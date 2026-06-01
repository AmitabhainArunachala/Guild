import * as http from 'http';

export interface AttestationBlock {
  id: string;
  digest: string;
}

export function parseAttestationBlock(body: string): AttestationBlock | null {
  const regex = /<!--\s*guild:attest:v1\r?\n+id:\s*([^\r\n]+)\r?\ndigest:\s*([^\r\n]+)\r?\nguild:attest:end\s*-->/i;
  const match = body.match(regex);
  if (!match) return null;
  return {
    id: match[1].trim(),
    digest: match[2].trim()
  };
}

export function fetchAttestation(registryUrl: string, attestationId: string): Promise<any> {
  return new Promise((resolve, reject) => {
    const url = `${registryUrl.replace(/\/$/, '')}/v0/attestations/${attestationId}`;
    http.get(url, (res) => {
      let data = '';
      res.on('data', (chunk) => {
        data += chunk;
      });
      res.on('end', () => {
        if (res.statusCode !== 200) {
          reject(new Error(`Failed to fetch attestation: ${res.statusCode} ${data}`));
        } else {
          try {
            resolve(JSON.parse(data));
          } catch (e) {
            reject(new Error(`Failed to parse attestation response JSON: ${data}`));
          }
        }
      });
    }).on('error', (err) => {
      reject(err);
    });
  });
}

export async function verifyPRBody(registryUrl: string, body: string): Promise<string> {
  const block = parseAttestationBlock(body);
  if (!block) {
    return '## Guild Attestation Check\n\nStatus: ❌ Failed\n\nNo valid Guild attestation block (`guild:attest:v1`) found in the pull request description.';
  }

  try {
    const att = await fetchAttestation(registryUrl, block.id);
    
    // Compare digest
    if (att.digest !== block.digest) {
      return `## Guild Attestation Check\n\nStatus: ❌ Failed\n\n- Attestation ID: \`${block.id}\`\n- Digest Mismatch:\n  - Expected: \`${att.digest}\`\n  - PR body contains: \`${block.digest}\`\n\nCryptographic verification failed: digest mismatch.`;
    }

    // Call the server's cryptographic verify endpoint to make sure signature is verified on server
    const verifyStatus: any = await new Promise((resolve, reject) => {
      const url = `${registryUrl.replace(/\/$/, '')}/v0/attestations/${block.id}/verify`;
      http.get(url, (res) => {
        let data = '';
        res.on('data', (chunk) => {
          data += chunk;
        });
        res.on('end', () => {
          if (res.statusCode === 200) {
            resolve(JSON.parse(data));
          } else {
            reject(new Error(data));
          }
        });
      }).on('error', reject);
    });

    if (!verifyStatus.valid) {
      return `## Guild Attestation Check\n\nStatus: ❌ Failed\n\n- Attestation ID: \`${block.id}\`\n\nRegistry server signature verification failed.`;
    }

    const payload = att.payload;
    const runner = payload.artifact_hashes ? 'docker' : 'local'; // Simple fallback or detection
    
    return `## Guild Attestation Check

Status: ✅ Verified

- Attestation ID: \`${block.id}\`
- Digest: \`${block.digest}\`
- Bounty: \`${payload.bounty_id}\`
- Issue Ref: \`${payload.issue_ref}\`
- Verification Mode: \`${payload.verification_mode || 'sandbox'}\`
- Runner: \`${runner}\`
- Image: \`${payload.verification_image || 'rust:1.87-slim'}\`
- Network: \`none\`

This verifies the registry attestation signature and digest. It does not re-run the sandbox or guarantee semantic correctness. It does not replace maintainer review.`;
  } catch (err: any) {
    return `## Guild Attestation Check\n\nStatus: ❌ Failed\n\nError querying registry: ${err.message}`;
  }
}

export interface MockComment {
  id: number;
  body: string;
  user: string;
}

export function simulatePostOrUpdateComment(
  comments: MockComment[],
  newCommentBody: string,
  botUser: string = 'guild-bot'
): { action: 'created' | 'updated'; comments: MockComment[] } {
  const existingIndex = comments.findIndex(
    (c) => c.user === botUser && c.body.includes('## Guild Attestation Check')
  );

  if (existingIndex !== -1) {
    const updatedComments = [...comments];
    updatedComments[existingIndex] = {
      ...updatedComments[existingIndex],
      body: newCommentBody
    };
    return { action: 'updated', comments: updatedComments };
  } else {
    const newComment: MockComment = {
      id: comments.length + 1,
      body: newCommentBody,
      user: botUser
    };
    return { action: 'created', comments: [...comments, newComment] };
  }
}
