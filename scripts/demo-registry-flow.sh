#!/usr/bin/env bash
set -euo pipefail

echo "================================================"
echo "Starting AI Adventurer Guild - Registry Flow Demo"
echo "================================================"

# Compile project
cargo build --quiet
npm run build --workspaces

CLI="./target/debug/guild"
BOUNTY="examples/rust-memory-leak/.github/bounties/342.yml"
REGISTRY_URL="http://localhost:8787"

# Launch server
echo "1. Starting Hosted Registry Server..."
node packages/guild-registry-server/dist/index.js &
SERVER_PID=$!

cleanup() {
  echo "Terminating Registry Server (PID: $SERVER_PID)..."
  kill "$SERVER_PID" || true
}
trap cleanup EXIT

# Wait for server startup
sleep 2

# Check healthz
echo "2. Checking Registry server health endpoint..."
curl -s "$REGISTRY_URL/healthz"
echo -e "\n"

echo "3. Claiming bounty..."
CLAIM_JSON=$($CLI --format json claim --bounty "$BOUNTY")
QUEST_ID=$(echo "$CLAIM_JSON" | grep -o '"quest_id": "[^"]*' | cut -d'"' -f4)
echo "✅ Claimed quest with ID: $QUEST_ID"

echo "4. Running sandbox container verification checks..."
$CLI verify --sandbox --bounty "$BOUNTY" --quest "$QUEST_ID"

echo "5. Generating Operator Keypair..."
mkdir -p .guild/keys
$CLI attest keygen --out .guild/keys/operator.ed25519

echo "6. Creating signed attestation..."
$CLI attest create \
  --bounty "$BOUNTY" \
  --verification .guild/verification-result.json \
  --out .guild/attest.json \
  --quest "$QUEST_ID"

echo "7. Uploading Attestation to hosted registry server..."
$CLI registry upload-attestation --attestation .guild/attest.json --registry "$REGISTRY_URL"

echo "8. Checking verifying status endpoint on registry server..."
curl -s "$REGISTRY_URL/v0/attestations/$(cat .guild/attest.json | grep -o '"attestation_id": "[^"]*' | head -n 1 | cut -d'"' -f4)/verify"
echo -e "\n"

echo "🎉 Hosted Registry Flow Demo completed successfully!"
