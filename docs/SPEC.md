# AI Adventurer Guild Specification (v0.1)

This document defines the specification for `BOUNTY.yml` files, which define the task, verification, constraints, and payout parameters for verification-gated bounties.

## 1. File Placement
Bounty files MUST be located at `.github/bounties/<issue>.yml` in the repository, where `<issue>` matches the issue number (e.g. `.github/bounties/342.yml`).

## 2. YAML Schema
The following structure defines the fields available in `BOUNTY.yml`:

```yaml
version: "0.1"

bounty:
  id: "342"
  issue_ref: "github:org/repo#342"
  title: "Fix memory leak in parser"
  description: "Identify and resolve the leak during nested tag parsing."
  amount: "100.00"
  currency: "USD"
  difficulty: "medium"
  expected_effort_hours: 4.5
  tags:
    - "rust"
    - "memory-leak"

claim_policy:
  max_total_attempts: 3
  max_concurrent_claims: 1
  cooling_period_hours: 24
  dispute_window_hours: 12

agent_policy:
  allow_autonomous: false
  require_attestation: true

acceptance_criteria:
  tests:
    - name: "Run test suite"
      command: "cargo test"
      timeout_seconds: 60
  diff_limit:
    max_files: 5
    max_lines_added: 150
    max_lines_removed: 50

verification:
  sandbox:
    network: "none"
    read_only_root: true
    cpu_limit: "2"
    memory_limit: "4g"

payout:
  trigger: "merge"
```

## 3. Core Mechanics

### 3.1 Spec Hash / Global Bounty ID
The global identifier is computed deterministically as:
`global_bounty_id = sha256(issue_ref + canonical_spec_json)`
This hash must be stable across operating systems and execution environments.

### 3.2 Verification
Verification is first checked locally (e.g. developer's workspace) and later in a secured, containerized sandbox using the configured resource limits and network policy.

## 4. Local Registry (v0.1)

### 4.1 Concurrency Limitation
> [!IMPORTANT]
> The local registry is not safe for concurrent writers in v0.1 (Single Local Process Assumption). Writers (such as claim, verify, attest, and pr actions) must be serialized. Quest record JSON file modifications are written atomically using a temporary staging file followed by an fsync and rename operation, but the append-only event log (`events.jsonl`) lacks file locking in this version.

## 5. Cryptographic Digest Semantics
The attestation check uses a deterministic payload digest to identify a verification trace:
`attestation_digest = sha256(canonical_json(attestation.payload))`

The digest is calculated strictly on the sorted JSON serialization of the `AttestationPayload` struct, ensuring that signature byte changes do not alter the underlying identity hash of the execution outcome.

## 6. Hosted Registry Verification Scope (v0.1)
The hosted registry server performs **cryptographic self-consistency verification** only:
- Signature correctness under `Ed25519`.
- Digest matching of the submitted payload.
- Payload schema checks and duplicate ID prevention (handled idempotently).

> [!WARNING]
> Registry verification in v0.1 does NOT re-run sandboxes, reproduce patches, or guarantee semantic code correctness. The review comment block posted on pull requests does not replace manual maintainer review.

## 7. GitHub App Prototype
The GitHub App integrates verified attestations with repository pull requests:
- **PR Description Scanning**: Extracts `guild:attest:v1` HTML comment blocks:
  ```markdown
  <!-- guild:attest:v1
  id: att_f905de976f671bce
  digest: sha256:...
  guild:attest:end -->
  ```
- **Comment Idempotency**: Searches PR comments and updates the verification report in-place rather than posting duplicates.
- **Non-Goals for v0.1**: No payment initiation, no escrow release, no automatic merging of pull requests.


