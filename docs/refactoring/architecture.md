# System architecture and repository map

[Plan](index.md) · [SQLite v3 data model](data-model.md) · [Runtime contract](runtime.md) · [UI and design system](ui-ux.md) · [Migration](migration.md)

**SQLite v3 is the accepted design.** The default desktop uses v2. The [debug sandbox](../desktop-development.md#run-a-fresh-v3-desktop) writes a separate fresh v3 database. The [migrated desktop rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop) can instead load an explicitly selected frozen copy. The separate [V3 Lab package](../desktop-development.md#v3-lab-package) runs the migrated desktop with bundled Codex. These modes use the same Rust writer and UI. Keep v2 authoritative until a separate v3 copy passes verification and activation. A project is a canonical folder with chats, a Chief, a roster and team settings. A chat contains turns. A turn can create multiple assignments. A runtime session is a replaceable execution reference. Losing one must leave the local transcript readable.

### Phase 4 read path

The [desktop history commands](../../src-tauri/src/history.rs) use a project and task scope under the existing Rust owner. Startup returns sidebar summaries. Opening a chat or expanding its history queries a specific page. A send loads only the latest tail needed by the scheduler. Separate roster and chat edits preserve unloaded records. The webview rejects late results for other selections. A stream update still uses the active turn path. [Migration checks](migration.md#debug-cutover-boundary) run outside this read path.

## Process boundaries

The Rust desktop process owns the scheduler and the writer. Each agent runs in its own process boundary. The optional helper talks back to that same desktop process. The diagram shows who connects to whom. A command entering the core must pass a policy check regardless of which component sent it.

```mermaid
flowchart TB
    UI["Main webview"] <-->|"Scoped IPC"| Host
    subgraph Desktop["Rust desktop process"]
        Host["Tauri commands"] --> Core["ion-core"]
        Host <--> Store["ion-storage · single writer"]
        Host <--> ACP["ion-acp"]
        MCP["ion-mcp"] --> Host
    end
    Store <--> DB[("Local SQLite · one active profile")]
    ACP <-->|"stdio"| Adapter["Agent process"]
    Adapter -->|"Built-in tools"| MCP
    Adapter -->|"Native actions"| Work["Permitted workspace"]
```

A worker can ask Ion for help while its parent awaits a dispatch result. Continue processing cancellation, permissions and tool requests during that wait. Keep one scheduler and one history writer. Never start a second scheduler inside an MCP helper.

### Who owns each decision?

| Boundary | Owns | Must reject or avoid |
| --- | --- | --- |
| Main webview | Drafts, keyboard focus, navigation, display preferences and accessible rendering | Executing commands, trusting rendered Markdown, making final authorization decisions |
| Tauri host | Narrow command handlers, folder picker, window lifetime, file previews, process cleanup and opening approved local targets | Arbitrary shell, database or filesystem access from web content |
| Ion core | Identity, routing constraints, admission, dependencies, limits, grants, cancellation, review and recovery | Trusting role prose, model claims, mutable labels or retry IDs as authority |
| ACP client | Agent process, negotiated capabilities, authentication state, prompt and event translation | Inventing unsupported settings, transparently resuming a different account |
| MCP server | Tool schemas and scoped calls to the core | Accepting caller-supplied identity or leaking the entire roster to a restricted role |
| Storage | The writer lock, transactions, constrained records, projections, migration and restore | Holding a transaction across a model, human decision, tool or filesystem wait |
| Runtime | Model requests, native sessions, token use and execution under its actual sandbox | Deciding whether an Ion assignment counts as verified |

Use [Tauri capabilities](https://v2.tauri.app/security/capabilities/) and explicit restrictions on app commands. Scope access to the trusted main view and validate again in Rust. Give rendered previews no invoke rights. Use [channels](https://v2.tauri.app/develop/calling-frontend/) for ordered updates with project, task, turn, assignment and sequence IDs. The UI can request a snapshot after a gap or reconnect. Ignore late events from superseded sessions.

## Source map

The [Cargo workspace](../../Cargo.toml) keeps SQLite and provider protocols outside the core. These are the integration points for v3. The host passes validated decisions between crates.

| Boundary | Source | Responsibility |
|---|---|---|
| Desktop | [Commands](../../src-tauri/src/main.rs), [state](../../src-tauri/src/state.rs) | Authenticate the view, own live grants and publish committed revisions. |
| Policy | [Admission](../../crates/ion-core/src/lib.rs), [roster](../../crates/ion-core/src/roster.rs), [scheduler](../../crates/ion-core/src/scheduler.rs) | Validate project scope, participants, quotas, dependencies and independent review. |
| Execution | [Turns](../../src-tauri/src/turns.rs), [team tools](../../src-tauri/src/team.rs), [dispatch](../../src-tauri/src/dispatch.rs) | Bind the acting principal, coordinate workers and reconcile outcomes. |
| Protocols | [ACP](../../crates/ion-acp/src/lib.rs), [MCP](../../crates/ion-mcp/src/lib.rs) | Exchange scoped requests and events. Neither adapter writes history. |
| Storage | [Rust writer](../../crates/ion-storage/src/lib.rs), [migrations](../../crates/ion-storage/migrations) | Own schema checks, admission receipts, checkpoints and paged reads. |

## Proposed tree

Create directories as their first behavior lands. Use one [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) and keep the existing npm lockfile. Place policy in ordinary modules, with separate crates only at the integration boundaries.

```text
ION-Lite/
  README.md                 current instructions and entry to the plan
  CONTRIBUTING.md           prerequisites, focused checks, issue and PR examples
  SECURITY.md               private reporting and supported versions
  Cargo.toml  Cargo.lock    shared Rust toolchain and dependencies
  package.json  package-lock.json
  src-tauri/
    src/                    startup, commands, desktop lifetime and adapters
    capabilities/           minimum main-window permissions
    tauri.conf.json
  crates/
    ion-core/src/           project, team, turn, scheduler, policy, review, workspace
    ion-storage/            v3 schema, profile writer, projections and migration
    ion-acp/src/            process, framing, sessions, events, provider quirks
    ion-mcp/src/            tool schemas, assignment scope, transport bindings
  ui/
    index.html
    shared/                 theme, tokens, icons, avatars, bridge, focus helpers
    chat/                   history, composer, mentions, rendered replies, previews
    team/                   departments, roster, assignments, promotion
    activity/               reports, review evidence, conversations
    approvals/              decisions, questions, exact command and patch details
    settings/               connection, model, effort, appearance, team limits
  tests/
    fixtures/               synthetic histories, protocol transcripts, small projects
    conformance/            reusable runtime expectations and scripted agent
    integration/            subprocess, SQLite and workspace scenarios
    migration/              historical schema cases and restore drills
    e2e/                    installed desktop workflows
    benchmarks/             repeatable workloads and measurement instructions
  tools/                    existing fixture generators and release checks
  docs/refactoring/         decision record and acceptance guides
  .github/workflows/        desktop CI and release checks
```

Keep Rust unit tests beside their modules and UI tests beside their features. Wire shared test directories to named test targets or runners. Cargo does not discover arbitrary nested test folders automatically. Keep Tauri, SQL and provider JSON out of core decisions. Pass typed requests, replies and facts between modules. Start with one ACP adapter configuration for Codex and one scripted peer. Add provider-specific code only for observed differences.

## Dependency rules

The host constructs the concrete storage, protocol and workspace services. They exchange typed decisions and results with the core. A desktop command and an agent tool that can cause the same effect must share a policy check. A test can substitute a scripted peer or a disposable database without creating a webview.

```mermaid
flowchart TD
    View["ui / feature views"] -->|"IPC only"| Host["src-tauri / desktop host"]
    Host --> ACP["ion-acp"]
    Host --> MCP["ion-mcp"]
    Host --> Store["ion-storage"]
    Host --> Core["ion-core / domain rules"]
    ACP --> Core
    MCP --> Core
    Store --> Core
```

Arrows in this diagram mean compile-time dependency or an explicit IPC boundary. Runtime calls can go in either direction. A change to a provider field should affect the adapter and its fixtures. A change to review independence belongs in the core and its tests.

## Storage ownership

**Hybrid memory · offline v5 learning, planned delivery.** The [policy flow](hybrid-memory.md#2-who-can-see-what) keeps extraction proposals outside SQLite until Rust validates the current consent revision and evidence. The [writer contract](sqlite-v5.md) covers project and department audiences, provenance and revocation. The diagram below remains the current v3/v4 storage map.

[Department memory](department-memory.md) is a V3 Lab extension. The [host](../../src-tauri/src/memory.rs) owns account checks, marker observations and worker context. The [writer](../../crates/ion-storage/src/v3/memory.rs) upgrades the lab database only on explicit project opt-in. The standard desktop remains on v2. Opening Team or viewing Memory alone leaves v3 intact.

After a verified cutover, a [legacy export](migration.md#post-write-rehearsal-scope) is eligible only when every required field survives conversion. A [recovery preview](migration.md#debug-snapshot-recovery) follows a separate path. It reads a verified snapshot into memory, applies deletion history, disables session reuse and exposes read-only queries. It has no scheduler or runtime connection.

One Rust writer holds the canonical profile lock for its lifetime. Use a local rollback journal in DELETE mode, FULL synchronization, bounded lock waits and verified foreign keys on every connection. The [data model](data-model.md) defines 13 base tables. The dashed links show the three optional v4 tables.

```mermaid
flowchart TD
    Writer["ion-storage · one writer"] --> Profile["profile"]
    Profile --> Team["projects · departments · members"]
    Team --> History["tasks · sessions · turns"]
    History --> Send["submissions"]
    History --> Work["operations · jobs · job_dependencies"]
    History --> Record["turn_events · evidence"]
    Work --> Record
    Team -.-> Policy["v4 · memory_settings"]
    Policy --> Notes["department_memory"]
    Work -.-> Notes
    Team -.-> Suppress["v4 · forgotten_facts"]
```

SQLite enforces ownership, uniqueness and same-turn references. Rust validates live authority, workspace overlap and dependency order under the write reservation. Keep versioned, allowlisted JSON for snapshots and variable payloads. A roster edit cannot rewrite a historical assignment. Store ordered milestones and bounded message segments in `turn_events`. Keep grants and drafts in memory.

Read project and sidebar summaries separately. Fetch the latest ten turns, page backward by sequence and load long reports and evidence on expansion. Track profile revision separately from view sequence and draft revision. A missed update triggers a view refresh.

## Team and lifetime rules

- Store projects, departments, Ions and assignments under stable IDs. Ions can remain ungrouped. A department is a project grouping with a purpose and defaults. Removing it keeps its Ions. No list of department names or job titles belongs in policy.
- Resolve named recipients before sending. A renamed mention follows the ID. A removed recipient blocks the draft until corrected. A department mention requires at least one successful qualified member. One named member can also satisfy their department.
- Resolve model and reasoning independently for each worker. Prefer the Ion override, then the department default, then Auto. Chief has separate composer choices. Scope catalog choices to the runtime connection. Keep running selections fixed and revalidate queued choices. Explain unavailable pins before launching.
- Allow a temporary specialist or a temporary department of at least two temporary specialists for a single turn. Keep persistent members in place. Snapshot names, roles and reports in history. On expiry revoke grants and drop session mappings. Saving creates new IDs, fresh sessions and Auto choices. Prevent duplicate promotion.
- Freeze project limits at submission. Auto starts up to three by default within the limits. Lean uses 3 total and 2 active, Balanced 6 and 3, Swarm 12 and 6. Custom stays within 12 distinct teammates and 6 active. Separately cap dispatch at six calls and twelve assignments per turn, including reviews, consultations and repairs. Returning workers consume assignments again.
- Admit one active task per project. Reject simultaneous overlapping canonical roots, including nested projects and aliases. Independent projects may progress together. Start only ready assignments. Skip failed prerequisites and permit one explicit, evidenced recovery per failed or skipped assignment. Preserve named recipients.
- Keep findings and peer answers as untrusted evidence. Limit findings to two per assignment, peer questions to one per assignment and consultations to three per turn. Consultations use a separate read-only session with the scoped report. Outstanding help or required checks keep the result incomplete.

## Access and data boundaries

Start new tasks **With approval**. Explain that ordinary workspace writes can still change or remove data. Confirm the first **Full access** send per task and end that grant when the task returns to approval mode or Ion exits. Keep the grant in memory. It applies only to eligible writers. A read-only coordinator, reviewer or isolated worker cannot inherit broader access.

| Data | Default handling | Check |
| --- | --- | --- |
| Local prompts, drafts and reports | Keep durable history in the selected profile. Keep unsent drafts local. Treat the database, journal, recovery copies and exports as sensitive. | A different project cannot query a private report by guessing its ID. Archiving remains reversible and is distinct from deletion. |
| Runtime requests | Show the selected connection and constrain context to the request, permitted reports and selected files. The provider may process requests remotely and retain its own history. | Inspect scripted outbound requests for unrelated projects, unsent drafts and old account context. Local deletion cannot promise remote deletion. |
| Credentials and approval data | Delegate sign-in to the runtime. Keep tokens out of SQLite, command arguments, project files and renderer state. Store minimal decision metadata without reusable grants. | Search synthetic histories and diagnostic bundles for sentinel tokens and exact approval payloads. |
| Troubleshooting | Keep release telemetry off by default. Allow inspection of a redacted diagnostic export before sharing. Restrict its contents to versions, counts, capability results and error categories. | Check that logs exclude paths, prompts, secrets and raw tool exchanges. Confirm cancellation produces no upload. |

Before any public release, document data locations, retention, export and deletion scope, residual backups and provider-specific obligations. Review the actual implementation and distribution model before making any GDPR compliance claim.

## Writes and recovery

Use short transactions. Each domain commit advances the profile revision once and sets the first-write marker if needed. Publish only after commit. Release the transaction before waiting on people, processes or filesystem changes.

| Boundary | Atomic write |
|---|---|
| Send | Check the admission epoch and project-scoped client ID before creating a task. Commit the request digest, submission, task changes and admitted turn together. |
| Dispatch | Authenticate the principal. Commit the turn-scoped operation, argument digest, capacity reservations, jobs and dependency edges together. |
| Before action | Persist the running checkpoint and recovery reference before an effect. Commit the decision event before releasing a one-time approval. |
| Tool completion | Commit job changes, evidence, operation outcome and a sanitized reply or immutable result references before acknowledgement. |
| Turn completion | Commit final message segments, task activity, required participant and review reconciliation, outcome and reason. |

A retry with changed intent fails. An authorized identical retry joins live work or receives the committed result. An uncertain effect stays unknown until inspection. A deliberate recovery gets a new identity linked to its predecessor within the same task.

Turn phases are `admitted`, `running`, `waiting`, `reviewing` and `terminal`. Only terminal turns have an outcome of `done`, `partial`, `failed` or `stopped`. Keep review verdicts separate. Missing required evidence, outstanding help, unresolved effects or a necessary denial prevent success.

On commit failure withhold permission, pause admission, revoke affected grants, signal cancellation and show unsaved state. Before reuse, reconcile interrupted work and quarantine surviving processes. Never replay a prompt automatically. See [migration and restore](migration.md).

For parallel edits, enforce the [private edit rules](authority.md#integrate-private-edits-and-recover-from-failure). Use private copies from the same baseline for two to six independent authors in approval mode. Require disjoint declared paths, fresh restricted sessions, no links or hidden secrets, at most 32 MiB and 1,024 entries. Serialize shared configuration, migrations, unknown paths, dependent edits, Full access or unsafe copies. Serialization cannot grant a missing permission.

Validate the complete change set and recheck originals before installing. Reject undeclared edits, deletes, mode changes and new directories in isolated mode. Save rollback material first. Replace files individually, preserve an unexpected outside edit and report unresolved recovery locations. A SQLite transaction cannot undo filesystem effects. Run combined checks on the integrated tree and invalidate evidence when protected files change.
