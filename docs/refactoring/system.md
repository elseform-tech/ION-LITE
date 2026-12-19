# System overview

Ion coordinates work in a project folder. Its Rust core decides who can act and records the result in SQLite. An agent runtime supplies the model session and executes native tools.

## Target system

Ion sends work through ACP. The agent calls back through MCP when it needs an Ion tool.

```mermaid
flowchart TB
    User["Project owner"] --> UI["Ion desktop · TypeScript"]
    subgraph Local["On the user's device"]
      UI <-->|"Commands and updates"| Host["Tauri host"]
      Host <--> Core["Rust core · policy and scheduling"]
      Core <-->|"Transactions"| DB[("SQLite profile")]
      Core -->|"ACP · run a turn"| Agent["Agent runtime · Codex first"]
      Agent -->|"MCP · request an Ion tool"| Tools["Built-in MCP server"]
      Tools -->|"Check assignment"| Core
      Agent -->|"Permitted native tools"| Files["Workspace or private copy"]
      Core -->|"Inspect and integrate"| Files
    end
    Agent <-->|"Model requests and answers"| Model["Configured model provider"]
```

**Read the diagram from the core outward.** SQLite holds the record the user sees. Project files hold the work. The runtime has its own conversation context. A successful response from any one of these systems cannot establish that the others completed their work.

The desktop can open saved history without contacting a provider. Running a new turn may send text, files or tool results to the selected provider. The local database does not make model execution offline.

## Architectural choices

| Boundary | Target | Reason |
| --- | --- | --- |
| Window | Tauri 2 and platform WebKit | Separate the privileged host from the familiar renderer. Native rendering differences need direct tests. |
| Desktop communication | Typed commands, snapshots and ordered updates | Detect missed events and recover a single view without rerunning a job. |
| Team operations | Rust rules shared by UI, ACP and MCP entry points | Make one place responsible for limits, identity and recovery. |
| Agent | Agent Client Protocol via a compatible adapter | Connect other runtimes under a testable contract. Codex remains the first runtime. |
| Tools exposed to agents | Built-in Model Context Protocol server | Check the calling assignment every time an Ion operation is requested. |
| History | Local SQLite tables and verified backups | Make admission and operation identity durable, and page large histories. |

The choice of Tauri, Rust, SQLite, ACP and built-in MCP is agreed. The package layout, field names, IPC messages and deployment details are proposals. Runtime compatibility, performance and native visual parity must be measured. External MCP server management, hosting, synchronization and a separate CLI stay outside the initial release.

## One request from start to finish

Suppose a user asks Engineering to fix an export and an independent reviewer to check the totals. Ion must preserve those two responsibilities even if the agent changes its plan.

1. **Address the work.** The UI submits stable recipient IDs, the project, chat and message. Rust checks the active folder and team limits. If the recipient disappeared, the draft stays editable.
2. **Admit the turn.** Commit the request to SQLite. A failed commit ends the attempt before any worker starts.
3. **Coordinate.** Chief runs through ACP in a read-only role. It requests an author through MCP. Rust validates the job and starts an independent worker session.
4. **Edit.** The author works only within the assigned scope. If it asks to write outside that scope, the runtime must enforce the relevant policy. A declined action stays declined.
5. **Verify.** A fresh reviewer sees the integrated result and the expected totals. The reviewer can report a mismatch or missing check. Ion records which files were checked.
6. **Report.** Chief returns an answer. Rust reconciles it with unresolved requests and evidence. If the check failed, the user sees the partial result even if the answer sounded conclusive.

Follow the same request through [scheduling](orchestration.md), [tool permissions](authority.md), [data ownership](data-model.md) and [verification](testing.md).

## Vocabulary

| Term | Meaning in this handbook |
| --- | --- |
| Project | Canonical folder, team configuration, access choices and task history |
| Task or chat | A continuing user-visible conversation within one project |
| Turn | One submitted user request and the work it creates |
| Ion | A named team member with a role. Its current assignment determines what it can do. |
| Chief | The project's coordinating Ion, responsible for the final response |
| Department | User-defined grouping and defaults within one project |
| Assignment or job | One attempt by a worker, consultant or reviewer to perform specific work |
| Session | Provider-owned execution context referenced by an opaque identifier |
| Operation | A logical action that can be recognized across message retries |
| Evidence | An observation tied to specific inputs, work and results |
| Approval | A one-time decision on a specific pending action, distinct from review of a result |
