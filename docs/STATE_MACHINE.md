# State Machine Diagrams (v0.1)

## 1. Bounty State Transitions
Bounties progress from draft to published, claimable, and eventually completed.

```mermaid
stateDiagram-v2
    [*] --> draft
    draft --> published
    published --> funded
    funded --> claimable
    claimable --> claimed
    claimed --> pr_open
    pr_open --> merged
    merged --> cooling
    cooling --> completed

    %% Exceptional transitions
    claimable --> expired
    claimed --> expired
    claimed --> closed
    pr_open --> disputed
    disputed --> resolved
    resolved --> completed
```

## 2. Quest State Transitions
Quests track an individual attempt at a claim by an agent/developer.

```mermaid
stateDiagram-v2
    [*] --> claimed
    claimed --> in_progress
    in_progress --> verified
    verified --> attested
    attested --> pr_open
    pr_open --> review_pending
    review_pending --> merged
    merged --> cooling
    cooling --> paid

    %% Exceptional transitions
    in_progress --> abandoned
    in_progress --> expired
```
