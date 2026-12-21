# SQLite v3 · Local data model

[Delivery phases](index.md#database-implementation-phases) · [Tracker](progress.md#database-readiness) · [Migration runbook](migration.md) · [Test matrix](testing.md#sqlite-v3-acceptance-matrix)

**Accepted architecture · 20 December 2026.** One local SQLite database per profile, one Rust writer, 13 tables and 169 columns. The schema version is independent of the app release. The six-table alpha at `901aac1` still uses v2. A verified v3 generation must be activated before it can accept writes.

This chapter defines the target schema. The desktop defaults to v2. The [v3 writer](../../crates/ion-storage/src/v3/desktop.rs) supports fresh disposable profiles and the [migrated desktop rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop). The [V3 Lab package](../desktop-development.md#v3-lab-package) also runs the migrated writer on a closed synthetic copy. The [activation code](../../crates/ion-storage/src/v3/activation.rs) holds the root and generation locks for the life of a migrated connection. The [v3 migration](../../crates/ion-storage/migrations/003.sql) builds all 13 tables in a separate [offline generation](../../crates/ion-storage/src/v3/mod.rs). The examples specify required behavior. See [local evidence and remaining work](progress.md#database-readiness). All v3 delivery gates are open.

[Relationships](#relationships) · [Roster](#profile-projects-and-people) · [Chats](#chats-sessions-and-visible-history) · [Execution](#execution-evidence-and-events) · [Indexes](#index-catalog-and-read-paths) · [Transactions](#transaction-and-failure-contracts) · [Migration](#migration-and-activation) · [Recovery](#deletion-backup-and-rollback) · [Acceptance](#acceptance-gates-and-rollout)

## What changes

The alpha uses four ordered JSON-bearing tables, a metadata row and a dispatch receipt table. That preserves the original application shape. It leaves some relationships inside JSON and rebuilds the project tree when opening a profile. V3 keeps all six names, changes their shape and adds seven tables. Creating a task must work without loading every previous chat.

| Current location | v3 ownership | Decision |
|---|---|---|
| `profile` | `profile` | Separate file format, content revision, source digest, activation and first write. |
| `projects.body` | `projects`, `departments`, `members` | Enforce workspace identity, project-local membership, routing defaults and roster ordering. |
| `tasks.body` | `tasks`, `sessions` | Read navigation without transcript payloads. Scope a provider binding to a verified identity. |
| `turns.body` | `turns`, `submissions`, `turn_events` | Separate the submitted command, accepted turn and ordered visible activity. |
| `jobs.body` | `jobs`, `job_dependencies`, `evidence` | Pin actual attempts, inputs and observations. Retain historical snapshots after roster edits. |
| `operations` | `operations` | Replace the packed claim and success flag with an attributable, recoverable operation. |

**Why separate `turn_events`?** It makes messages, activity, decisions, findings and help available in order without rewriting a whole transcript. It holds committed milestones and bounded text segments. There is no row per token.

**Deliberate limits.** No server database, cloud sync, external MCP registry, persistent prompt drafts, per-token table, universal entity graph or second writable profile. No FTS index until measured search behavior justifies it. A restricted deletion journal outside the rollback boundary is described under [recovery](#deletion-backup-and-rollback). It contains no chat content.

### Decisions from nine departments

| Department | Design decision | Proof required |
|---|---|---|
| Engineering | Admit operations and their jobs together. Require same-turn references. | Inconsistent references fail atomically. |
| Review | Build a new v3 file beside an unchanged source. | Two cold reopens match an independent expectation. |
| Research | Separate readable local history from provider-owned sessions. | No resume under a different account, endpoint, role or workspace. |
| Security and privacy | Keep grants in memory. Minimize decision records. Reconcile deletions outside snapshots. | Restore never silently brings back a deleted conversation. |
| QA | Test lost replies separately from uncommitted effects. | A known result is returned once. An uncertain effect requires inspection. |
| UX/UI | Fetch narrow views and preserve drafts by revision. | Switching chats or retrying never drops a newer draft. |
| Docs | Distinguish current roster IDs, temporary identities and immutable snapshots. | Promotion is explainable and historical reports remain intact. |
| Performance & Optimization | Page history first. Keep rollback journaling initially. | Compare query plans, tail latency, memory and recovery at realistic sizes. |
| DevOps | Couple schema support to exact signed artifacts. | Verify migration and fallback on macOS and Linux, arm64 and x64. |

## Relationships

Read each line from a parent to records that refer to it. A circle allows zero, a bar means one and a fork means many. A child belongs to one parent unless marked optional. A parent can have many children except where uniqueness narrows that relation. The key definitions in the following three sections govern composite links and delete behavior.

### Ownership and current team

```mermaid
erDiagram
  PROFILE ||--o{ PROJECTS : owns
  PROJECTS ||--o{ DEPARTMENTS : defines
  PROJECTS ||--o{ MEMBERS : registers
  DEPARTMENTS o|--o{ MEMBERS : groups
  PROJECTS ||--o{ TASKS : contains
  TASKS ||--o{ SESSIONS : binds
  MEMBERS o|--o{ SESSIONS : identifies
  SESSIONS o|--o{ SESSIONS : maps
  TASKS ||--o{ TURNS : orders
  TASKS ||--o{ SUBMISSIONS : validates
  TURNS ||--o| SUBMISSIONS : acknowledges
```

One profile contains many projects. The same default worker ID may occur in multiple projects. One current member belongs to zero or one department. A Chief session has no member. Historical turns can predate client submission tracking. Each new receipt must match both its project’s task and the turn in that task. Session mappings stay within a task.

### Work, dependencies and evidence

```mermaid
erDiagram
  TURNS ||--o{ OPERATIONS : scopes
  TURNS ||--o{ JOBS : owns
  OPERATIONS o|--o{ JOBS : dispatches
  JOBS o|--o{ OPERATIONS : initiates
  JOBS ||--o{ JOB_DEPENDENCIES : requires
  JOBS ||--o{ JOB_DEPENDENCIES : precedes
  TURNS ||--o{ TURN_EVENTS : orders
  JOBS o|--o{ TURN_EVENTS : attributes
  OPERATIONS o|--o{ TURN_EVENTS : explains
  TURNS ||--o{ EVIDENCE : retains
  JOBS o|--o{ EVIDENCE : produces
  OPERATIONS o|--o| OPERATIONS : recovers
  TURN_EVENTS o|--o{ TURN_EVENTS : links
  EVIDENCE o|--o{ EVIDENCE : supersedes
```

Each operation can recover at most one earlier operation and have at most one direct successor. A dispatch operation can produce several jobs. A later tool operation can originate from a job. These are different links. The original Chief dispatch has no caller job. An imported job can lack a dispatch operation. A Chief observation can have no job. Every dependency has two job references in one turn. Related events and superseding observations also stay within their respective turn.

### Reading the dictionary

[profile](#profile) · [projects](#projects) · [departments](#departments) · [members](#members) · [tasks](#tasks) · [sessions](#sessions) · [turns](#turns) · [submissions](#submissions) · [operations](#operations) · [jobs](#jobs) · [job_dependencies](#job_dependencies) · [evidence](#evidence) · [turn_events](#turn_events)

- `T` means SQLite TEXT. `I` means INTEGER. `B` means INTEGER constrained to 0 or 1. `Time` means INTEGER UTC Unix milliseconds. `J` means TEXT containing validated JSON of the stated shape. `D` means a versioned digest encoded as TEXT. Use STRICT tables and underlying SQLite types. IDs are nonempty opaque TEXT unless stated otherwise.
- **Every field is required unless marked `?`**. Require explicit insert values except stated defaults. Reject empty identifiers, negative times, negative positions and negative revisions. Sequences and ordinals begin at 1. Stable IDs are never recycled. Use text equality with BINARY collation on keys. A scope key cannot be an empty string.
- `PK` and `U` denote a primary key and a unique key respectively. `FK` denotes a foreign key. Declare the listed composite parent keys even when a shorter key is already unique. All relationship checks are immediate unless explicitly stated. All identifiers are immutable. Never use row position as an identity.
- **Ownership** links cascade on explicit deletion of their parent. **Reference** links use NO ACTION at statement end. Remove or detach references explicitly where needed. The singleton profile cannot be deleted. Archive, cancellation, roster editing and ordinary saving never trigger history deletion.
- **DB** means an actual database key, constraint, index or checked domain. **Writer** means a Rust rule executed under the single writer and validated again on import. Do not rely on a UI-only guard. Require defined JSON object or array shapes, recursively allowlisted fields, size bounds and a format version. Leave absent optional JSON properties distinct from an explicitly permitted null.

## Profile, projects and people

### profile

One singleton row for the active database. The database format version lives in `PRAGMA user_version`, fixed at 3 for this design. It is independent of the app release and content revision.

| Fields | Meaning and constraints |
|---|---|
| `singleton I`, `profile_id T` | PK(singleton), singleton = 1. U(profile_id). Create exactly once. Stable lineage ID across restore. |
| `generation_id T`, `revision I`, `admission_epoch T` | Fresh generation per staged cutover or restored copy. Revision starts at zero and advances once per committed domain change. The epoch fences stale submission retries after deletion or restore. |
| `source_kind T`, `source_digest D?`, `legacy_digest D?` | Kind = fresh, electron, sqlite1, sqlite2 or restored. A verified source digest is required except for fresh. Preserve the earlier Electron fingerprint separately if known. |
| `migration_id T?`, `backup_ref T?`, `imported_at Time?`, `activated_at Time?` | For a non-fresh source require a migration ID, restricted backup reference and import timestamp. A null activation time means no normal writer may start. Backup refs name a restricted manifest entry, never credentials. |
| `first_write_revision I?`, `created_at Time` | First domain mutation after activation sets the marker in that transaction. If present it is positive and at most revision. Verification reads and activation bookkeeping never set it. |

**Writer.** Never infer rollback permission just because the marker is null. Verify the source, external deletion history and effect records as well. If a prior source already contained post-import writes, preserve that flag in the migration manifest.

### projects

| Fields | Meaning and constraints |
|---|---|
| `project_id T`, `profile_slot I`, `position I` | PK(project_id). Reference FK(profile_slot) → profile(singleton), fixed at 1. U(position). |
| `workspace_path T`, `workspace_key T`, `name T` | Canonical path and platform-aware comparison key. U(workspace_key). Preserve the human-readable name. |
| `resource_mode T`, `max_agents I`, `parallel_limit I` | Mode = auto, lean, balanced, swarm or custom. 1–12 distinct Ions. Width between 1 and min(6, max_agents). Lean 3/2, balanced 6/3 and swarm 12/6. Auto applies at most three active workers. |
| `preferences J`, `created_at Time?`, `updated_at Time?` | Object with versioned non-secret project preferences and resource references. Unknown legacy timestamps stay null. |

**Writer.** For an unresolved legacy location retain the original display path, or a visibly unavailable label, and reserve an inert key in a disjoint namespace keyed by project ID. Only a verified canonical workspace may use a live key. Recheck identity on every launch. Respect platform case semantics and workspace identity. Reject active overlapping writer roots. Preserve offline history if a folder moves. Block execution until the user verifies the workspace. Do not silently bind it to a new directory. A single database may contain several projects.

### departments

| Fields | Meaning and constraints |
|---|---|
| `project_id T`, `department_id T`, `position I` | PK(project_id, department_id). Ownership FK(project_id) → projects. U(project_id, position). |
| `name T`, `name_key T`, `purpose T` | U(project_id, name_key). Shared name namespace with members. |
| `model_pin T?`, `effort_pin T?` | Null means inherit. Stored choices must be compatible when used. |
| `promotion_key D?` | Partial unique by project when present. Derived from project, source turn, entity kind and temporary ID. No live FK to the old chat. |

### members

| Fields | Meaning and constraints |
|---|---|
| `project_id T`, `member_id T`, `position I` | PK(project_id, member_id). Ownership FK(project_id) → projects. U(project_id, position). |
| `department_id T?` | Reference FK(project_id, department_id) → departments(project_id, department_id). Null means ungrouped. |
| `name T`, `name_key T`, `kind T`, `role T`, `avatar_key T` | U(project_id, name_key). Names, kind and role describe a member. They never confer permissions. |
| `is_reviewer B`, `model_pin T?`, `effort_pin T?`, `promotion_key D?` | At most one configured reviewer per project. Zero is valid. Independent field inheritance and a unique promotion origin when present. |

**Writer rules shared by 03 and 04**

1. Normalize and case-fold a trimmed display name using one versioned rule. Check the combined member and department namespace and ID collisions under the same writer transaction. Separate table indexes alone cannot enforce cross-table uniqueness.
2. On department deletion clear only `department_id` on its members before removing the department. Revoke affected bindings. Retain the members and historical job snapshots. Do not use composite SET NULL, which would also clear the project.
3. On member removal, drain its work and remove its persistent session references before removing the live row. Retained jobs keep launch-time identities. New IDs never inherit old privileges.
4. Temporary Ions and groups exist as turn-local identities in assignment snapshots. Reuse an in-memory temporary session only in that turn and only where permitted. A new temporary group must have at least two distinct new members. No persistent temporary grant, role binding or session.
5. Promotion validates the source turn and project, creates fresh permanent IDs, deduplicates repeated temporary assignments, and resets pins, reviewer role and session state. Commit a group and its members together. Record an immutable promotion event with the origin and result. A repeated request returns the surviving result. If it was removed, disclose that fact and require a new explicit creation, never automatic re-promotion. A deleted source chat removes the promotion event and clears its surviving roster origin keys. No chat text is retained by the roster.
6. Resolve model and effort independently at launch. Member pin → department pin → compatible Chief choice → catalog default. Record each value and provenance. Recompute queued jobs after an eligible change. Freeze launched jobs. Do not substitute for an invalid explicit pin.

## Chats, sessions and visible history

### tasks

| Fields | Meaning and constraints |
|---|---|
| `task_id T`, `project_id T`, `position I` | PK(task_id). Ownership FK(project_id) → projects. U(project_id, task_id) and U(project_id, position). |
| `title T`, `archived B`, `pinned B` | Never both archived and pinned. Archiving clears pin and is forbidden while work is active. |
| `last_read_seq I`, `last_activity_at Time?`, `created_at Time?` | Read watermark defaults to zero. Writer ensures it is no higher than the latest turn. Use newest turn state plus the watermark for unread status. |
| `defaults J` | Versioned object for non-secret composer choices and explicit Auto choices. A saved preference for access never constitutes a grant. |

**Writer.** Current task and sidebar selection are view state. Preserve the original ordering in migration. Use sparse integer positions, stable ID ties and transaction-safe reordering through unused positions to avoid transient uniqueness conflicts. The sidebar can read just the newest turn’s state using the sequence key.

### sessions

| Fields | Meaning and constraints |
|---|---|
| `session_id T`, `project_id T`, `task_id T` | PK(session_id). Ownership FK(project_id, task_id) → tasks(project_id, task_id). Internal session ID is distinct from the runtime identifier. |
| `role_key T`, `member_id T?`, `role_digest D?` | Permanent member reference FK(project_id, member_id) → members. Chief uses the reserved chief role. Use an opaque legacy role key for unresolved imports. |
| `provider T?`, `account_ref T?`, `endpoint_ref T?`, `adapter_ref T?`, `workspace_key T?`, `access_class T?` | Sanitized binding fields. The adapter ref includes its tested version. Access class includes the effective restrictions. No endpoint secrets, email or credentials. |
| `id_kind T`, `provider_session_id T`, `state T` | Kind = acp or codex_native. State = current, inactive, unverified or revoked. Native references are never current ACP bindings. |
| `mapped_from_id T?`, `verified_at Time?`, `last_used_at Time?` | U(task_id, session_id). Optional reference FK(task_id, mapped_from_id) → sessions(task_id, session_id). No self-link. Retain a mapping only after independent continuity proof. |

**DB.** Current means ACP, verified, complete and nonempty across every scope field, including role digest. Current Chief has no member. Current worker has a member. Use a reserved role key for Chief and a stable member-derived role key for workers. Conditional uniqueness is specified in the [index catalog](#index-catalog-and-read-paths). Incomplete historical references can only be inactive or unverified. A revoked reference is never reused. On a scope change retire the previous current row before admitting a replacement. A mapping must refer to an older native reference in the same role and task. Clear mappings before deleting their referenced row.

**Writer.** Revalidate the live provider, effective endpoint, adapter, account, task, role and canonical workspace before any resume. Use an opaque provider account reference or device-protected alias. Never persist an authentication token. Recreate tool registration and restrictions for the new generation. Enforce one live writer per provider session. On uncertainty keep history readable, start empty or offer an editable, explicitly approved handoff. No durable router, peer, temporary or independent reviewer session.

### turns

| Fields | Meaning and constraints |
|---|---|
| `turn_id T`, `task_id T`, `seq I` | PK(turn_id). Ownership FK(task_id) → tasks. U(task_id, seq) and U(task_id, turn_id). Sequence never changes. |
| `prompt T`, `recipients J`, `limits J` | Prompt, ordered ID and name snapshots, and the effective resource limits for this turn. No grant objects. |
| `access T`, `route T`, `routing J` | Access = approval, full or legacy_unknown. Route = pending, coordinator, solo or legacy. The object holds effective model, effort, separate reasons and pin flags. No legacy_unknown turn can launch. |
| `phase T`, `outcome T?`, `reason_code T?` | Phase = admitted, running, waiting, reviewing or terminal. Outcome exists exactly when terminal and is done, partial, failed or stopped. |
| `review_requirement T`, `review_state T`, `verification_policy J` | Requirement = undetermined, none or required. Review state = none, pending, pass, changes, incomplete or superseded. Policy records scope, named checks and protected input refs. |
| `created_at Time?`, `started_at Time?`, `ended_at Time?`, `origin T` | Origin = native, electron, sqlite1 or sqlite2. Require creation time for new native turns and end time for terminal native turns. Preserve unavailable legacy values as null. |

**Writer.** One nonterminal turn per task and at most one active turn per project under the current scheduling policy. Serialize admission by checking the whole project before commit. Capture explicit review independently of named routing. If review is undecided, a required check is missing, a required actor failed, blocking help remains open or a necessary action was denied, a confident model reply cannot make the turn done. Preserve earlier reported outcomes as historical facts with unverified evidence marked accordingly. Never automatically reopen terminal turns.

### submissions

| Fields | Meaning and constraints |
|---|---|
| `project_id T`, `client_operation_id T` | PK(project_id, client_operation_id). The client ID contains an admission epoch and random unique request ID. A transport retry keeps the original ID. |
| `request_digest D`, `task_id T`, `turn_id T`, `accepted_at Time` | U(turn_id). Reference FK(project_id, task_id) → tasks. Ownership FK(task_id, turn_id) → turns. A receipt cannot point to another project’s turn. |

**Writer.** The renderer allocates the ID before sending, including for a new chat. Use one canonical, versioned digest of the submitted intent including project, requested task or new-chat marker, prompt, recipient IDs, pins and access. An identical authorized retry returns the assigned IDs. A different digest is a conflict. An obsolete epoch cannot create a new command. Every native admission has one receipt. Imported turns may have none. Never store an unsent draft or mint a new ID simply because a reply is late.

## Execution, evidence and events

### operations

| Fields | Meaning and constraints |
|---|---|
| `operation_id T`, `task_id T`, `turn_id T` | PK(operation_id). Ownership FK(task_id, turn_id) → turns. U(turn_id, operation_id) and U(task_id, operation_id). |
| `principal_key T`, `caller_job_id T?`, `logical_id T` | U(turn_id, principal_key, logical_id). Reference FK(turn_id, caller_job_id) → jobs. Chief = chief with null caller. Other principals = job/ followed by the actual caller job ID. No user-supplied principal. |
| `tool_name T`, `args_digest D`, `state T` | State = admitted, running, succeeded, failed, cancelled, unknown or legacy_receipt. Bind name, version and canonical validated arguments to the intent. |
| `result J?`, `error_code T?`, `created_at Time?`, `started_at Time?`, `ended_at Time?` | Typed, sanitized reply or stable immutable references sufficient to reproduce the authorized response after restart. A terminal known result requires a receipt. No arbitrary protocol frame. |
| `recovery_of T?`, `reconciliation J?` | Reference FK(task_id, recovery_of) → operations(task_id, operation_id). No self-link. A new turn in the same task may recover a prior attempt. Reconciliation records inspection and disposition without granting permission. |

**Writer.** Authenticate the current assignment before lookup or disclosure. A tool change under the same logical key is a conflict. The same logical ID under another authorized principal is a different namespace. Never let a changed caller join someone else’s result. A recovery gets a new identity, follows only earlier attempts and requires inspection and fresh authorization. Use one direct recovery attempt per predecessor. Keep an unknown receipt unresolved until evidence is recorded. Legacy success flags cannot reconstruct an old reply.

### jobs

| Fields | Meaning and constraints |
|---|---|
| `job_id T`, `turn_id T`, `seq I`, `dispatch_id T?` | PK(job_id). Ownership FK(turn_id) → turns. U(turn_id, seq) and U(turn_id, job_id). Reference FK(turn_id, dispatch_id) → operations. Native jobs require a dispatch or consultation operation. Imported jobs may lack one. |
| `actor_key T`, `temporary B`, `kind T`, `actor_snapshot J` | Kind = worker, peer or reviewer. Actor key identifies a permanent member in the turn’s project or a turn-local temporary actor. Snapshot contains name, role, department ID and name, role reason and original affiliation. |
| `routing J`, `assignment T`, `access T`, `execution_scope J` | Effective model and effort with independent pin sources and reasons. Access = read_only, approval, full, isolated or legacy_unknown. Scope includes approved relative path set and relevant baseline refs, never a reusable grant. |
| `status T`, `report T?`, `error_code T?`, `review_state T`, `review_summary T?` | Status = queued, running, waiting, done, failed, skipped or stopped. Review domain matches turns. The report is the final worker answer, separate from progress. |
| `work_ref T?`, `integration T`, `legacy_refs J?` | Integration = none, staged, checking, installed, rolled_back or recovery. A controlled relative reference is required for retained staged or recovery data. Historical unresolved associations are inert. |
| `origin T`, `queued_at Time?`, `started_at Time?`, `ended_at Time?` | Origin matches the turn set. Require native queued time and an end time for native terminal jobs. Native reviewer and peer jobs are read-only. Independent reviewers must be permanent. |

**Writer.** Restrict the dispatch target to an allowed operation kind. A worker cannot dispatch child assignments. A peer consultation, where authorized, has its own operation and read-only job. Insert the originating operation first and its jobs second. A later tool call from a worker references an existing job. Never create an operation that needs an as-yet-uncreated caller. Actor snapshots deliberately have no live roster FK.

Freeze the assignment and settings at launch. Reserve review capacity, keep the configured reviewer independent of authors, and track explicit named coverage. Count six dispatches and twelve total jobs per turn including review and consultation work. Reuse an actor without consuming a second distinct seat. Preserve failed attempts. Parallel reads can proceed within limits. Keep ordinary writes serialized until private-copy installation and rollback have independently passed their safety gates.

### job_dependencies

| Fields | Meaning and constraints |
|---|---|
| `turn_id T`, `job_id T`, `prerequisite_id T` | PK(turn_id, job_id, prerequisite_id). Ownership FK(turn_id, job_id) → jobs. Reference FK(turn_id, prerequisite_id) → jobs. Reject identical job IDs. |

**Writer.** For native dispatch, translate participant IDs to earlier, distinct job IDs within the same batch. Require the prerequisite’s sequence to be lower. This excludes cycles without a general graph traversal. Review depends on all required jobs in its batch. An unmet prerequisite blocks dependent work. Cross-batch reports travel as cited evidence. Never guess which of several attempts an old participant ID meant.

### evidence

| Fields | Meaning and constraints |
|---|---|
| `evidence_id T`, `turn_id T`, `job_id T?`, `ordinal I` | PK(evidence_id). Ownership FK(turn_id) → turns. Reference FK(turn_id, job_id) → jobs. U(turn_id, evidence_id). U(job_id, ordinal) for job evidence. A separate Chief partial unique key handles null job IDs. |
| `stage T`, `check_key T`, `scope_key T`, `input_manifest J`, `input_digest D?` | Stage = checkpoint, team, independent or legacy. Scope identifies a protected work set. Manifest contains allowlisted relative file identities, versions and check configuration. Require a digest for a new pass. |
| `observed T`, `summary T`, `artifact_ref T?`, `artifact_digest D?`, `observed_at Time?` | Observed = pass, fail, blocked, unverified or superseded. Artifact reference and digest must both be present or both absent. A reference never grants file access. |
| `supersedes_id T?` | Reference FK(turn_id, supersedes_id) → evidence. No self-link. A supersession record identifies its prior observation. |

**Writer.** Observations are append-only for the retained chat. On a protected change append an invalidation, set current review state to incomplete or superseded, and require a new check against current inputs. A checkpoint cannot certify a wider team scope. Revalidate input versions before relying on old evidence, including after external edits. Missing artifact, unavailable required verifier or an unsupported historical claim is unverified. Never manufacture a pass from model prose.

### turn_events

| Fields | Meaning and constraints |
|---|---|
| `turn_id T`, `event_seq I`, `event_id T` | PK(turn_id, event_seq). U(event_id) and U(turn_id, event_id). Ownership FK(turn_id) → turns. Order by sequence, never by wall clock. |
| `job_id T?`, `operation_id T?`, `relates_to_id T?` | Reference FKs from (turn_id, each non-null ID) to jobs, operations or an earlier event respectively. No self-link. |
| `kind T`, `actor_key T`, `recorded_at Time?`, `payload J` | Kind = message, progress, activity, decision, finding, help, resolution, question_status, promotion, recovery or legacy. Actor = user, system, chief or an immutable assignment identity. Versioned and bounded payload. |

**Writer.** Persist the original user prompt once in turns, final worker reports in jobs and Chief messages in events. Message segments have a stable message ID, part number, channel and completion flag. The final channel excludes intermediate narration. Batch transient progress at a bounded interval and flush the last segments at terminal commit. Discard duplicate replay frames. Keep help and its resolution linked. Enforce one help request and two findings per assignment, one peer consultation per assignment and three per turn. Later permitted reads receive bounded, source-attributed context.

Decision events contain an opaque actor and request reference, scope summary, action fingerprint, decision and time. A later linked event records execution outcome. The pending request, actionable command, patch preview, typed private answer, raw tool arguments and one-time capability never become reusable stored authority. A required declined action stays visible even when Chief returns prose.

### Payload boundaries

These are the initial field contracts. Every object carries a format version. Ordered lists use a versioned envelope. Reject unrecognized active keys. Limit nesting, entry counts and encoded bytes before opening a write transaction. Derive byte ceilings from the largest accepted fixtures before rollout. Never silently truncate a report, decision or user message.

| Field group | Allowed content and validation |
|---|---|
| projects.preferences, tasks.defaults | Explicit resource references and display choices, provider and model selections, effort, Auto flags and requested access. No tokens or approval grants. |
| turns.recipients, turns.limits | Ordered recipient kind, ID and display label. Effective resource mode, seat count, parallel width, dispatch and job limits. Resolve names against the same project before admission. |
| turns.routing, jobs.routing | Provider, model, effort, independent source and reason for each selection, pin flags and catalog revision. Empty choices are valid only before routing or on incomplete imports. |
| turns.verification_policy | Required check keys, scope keys, protected inputs and independent review requirement. Cross-check against the relational review fields. |
| operations.result, operations.reconciliation | Tagged tool response with immutable result IDs or sanitized output and status. Reconciliation carries an inspector identity, inspection time, observation, disposition and evidence references. A legacy receipt carries only the original status. |
| jobs.actor_snapshot, jobs.execution_scope, jobs.legacy_refs | Role and affiliation at assignment, including temporary group identity. Approved relative locations and baseline identity. Inert migration labels for ambiguous associations. Never follow a historical label as a path or a grant. |
| evidence.input_manifest | Sorted relative input identifiers, version or content digest per input, verifier version and normalized check configuration. Match the stated scope. |
| turn_events.payload | Select exactly the fields for the event kind. Message uses ID, part, channel, text and final-part flag. Activity, progress and feedback use summary, status and bounded references. Decisions use the receipt fields above. Promotion maps temporary IDs to new IDs. Recovery records inspection and disposition. Legacy entries retain only recognized display fields. |

### State and reconciliation rules

- A native turn moves from admitted into running, with waiting and review allowed before terminal completion. Cancellation and failure may terminate any open state. A queued job may run, stop, fail or be skipped. Running and waiting may alternate before a terminal job status. A terminal record never restarts.
- A native operation starts admitted. It may be cancelled or rejected before work, or advance through running to a known terminal result. A running operation with uncertain effects becomes unknown. No lease, timeout or model output resolves uncertainty. Inspection may establish a known result with a dated receipt. If the reply is unavailable, return the inspected disposition explicitly. Never invent the original reply.
- A deliberate new attempt requires a recorded failed or cancelled predecessor, or a documented inspection clearing an uncertain predecessor for recovery. In the latter case keep the original outcome unknown and record the disposition separately. Exclude cleared records from the actionable recovery queue. Link each later retry to the latest attempt, enforce one successor by unique key and keep the original receipt intact. A reconciled success cannot be retried as a recovery.
- Use one versioned canonical serialization for comparison digests, with ordered keys, preserved list order, typed values and separate domains per purpose. Normalize only the fields whose contracts allow it. Never normalize free-form prompt text. A digest identifies content and provides no authority.

## Index catalog and read paths

All PK and U tuples above are required keys. They supply the identity and ordering lookups listed below. Do not duplicate them as ordinary indexes. Conditional keys are specified separately because they enforce uniqueness only within a subset.

| Conditional unique key | Ordered columns | Predicate and purpose |
|---|---|---|
| `department_promotion` | project_id, promotion_key | promotion_key present. One saved group per origin. |
| `member_promotion` | project_id, promotion_key | promotion_key present. One saved member per origin. |
| `configured_reviewer` | project_id | is_reviewer = 1. At most one configured reviewer. |
| `current_binding` | task_id, role_key, role_digest, provider, account_ref, endpoint_ref, adapter_ref, workspace_key, access_class, id_kind | state = current. Require every component non-null for current rows. |
| `exclusive_runtime_thread` | provider, account_ref, endpoint_ref, id_kind, provider_session_id | state = current. A current runtime thread cannot be shared across two chats or roles. |
| `active_task_turn` | task_id | phase differs from terminal. Reject a second running turn for the task. |
| `recovery_successor` | recovery_of | recovery_of present. One direct successor per predecessor. Further recoveries form a chain. |
| `chief_evidence` | turn_id, ordinal | job_id absent. Chief observations have their own ordered namespace. |

| Additional index | Ordered columns | Query served |
|---|---|---|
| `member_group_order` | project_id, department_id, position | Load group members and detach them safely on removal. |
| `task_sidebar` | project_id, archived, pinned DESC, position, task_id | Active and archived sidebars. Page using the complete order key. |
| `member_sessions` | project_id, member_id | Remove or invalidate member bindings. |
| `session_origin` | task_id, mapped_from_id | Verify session mappings when retiring references. |
| `operation_caller` | turn_id, caller_job_id | Find a caller’s operations and verify references. |
| `operation_recovery` | task_id, recovery_of | Inspect all historical recoveries, including resolved ones. |
| `operation_open` | state, turn_id, operation_id | Only admitted, running or unknown rows. Startup inspection. |
| `job_operation` | turn_id, dispatch_id, seq | Reconstruct the job list for a tool reply. |
| `job_status` | turn_id, status, seq | Ready work, interruption and recovery within a turn. |
| `dependency_reverse` | turn_id, prerequisite_id, job_id | Find dependents when a prerequisite completes. |
| `evidence_scope` | turn_id, scope_key, stage, observed_at DESC | Locate observations for a protected work set. Use ordinal and identity to disambiguate. |
| `evidence_previous` | turn_id, supersedes_id | Identify invalidated evidence. Only rows with supersedes_id present. |
| `event_job` | turn_id, job_id, event_seq | Display one assignment’s activity. |
| `event_operation` | turn_id, operation_id, event_seq | Reconcile an operation from committed events. |
| `event_relation` | turn_id, relates_to_id, event_seq | Join help, decisions and resolutions. |

**Access plans**

- **Startup.** Read profile and project summaries. Inspect unresolved operations and nonterminal turns before enabling writes. Check retained recovery locations independently, including those in stopped turns. The ordinary startup path never reconstructs every task and turn. If profile-wide recovery scans prove expensive, measure a separate partial index on retained recovery jobs before adding it.
- **Chat.** Read the latest ten turns by task and descending seq. For an older page use seq strictly below the oldest returned. Reuse U(task_id, seq) in reverse. Display ascending. Batch-fetch only those turns’ jobs and events. Cap event pages independently, for example 100 entries with a keyset cursor. Load evidence and long reports when expanded.
- **Roster and search.** Use U(project_id, position) and group order. Search normalized titles within the selected project. Verify any required transcript search separately before promising indexed full-text search.
- **Rendering.** Separate schema version, committed profile revision, per-view subscription sequence, draft revision and client operation ID. On a gap refetch the affected view. Keep selected recipients, ranges, draft content, cursor, scroll anchors and focus in the renderer. Clear only the acknowledged draft revision.
- **Why these keys matter.** A parent composite FK needs the exact matching unique tuple. A nullable child component can bypass a composite FK. Keep owning fields non-null and make optional links explicit. For the SQLite semantics see [parent and child keys](https://www.sqlite.org/foreignkeys.html), [partial unique indexes](https://www.sqlite.org/partialindex.html) and [reverse index scans](https://www.sqlite.org/queryplanner.html).

The current debug [desktop projection](../../crates/ion-storage/src/v3/desktop_read.rs) limits each sidebar bucket to 50 chats, a chat page to 10 turns and an Activity page to 100 display entries. Final text and jobs for those turns are materialized separately. An individual report or final answer can be large. Search pages contain up to 50 matches. Sparse matches can scan the whole project. Initial import and offline reverse verification still inspect full histories.

No universal read-performance claim follows from adding indexes. Check query plans and write amplification with realistic distributions. Retain the constraints that enforce correctness even where tables are small.

## Transaction and failure contracts

### Storage policy

One Rust writer owns the canonical profile for its entire lifetime. Initially use the local rollback journal in DELETE mode with FULL synchronization. Enable and verify foreign keys on every connection before transactions. Use bounded lock waits. SQLite stays on a local filesystem. Do not introduce a connection pool for the initial design. Reconsider WAL only after measuring read contention and validating checkpoint and backup behavior. See [SQLite PRAGMAs](https://www.sqlite.org/pragma.html), [STRICT tables](https://www.sqlite.org/stricttables.html) and [WAL tradeoffs](https://www.sqlite.org/wal.html).

Use short transactions. Acquire the write reservation before checking uniqueness, quotas and active ownership. Commit before publishing a revision, launching work or acknowledging completion. Never hold a SQLite transaction while waiting for the user, a model, disk integration or a subprocess. Keep live lease checks and workspace protections separate from database keys.

### One request, two retry identities

```mermaid
flowchart TD
  A[Send with stable client ID] --> B{Existing receipt?}
  B -->|Same intent| C[Return committed IDs]
  B -->|Changed intent| D[Reject conflict]
  B -->|New| E[Commit task, turn and submission]
  E --> F[Start Chief after commit]
  F --> G[Authenticate dispatch and validate graph]
  G --> H[Commit operation, jobs and dependencies]
  H --> I[Checkpoint running before effect]
  I --> J[Perform work outside transaction]
  J --> K[Commit reports, evidence and result]
  K --> L[Reply or recover saved result]
  J -->|Crash before durable result| M[Unknown, inspect before retry]
```

| Boundary | Must commit together | On failure or duplicate |
|---|---|---|
| Send | Fresh task if needed, turn, request digest, submission receipt, sidebar state, revision and first-write marker. | No launch on failure. Lookup before creating a task. An identical ID returns its result, never a second launch. |
| Tool admission | Validated operation and fingerprint, reserved participants and review capacity, ordered jobs and dependency edges. | Reauthorize first. Reject mismatches. Identical request joins live work or receives stored result. A running job without a live owner goes to reconciliation. |
| Effect | Prior to external work, mark operation and applicable job running with a minimum recovery reference. | A saved intent alone does not prove execution. Never replay a possibly applied effect automatically. |
| Checkpoint | Committed event batch and affected job or turn fields. Include a decision receipt before releasing any one-time approval. | If persistence fails, withhold permission, stop accepting work, revoke affected grants, signal cancellation and show unsaved state. |
| Tool completion | Final job changes, observed evidence, terminal operation state and immutable sanitized response or reconstructable result references. | A lost acknowledgement after commit is recoverable. Resolve from storage, subject to current authorization. Never reconstruct from mutable present-day roster data. |
| Turn completion | Final message segments, participant and review reconciliation, task activity and terminal outcome. | Untested required evidence, outstanding help, unresolved effects or unmet denials prevent success. |
| Stop or crash | Record interrupted execution, terminate pending approvals, preserve unresolved effects and isolated workspace references. | Drain or quarantine surviving workers before reusing a workspace. Restart does not resume a prompt or silently merge staged edits. |

**Worked example.** A request to reconcile two reports and obtain independent review creates one submission and one turn. A single Chief dispatch creates one operation and three jobs. The reviewer has two dependency rows, each pointing to one actual source job. If the reply is lost after commit, a retry returns the saved report identities. If a file changed before completion was recorded, inspection comes first. An accepted repair in a new turn uses a new operation linked to the old one within the same task.

**Limit.** SQLite can make admission atomic. It cannot atomically commit an arbitrary filesystem edit, provider call and SQL transaction together. The design promises duplicate suppression and explicit uncertainty. It does not promise exactly-once external effects.

## Migration and activation

**Offline Lab format.** [SQLite v5](sqlite-v5.md) preserves the 13 base tables. Its four memory tables cover policy, audience-scoped entries, source links and suppression. The [relationship diagram](sqlite-v5.md#1-ownership-and-relationships) and index dictionary define the 17-table target. The migration requires separate format consent. The offline learning session owns writes to v5. Ordinary opens remain read-only.

**Optional Lab extension.** The [v4 migration](../../crates/ion-storage/migrations/004.sql) adds three tables to the v3 base, for 16 total. `memory_settings` holds the project mode and account scope. `department_memory` stores up to 200 notes per department. `forgotten_facts` keeps scoped suppression keys and digests without the forgotten text. See [department memory](department-memory.md) for retention and worker selection. The v3 counts and acceptance matrix below describe the base format.

**Generation layout.** Keep `ION_HOME` or the existing default `~/.ion-lite`. Use a generation-specific directory under `v3/` with a file named `ion.sqlite3`. A restricted, atomically replaced active-profile manifest under the root identifies the verified generation. The old `v2/ion.sqlite3` and Electron source stay untouched. There is one authoritative writer, never dual writes.

The manifest carries the profile ID, generation ID, relative database path, expected format, migration ID and source fingerprint. Use a separate pending-migration record to distinguish an interrupted cutover from a genuinely fresh install. A missing, conflicting or unreadable manifest in a nonempty root is a recovery state. Never select an empty database or fall back based on modification time.

### Cutover and rollback

```mermaid
flowchart TD
  A[Drain clients and lock profile] --> B[Verify restricted source snapshot]
  B --> C[Map to allowlisted canonical records]
  C --> D[Commit separate v3 generation]
  D --> E{Two independent reopens agree?}
  E -->|No| F[Keep source, hold activation]
  E -->|Yes| G[Switch active manifest]
  G --> H{Rollback requested after writes?}
  H -->|No writes| I[Verify original and deletion history]
  H -->|New writes| J[Validate reverse export in fresh target]
  J -->|Lossless| K[Switch after offline validation]
  J -->|Lossy| L[Keep v3 and compatible recovery build]
  I -->|Safe| K
  I -->|Drift or missing proof| L
```

### Supported entry paths

| Source | Mapping and refusal rules |
|---|---|
| Genuinely empty profile | Create all v3 objects and metadata in one transaction. Reopen, verify and activate using the same marker protocol. |
| Electron 0.1.0 | Read a trusted, explicitly selected copy of projects.json and preserve configuration separately. Preserve valid IDs, names, project-local bot IDs, transcript order and origin. Map proven native thread IDs to inactive native references. No automatic continuation. |
| SQLite v1 | Verify its expected table and index layout. Apply the v1→v2 meaning on the staged copy only. The original source SHA field was absent. Preserve that as unknown. Record a separate digest of this verified snapshot. |
| SQLite v2 | Read ordered rows and reconstruct supported fields. Preserve source_sha256, prior mutation status and restricted backup provenance in the new lineage manifest. Never use the old lock marker as an import receipt. |
| Existing v3 | Open the active generation only after matching the manifest, database identity and schema. Finish a recorded activation if it was interrupted. Do not reimport. |
| Multiple divergent sources, unknown version or damaged state | Stop. Display a read-only inventory and require explicit recovery or source selection. A newer schema is never opened for writing by an older reader. |

### Transformation crosswalk

| Input | Canonical output and checks |
|---|---|
| IDs, nested arrays and positions | Preserve valid stable identities. For records with legitimately missing IDs assign deterministic IDs within the migration manifest’s namespace and retain a restricted mapping until acceptance. Detect collisions and ambiguous references. Zero-based order maps to stable one-based seq. Never assign a new identity to conceal a duplicate. |
| Project and roster | Move bot and department arrays into project-scoped rows. Validate normalized cross-kind names, membership, pins, reviewer eligibility, resource bounds and promotion origins. Preserve unresolved offline workspace labels for display and block execution until verified. |
| Chat, status and transcript | Keep IDs, title, archive and pin state, access history, selected actors, task order, prompt, messages and user-visible outcomes. Rebuild deterministic event order from supported records. Preserve unknown timestamps as null. Contradictory flags or ambiguous order require review. |
| Session links | Keep native IDs typed and inactive. A v2 hash alone cannot reconstruct an endpoint or authority. Keep an unverified, non-current reference only when origin and task are known. Otherwise retain just local conversation content and flag the omission. No credentials, grants or active requests. |
| Operation records | Decode only documented packed keys. Validate project, turn and caller against the owning task. Preserve original digest with a legacy version tag. A null result is unknown. A stored success flag becomes legacy_receipt with its reported status, never a reconstructed reply. Unresolvable operations block activation until explicitly reconciled. Never create fake desktop submission IDs for old turns. |
| Jobs and edges | Preserve name, role, department, scope and result snapshots. Link a job to an operation only if its identity is unambiguous. Resolve dependencies to unique earlier jobs within the same dispatch. Preserve unresolved historical labels only as inert, allowlisted annotations. If the ambiguity affects work, stop activation. |
| Evidence and approval history | Preserve recognizable observations with origin and scope. Old claims without verifiable inputs remain unverified. Keep minimal decision outcomes. Convert interrupted jobs to stopped, any live action to expired, possible effects to unknown and retained work to recovery. Never adopt pending authority. |
| Unknown data | Validate a versioned allowlist at every depth. Preserve absent versus explicit null where meaningful. Exclude unknown fields from active v3. List paths and reasons without values. Unknown originals may survive only in the restricted original backup. Pause if exclusion could change meaning. |

### Activation protocol

1. **Preflight.** Show source, destination, disk estimate and backup location. Resolve save errors. Stop submissions, drain workers, invalidate leases and close the original apps. Acquire the canonical root lock, existing v2 profile lock where applicable and generation lock in that order. Never truncate v2’s lock marker. Hold the applicable locks throughout v3 use. Electron ignores these locks, and older binaries may still write after v3 closes. Disable old auto-launch during cutover and detect source drift on subsequent opens.
2. **Freeze.** Make a consistent SQLite snapshot through the [SQLite backup interface](https://www.sqlite.org/backup.html), or copy closed Electron history and configuration with restricted permissions. Preserve source files and recovery sidecars on failures. Use a stable content fingerprint tied to a frozen source, independent of file layout. Verify the backup can be opened and record counts, version and binary digest. Never copy just a live main database file.
3. **Stage.** Produce an independent expectation for IDs, ordering, actors, content, status, edges, evidence, session eligibility and excluded paths. Create an unreferenced generation. Normalize under one transaction with all keys enabled. Insert parents first, followed by Chief operations, their jobs and later caller operations in causal order. Insert edges, events and evidence in dependency order. A cyclic or unsupported source is held for inspection.
4. **Commit.** Check counts and references against the expected projection. Recheck source stability. Commit schema version 3, migration ID, source and backup refs, null first-write marker and all transformed rows together. Preserve the staged file on an uncertain commit. There is no external work during this transaction.
5. **Verify.** Close and reopen twice with no app effects. Require `integrity_check` to return ok and `foreign_key_check` to return no rows. Compare independent projections and digests. Counts and a round trip through the same mapper alone cannot prove equivalence. Check schema/index inventory, absence of prohibited fields, terminalization, pagination, grant expiry and no outbound runtime calls. Recheck source fingerprint under locks.
6. **Activate.** Mark verified readiness in the pending record. Durably replace the active manifest and flush its directory. Set activated_at in the matching target, then release the admission barrier. If the manifest switched before that stamp, resume verification for that exact generation before any write. If the stamp exists but final cleanup was interrupted, only finish bookkeeping. Never select between databases by timestamp.
7. **Observe.** Show imported totals, exclusions and recovery location. Compare the legacy source fingerprint on subsequent starts. Preserve divergent copies and block automatic merging. The first domain change sets first_write_revision with that change. Never delete the only verified backup during cutover.

## Deletion, backup and rollback

The debug [recovery reader](migration.md#debug-snapshot-recovery) verifies the 13-table snapshot and its external seal. It clears the activation stamp only in the temporary in-memory copy before deletion replay. Schema version and stored profile lineage remain distinct from the rotated submission epoch. [Post-write legacy exports](migration.md#post-write-rehearsal-scope) require exact agreement across all 12 domain tables after re-import.

**Normal privacy boundary.** Store local history under owner-only file and directory permissions. Do not promise encryption at rest from permissions. Provider sign-in, secrets and active authority stay outside the database. Configuration and any device-held alias material are resolved separately. Treat chat content, filenames, aliases, manifests and backups as sensitive. No automatic diagnostics upload.

**Portable export.** Preview selected user-visible prompts, messages, reports and evidence summaries. Omit runtime IDs, grants, private activity, account configuration and referenced files by default. Display the destination and warn about sensitive message text. Treat local removal, provider session removal and remote erasure as separate actions.

**Deletion journal.** Keep a restricted, append-only reconciliation file outside the generations that can be restored. Each entry contains only lineage, monotonic journal sequence, deletion ID, target kind and ID, action (intent or committed) and snapshot coverage watermark. No transcript content. Never roll back this journal with the database.

1. Drain related workers and revoke sessions. Write and flush the deletion intent first. Under the writer remove derived data, clear relevant promotion keys, remove affected bindings and delete the owned history. Rotate the admission epoch and commit. Preserve unrelated projects, active roster identities and workspace files.
2. Append and flush completion before acknowledging deletion. On startup, reconcile an intent with the destination. If status cannot be established, quarantine the affected records and block activation pending review. Suppress stale requests bearing the old epoch. Never treat an old command ID as a fresh intent.
3. A managed snapshot has an opaque ID, lineage, generation, creation time, verified digest, schema, app version, journal watermark, expiry and restricted path. Restore into a new generation. Exclude later deletions before enabling reads. With incomplete journal coverage, show a restricted recovery preview and require explicit selection.
4. Display recovery location and expiry and allow early removal after a warning. Retain the minimum tombstone entries until all covered snapshots and rollback sources are retired. The release owner must set a retention window and supported schema window before rollout. The retention window remains open.

| Situation | Safe decision |
|---|---|
| Failure before activation | Keep the prior source authoritative. Validate staged identity and commit outcome. Resume verification of a committed target, or retry a clearly uncommitted conversion from the unchanged verified source. |
| Rollback before new writes | Drain v3, snapshot it, confirm unchanged source fingerprint, known effect state and complete deletion reconciliation. Only then deliberately select the old profile and matching binary. |
| Rollback after new writes | Validate a reverse export into a fresh target profile with its exact older binary offline. Preserve only proven compatible identifiers and respect later deletions. If required information would be lost, keep v3 authoritative and use a v3-capable recovery build. Never point Electron at SQLite or substitute ACP IDs. |
| Database missing or damaged | Refuse silent reinitialization. Preserve the database and journal files together. Recover a verified snapshot separately, report the missing interval and reconcile deleted records and possible external effects before reopening. |
| Workspace already edited | Restoring chat history cannot undo an edit. Block new writes until the user can inspect affected paths and reconcile uncertain outcomes. Never apply staged files automatically. |

## Acceptance gates and rollout

These 16 gates define the exit criteria. See the [test matrix](testing.md#sqlite-v3-acceptance-matrix) for fixtures and the [tracker](progress.md#database-readiness) for status.

| Gate | Fixture or failure | Required observation |
|---|---|---|
| 01 · Schema | Fresh, v1, v2 and Electron equivalent profiles | Identical canonical records, named key inventory and supported version. Compare two cold reopens. |
| 02 · Relationships | Repeated default member IDs in different projects, invalid membership, orphan job, cross-task submission, cross-turn evidence | Valid local IDs coexist. Invalid references fail with no partial writes. Foreign keys are active on every connection. |
| 03 · Roster | Name collisions, group removal, duplicate promotion, repeated temp jobs and reviewer reassignment | No orphan memberships or duplicate identities. Existing reports retain original roles. No inherited grant or session. |
| 04 · Sessions | Missing scope values, duplicate current sessions, changed account, workspace, role or endpoint, unverified native ID | Incomplete scope cannot become current. No incorrect resume or automatic context transfer. Offline transcript remains available. |
| 05 · Send | Duplicate submit after lost response or restart. Repeat with changed arguments. | One task, turn, receipt and launch. Identical authorized retry returns original IDs. Changed payload fails. |
| 06 · Dispatch | Duplicate tool call with new transport ID, other principal, changed tool and changed arguments | One admission per authenticated intent. No automatic replay of uncertain effects. Identity and grant rechecked. No disclosure across principals. |
| 07 · Crash boundaries | Kill between claim, graph commit, running, external effect, terminal commit and reply | No partial graph. A committed result is recoverable. An uncertain effect requires inspection and never automatically repeats. |
| 08 · Failure | Real writer contention, disk full, interrupted transaction, denied save or expired grant | No uncommitted state is published. Admission stops, unsaved work is visible, and persistence retry cannot re-execute an effect. |
| 09 · Scheduling | Earlier, self, cyclic, missing and cross-batch dependencies. Named work requires separate review. | Invalid graphs are rejected before launch. Missing independent review or a necessary denial prevents done. |
| 10 · Evidence | Pass a checkpoint, modify protected inputs, then reopen under team verification | Earlier evidence survives as superseded. No stale pass. A missing registered check is visibly unverified. |
| 11 · Privacy | Unknown nested secret sentinel, old approval, private answer, cross-project export | No prohibited field reaches active rows, diagnostics, exports or artifacts. Missing and null remain distinct. |
| 12 · Cutover | Crash at every stage, including manifest switch. Attempt a second writer, changed source, corrupt DB or future version | Exactly one authority or a visible recovery hold. Source preserved. No empty fallback. |
| 13 · Restore | Delete a chat after backup. Restore with a full, truncated or missing deletion journal. Try both rollback branches. | Deleted history never silently returns. Reject stale sends. No reverse export promoted until the target binary verifies it. |
| 14 · UI | Ten-turn page boundaries, long transcripts, repeated timestamps, newer draft with identical text, missed update | No gaps or duplicate turns. Preserve focus, reading anchor, disclosure state and newer drafts. |
| 15 · Performance | 0, 1, 10, 1,000 and 10,000 turns plus skewed long chats, many projects, high event volume | Record query plans, rows and bytes read, p50/p95 activation, first interaction, history paging, commit, notification, event-to-paint, stop-to-exit, peak RSS and file growth. No full-history read on the ordinary navigation path. |
| 16 · Packages | macOS and Linux on arm64 and x64, each distributed variant on its supported targets | Exact signed archive installs, upgrades, restores and launches offline. Slim reports external runtime availability separately. No dependency on a checkout. |

### Quality and delivery responsibilities

- **Pull requests.** Replay deterministic migrations and minimized parser cases, unit and property tests for project boundaries and graph order, real temporary SQLite integration and scripted ACP/MCP journeys. Inspect query plans with a representative fixture. Run formatting, Clippy, strict TypeScript and lint. Include changed-line and UI coverage alongside host results.
- **Scheduled.** Fuzz history, import fields, frame sizes, operation inputs, path handling and cancellation order under limits. Mutate approval, ownership, receipt, dependency, evidence and rollback guards. Every non-equivalent critical mutation must have a named failing test. Measure performance separately from mutation jobs.
- **Release.** Embed immutable migrations in each binary. Publish the compatible reader and writer range, migration hashes, package digest, fixture fingerprints, sanitized counts, exclusions, cold-open results and rollback evidence. Keep real profiles, raw database files, backups, logs containing user text and session identifiers out of CI artifacts. Require the exact tested signed artifacts.
- **Rollout order.** First qualify the reader and independent canonical fixtures. Next qualify transactional writes and negative cases. Then rehearse cutover and recovery on disposable copies. Only then authorize limited opt-in trials. Keep the prior compatible recovery build and backups for the agreed support window. No automatic default switch.

### Open release decisions

Maintainers still need to approve retention and rollback durations, minimum tested Linux platform, the performance budget by hardware class, and the exact supported adapter and account identity matrix. An unsupported identity prevents session reuse. A failed rollback rehearsal blocks real-profile rollout. No release decision follows from this document alone.

## Evidence and design references

The underlying workspace was inspected at `codex/ion-lite-tauri`, `901aac1`. The original Electron reference is `93d2cf9`. Line references below refer to that revision, including the earlier handbook chapters.

| Reference | Basis |
|---|---|
| `docs/refactoring/data-model.md`, lines 5–83 | Proposed relationships, ten-turn pages, same-turn dependencies, evidence and operation scope. |
| `docs/refactoring/migration.md`, lines 7–74 and `privacy.md`, lines 22–58 | One owner, import, profile activation, disclosure, deletion and recovery. |
| `docs/refactoring/teams.md`, `orchestration.md`, `runtime.md` and `authority.md` | Role lifetimes, budgets, approval boundaries, supervision and replay. |
| `docs/refactoring/ui-ux.md`, `testing.md` and `ci.md` | Projection behavior, acceptance scenarios and distribution gates. |
| `crates/ion-storage/migrations/001.sql` and `002.sql` | Current six-table schema and v2 source fingerprint addition. |
| `crates/ion-storage/src/lib.rs`, lines 47–170, 172–295, 503–682 | Profile lock, active-turn writes, import, claims, recursive reconstruction and recovery. |
| `crates/ion-core/src/roster.rs`, `scheduler.rs` and `src-tauri/src/dispatch.rs` | Promotion, roster checks, per-job choices, dependencies and concurrency. |
| `src-tauri/src/team.rs`, lines 135–162 and `turns.rs`, lines 216–233 | Current claim, in-memory reply and session scope representation. |
| `crates/ion-acp/src/lib.rs`, lines 339–359 and 429–448 | Account binding and resume semantics. |
| `ui/shared/desktop.ts`, `public/app.js` and `src-tauri/src/state.rs` | Current snapshots, subscriptions, draft acknowledgement and completion logic. |
