# Who can act on a project?

**Hybrid memory design.** A [remembered decision](hybrid-memory.md#5-conflicts-corrections-and-forgetting) cannot issue a grant, bypass consent or substitute for independent evidence. Rust rechecks scope at the actual handoff and persistence boundaries.

[Plan](index.md) · [Architecture](architecture.md) · [Runtime contract](runtime.md) · [Acceptance tests](testing.md)

**A role describes the job. A grant limits what the assignment can do.** The diagrams below describe the proposed Tauri port. Rust owns assignment policy and project integration. The runtime or operating system must independently enforce limits on native actions.

## Bind each operation to a live assignment

Session startup and resume must apply the read-only override even under Full access. A coordinating Chief stays read-only. A solo Chief can edit with delegation disabled. Registered checks run read-only without network access even for a Full access task.

Before launch, Rust resolves the canonical project and workspace, task, turn, assignment, role, access mode, connection and permitted operations. Bind that snapshot in memory to a fresh session generation. On resume, recompute permissions and replace the old binding. A saved session ID, role description or report cannot restore authority. Under the [SQLite v3 design](data-model.md), revalidate the current ACP binding in `sessions`, recreate restrictions and allow one live writer per provider session. Never persist router, peer, temporary or independent reviewer sessions.

```mermaid
flowchart TD
    A[Scheduler admits assignment] --> B{Can runtime enforce role limits?}
    B -->|No| C[Refuse assignment and explain missing control]
    B -->|Yes| D[Bind live grant to session]
    D --> E[Built-in MCP call]
    D --> F[Native runtime action]
    E --> G{Caller, operation and scope valid?}
    G -->|Yes| H[Check authenticated operation identity and receipt]
    G -->|No| I[Deny and record reason]
    H -->|New| K[Commit admission before launch]
    H -->|Known| L[Return authorized result]
    H -->|Conflict or uncertain| M[Stop and report]
    F --> J[Runtime enforces filesystem and network policy]
```

- **Built-in MCP.** Filter discovery using the [role table](runtime.md#proposed-tool-names-and-access). On every call, authenticate the connection and recheck the grant, arguments, paths and remaining budget. A stdio helper must use a private authenticated channel to Rust. Deny ambiguous callers. A caller-supplied ID cannot select another assignment.
- **Native actions.** [ACP agents execute their own tools](https://agentclientprotocol.com/protocol/tool-calls). Verify the effective configuration, including inherited integrations, on launch and resume. Disable native delegation unless every child receives a distinct, narrower grant under Ion's scheduler. External MCP server management is deferred.
- **Revocation.** On completion, cancellation, reassignment, disconnect or temporary role expiry, invalidate the binding first. Reject pending requests, close its channel and stop outstanding work. Wait for child exit before releasing a writer slot. If exit is uncertain, block further writes and surface recovery instructions. Revocation cannot undo completed actions. Restart with no live grants and never replay pending work automatically.

**Acceptance check.** Resume a reviewer in a Full access task. Both native writes and writer-only host operations must fail. Cancel and reassign the job, then confirm a delayed call from the old connection produces no side effect.

## Approve one exact action

Access modes start With approval. Ordinary project edits can still remove data. Full access requires confirmation on the first such send per task and expires on a send With approval or app exit.

Rust holds an immutable pending action with its live assignment, session generation, request ID, working directory, exact command or patch, affected paths and requested permissions. The renderer returns only the decision and opaque request reference. Show the full action on demand. Require detailed review for ambiguous summaries or extra permissions. Keep Deny available immediately.

```mermaid
sequenceDiagram
    participant A as ACP agent
    participant R as Rust policy
    participant U as User
    A->>R: Request permission for an exact action
    R->>R: Validate scope and retain pending action
    R->>U: Show action, paths and requested permissions
    U->>R: Allow once or deny
    R->>R: Check live binding and unchanged action
    alt Allowed, current and unused
        R->>R: Atomically consume request
        R-->>A: Permit this action once
    else Denied, changed, stale or cancelled
        R->>R: Invalidate pending request
        R-->>A: Decline if still pending
    end
```

Reject incomplete or unsupported requests before prompting. A changed action needs a fresh decision. Discard replies after resolution. If the acknowledgement is lost, check for a committed outcome. If the effect remains uncertain, stop for inspection. Append minimal decision and outcome events to `turn_events` with actor, scope and time. A decision event never authorizes execution. Keep exact payloads, credentials and reusable grants out of logs and history.

**Acceptance check.** Replace a patch while the prompt is open. The old Allow once must authorize neither patch. Repeat with cancellation and duplicate replies. Only one unchanged, live request may receive one positive response.

## Retry without repeating effects

- For a lost send reply, check `submissions` by project and original client operation ID. Return assigned IDs only for an authorized matching digest. Reject changed intent and never admit a new send with an obsolete epoch.
- Authenticate before looking up `operations` by turn, assignment-derived principal and logical ID. Reject a changed tool or argument digest. Commit dispatch, jobs and dependencies together before launch. Return a committed sanitized result or immutable references only to the authorized caller. An in-flight duplicate cannot launch again.
- A lost reply after commit permits receipt lookup. An uncertain effect stays `unknown` pending inspection. A legacy success flag cannot reconstruct a reply. Never repeat an effect on save retry or restart. Recovery requires recorded reconciliation, fresh authorization and a new operation linked by `recovery_of` to an earlier attempt in the same task. Allow one direct successor per attempt.

## Integrate private edits and recover from failure

Keep edits serialized until private installation and rollback have passed their safety checks. Once qualified, parallel editing admits two to six independent authors With approval. Copy preparation checks up to 16 declared paths per author, rejects case-insensitive overlap and creates separate copies of one baseline. Preserve the 32 MiB and 1,024-entry limits, root Git exclusion and rejection of hidden files, common secrets, links, special files, unsupported names and dependency trees.

Rust owns the writer slot through integration and cleanup. Serialize dependent edits, shared configuration, migrations, unknown or overlapping scopes, Full access and ineligible copies before authors start. A single editor still needs the required permissions. Give each isolated author a fresh, non-escalating workspace with network disabled. Only Rust installs the combined changes.

```mermaid
flowchart TD
    A{Eligible for private copies?} -->|No| B[Use one eligible editor]
    A -->|Yes| C[Copy one baseline and run authors]
    C --> D{All authors succeeded and scopes valid?}
    D -->|No| E[Discard batch and clean scratch]
    D -->|Yes| F{Original still matches baseline?}
    F -->|No| E
    F -->|Yes| G[Stage files and install individually]
    G -->|Success| H[Clean up and run combined checks]
    G -->|Error or cancellation| I[Undo installed files in reverse order]
    I --> J{All installed changes undone?}
    J -->|Yes| K[Clean up and report failed batch]
    J -->|No| L[Preserve concurrent edits and recovery files]
```

Reject missing declared files, unassigned changes, deletions, mode changes and new directories before installation. If preparation fails after copying begins, clean scratch and report the failure. Never silently rerun failed authors against the original project.

Installation replaces existing files individually after checking their versions and retaining backups. New files use a link that fails if the destination exists. The batch has no filesystem transaction guarantee. During rollback, restore or remove only files whose identity and bytes still match what Ion installed. If either changed, preserve the user's version, keep the staging directory and report its recovery path. Mark the task incomplete and require reconciliation before another write. A successful install still needs combined verification and review.

**Acceptance check.** Reproduce the isolation scenarios with a stale baseline, a later install failure and a concurrent edit during rollback. Expect zero installs, complete restoration and preserved recovery files respectively. Confirm private scratch is removed independently of retained backups.
