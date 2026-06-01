import express from 'express';
import Database from 'better-sqlite3';
import * as crypto from 'crypto';
import * as path from 'path';
import * as fs from 'fs';
// __dirname is globally available in CommonJS output


const PORT = process.env.PORT || 8787;
const DB_DIR = path.resolve(__dirname, '../../../.guild-registry');
if (!fs.existsSync(DB_DIR)) {
  fs.mkdirSync(DB_DIR, { recursive: true });
}
const DB_PATH = path.join(DB_DIR, 'registry.db');
const db = new Database(DB_PATH);

// Initialize tables
db.exec(`
  CREATE TABLE IF NOT EXISTS bounties(
    bounty_global_id text primary key,
    bounty_id text not null,
    issue_ref text not null,
    spec_hash text not null,
    spec_json text not null,
    created_at text not null
  );

  CREATE TABLE IF NOT EXISTS quests(
    quest_id text primary key,
    bounty_global_id text not null,
    state text not null,
    operator_id text,
    agent_id text,
    created_at text not null,
    updated_at text not null
  );

  CREATE TABLE IF NOT EXISTS attestations(
    attestation_id text primary key,
    quest_id text,
    bounty_global_id text not null,
    digest text not null,
    payload_json text not null,
    signature_json text not null,
    created_at text not null
  );

  CREATE TABLE IF NOT EXISTS events(
    id integer primary key autoincrement,
    quest_id text,
    type text not null,
    event_json text not null,
    created_at text not null
  );
`);

const app = express();
app.use(express.json({ limit: '2mb' }));

// GET /healthz
app.get('/healthz', (req, res) => {
  res.json({
    ok: true,
    service: "guild-registry-server",
    version: "0.1.0-rc.1",
    access_mode: "private_pilot",
    note: "Hosted registry is in private pilot. See https://github.com/yasuno/guild/blob/main/docs/PILOT.md"
  });
});

function sortObjectKeys(val: any): any {
  if (val === null || typeof val !== 'object') {
    return val;
  }
  if (Array.isArray(val)) {
    return val.map(sortObjectKeys);
  }
  const sorted: Record<string, any> = {};
  const keys = Object.keys(val).sort();
  for (const key of keys) {
    sorted[key] = sortObjectKeys(val[key]);
  }
  return sorted;
}

function canonicalizePayload(payload: any): string {
  const sorted = sortObjectKeys(payload);
  return JSON.stringify(sorted);
}

function verifyEd25519Signature(publicKeyHex: string, signatureHex: string, data: Buffer): boolean {
  try {
    const publicKey = crypto.createPublicKey({
      key: Buffer.concat([
        Buffer.from([0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00]),
        Buffer.from(publicKeyHex, 'hex')
      ]),
      format: 'der',
      type: 'spki'
    });
    
    return crypto.verify(
      undefined,
      data,
      publicKey,
      Buffer.from(signatureHex, 'hex')
    );
  } catch (err) {
    return false;
  }
}

// POST /v0/attestations
app.post('/v0/attestations', (req, res) => {
  try {
    const bundle = req.body;
    if (!bundle || !bundle.payload || !bundle.signature) {
      return res.status(400).json({ error: 'Invalid attestation bundle structure' });
    }

    const { payload, signature } = bundle;
    const { attestation_id, quest_id, bounty_id, bounty_spec_hash, bounty_global_id, issue_ref, created_at } = payload;

    if (!attestation_id || !bounty_id || !bounty_global_id) {
      return res.status(400).json({ error: 'Missing required payload fields' });
    }

    // 1. Check duplicate attestation_id and digest consistency for idempotency
    const existing = db.prepare('SELECT digest FROM attestations WHERE attestation_id = ?').get(attestation_id) as { digest: string } | undefined;
    if (existing) {
      let canonicalStr: string;
      try {
        canonicalStr = canonicalizePayload(payload);
      } catch (e: any) {
        return res.status(400).json({ error: `Payload canonicalization failed: ${e.message}` });
      }
      const dataBuffer = Buffer.from(canonicalStr, 'utf8');
      const hasher = crypto.createHash('sha256');
      hasher.update(dataBuffer);
      const recomputedDigest = `sha256:${hasher.digest('hex')}`;

      if (existing.digest === recomputedDigest) {
        return res.status(200).json({
          uploaded: true,
          attestation_id,
          digest: recomputedDigest,
          registry_url: `http://localhost:${PORT}/v0/attestations/${attestation_id}`,
          message: "already uploaded"
        });
      } else {
        return res.status(409).json({ error: `Conflict: attestation_id ${attestation_id} already exists with a different digest` });
      }
    }

    // 2. Canonicalize payload and check signature
    let canonicalStr: string;
    try {
      canonicalStr = canonicalizePayload(payload);
    } catch (e: any) {
      return res.status(400).json({ error: `Payload canonicalization failed: ${e.message}` });
    }

    const dataBuffer = Buffer.from(canonicalStr, 'utf8');
    const isValidSignature = verifyEd25519Signature(signature.public_key, signature.signature, dataBuffer);
    if (!isValidSignature) {
      return res.status(400).json({ error: 'Ed25519 signature verification failed' });
    }

    // 3. Recompute digest (payload only)
    const hasher = crypto.createHash('sha256');
    hasher.update(dataBuffer);
    const recomputedDigest = `sha256:${hasher.digest('hex')}`;

    // 4. Save to DB
    const insertAtt = db.prepare(`
      INSERT INTO attestations (attestation_id, quest_id, bounty_global_id, digest, payload_json, signature_json, created_at)
      VALUES (?, ?, ?, ?, ?, ?, ?)
    `);
    
    insertAtt.run(
      attestation_id,
      quest_id || null,
      bounty_global_id,
      recomputedDigest,
      JSON.stringify(payload),
      JSON.stringify(signature),
      created_at
    );

    // Upsert Bounty
    const insertBounty = db.prepare(`
      INSERT INTO bounties (bounty_global_id, bounty_id, issue_ref, spec_hash, spec_json, created_at)
      VALUES (?, ?, ?, ?, ?, ?)
      ON CONFLICT(bounty_global_id) DO NOTHING
    `);
    insertBounty.run(
      bounty_global_id,
      bounty_id,
      issue_ref,
      bounty_spec_hash.replace('sha256:', ''),
      JSON.stringify({ id: bounty_id, issue_ref }),
      created_at
    );

    // If quest_id is present, upsert Quest as 'attested'
    if (quest_id) {
      const insertQuest = db.prepare(`
        INSERT INTO quests (quest_id, bounty_global_id, state, operator_id, agent_id, created_at, updated_at)
        VALUES (?, ?, 'attested', null, null, ?, ?)
        ON CONFLICT(quest_id) DO UPDATE SET
          state = 'attested',
          updated_at = excluded.updated_at
      `);
      insertQuest.run(quest_id, bounty_global_id, created_at, created_at);

      // Append event
      const insertEvent = db.prepare(`
        INSERT INTO events (quest_id, type, event_json, created_at)
        VALUES (?, 'quest.attested', ?, ?)
      `);
      insertEvent.run(
        quest_id,
        JSON.stringify({ attestation_id, digest: recomputedDigest }),
        created_at
      );
    }

    return res.status(201).json({
      uploaded: true,
      attestation_id,
      digest: recomputedDigest,
      registry_url: `http://localhost:${PORT}/v0/attestations/${attestation_id}`
    });
  } catch (err: any) {
    return res.status(500).json({ error: err.message });
  }
});

// GET /v0/attestations/:id
app.get('/v0/attestations/:id', (req, res) => {
  try {
    const id = req.params.id;
    const row = db.prepare('SELECT * FROM attestations WHERE attestation_id = ?').get(id) as any;
    if (!row) {
      return res.status(404).json({ error: `Attestation ${id} not found` });
    }
    return res.json({
      attestation_id: row.attestation_id,
      quest_id: row.quest_id,
      bounty_global_id: row.bounty_global_id,
      digest: row.digest,
      payload: JSON.parse(row.payload_json),
      signature: JSON.parse(row.signature_json),
      created_at: row.created_at
    });
  } catch (err: any) {
    return res.status(500).json({ error: err.message });
  }
});

// GET /v0/attestations/:id/verify
app.get('/v0/attestations/:id/verify', (req, res) => {
  try {
    const id = req.params.id;
    const row = db.prepare('SELECT * FROM attestations WHERE attestation_id = ?').get(id) as any;
    if (!row) {
      return res.status(404).json({ error: `Attestation ${id} not found` });
    }

    const payload = JSON.parse(row.payload_json);
    const signature = JSON.parse(row.signature_json);

    // Cryptographic self-consistency verification
    const canonicalStr = canonicalizePayload(payload);
    const dataBuffer = Buffer.from(canonicalStr, 'utf8');
    const isValidSignature = verifyEd25519Signature(signature.public_key, signature.signature, dataBuffer);

    const hasher = crypto.createHash('sha256');
    hasher.update(dataBuffer);
    const recomputedDigest = `sha256:${hasher.digest('hex')}`;

    const digestMatches = recomputedDigest === row.digest;

    return res.json({
      attestation_id: id,
      valid: isValidSignature && digestMatches,
      details: {
        signature_valid: isValidSignature,
        digest_matches: digestMatches,
        digest: row.digest
      }
    });
  } catch (err: any) {
    return res.status(500).json({ error: err.message });
  }
});

app.listen(PORT, () => {
  console.log(`Guild registry server listening on port ${PORT}`);
});
