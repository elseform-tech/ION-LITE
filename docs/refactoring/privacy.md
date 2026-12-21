# Privacy and history

[Refactoring index](index.md) · [Runtime](runtime.md) · [Migration and recovery](migration.md)

Ion can display saved history offline. Running a task can send content outside the device. A local runtime process does not establish where a model processes prompts or how long a provider keeps them.

## Data leaving the device

In V3 Lab, [department memory](department-memory.md) starts **Off**. Both **Saved notes only** and **Automatic** can send department notes to eligible workers’ models on the verified account. Account scope changes pause sharing. Automatic derives observations from local project markers, without copying chat or report text into memory. Forget prevents reuse of the unchanged automatic fact by retaining a scoped key and digest. Existing chats and provider history remain.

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

## Proposed v5 hybrid memory

The debug Lab tests delivery against a scripted peer. [Settings → Memory](ui-ux.md#proposed-v5-hybrid-memory) defaults to **Off**. An explicit choice covers current and future projects for one verified account in this local profile. There is no cloud sync. An exclusion survives account-wide Off and reactivation. Migration keeps [v4 choices](department-memory.md#3-learning-and-recall), with **Project files** as the only source for prior Automatic projects. Never infer consent to **Decisions & feedback**.

The preferences request reads no note bodies. The Memory side panel requests only the active project and selected audience. Having the same account, project name or department label grants no access to another project’s notes. Eligible references can still leave the device when sent to the configured provider.

```mermaid
flowchart TD
    A[Request] --> B{Off or skipped?}
    B -->|Yes| C[No memory delivery or learning]
    B -->|No| D{Account and audience verified?}
    D -->|No| C
    D -->|Yes| E[Recheck scope before delivering eligible notes]
    D -->|Yes| F{Automatic and source enabled?}
    F -->|Yes| G[Validate evidence and recheck scope before commit]
    F -->|No| H[No learning]
```

- **Immediate opt-out.** Accept Off even while busy. Invalidate pending memory deliveries and learning writes before acknowledging the change. Check the current policy revision at delivery and commit, including retries. An Off → On cycle cannot revive stale work. A failed save or interrupted session leaves a durable pause on next open. **Share project memory** is a separate opt-in. Turning it off disables use of shared notes without changing the owner of any entry. Skip prevents memory reads and writes for the whole request. Neither control removes local notes, rewrites chat history, retracts prior provider submissions or changes ordinary workspace access.
- **Sources.** Saved notes only permits recall. Automatic accepts only evidence from enabled sources. For Decisions & feedback, use explicit, attributable user choices after opt-in. Exclude ambiguous targets, quoted instructions, secrets, tool output and model-authored claims. Store the minimum decision and provenance. Do not send a transcript for extraction.
- **Audience.** Recheck project, account and stable recipient IDs. Pause on an unknown or changed account and require explicit confirmation before rebinding. Moving a member or matching a department name grants no access to the former scope. Repetition alone never promotes a private note. Require explicit **Share to project** for wider access. Create an independent snapshot. Edits and Forget apply only to the selected copy. Independent project-wide evidence may support a separate shared fact without exposing private wording or provenance.
- **Corrections and deletion.** Preserve manual edits and pins against automatic replacement. Withhold conflicting pins within a scope until resolved. Undo invalidates pending use of the reverted revision. Forget removes the selected note, cancels pending promotion and blocks replay of the same evidence. Retain only scoped suppression metadata for that purpose. Existing chats and provider history remain.

## Proposed Tauri release

Rust owns the [13-table SQLite v3 profile](data-model.md) and mediates runtime access. Restrict profile files, manifests and backups to the owner. File permissions do not guarantee encryption. Never upload diagnostics automatically. Keep history readable without signing in. Fetch summaries for navigation and load only the selected transcript. Treat titles, paths and summaries as sensitive wherever they appear.

| Boundary | What crosses it |
| --- | --- |
| User to chief | The request, selected resources and relevant task context. Show the destination account and endpoint before submission. |
| Chief to worker | The assignment and required excerpts. Include the whole request only when needed. |
| Ion to reviewer | Acceptance criteria, selected evidence and relevant public choices. Exclude private answers and unrelated chats. |
| Runtime to built-in MCP tools | Validate caller, operation and project scope in Rust. Return only the requested result. A result returned to a runtime can reach its model. User-managed external servers are outside this release. |
| Rust core to SQLite | Keep ordered messages, reports, evidence references and durable session bindings. For approvals record in `turn_events` the actor, scope, decision, time and execution outcome. Keep raw protocol frames, approval previews, answer payloads and credentials out of audit records. |

Leave sign-in credentials with the provider. Store opaque account references in `sessions`. Only verified current ACP bindings qualify for reuse. Keep native references inactive. Before resuming, match the connection, account reference, endpoint, adapter, canonical workspace, task, role digest, access class and identifier type. On a change or an uncertain match, pause dispatch, invalidate pending grants and keep prior history local. Offer an empty session or let the user edit and approve the exact handoff. Never silently forward a failed job to another account. Treat replayed events as history and never execute their tool requests.

## Export and deletion

Offer a portable export of selected chats with a preview of included messages, reports and evidence. Omit runtime identifiers, account configuration, grants and raw tool activity. Exclude referenced files by default. Show the destination. Warn that messages can contain secrets and that the exported copy remains under the recipient's control. Keep recovery snapshots separate from portable exports.

### Delete a chat

Keep a restricted append-only journal outside all restorable generations. Record only profile lineage, monotonic sequence, deletion ID, target kind and ID, intent or committed status and snapshot coverage watermark.

1. Drain related workers and writers, revoke sessions and flush the deletion intent.
2. In one writer transaction remove derived summaries and search entries, clear related roster promotion keys, remove session links and delete owned history including events, evidence and receipts. Rotate `profile.admission_epoch` to reject stale sends. Preserve roster identities, unrelated projects and workspace files.
3. Flush the committed journal entry before acknowledging deletion. On startup reconcile incomplete intents against the destination. If uncertain, quarantine affected records and block activation for review.

Report deletion scope and remaining recovery copies with expiry. Distinguish local deletion, agent history removal and provider erasure. Optional [ACP session deletion](https://agentclientprotocol.com/protocol/v1/session-delete) guarantees removal from session listings only.

## Recovery without undoing deletion

The [debug recovery reader](migration.md#debug-snapshot-recovery) checks the deletion journal on each read and refuses stale previews. The snapshot can still physically contain deleted history and inactive session identifiers. Restrict its directory and the original source to the owner, exclude them from artifacts and manage their removal independently. Expiry blocks preview access and does not erase the underlying bytes. A trusted deletion head and checkpoint digest must survive outside the recovery set before real-profile rollout.

```mermaid
flowchart TD
  A[Verify snapshot in a fresh generation] --> B{Complete journal since snapshot watermark?}
  B -->|Yes| C[Exclude later deletions]
  B -->|No| D[Restricted preview and explicit selection]
  C --> E[Verify references and reconcile uncertain effects]
  D --> E
  E --> F[Rotate admission epoch and clear grants]
  F --> G[Enable verified local history]
```

Follow the [migration runbook](migration.md#cut-over-a-profile). Allowlist every nested field and distinguish missing values from explicit nulls. Keep unknown fields only in the restricted original backup. Report excluded paths without values and stop for review if an omission could change behavior. Never activate imported credentials, pending requests or grants.

Apply deletion checks to legacy rollback too. Track snapshot ID, lineage, generation, creation time, verified digest, schema, app version, journal watermark, restricted path and expiry. Set retention and supported schema windows before rollout. Show location and expiry, offer early removal with a rollback warning and expire managed copies on schedule. Retain minimal deletion records until all covered snapshots and rollback sources retire.

Rehearse with synthetic profiles containing a secret in an unknown field, a changed account, a pending approval and a chat deleted after backup. Try complete, truncated and missing journals and reject stale sends. Verify that opening history sends nothing, restored grants stay inactive and the deleted chat never reappears automatically. Exclude backups, journals and raw protocol frames from CI artifacts.
