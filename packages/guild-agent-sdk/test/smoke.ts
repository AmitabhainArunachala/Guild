import { Guild } from '../dist/index.js';
import * as path from 'path';
import * as fs from 'fs';
import { fileURLToPath } from 'url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

async function main() {
  console.log('Starting SDK E2E Smoke Test...');

  const binPath = path.resolve(__dirname, '../../../target/debug/guild');
  const guild = new Guild(binPath);

  const bountyPath = path.resolve(__dirname, '../../../examples/rust-memory-leak/.github/bounties/342.yml');

  // 1. Validate Bounty YML
  console.log('1. Validating bounty...');
  const isValid = guild.bounty.validate(bountyPath);
  console.log('Bounty valid:', isValid);
  if (!isValid) {
    throw new Error('Bounty validation failed');
  }

  // 2. Claim Bounty -> Get Quest ID
  console.log('2. Claiming bounty...');
  const claimRes = guild.registry.claim({ bounty: bountyPath });
  console.log('Claim result:', claimRes);
  const questId = claimRes.quest_id;
  if (!questId) {
    throw new Error('Failed to claim quest');
  }

  // 3. Status Check (Claimed)
  console.log('3. Checking status (Claimed)...');
  let statusRes = guild.registry.status({ quest: questId });
  console.log('Status state:', statusRes.state);
  if (statusRes.state !== 'claimed') {
    throw new Error(`Expected state claimed, got ${statusRes.state}`);
  }

  // 4. Verify in sandbox with quest ID
  console.log('4. Running verification in sandbox with quest ID...');
  const verifyRes = guild.verify({
    mode: 'sandbox',
    bounty: bountyPath,
    quest: questId,
    base: 'main'
  });
  console.log('Verify result verdict:', verifyRes.verdict);
  if (verifyRes.verdict !== 'pass') {
    throw new Error(`Expected pass, got ${verifyRes.verdict}`);
  }

  // 5. Status Check (Verified)
  console.log('5. Checking status (Verified)...');
  statusRes = guild.registry.status({ quest: questId });
  console.log('Status state:', statusRes.state);
  if (statusRes.state !== 'verified') {
    throw new Error(`Expected state verified, got ${statusRes.state}`);
  }

  // 6. Generate attestation key and create attestation
  console.log('6. Creating attestation...');
  const keyPath = path.resolve(__dirname, '../temp_operator.ed25519');
  if (fs.existsSync(keyPath)) {
    fs.unlinkSync(keyPath);
  }
  const pubPath = keyPath + '.pub';
  if (fs.existsSync(pubPath)) {
    fs.unlinkSync(pubPath);
  }

  guild.attest.keygen(keyPath);

  const verResultJsonPath = path.resolve(__dirname, '../../../.guild/verification-result.json');
  const attestJsonPath = path.resolve(__dirname, '../temp_attest.json');

  if (fs.existsSync(attestJsonPath)) {
    fs.unlinkSync(attestJsonPath);
  }

  const attestRes = guild.attest.create({
    bounty: bountyPath,
    verification: verResultJsonPath,
    out: attestJsonPath,
    quest: questId,
    key: keyPath
  });
  console.log('Attest result attestation_id:', attestRes.payload.attestation_id);

  // 7. Status Check (Attested)
  console.log('7. Checking status (Attested)...');
  statusRes = guild.registry.status({ quest: questId });
  console.log('Status state:', statusRes.state);
  if (statusRes.state !== 'attested') {
    throw new Error(`Expected state attested, got ${statusRes.state}`);
  }

  // 8. PR Dry-run
  console.log('8. Generating PR dry-run...');
  const prRes = guild.pr.dryRun({
    bounty: bountyPath,
    attestation: attestJsonPath,
    verification: verResultJsonPath,
    quest: questId
  });
  console.log('PR Dry run branch:', prRes.branch);

  // 9. Status Check (PrDryRun)
  console.log('9. Checking status (PrDryRun)...');
  statusRes = guild.registry.status({ quest: questId });
  console.log('Status state:', statusRes.state);
  if (statusRes.state !== 'pr_dry_run') {
    throw new Error(`Expected state pr_dry_run, got ${statusRes.state}`);
  }

  // 9.5 Watch Events Check
  console.log('9.5. Watching quest events...');
  const watchRes = guild.registry.watch({ quest: questId });
  console.log('Watch events found:', watchRes.length);
  if (!Array.isArray(watchRes) || watchRes.length === 0) {
    throw new Error('Expected watch to return quest events array');
  }

  // 10. Clean up temporary files
  console.log('10. Cleaning up temp files...');
  if (fs.existsSync(keyPath)) fs.unlinkSync(keyPath);
  if (fs.existsSync(pubPath)) fs.unlinkSync(pubPath);
  if (fs.existsSync(attestJsonPath)) fs.unlinkSync(attestJsonPath);

  console.log('SDK E2E Smoke Test PASSED successfully!');
}

main().catch((err) => {
  console.error('Smoke test failed:', err);
  process.exit(1);
});
