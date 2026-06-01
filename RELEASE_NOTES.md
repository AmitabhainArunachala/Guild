# AI Adventurer Guild v0.1.0-rc.1

First public release candidate.

An agent-native OSS bounty protocol for sandbox-verified, cryptographically-signed, AI-generated pull requests.

**The CLI core is open source. Hosted Registry and GitHub App verification are available as a [private pilot](docs/PILOT.md).**

---

## What's in this release

### Protocol kernel
- `BOUNTY.yml` validation, canonicalization, and deterministic hashing
- Quest lifecycle with collision-resistant `qst_` IDs and append-only event log
- `next_action` hints for agent loop integration
- Local and Docker sandbox verification with command timeout enforcement
- `latest` image tag detection → `WARNING` in verification result

### Attestation
- Ed25519 signed `AttestationBundle`
- Digest: `sha256(canonical_json(attestation.payload))`
- Artifact hash verification (verification result JSON, git patch)
- Offline re-verification via `guild attest verify`

### PR dry-run
- Re-verifies attestation before generating any markdown
- Non-`pass` verdicts are rejected before any output
- Embeds attestation block, environment metadata, risk notes, `Closes #<issue>`

### Hosted Registry (private pilot)
- `POST /v0/attestations` with Ed25519 server-side re-verification
- Idempotent upload (same ID + digest → `200 OK`; ID collision → `409 Conflict`)
- `GET /healthz` with `access_mode: "private_pilot"`

### GitHub App (private pilot)
- Idempotent PR verification comment
- Shows attestation ID, payload digest, sandbox environment, risk notes

---

## What's not in this release

- Bounty escrow or payouts (Phase 9)
- Automatic PR creation or merge
- Durable registry persistence (in-memory only; data lost on restart)

See [docs/V0.1_SCOPE.md](docs/V0.1_SCOPE.md) for the full list.

---

## Getting started

```sh
cargo build --release
guild bounty validate examples/rust-memory-leak/.github/bounties/342.yml
guild attest keygen --out ~/.guild/operator.key
```

Full walkthrough in [README.md](README.md).

---

## Interested in the hosted pilot?

Open an issue with the label **`pilot`** or see [docs/PILOT.md](docs/PILOT.md).
