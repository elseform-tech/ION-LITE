# System architecture and repository map

[Plan](index.md) · [Runtime contract](runtime.md) · [UI and design system](ui-ux.md) · [Migration](migration.md)

The proposed desktop has one local owner for a profile. A project is a canonical folder with chats, a Chief, a roster and team settings. A chat contains turns. A turn can create multiple assignments. A runtime session is a replaceable execution reference. Losing one must leave the local transcript readable.

## Process boundaries

The Rust desktop process owns the scheduler and the writer. Each agent runs in its own process boundary. The optional helper talks back to that same desktop process. The diagram shows who connects to whom. A command entering the core must pass a policy check regardless of which component sent it.

```mermaid
flowchart TB
    UI["Main webview"] <-->|"Scoped IPC"| Host
    subgraph Desktop["Rust desktop process"]
        Host["Tauri commands"] --> Core["ion-core"]
        Core <--> Store["ion-storage"]
        Core <--> ACP["ion-acp"]
        MCP["ion-mcp"] --> Core
    end
    Store <--> DB[("Local SQLite")]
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
| Storage | Transactions, queries, migrations, operations and import/export | Holding a transaction across a model, human decision, tool or filesystem wait |
| Runtime | Model requests, native sessions, token use and execution under its actual sandbox | Deciding whether an Ion assignment counts as verified |

Use [Tauri capabilities](https://v2.tauri.app/security/capabilities/) and explicit restrictions on app commands. Scope access to the trusted main view and validate again in Rust. Give rendered previews no invoke rights. Use [channels](https://v2.tauri.app/develop/calling-frontend/) for ordered updates with project, task, turn, assignment and sequence IDs. The UI can request a snapshot after a gap or reconnect. Ignore late events from superseded sessions.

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
    ion-storage/            src/ and migrations/ for SQLite and legacy import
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
  .github/workflows/        CI if GitHub Actions is selected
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

**Admission → running → waiting or executing → reviewing → terminal.** Waiting for a person or a child is resumable only within a live, authorized run. A terminal outcome may be complete, incomplete, failed or stopped. Record the reason independently from the review verdict. A stale event cannot reopen a terminal job.

Use a dedicated SQLite writer with short [transactions](https://sqlite.org/lang_transaction.html). Commit the request, assignment and operation identity before executing effects. Checkpoint durable session references, decisions, reports and terminal transitions. Batch transient progress with a bounded delay. On commit failure pause admission and show unsaved state. Read the sidebar separately from turn bodies, load the latest ten turns first and page older history by stable order. Index by project and task order, turn sequence and operation identity. Use foreign keys and enforce uniqueness in storage. Confirm behavior on every connection. See [migration and restore](migration.md).

For parallel edits, enforce the [private edit rules](authority.md#integrate-private-edits-and-recover-from-failure). Use private copies from the same baseline for two to six independent authors in approval mode. Require disjoint declared paths, fresh restricted sessions, no links or hidden secrets, at most 32 MiB and 1,024 entries. Serialize shared configuration, migrations, unknown paths, dependent edits, Full access or unsafe copies. Serialization cannot grant a missing permission.

Validate the complete change set and recheck originals before installing. Reject undeclared edits, deletes, mode changes and new directories in isolated mode. Save rollback material first. Replace files individually, preserve an unexpected outside edit and report unresolved recovery locations. A SQLite transaction cannot undo filesystem effects. Run combined checks on the integrated tree and invalidate evidence when protected files change.
