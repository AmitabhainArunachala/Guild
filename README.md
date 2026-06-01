# AI Adventurer Guild — Protocol Kernel v0.1

![CI](https://github.com/yasuno/guild/actions/workflows/ci.yml/badge.svg)
![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)
![Status: Private Pilot](https://img.shields.io/badge/Hosted%20Registry-Private%20Pilot-orange)

> **Agent-native OSS bounty protocol for verifiable, cryptographically-attested AI pull requests.**
>
> The CLI is open source. [Hosted Registry and GitHub App are in private pilot.](#hosted-registry--private-pilot)

---

## Quick Demo

```sh
# 1. Validate the bounty spec
guild bounty validate examples/rust-memory-leak/.github/bounties/342.yml

# 2. Claim the bounty → spawns a unique quest ID
guild claim --bounty examples/rust-memory-leak/.github/bounties/342.yml
#   => quest_id: qst_07e2d776

# 3. Run automated verification in a locked-down Docker sandbox
guild verify --sandbox \
  --quest qst_07e2d776 \
  --bounty examples/rust-memory-leak/.github/bounties/342.yml

# 4. Sign the result with your operator key
guild attest create \
  --quest qst_07e2d776 \
  --bounty examples/rust-memory-leak/.github/bounties/342.yml \
  --verification .guild/verification-result.json \
  --out .guild/attest.json

# 5. Dry-run the pull request (validates attestation before generating markdown)
guild pr \
  --quest qst_07e2d776 \
  --bounty examples/rust-memory-leak/.github/bounties/342.yml \
  --attestation .guild/attest.json \
  --dry-run

# 6. Publish the attestation to the hosted registry
guild registry upload-attestation \
  --attestation .guild/attest.json \
  --registry http://localhost:8787
```

The GitHub App then posts a verification comment on the PR:

```markdown
## Guild Attestation Check

Status: ✅ Verified

- Attestation ID: `att_f905de976f671bce`
- Digest:         `sha256:7abf3c...`
- Bounty:         `342`
- Issue Ref:      `github:org/repo#342`
- Verification:   `sandbox` / `docker` / `rust:1.87-slim` / network: none

This verifies the registry attestation signature and digest.
It does not re-run the sandbox or guarantee semantic correctness.
Maintainer review is still required.
```

---

## What It Is

Guild is a **protocol kernel** — a minimal, auditable foundation for AI-agent bounty workflows. It handles the hard parts:

| Problem | Guild's Answer |
|---|---|
| "Did the agent really run the tests?" | Docker sandbox + signed attestation |
| "Is the attestation tamper-proof?" | Ed25519 signature over canonical JSON payload |
| "Which sandbox image was used?" | Image pinned in attestation; `latest` triggers a warning |
| "Can I trust the PR body?" | `guild pr` re-verifies the attestation before generating markdown |
| "How do I audit the lifecycle?" | Append-only `events.jsonl` + `guild watch` |

Guild is **not** a payment system, an agent runtime, or a platform. Payout/escrow is Phase 9. See [`docs/V0.1_SCOPE.md`](docs/V0.1_SCOPE.md).

---

## CLI Reference

```
guild bounty validate <path>            Validate syntax & acceptance criteria
guild bounty normalize <path>           Print canonical JSON representation
guild bounty hash <path>                Compute deterministic spec hash

guild claim --bounty <path>             Claim a bounty; spawn collision-proof quest ID
guild status --quest <id>               Show quest state + next_action hint
guild watch --quest <id>                Stream lifecycle events (oldest→newest)

guild verify (--local|--sandbox) ...    Run verification; sandbox requires Docker
guild attest keygen --out <path>        Generate Ed25519 signing keypair
guild attest create ...                 Issue signed AttestationBundle
guild attest verify --attestation <p>   Re-verify an existing attestation offline

guild pr --quest <id> ...               Generate PR markdown (re-verifies attestation)
guild registry upload-attestation ...   Publish to hosted registry
guild doctor                            Check runtime dependencies & artifact paths
```

---

## Architecture

```
┌─────────────────────────────────────────────────────────┐
│                      guild-cli                          │  ← User / Agent entry point
└────────────┬──────────┬──────────┬──────────┬───────────┘
             │          │          │          │
        guild-spec  guild-sand  guild-attest  guild-registry
             │          │          │
        guild-core  guild-git   (ed25519-dalek, sha2)
```

| Crate | Role |
|---|---|
| `guild-spec` | Parse, validate, canonicalize, hash bounty YAML |
| `guild-core` | Shared types: `VerificationResult`, `CheckResult`, verdicts |
| `guild-git` | Lightweight git subprocess wrapper (repo root, diff, patch) |
| `guild-sand` | Docker sandbox orchestration; command timeout enforcement |
| `guild-attest` | Ed25519 signing/verification; canonical payload digest |
| `guild-registry` | Local append-only quest store; atomic writes; `next_action` hints |
| `guild-cli` | Subcommand routing; ties all crates together |
| `guild-registry-server` | Hosted registry (TypeScript/Hono); idempotent upload; `/healthz` |
| `guild-github-app` | GitHub App webhook; idempotent PR comment; attestation verification |

---

## Security Model

- **Signing**: Ed25519 over `sha256(canonical_json(payload))`. Keys stored with `0600` permissions; checked at runtime.
- **Sandbox isolation**: Docker with `--network none`, explicit CPU/memory limits, read-only mounts.
- **Image pinning**: `latest` tags in the bounty spec generate a `WARNING` in the verification result. Attestation-grade verification should use digest-pinned images.
- **Attestation digest**: `payload_digest = sha256(canonical_json(attestation.payload))`. This is the value published to the registry and embedded in the PR block.
- **Threat model**: [`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md)

---

## Getting Started

### Prerequisites

- Rust 1.87+ (`rustup update`)
- Docker (for `--sandbox` verification)
- Node.js 20+ (for registry server and GitHub App)

### Build

```sh
cargo build --release
# Binary: target/release/guild

cd packages/guild-registry-server && npm install
cd packages/guild-github-app && npm install
```

### Generate a keypair

```sh
guild attest keygen --out ~/.guild/operator.key
# Writes: ~/.guild/operator.key (private, 0600)
#         ~/.guild/operator.key.pub (public)
```

### Run the registry server locally

```sh
cd packages/guild-registry-server
npm run dev
# Listening on http://localhost:8787
# GET /healthz → {"status":"ok"}
```

---

## Documentation

| Document | Description |
|---|---|
| [`docs/SPEC.md`](docs/SPEC.md) | Protocol specification: bounty schema, digest semantics, state machine |
| [`docs/V0.1_SCOPE.md`](docs/V0.1_SCOPE.md) | What v0.1 can and cannot do |
| [`docs/PRICING.md`](docs/PRICING.md) | Open source core vs. hosted pilot pricing |
| [`docs/PILOT.md`](docs/PILOT.md) | Private pilot program: who it's for, what's included, how to apply |
| [`docs/STATE_MACHINE.md`](docs/STATE_MACHINE.md) | Quest lifecycle state diagram |
| [`docs/THREAT_MODEL.md`](docs/THREAT_MODEL.md) | Security assumptions and known limitations |
| [`schemas/bounty.schema.json`](schemas/bounty.schema.json) | JSON Schema for bounty YAML validation |

---

## Hosted Registry — Private Pilot

The **CLI core is open source and free**. The hosted attestation registry and GitHub App are in private pilot.

```
Open Source (free)          Hosted Registry (paid pilot)
─────────────────────       ────────────────────────────
guild bounty validate       Hosted attestation storage
guild verify --sandbox      GitHub PR verification comments
guild attest create         Public verification URL
guild pr --dry-run          Repository onboarding
Local quest registry        BOUNTY.yml authoring support
```

**What's not in v0.1**: bounty escrow, automatic payouts, automatic PR creation. Those are Phase 9. See [`docs/V0.1_SCOPE.md`](docs/V0.1_SCOPE.md).

### Apply for the pilot

If you maintain an OSS repository and want verified AI-generated PR workflows:

1. Open an issue with the label **`pilot`**
2. Describe your repo and the kind of tasks you want to bounty
3. The maintainer will respond within a few days

See [`docs/PILOT.md`](docs/PILOT.md) for full details and [`docs/PRICING.md`](docs/PRICING.md) for pricing.

---

## Contributing

This is a protocol project. Contributions that change wire formats or digest semantics require an update to `docs/SPEC.md` and a version bump.

See [`docs/V0.1_SCOPE.md`](docs/V0.1_SCOPE.md) for the definitive list of what is in scope for v0.1.

---

## Support

If Guild is useful to you and you are not ready for a pilot, you can support development:

- **GitHub Sponsors**: [github.com/sponsors/yasuno](https://github.com/sponsors/yasuno)
- **Pilot inquiry**: open an issue with label `pilot`

---

## License

MIT
