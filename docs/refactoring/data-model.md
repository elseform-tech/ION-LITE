# Local data model

[Handbook](index.md) · [Architecture](architecture.md) · [Runtime contract](runtime.md) · [Migration runbook](migration.md)

The proposed SQLite schema supports the Tauri host. Rust owns the writer. TypeScript requests projections such as the sidebar or a page of turns. Saved history remains readable without an ACP provider.

## Project and roster relationships

```mermaid
erDiagram
    PROJECT ||--o{ DEPARTMENT : contains
    PROJECT ||--o{ MEMBER : registers
    DEPARTMENT o|--o{ MEMBER : groups
    PROJECT ||--o{ TASK : owns
    TASK ||--o{ SESSION : references
    TASK ||--o{ TURN : orders
```

Each database represents one profile. Its single metadata row records schema version, source fingerprint, import completion and first post-import mutation. Use opaque text identifiers and explicit integer positions. Enable and verify foreign keys on every connection. Preserve unknown nested fields only in the restricted original backup. Allowlist active fields at every depth and distinguish absent values from explicit nulls during import and export.

| Record | Identity and constraints | Read path |
| --- | --- | --- |
| Project | Primary key `project_id`. Keep canonical workspace path, name, resource references and display position. | Order by position then ID. |
| Department and member | Composite keys `(project_id, department_id)` and `(project_id, member_id)`. Default bot IDs repeat across projects. Optional membership must resolve inside the same project. | Index members by project, department and position. |
| Task | Primary key `task_id` and required project reference. Disallow simultaneous archived and pinned flags. | Index `(project_id, archived, pinned, position, task_id)` for the sidebar. |
| Turn | Primary key `turn_id` and unique `(task_id, sequence)`. Preserve prompt, transcript, access selection and outcome. | Read the latest ten by descending sequence. Page backward from the oldest sequence returned. |
| Session | Primary key `session_id`. Scope a binding by task, role key, provider, account reference, endpoint, adapter, canonical workspace and identifier type. Permit one current binding per scope. | Use a partial unique index on current bindings. Keep the provider identifier opaque. |

Validate shared member and department names inside the serialized roster transaction. On department deletion clear membership first. Preserve historical role snapshots. A temporary specialist has a turn-local identity. Promotion creates a fresh roster identity with a unique source turn and temporary identity per project and entity kind. Never promote grants or session bindings.

Keep native Codex references distinct from ACP identifiers. Record a mapping only after verifying continuity. Otherwise offer an empty session or a user-reviewed handoff. Temporary sessions, live approvals and credentials stay outside SQLite.

## Execution and evidence relationships

```mermaid
erDiagram
    TURN ||--o{ OPERATION : scopes
    TURN ||--o{ JOB : contains
    OPERATION o|--o{ JOB : dispatches
    JOB ||--o{ DEPENDENCY : requires
    JOB ||--o{ DEPENDENCY : precedes
    JOB ||--o{ EVIDENCE : produces
```

An operation represents a logical request. One dispatch can produce multiple jobs. Imported jobs can lack an operation. A Chief request may originate without a parent job. Preserve this distinction when rebuilding Activity.

- **Jobs** use `job_id` as primary key and unique `(turn_id, sequence)` and a unique parent key `(turn_id, job_id)` for dependency references. Store the selected role, department, model, effort, execution scope, status, report and review outcome at assignment time. Index `(turn_id, status, sequence)` for recovery. Keep isolated workspace locations until reconciliation.
- **Dependencies** use unique `(turn_id, job_id, prerequisite_id)`. Composite foreign keys to both jobs enforce the same turn. Resolve dispatch bot IDs to earlier jobs in the same batch before admission. Reject missing, ambiguous or forward references. Preserve legacy dependency values when reconstruction would require guessing.
- **Evidence** uses a unique job and ordinal pair. Retain check identity, observed result and artifact reference. Keep turn-wide review summaries and team exchanges with their turn. Never cascade roster deletion into reports.
- **Operations** use an internal primary key and a unique index on `(turn_id, principal_id, logical_id)`. Bind the principal to the authenticated assignment or Chief. Store tool name, normalized argument fingerprint, state, result reference and an optional link to the operation being recovered. Index unresolved states for startup inspection.

## Commit and retry boundaries

Before a turn exists, deduplicate desktop submissions by a unique pair of project ID and client operation ID. Store a fingerprint of the original request and the assigned task and turn IDs in that same admission transaction. Reject conflicting reuse. Tool operations have the separate turn-scoped key above.
1. Commit the user's turn before launching the Chief. For a tool call, validate current grants and commit operation identity, jobs and dependencies together before dispatch. Set the profile's first-write marker in the first post-import mutation.
2. Resolve a duplicate under the same writer transaction. Reject a changed tool or fingerprint. For an identical authorized request return its saved result or join the live operation. A new transport ID alone cannot establish a new intent. If identity is uncertain, pause for reconciliation.
3. Commit a running checkpoint before an external effect. Release the transaction before waiting on a process, permission or filesystem action. Batch only transient progress. Commit terminal state, evidence and result references before acknowledging completion.
4. On failed commit, block admission, cancel affected work and surface unsaved state. On restart check surviving processes, stop interrupted jobs and retain isolated edits. A running operation without a committed outcome may already have changed files. Mark it unknown. Inspect the destination before a deliberate retry with a new linked identity.

## Profile cutover and rollback

The migration source and rollback target in this diagram are Electron 0.1.0.

```mermaid
flowchart TD
    A[Drain Electron and lock destination] --> B[Verify restricted backup]
    B --> C[Import and compare in one transaction]
    C -->|Failed before commit| D[Retain backup and retry cleanly]
    C -->|Committed| E[Reopen and verify SQLite]
    E -->|Failed| F[Hold writes and inspect recovery copies]
    E -->|Passed| G[Enable Rust writer]
    G --> H[Drain and snapshot for rollback]
    H --> I{New writes?}
    I -->|No| J[Verify legacy fingerprint]
    I -->|Yes| K[Export fresh legacy profile]
    K --> L{Offline round trip passes?}
    L -->|No| F
    L -->|Yes| M[Close Tauri and start Electron]
    J -->|Unchanged| M
    J -->|Drift| F
```

Electron does not honor the new profile lock. Keep it closed throughout migration. A committed import resumes at verification after a crash. Never retry by silently replacing a damaged database with stale JSON. If the final drain or snapshot fails, stop before switching applications. Follow the [restore branches](migration.md#choose-the-restore-branch) for damage or incompatible exports. A database restore cannot reverse workspace changes.
