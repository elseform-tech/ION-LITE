# Profile migration and recovery

[Refactoring index](index.md)

This runbook describes proposed release requirements. The source and rollback target are [Electron 0.1.0](electron-0.1.0.md#reproduce-the-baseline) with a local JSON profile. JavaScript filenames below refer to that external archive. Rehearse every branch with synthetic profiles before enabling migration.

## Assign one owner

In Tauri 2, Rust owns the SQLite writer, subprocesses, approvals and built-in MCP tools. The TypeScript UI requests operations and renders committed state. Start with Codex through ACP. Admit a second adapter after it passes the same recovery checks. User-managed external MCP servers are outside this release.

Keep the initial schema small.

| Record | Durable contents |
| --- | --- |
| Profile | Schema version, source fingerprint, import completion and first post-import write marker |
| Projects and tasks | Stable IDs, parent relationships, explicit display order, archives, roster, departments, resource references and settings |
| Turns and jobs | Ordered history, reports, evidence, dependencies, review state and recovery locations |
| Sessions | Task and role key, provider, account reference, endpoint, adapter identity, workspace, identifier type and opaque identifier |
| Operations | Turn, caller, stable operation ID, argument fingerprint, status, result reference and explicit recovery link |

Allowlist fields at every nesting level. Keep missing values distinct from explicit nulls. Preserve unknown data only in the restricted original backup. Report excluded field paths without values and stop for review if any exclusion may change behavior. Never activate imported credentials, pending approval requests or grants. Retain legitimate user messages and approval outcomes. Treat messages as sensitive even after filtering. Leave executable selection (`settings.mjs`) and regression configuration intact and revalidate before first use.

## Cut over a profile

1. Resolve the actual source from `ION_HOME` or `~/.ion-lite`. Read `projects.json` there and propose a separate `v2/ion.sqlite3` destination under that root. Stop new submissions, finish or cancel work, quit Electron and confirm its app-server children have exited. Resolve any save warning before continuing.
2. Acquire an exclusive OS lock on the canonical destination profile before opening SQLite. Hold it through shutdown. Electron's single-instance check cannot enforce this lock. Use a separate destination, disable legacy auto-launch and keep the old application closed. Both builds can still edit the same workspace.
3. Make an access-restricted backup of the legacy history and configuration. Record the source fingerprint. Reject malformed files, ambiguous IDs and broken references with a diagnostic. Never substitute an empty profile for unreadable history.
4. Import into a new database in one transaction. Reconstruct the supported document and compare values, ordering and counts against an independently prepared expectation with documented exclusions. Commit the completion marker with the rows. Recheck the source fingerprint. Abort on drift. Reopen and verify database integrity, relationships and the reconstructed document before enabling writes.
5. On restart, retry an incomplete import only from the verified unchanged backup into a clean destination. A committed marker makes SQLite authoritative. If legacy JSON later changes, preserve both copies and block automatic reconciliation. A missing or corrupt database after cutover requires recovery from backup. Never silently reimport stale JSON.

## Preserve session boundaries

Ion's orchestrator (`run.mjs`) checkpoints durable thread IDs and keeps temporary threads in memory. Codex (`codex.mjs`) owns its thread history. Import native IDs as native references. An ACP adapter must demonstrate that it can reopen the same provider thread in the correct workspace and role before Ion records a mapping. Otherwise retain the transcript, label the continuation as a new session and provide a scoped handoff. Never send an old prompt automatically. Recheck permissions on every new or resumed session.

Match the account and endpoint as well as the runtime and workspace. If identity or compatibility is uncertain, keep history local, explain the gap and offer a fresh session. Show the exact handoff text for opt-in editing. A user may start empty. New durable sessions on the supported Codex adapter must survive restart.

## Recover interrupted work

Commit admission before starting a subprocess or executing a tool. Mark the first post-import mutation in the same transaction. On a failed commit, stop accepting work, cancel affected runs and surface the error. Retry persistence separately from execution.

On cancellation, invalidate pending approvals, interrupt children and await process exit before releasing a thread. After a crash, check for surviving children before reusing a workspace. Mark interrupted turns, jobs and exchanges stopped. Preserve isolated work for inspection. Never merge it automatically.

For a repeated operation ID, verify caller and arguments. Return the recorded result or attach to ongoing work. Reject mismatches. If a crash occurred between an external effect and its result commit, mark the outcome unknown. Inspect the destination before authorizing a separate recovery attempt linked to the original job.

### Lost replies and uncertain effects

Suppose an editor writes a file and exits before its reply reaches the scheduler. A retry of the original request is a lookup. It must not cause another edit. The recovery path depends on the last durable record.

```mermaid
flowchart TD
    Retry["Request arrives again"] --> Check{"Caller authorized and fingerprint matches?"}
    Check -->|No| Deny["Reject conflicting request"]
    Check -->|Yes| Recorded{"Durable state"}
    Recorded -->|Complete| Result["Return committed result"]
    Recorded -->|Live owner| Join["Join existing operation"]
    Recorded -->|Effect uncertain| Inspect["Block replay and inspect the destination"]
    Inspect --> Decision{"Recovery authorized?"}
    Decision -->|No| Unknown["Retain unresolved outcome"]
    Decision -->|Yes| New["Create separate recovery linked to original"]
```

## Choose the restore branch

Freeze submissions, drain children and verify the final commit. Back up SQLite with a [consistent database snapshot](https://sqlite.org/backup.html). If the final commit fails, preserve the database and [journal files](https://sqlite.org/wal.html) together and investigate before switching builds.

- **Before new writes**, reopen the unchanged legacy profile only after verifying its fingerprint and closing Tauri.
- **After new writes**, export current history into a fresh legacy profile. Validate it with the target Electron build offline. Preserve native references only where continuity is verified. Never substitute ACP IDs for native IDs. If any required state cannot round-trip, keep SQLite authoritative and use a compatible recovery build.
- **If SQLite is damaged**, restore the latest verified snapshot to a separate destination. Report the uncovered interval and reconcile workspace effects before resuming. Restoring history cannot undo file edits.

Keep a verified pre-upgrade snapshot until the rollback window closes. Show its location and expiry, offer early removal with a warning and define the retention period before release. Reconcile deletions since the snapshot before restoring any chat. If deletion history is unavailable, open a recovery preview for explicit selection. Test deletion followed by restore, account changes and synthetic credentials in unknown nested fields. Keep backup contents, database journals and raw protocol frames out of CI artifacts.

## Release evidence

Extend the scenarios in `server.test.mjs`, `approval.test.mjs` and UI smoke checks (`ui-smoke.cjs`). Record build and adapter versions, fixture fingerprints, expected outcomes and observed results. Require successful rehearsals for both restore branches, unknown nested fields, duplicate startup, legacy drift, disk-full commits, crashes either side of import commit, lost tool replies, cancellation during approval, delayed child exit and unsupported session resume. Verify zero duplicate writes, no leaked grants and readable history after reopening. Hold release on any unexplained difference.
