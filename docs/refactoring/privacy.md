# Privacy and history

[Refactoring index](index.md) · [Runtime](runtime.md) · [Migration and recovery](migration.md)

Ion can display saved history offline. Running a task can send content outside the device. A local runtime process does not establish where a model processes prompts or how long a provider keeps them.

## Data leaving the device

```mermaid
flowchart TB
    UI[Desktop] --> Core[Rust core]
    Core <--> DB[("Local profile")]
    Core -->|Selected context| Runtime[ACP agent]
    Runtime -->|Provider requests| Remote[Configured model service]
    Runtime -->|Scoped Ion tools| Core
    DB -->|User selects records| Export[Reviewed local export]
    DB -->|Restricted copy| Snapshot[Recovery snapshot]
```

The runtime can forward an MCP tool result to a model. Review the content at the point it leaves the core. Apply the same rule to a peer answer, a registration label or a file excerpt.

## Proposed Tauri release

Rust owns the profile and mediates access to the runtime. Keep history readable without signing in. Fetch summaries for navigation and load only the selected transcript. Treat titles, paths and summaries as sensitive wherever they appear.

| Boundary | What crosses it |
| --- | --- |
| User to chief | The request, selected resources and relevant task context. Show the destination account and endpoint before submission. |
| Chief to worker | The assignment and required excerpts. Include the whole request only when needed. |
| Ion to reviewer | Acceptance criteria, selected evidence and relevant public choices. Exclude private answers and unrelated chats. |
| Runtime to built-in MCP tools | Validate caller, operation and project scope in Rust. Return only the requested result. A result returned to a runtime can reach its model. User-managed external servers are outside this release. |
| Rust core to SQLite | Keep ordered messages, reports, evidence references and durable session bindings. For approvals record the actor, scope, decision, time and execution outcome. Keep raw protocol frames, approval previews, answer payloads and credentials out of audit records. |

Leave sign-in credentials with the provider. Before resuming, match the connection, account reference, endpoint, adapter, canonical workspace, task, role and identifier type. On a change or an uncertain match, pause dispatch, invalidate pending grants and keep prior history local. Offer an empty session or let the user edit and approve the exact handoff. Never silently forward a failed job to another account. Treat replayed events as history and never execute their tool requests.

## Export and deletion

Offer a portable export of selected chats with a preview of included messages, reports and evidence. Omit runtime identifiers, account configuration, grants and raw tool activity. Exclude referenced files by default. Warn that messages can contain secrets and that the exported copy remains under the recipient's control. Keep recovery snapshots separate from portable exports.

Before local deletion, stop affected work and drain writers. Remove the selected history, derived summaries, search entries and session links together. Preserve unrelated projects and workspace files. Report the scope of deletion, remaining recovery copies and their expiry. Describe agent history removal separately from provider erasure. [ACP session deletion](https://agentclientprotocol.com/protocol/v1/session-delete) is optional and guarantees removal from session listings only. Never infer remote erasure from a successful local commit.

## Recovery without undoing deletion

```mermaid
flowchart TD
  A[Open verified snapshot separately] --> B{Complete deletion history available?}
  B -->|Yes| C[Exclude deleted records]
  B -->|No| D[Preview and require explicit selection]
  C --> E[Verify surviving references]
  D --> E
  E --> F[Enable local history with grants cleared]
```

Follow the [migration runbook](migration.md#cut-over-a-profile). Allowlist every nested field and distinguish missing values from explicit nulls. Keep unknown fields only in the restricted original backup. Report excluded paths without values and stop for review if an omission could change behavior. Never activate imported credentials, pending requests or grants.

Set the rollback period before release. Show the verified snapshot's location and expiry, offer early removal with a rollback warning and expire managed copies when the window closes. Keep only the deleted record IDs and ordering information needed to reconcile eligible snapshots, outside the state being rolled back. If that record is incomplete, require explicit selection before restoring any chat. Apply the same rule to legacy rollback.

Rehearse with synthetic profiles containing a secret in an unknown field, a changed account, a pending approval and a chat deleted after backup. Verify that opening history sends nothing, restored grants stay inactive and the deleted chat never reappears automatically. Exclude backups, journals and raw protocol frames from CI artifacts.
