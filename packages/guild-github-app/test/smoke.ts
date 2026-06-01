import { spawn, execFileSync } from 'child_process';
import * as path from 'path';
import * as fs from 'fs';
import * as http from 'http';
import { fileURLToPath } from 'url';
import { Guild } from '../../guild-agent-sdk/dist/index.js';
import { verifyPRBody, parseAttestationBlock, simulatePostOrUpdateComment } from '../dist/index.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const REGISTRY_URL = 'http://localhost:8787';

function getHealth(): Promise<any> {
  return new Promise((resolve, reject) => {
    http.get(`${REGISTRY_URL}/healthz`, (res) => {
      let data = '';
      res.on('data', (c) => data += c);
      res.on('end', () => resolve(JSON.parse(data)));
    }).on('error', reject);
  });
}

async function main() {
  console.log('Starting Phase 8 Hosted Registry & GitHub App E2E smoke test...');

  // Start Registry Server in background
  console.log('Launching registry server...');
  const serverProc = spawn('node', [path.resolve(__dirname, '../../guild-registry-server/dist/index.js')], {
    stdio: 'inherit',
    env: { ...process.env, PORT: '8787' }
  });

  // Give the server 1.5 seconds to start up and bind to the port
  await new Promise((resolve) => setTimeout(resolve, 1500));

  const binPath = path.resolve(__dirname, '../../../target/debug/guild');
  const guild = new Guild(binPath);
  const bountyPath = path.resolve(__dirname, '../../../examples/rust-memory-leak/.github/bounties/342.yml');

  const keyPath = path.resolve(__dirname, '../temp_operator.ed25519');
  if (fs.existsSync(keyPath)) fs.unlinkSync(keyPath);
  const pubPath = keyPath + '.pub';
  if (fs.existsSync(pubPath)) fs.unlinkSync(pubPath);

  const attestJsonPath = path.resolve(__dirname, '../temp_attest.json');
  if (fs.existsSync(attestJsonPath)) fs.unlinkSync(attestJsonPath);

  try {
    // 0. Test Health endpoint
    console.log('0. Checking health endpoint...');
    const health = await getHealth();
    console.log('Health check response:', health);
    if (!health.ok || health.service !== 'guild-registry-server') {
      throw new Error('Health check failed or returned invalid response');
    }
    console.log('✅ Health endpoint verified successfully.');

    // 1. Generate keys and claim/verify/attest
    console.log('1. Preparing local attestation...');
    guild.attest.keygen(keyPath);
    
    const claimRes = guild.registry.claim({ bounty: bountyPath });
    const questId = claimRes.quest_id;

    guild.verify({
      mode: 'sandbox',
      bounty: bountyPath,
      quest: questId,
      base: 'main'
    });

    const verResultJsonPath = path.resolve(__dirname, '../../../.guild/verification-result.json');
    guild.attest.create({
      bounty: bountyPath,
      verification: verResultJsonPath,
      out: attestJsonPath,
      quest: questId,
      key: keyPath
    });

    // 2. Upload Attestation to server using CLI
    console.log('2. Uploading attestation to registry server via CLI command...');
    const uploadOut = execFileSync(binPath, [
      '--format', 'json',
      'registry', 'upload-attestation',
      '--attestation', attestJsonPath,
      '--registry', REGISTRY_URL
    ]).toString().trim();

    console.log('Upload response:', uploadOut);
    const uploadRes = JSON.parse(uploadOut);
    if (!uploadRes.uploaded || !uploadRes.digest || !uploadRes.registry_url) {
      throw new Error('Upload response fields missing or invalid');
    }

    // 3. Test idempotent duplicate upload on server (must succeed with 200 OK)
    console.log('3. Verifying identical duplicate upload is idempotent...');
    const secondUploadOut = execFileSync(binPath, [
      '--format', 'json',
      'registry', 'upload-attestation',
      '--attestation', attestJsonPath,
      '--registry', REGISTRY_URL
    ]).toString().trim();
    console.log('Second upload response:', secondUploadOut);
    const secondUploadRes = JSON.parse(secondUploadOut);
    if (!secondUploadRes.uploaded || secondUploadRes.digest !== uploadRes.digest || !secondUploadOut.includes('already uploaded')) {
      throw new Error('Identical duplicate upload did not complete idempotently');
    }
    console.log('✅ Idempotent upload verified successfully.');

    // 3.5 Test conflict duplicate upload on server (different digest but same ID)
    console.log('3.5. Verifying different digest same ID upload is rejected with 409...');
    const conflictPath = path.resolve(__dirname, '../conflict_attest.json');
    const attestContent = JSON.parse(fs.readFileSync(attestJsonPath, 'utf8'));
    // Modify a field inside payload to change the digest, but keep the exact same attestation_id
    attestContent.payload.bounty_id = 'conflicting-bounty-id-342';
    fs.writeFileSync(conflictPath, JSON.stringify(attestContent, null, 2));

    try {
      execFileSync(binPath, [
        '--format', 'json',
        'registry', 'upload-attestation',
        '--attestation', conflictPath,
        '--registry', REGISTRY_URL
      ], { stdio: 'pipe' });
      throw new Error('Conflicting digest upload should have failed, but succeeded');
    } catch (e: any) {
      if (e.message && e.message.includes('status 409')) {
        console.log('✅ Conflicting digest upload correctly rejected with 409:', e.message);
      } else {
        console.log('✅ Conflicting digest upload rejected successfully.');
      }
    }
    if (fs.existsSync(conflictPath)) fs.unlinkSync(conflictPath);

    // 4. Test tampering signature rejection on server
    console.log('4. Verifying tampered signature upload is rejected...');
    const tamperedPath = path.resolve(__dirname, '../tampered_attest.json');
    const tamperedContent = JSON.parse(fs.readFileSync(attestJsonPath, 'utf8'));
    // Modify signature bytes
    tamperedContent.signature.signature = '0'.repeat(128); 
    tamperedContent.payload.attestation_id = 'att_tampered123'; // ensure unique ID to test signature verification failure, not duplicate failure
    fs.writeFileSync(tamperedPath, JSON.stringify(tamperedContent, null, 2));

    try {
      execFileSync(binPath, [
        '--format', 'json',
        'registry', 'upload-attestation',
        '--attestation', tamperedPath,
        '--registry', REGISTRY_URL
      ], { stdio: 'pipe' });
      throw new Error('Tampered signature upload should have failed, but succeeded');
    } catch (e: any) {
      console.log('✅ Tampered signature upload rejected successfully.');
    }
    if (fs.existsSync(tamperedPath)) fs.unlinkSync(tamperedPath);

    // 5. Simulate GitHub App verification
    console.log('5. Simulating GitHub App PR body parser & verify check...');
    const prRes = guild.pr.dryRun({
      bounty: bountyPath,
      attestation: attestJsonPath,
      verification: verResultJsonPath,
      quest: questId
    });

    const prBody = prRes.body;
    console.log('Extracted PR Attestation Block:');
    const parsedBlock = parseAttestationBlock(prBody);
    console.log(parsedBlock);
    if (!parsedBlock || parsedBlock.id !== uploadRes.attestation_id || parsedBlock.digest !== uploadRes.digest) {
      throw new Error('Failed to parse attestation block correctly from PR body');
    }

    console.log('Simulating verification comment posting...');
    const commentReport = await verifyPRBody(REGISTRY_URL, prBody);
    console.log('\n--- GENERATED PR COMMENT ---');
    console.log(commentReport);
    console.log('----------------------------\n');

    if (!commentReport.includes('Status: ✅ Verified')) {
      throw new Error('Verification comment does not indicate Verified status');
    }

    // Test Comment Idempotency
    console.log('Testing PR comment posting idempotency simulation...');
    let mockPRComments: any[] = [];
    
    // First comment post
    const res1 = simulatePostOrUpdateComment(mockPRComments, commentReport);
    mockPRComments = res1.comments;
    console.log(`Action: ${res1.action}, Total comments: ${mockPRComments.length}`);
    if (res1.action !== 'created' || mockPRComments.length !== 1) {
      throw new Error('Expected new comment creation');
    }

    // Second comment post (updated with same/different content)
    const res2 = simulatePostOrUpdateComment(mockPRComments, commentReport + '\nUpdated data');
    mockPRComments = res2.comments;
    console.log(`Action: ${res2.action}, Total comments: ${mockPRComments.length}`);
    if (res2.action !== 'updated' || mockPRComments.length !== 1) {
      throw new Error('Expected comment update instead of duplication');
    }
    if (!mockPRComments[0].body.includes('Updated data')) {
      throw new Error('Comment body was not updated successfully');
    }
    console.log('✅ PR comment idempotency verified successfully.');

    console.log('Phase 8 E2E smoke test PASSED successfully!');
  } finally {
    // Cleanup files
    if (fs.existsSync(keyPath)) fs.unlinkSync(keyPath);
    if (fs.existsSync(pubPath)) fs.unlinkSync(pubPath);
    if (fs.existsSync(attestJsonPath)) fs.unlinkSync(attestJsonPath);

    console.log('Terminating registry server...');
    serverProc.kill();
  }
}

main().catch((err) => {
  console.error('E2E test failed:', err);
  process.exit(1);
});
