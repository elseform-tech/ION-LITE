# Turn orchestration

**Proposed v5 handoff.** Freeze Skip and consent at admission. [Recheck before delivery and commit](hybrid-memory.md#6-delivery-and-revocation). A queued worker cannot inherit revoked notes, and a stale completion cannot learn after Off.

[Architecture](architecture.md) · [Runtime contract](runtime.md) · [Migration](migration.md)

This chapter describes the [SQLite v3 design](data-model.md). See the [tracker](progress.md) for alpha limitations. The Tauri host forwards validated requests to one Rust scheduler. A project owns a canonical folder, Chief, roster and chats. Each chat contains turns and replaceable runtime session references. A turn represents one user request. Chief can answer directly, make an eligible solo edit or coordinate assignments. Ion core decides which assignments may run.

## Turn lifecycle

During admission, resolve the canonical root, reject concurrent work in the same or overlapping projects, resolve named recipients by ID and freeze team limits. Unrelated projects can run concurrently. Commit the accepted `turns` row and its `submissions` receipt together before launching work. An authorized retry with the same project, client operation ID and intent digest returns the original task and turn IDs. Reject conflicting intent or a stale admission epoch. Confirm Full access before granting it to an eligible writer.

```mermaid
stateDiagram-v2
    [*] --> admitted : Admission committed
    admitted --> running : Start work
    admitted --> terminal : Failure or stop
    running --> waiting : Decision required
    waiting --> running : Authorized reply
    running --> reviewing : Assess evidence
    reviewing --> running : Authorized repair
    reviewing --> terminal : Record outcome
    running --> terminal : Finish or stop
    waiting --> terminal : Failure or stop
    terminal --> [*]
```

For **Include everyone**, [admission](../../crates/ion-core/src/mentions.rs) checks the selected member IDs against the entire department and expands them into distinct required Ions before applying limits and model checks. The [desktop receipt](../../crates/ion-storage/src/v3/desktop.rs) includes the sorted IDs in its intent digest. Replay uses that original selection. History retains the department and each named participant. One successful representative cannot satisfy other members’ unfinished assignments.

Record the terminal outcome separately from the review verdict and reason. Use `done` when all obligations are met, `partial` for unresolved work, help or required checks, `failed` for an execution failure that ends the turn and `stopped` for cancellation. Only a live authorized run can resume a wait. Ignore late replies after termination. Cancellation cannot undo earlier writes.

## Scheduling and dependencies

The `ion_dispatch` handler accepts distinct earlier bot IDs in `dependsOn` within one batch. This rules out cycles and forward references. Persist each edge in `job_dependencies` using two same-turn job IDs. The prerequisite must have a lower sequence. Across batches, cite evidence instead of guessing an earlier attempt from a participant ID. A bot ID identifies a participant. A job ID identifies one attempt.

For a CSV export fix, submit the first four assignments in the order shown by their numbers. Reserve a separate reviewer through the review field of `ion_dispatch`. Solid arrows represent explicit dependencies. The dotted arrow summarizes the review gate. Persist a review dependency on every required job in the batch.

```mermaid
flowchart LR
    A["1. parser reads CSV handling"] --> C["3. author fixes export"]
    B["2. analyst reads expected output"] --> C
    C --> D["4. checker compares exported rows"]
    D -.-> E["Independent review of completed batch"]
```

Here `author.dependsOn` is `["parser", "analyst"]` and `checker.dependsOn` is `["author"]`. At width two the first two reads run together. The author receives redacted reports of up to 4,000 characters each. If the parser fails, the analyst can finish, the author and checker are skipped, and the reserved review cannot pass.

The scheduler serializes batches to protect resumed threads. Within a batch it waits for each group to finish before starting the next. Ready reads before the next writer share the available slots. An ordinary writer runs alone. A failed or skipped read blocks later writes, and a failed or skipped writer blocks later reads too. A declined prerequisite blocks its dependents.

- **Capacity.** The distinct teammate limit includes temporary members and independent review. Reusing a teammate consumes another job. Auto caps concurrency at three within project limits. The turn budget is six dispatch calls and twelve jobs, including reviews and peer answers.
- **Private edits.** Keep writes serialized until private installation and rollback pass their safety gates. Then eligible contiguous authors in approval mode can share a starting snapshot when they declare disjoint files and have no dependencies or recovery work. Ion stages changes in separate folders, then checks and integrates the group. Report the recorded integration outcome, including discarded edits or required recovery.
- **Recovery.** Inspect uncertain effects and record reconciliation before seeking fresh authorization. Use a new operation with `recovery_of` pointing to an earlier operation in the same task, even across turns. Allow only one direct successor. Preserve the original attempt and never replay a denial automatically.

## Desktop dispatch sequence

The [Rust core](architecture.md#process-boundaries) receives assignment-bound calls from the built-in MCP server. Authenticate the caller before lookup. Scope a logical ID to the turn and host-derived principal. Reject changes to the tool or validated arguments. A retry attaches to active work or returns the recorded result. If the result of a possible write is unknown, require inspection before another launch. The sequence shows a successful delegated turn with one worker.

```mermaid
sequenceDiagram
    participant UI as Tauri desktop
    participant Core as Ion core
    participant DB as SQLite
    participant Chief as Chief runtime
    participant MCP as Ion MCP
    participant Worker as Worker runtime
    UI->>Core: Submit intent with client operation ID
    Core->>DB: Commit turn and submission receipt
    Core->>Chief: ACP prompt
    Chief->>MCP: Call ion_dispatch
    MCP->>Core: Validate caller and batch
    Core->>DB: Commit dispatch operation, jobs and dependencies together
    Core->>Worker: ACP prompt with scoped tools
    Worker->>MCP: Call ion_verify_cases
    MCP->>Core: Authenticate caller job and validate scope
    Core->>DB: Admit verification operation with caller job ID
    Core->>Core: Run registered cases in assigned folder
    Core->>DB: Append evidence and finish verification operation
    Core-->>MCP: Return evidence
    MCP-->>Worker: Return check results
    Worker-->>Core: Report outcome
    Core->>DB: Save job report and dispatch result
    Core-->>MCP: Return batch report
    MCP-->>Chief: Complete ion_dispatch
    Chief-->>Core: Final response
    Core->>DB: Flush final events and commit terminal outcome
    Core-->>UI: Publish ordered update
```

Insert the dispatch operation before its jobs in one transaction. `jobs.dispatch_id` identifies the originating dispatch or consultation. Imported jobs may lack it. A later worker tool call sets `operations.caller_job_id` to an existing job in the same turn. Chief has no caller job. A permitted peer consultation owns a separate read-only job.

Keep handling cancellation, approvals and worker calls while Chief awaits dispatch. Close each transaction before waiting on a runtime, filesystem operation or user. A cancelled assignment must lose authority to submit late tool calls or replies.

## Evidence and partial outcomes

Use [registered verification tools](runtime.md) for known cases and eligible local HTML reports. A fresh read-only reviewer evaluates the integrated tree independently. Record missing outputs, changes to protected files and any open findings. A completed reviewer assignment can request changes. A successful command exit alone does not establish correct output.

Store the prompt once in `turns` and final worker reports in `jobs`. Order Chief messages, decisions, findings and help by `turn_events.event_seq` within the turn. Link optional job and operation references only within that turn. Batch text segments and keep one-time authority out of history.

Append observations to `evidence` with the turn ID, optional producing job, scope and input manifest. Chief observations can omit the job. A protected change requires a new invalidation referencing the prior same-turn observation via `supersedes_id`. Mark review incomplete or superseded. For the CSV example, record which rows differed and which output was checked. If the author edits it again, preserve the earlier evidence as history and recheck the changed output before claiming verification.
