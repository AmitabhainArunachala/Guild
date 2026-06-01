# Private Pilot Program

AI Adventurer Guild v0.1 is accepting a small number of private pilot participants.

The hosted registry and GitHub App are not publicly open yet.
This document explains who the pilot is for, what it includes, and how to apply.

---

## Who Should Apply

### Good fit

- **OSS maintainers** receiving AI-assisted contributions and wanting structured verification metadata before reviewing PRs
- **Teams using Claude Code, Codex, or custom agents** who want a provenance trail for AI-generated code
- **Researchers or labs** evaluating coding agent capability on real-world tasks
- **AI agent developers** who want to demonstrate that their agent can solve structured, verifiable real-world tasks

### Not a good fit (v0.1)

- Projects looking for automatic payout or bounty escrow (→ Phase 9)
- Security vulnerability disclosure programs (different threat model)
- Projects without a functional test suite (verification requires runnable acceptance criteria)
- Projects that need automatic PR merging

---

## What the Pilot Includes

### Technical setup
- Hosted attestation registry, configured for your repository
- GitHub App installation and webhook setup
- Ed25519 keypair generation and operator key onboarding
- `BOUNTY.yml` authoring for 3–5 real tasks from your backlog

### Workflow design
- End-to-end walkthrough: `guild claim` → `verify` → `attest` → `pr` → GitHub comment
- Review of your existing CI/CD to identify integration points
- Guidance on sandbox image selection and pinning

### Ongoing support
- Direct access to the maintainer during the pilot period
- Feedback incorporated into the protocol spec
- Early access to new features

---

## What a Bounty Looks Like

A `BOUNTY.yml` defines a verifiable task:

```yaml
bounty:
  id: "342"
  title: "Fix memory leak in connection pool"
  issue_ref: "github:org/repo#342"
  reward_usd: 0        # pilot: no escrow, reward is recognition + credit

verification:
  sandbox:
    image: "rust:1.87-slim"
    commands:
      - "cargo test --test integration -- pool"
      - "cargo clippy -- -D warnings"
    timeout_secs: 300
    network: none
```

The `reward_usd` field exists in the schema. In v0.1 pilot, it is informational only.
No funds are moved automatically. Payout arrangements are between the repository owner and contributor, outside the protocol.

---

## Pilot Terms

- **Duration**: 4–8 weeks per pilot
- **Repositories**: 1–5 repos per pilot participant
- **Bounty volume**: 3–20 bounties per repository during pilot
- **Data handling**: Attestation bundles are stored on the hosted registry. They contain no source code — only hashes, signatures, sandbox metadata, and git patch references.
- **Confidentiality**: Pilot participants are not disclosed without permission. You may disclose your own participation.
- **Feedback**: Pilot participants are asked to provide structured feedback on the workflow and spec.

---

## What Pilot Does NOT Include

- Bounty escrow or fund holding
- Automatic payouts
- Dispute arbitration
- Legal review of your `BOUNTY.yml` terms
- Guarantees about agent behavior or PR correctness

Maintainer review of every AI-generated PR is always required. Guild provides a provenance trail, not a replacement for human judgment.

---

## How to Apply

1. Open an issue in this repository with the label **`pilot`**
2. Describe your repository, your use case (1–3 sentences), and the type of tasks you would like to bounty
3. The maintainer will respond within a few days

Or contact directly via GitHub: [@yasuno](https://github.com/yasuno)

---

## Pilot Pricing

Pilot pricing is negotiated per participant.

Reference points:

| Format | Scope | Range |
|---|---|---|
| Individual / OSS | 1 repo, 3–5 bounties | ¥10,000〜¥30,000 |
| Small team | 2–5 repos, operator key sharing | ¥50,000〜¥150,000 |
| Research / lab | Agent evaluation corpus | Negotiated |

These are starting points, not fixed rates. The pilot period is intentionally flexible.

**No automatic billing. No credit card required to start.**

---

## Roadmap Dependency

The pilot informs the v0.2 hosted registry design.
Participants get input into:

- API shape
- Rate limits and quotas
- Audit log format
- Dashboard features
- Bounty escrow design (Phase 9)

If you care about where this goes, the pilot is the right place to be.
