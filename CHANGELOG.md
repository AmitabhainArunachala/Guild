# Changelog

All notable changes to Guild are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).
Guild uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [0.1.0-rc.1] — 2026-06

First public release candidate of the Guild Protocol Kernel.

### Added

#### Bounty Specification (`guild-spec`)
- Parse, validate, and canonicalize `BOUNTY.yml` files against `schemas/bounty.schema.json`
- Deterministic content-addressed hash (`sha256` over canonical JSON)
- CLI commands: `guild bounty validate`, `guild bounty normalize`, `guild bounty hash`

#### Quest Lifecycle (`guild-registry`)
- `guild claim`: generates collision-resistant `qst_` quest IDs; retries on collision
- Append-only `events.jsonl` event log; events exposed via `guild watch` (oldest→newest)
- `guild status --quest <id>`: returns current state + `next_action` hint for agent loops
- State machine: `claimed → verified → attested → pr_dry_run`; `abandoned` from any live state
- Atomic quest record writes via `.json.tmp` + `rename`

#### Verification (`guild-sand`)
- `guild verify --local`: run acceptance criteria in the current shell environment
- `guild verify --sandbox`: isolated Docker container with `--network none`, CPU/memory limits,
  read-only workspace mount, and per-command timeout enforcement
- `latest` image tag detection: emits `WARNING` in verification result
- Profile-based image fallback with `WARNING` annotation when no image is pinned in the spec

#### Attestation (`guild-attest`)
- `guild attest keygen --out <path>`: generate Ed25519 signing keypair; private key written `0600`
- `guild attest create`: sign `AttestationBundle` over `sha256(canonical_json(payload))`
  - Payload includes: sandbox environment (image, runner, network), artifact hashes, git patch, timestamps
  - Verdict must be `pass`; non-passing verification results are rejected
- `guild attest verify --attestation <path>`: offline signature + digest re-verification
- Key permission runtime check

#### PR Dry-Run (`guild-cli pr`)
- Re-verifies attestation (signature + digest + artifact hashes) before generating any markdown
- Embeds attestation block in PR body: ID, `payload_digest`, bounty ref, environment info, risk notes
- Appends `Closes #<issue>` footer
- Derives branch name from short attestation ID (`guild/att-<short_id>`)
- Rejects non-`pass` verdicts before any output is produced

#### Hosted Registry (`guild-registry-server`)
- `POST /v0/attestations`: upload signed attestation bundle
  - Idempotent: identical ID + digest → `200 OK`; ID collision with different digest → `409 Conflict`
  - Re-verifies Ed25519 signature and payload digest on ingestion
  - Request body size limit: 64 KB
- `GET /v0/attestations/:id`: retrieve attestation by ID
- `GET /healthz`: liveness probe

#### GitHub App (`guild-github-app`)
- Posts or updates a single idempotent "Guild Attestation Check" comment on a PR
- Re-verifies signature and digest against hosted registry
- Surfaces environment metadata and risk notes in the comment body

#### Developer Experience
- `guild doctor`: checks Docker, keypair, and registry folder readiness
- Demo scripts: `scripts/demo-local.sh`, `scripts/demo-sandbox.sh`
- CI workflow: `.github/workflows/ci.yml` — runs `cargo fmt --check`, `cargo clippy -D warnings`,
  `cargo test --all`, TypeScript build check

#### Documentation
- `README.md`: Quick Demo first, then architecture, CLI reference, security model
- `docs/SPEC.md`: protocol specification (bounty schema, digest semantics, state machine)
- `docs/V0.1_SCOPE.md`: definitive Can Do / Cannot Do / Deferred feature list
- `docs/STATE_MACHINE.md`: quest lifecycle state diagram
- `docs/THREAT_MODEL.md`: security assumptions and known limitations
- `schemas/bounty.schema.json`: JSON Schema for bounty YAML validation

### Security

- Attestation signing uses Ed25519 (via `ed25519-dalek`); `ring` is not used
- Signing payload is strictly `sha256(canonical_json(attestation.payload))`; full-bundle hashing is not used
- `payload_digest` is the canonical identifier in the PR block and the registry; the term "digest" without qualification means `payload_digest` in v0.1 (see `docs/SPEC.md`)
- Private key permission check enforced at runtime; warns if not `0600`

### Known Limitations

See [`docs/V0.1_SCOPE.md`](docs/V0.1_SCOPE.md) for the full list.

- Registry server uses in-memory storage; data is lost on restart
- No payment, escrow, or payout logic (Phase 9)
- `latest` Docker image tags produce warnings but are not hard-blocked in v0.1
- No automated PR branch push; `guild pr` generates markdown only

---

## [Unreleased]

_Planned for post-v0.1: durable registry persistence, digest-pinned image enforcement,
automated branch push, payout/escrow protocol (Phase 9)._
