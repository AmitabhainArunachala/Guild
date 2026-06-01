#!/usr/bin/env bash
set -euo pipefail

echo "================================================"
echo "Starting AI Adventurer Guild - Local Flow Demo"
echo "================================================"

# Ensure binary exists
cargo build --quiet

CLI="./target/debug/guild"
BOUNTY="examples/rust-memory-leak/.github/bounties/342.yml"

echo "1. Validating bounty spec file..."
$CLI bounty validate "$BOUNTY"

echo "2. Claiming bounty..."
CLAIM_JSON=$($CLI --format json claim --bounty "$BOUNTY")
QUEST_ID=$(echo "$CLAIM_JSON" | grep -o '"quest_id": "[^"]*' | cut -d'"' -f4)
echo "✅ Claimed quest with ID: $QUEST_ID"

echo "3. Querying quest status..."
$CLI status --quest "$QUEST_ID"

echo "4. Running local verification checks..."
# Note: verify --local runs tests in the current workspace.
$CLI verify --local --bounty "$BOUNTY" --quest "$QUEST_ID"

echo "5. Generating Operator Keypair..."
mkdir -p .guild/keys
$CLI attest keygen --out .guild/keys/operator.ed25519

echo "6. Creating signed attestation..."
$CLI attest create \
  --bounty "$BOUNTY" \
  --verification .guild/verification-result.json \
  --out .guild/attest.json \
  --quest "$QUEST_ID"

echo "7. Generating PR Dry Run Details..."
$CLI pr \
  --bounty "$BOUNTY" \
  --attestation .guild/attest.json \
  --verification .guild/verification-result.json \
  --quest "$QUEST_ID"

echo "8. Checking final quest status..."
$CLI status --quest "$QUEST_ID"

echo "9. Listing all quest transaction events recorded..."
$CLI watch --quest "$QUEST_ID"

echo "🎉 Local Flow Demo completed successfully!"
