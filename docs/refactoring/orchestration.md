# Turn orchestration

[Architecture](architecture.md) · [Runtime contract](runtime.md) · [Migration](migration.md)

The Tauri host forwards validated requests to one Rust scheduler. A project owns a canonical folder, Chief, roster and chats. Each chat contains turns and replaceable runtime session references. A turn represents one user request. Chief can answer directly, make an eligible solo edit or coordinate assignments. Ion core decides which assignments may run.

## Turn lifecycle

During admission, resolve the canonical root, reject concurrent work in the same or overlapping projects, resolve named recipients by ID and freeze team limits. Unrelated projects can run concurrently. Commit the request and its operation identity in SQLite before launching work. Confirm Full access before granting it to an eligible writer.

```mermaid
stateDiagram-v2
    [*] --> admission
    admission --> running : Accepted
    admission --> terminal : Rejected or stopped
    running --> executing : Ready work
    running --> waiting : Decision required
    waiting --> executing : Authorized reply or child result
    executing --> waiting : Await decision or child
    executing --> reviewing : Assess evidence
    reviewing --> executing : Authorized repair
    reviewing --> terminal : Record outcome
    running --> terminal : Failure or stop
    waiting --> terminal : Failure or stop
    executing --> terminal : Failure or stop
    terminal --> [*]
```

Record the terminal outcome separately from the review verdict and reason. Use **complete** when all obligations are met, **incomplete** for unresolved work, help or required checks, **failed** for an execution failure that ends the turn and **stopped** for cancellation. Only a live authorized run can resume a wait. Ignore late replies after termination. Cancellation cannot undo earlier writes.

## Scheduling and dependencies

The `ion_dispatch` handler accepts distinct earlier bot IDs in `dependsOn` within one batch. This rules out cycles and forward references. Across batches, Chief supplies previous findings through `evidence`. A bot ID identifies a participant. A job ID identifies one attempt.

For a CSV export fix, submit the first four assignments in the order shown by their numbers. Reserve a separate reviewer through the review field of `ion_dispatch`. Solid arrows represent explicit dependencies. The dotted arrow represents the scheduler's review gate.

```mermaid
flowchart LR
    A["1. parser reads CSV handling"] --> C["3. author fixes export"]
    B["2. analyst reads expected output"] --> C
    C --> D["4. checker compares exported rows"]
    D -.-> E["Independent review of completed batch"]
```

Here `author.dependsOn` is `["parser", "analyst"]` and `checker.dependsOn` is `["author"]`. At width two the first two reads run together. The author receives redacted reports of up to 4,000 characters each. If the parser fails, the analyst can finish, the author and checker are skipped, and the reserved review cannot pass.

The scheduler serializes batches to protect resumed threads. Within a batch it waits for each group to finish before starting the next. Ready reads before the next writer share the available slots. An ordinary writer runs alone. A failed or skipped read blocks later writes, and a failed or skipped writer blocks later reads too. A declined prerequisite blocks its dependents.

- **Capacity.** The distinct teammate limit includes temporary members and independent review. Reusing a teammate consumes another job. Auto defaults to three concurrent teammates capped by project settings. The turn budget is six dispatch calls and twelve jobs, including reviews and peer answers.
- **Private edits.** Eligible contiguous authors in approval mode can share a starting snapshot when they declare disjoint files and have no dependencies or recovery work. Ion stages changes in separate folders, then checks and integrates the group. Report the recorded integration outcome, including discarded edits or required recovery.
- **Recovery.** Inspect the resulting files first. One recovery attempt can reference an unresolved failed or skipped job through `recoveryOf` with evidence and unchanged read/write classification. A denial bars recovery. Success records `resolvedBy` on the original job.

## Desktop dispatch sequence

The [Rust core](architecture.md#process-boundaries) receives assignment-bound calls from the built-in MCP server. Validate the caller and argument fingerprint against a stable operation ID scoped to the turn and principal. A transport retry attaches to that operation. If the result of a possible write is unknown, require inspection before another launch. The sequence shows a successful delegated turn with one worker.

```mermaid
sequenceDiagram
    participant UI as Tauri desktop
    participant Core as Ion core
    participant DB as SQLite
    participant Chief as Chief runtime
    participant MCP as Ion MCP
    participant Worker as Worker runtime
    UI->>Core: Submit turn
    Core->>DB: Commit admitted turn
    Core->>Chief: ACP prompt
    Chief->>MCP: Call ion_dispatch
    MCP->>Core: Validate caller and batch
    Core->>DB: Commit queued assignment
    Core->>Worker: ACP prompt with scoped tools
    Worker->>MCP: Call ion_verify_cases
    MCP->>Core: Run registered cases in assigned folder
    Core->>DB: Record check results
    Core-->>MCP: Return evidence
    MCP-->>Worker: Return check results
    Worker-->>Core: Report outcome
    Core-->>MCP: Return batch report
    MCP-->>Chief: Complete ion_dispatch
    Chief-->>Core: Final response
    Core->>DB: Commit outcome and unresolved work
    Core-->>UI: Publish ordered update
```

Keep handling cancellation, approvals and worker calls while Chief awaits dispatch. Close each transaction before waiting on a runtime, filesystem operation or user. A cancelled assignment must lose authority to submit late tool calls or replies.

## Evidence and partial outcomes

Use [registered verification tools](runtime.md) for known cases and eligible local HTML reports. A fresh read-only reviewer evaluates the integrated tree independently. Record missing outputs, changes to protected files and any open findings. A completed reviewer assignment can request changes. A successful command exit alone does not establish correct output.

In SQLite, retain the assignment attempt, checked files, observed results, denials, review findings and recovery links alongside the transcript. For the CSV example, record which rows differed and which output was checked. If the author edits it again, preserve the earlier evidence as history and recheck the changed output before claiming verification.
