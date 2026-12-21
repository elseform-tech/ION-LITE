# Profile migration and recovery

[Refactoring index](index.md) · [SQLite v3 data model](data-model.md) · [Electron 0.1.0 reference](electron-0.1.0.md#reproduce-the-baseline)

This runbook defines release requirements for the accepted 13-table design. The default desktop writes SQLite v2. The [fresh sandbox](../desktop-development.md#run-a-fresh-v3-desktop) and the [migrated desktop rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop) require explicit debug flags. Keep the prior source authoritative until verification and activation succeed. Rehearse on synthetic profiles before rollout.

For the currently runnable subset, see [disposable staging checks](../desktop-development.md#check-v3-staging). A ready pending marker alone permits inspection only. The debug host and [V3 Lab package](../desktop-development.md#v3-lab-package) can activate a separate disposable generation. The separate [offline recovery package](../desktop-development.md#offline-recovery-package) can initialize the external deletion journal before the first write, capture a checkpoint, restore it after primary loss and edit chat metadata under independent custody. Its viewer opens the restored generation read-only. Production activation and automatic rollback remain disabled.

## Hybrid memory upgrade

The [v5 cutover contract](sqlite-v5.md#version-transition) is implemented for disposable, offline migration tests. Keep the standard desktop, v3 and v4 paths intact. Require explicit format consent, an idle writer, a verified closed backup, a witnessed revision pair and an atomic conversion. Preserve department-only settings. Opening Settings or switching Off must never upgrade a profile. No v3 exporter or recovery reader may open v5 for writing. See the [failure matrix](testing.md#proposed-hybrid-memory-gates).

## Debug cutover boundary

**Before enabling [department memory](department-memory.md)**, set aside a separate disposable V3 Lab profile. The first project opt-in through **Memory** applies [migration 004](../../crates/ion-storage/migrations/004.sql) to the entire database. Other projects stay off. Turning memory off keeps v4. The v3-only rollback and recovery tools refuse v4, so keep the profiles used for those rehearsals on v3.

1. Set up a private experiment as described in the [desktop guide](../desktop-development.md#rehearse-a-migrated-v3-desktop). The host checks a closed input file and validates every project directory before staging. A new project or turn must pass the same workspace boundary. Stop other writers for the entire rehearsal.
2. Stage and verify the source backup, schema, ordered history and database fingerprint. An interrupted verification can resume from a complete, committed generation. Preserve incomplete layouts for inspection.
3. The [debug activator](../../crates/ion-storage/src/v3/activation.rs) takes the root and generation locks, checks the pending record and publishes a synced manifest by rename. It records the manifest digest in the root lock file, stamps the database, then syncs a completion marker before returning a writer. If the process stops between publication and stamping, the exact unstamped generation must still pass inspection. Once marked complete, restoring the unstamped file is rejected. A stop before the rename can leave an unpublished revision witness. In that case the opener refuses both retries in the [activation rehearsal](progress.md#phase-4--activation-and-navigation). Preserve the files for inspection.
4. Reopen with the same input path and frozen contents. The host checks provenance, schema, integrity, foreign keys and selector identity. Missing or divergent inputs stop the rehearsal. These checks do not authenticate arbitrary live row edits or prevent coordinated replacement of all files.
5. Opening a chat leaves revision zero unchanged. The first domain transaction sets the first-write revision. A separate copy of the old source is usable in the pre-write fixture after checking there were no effects or deletions. After new writes the desktop refuses v2 fallback on the migrated home. Keep v3 authoritative pending a verified reverse export.

### Detecting a stale generation

New disposable imports attach a private SQLite file named `revision.witness` beside the active manifest. A temporary trigger advances its revision with the main transaction. The 13 application tables stay unchanged. A missing, damaged or mismatched witness blocks opening. Replacing only the main file with an earlier stamped copy is detectable. Replacing the complete directory and matching witness together is outside this guarantee. Older debug manifests without the witness retain the older checks. A fully sealed reopen streams the hashes of the source, backup and backup metadata and checks active workspace paths. Hashing and SQLite integrity checks still read data proportional to file size.

## Assign one owner

Rust owns the writer, subprocesses, approvals and built-in MCP tools. The UI requests projections. Keep one writable generation under `ION_HOME` or `~/.ion-lite`. Never dual-write. The [data model](data-model.md) defines keys, constraints and transformation rules.

| Entry | Required action |
| --- | --- |
| Genuinely empty root | Create all 13 tables and fresh metadata together. Use the same verification and activation protocol. |
| Electron 0.1.0 | Explicitly select a trusted, closed `projects.json` copy. Preserve configuration separately and revalidate it before use. |
| SQLite v1 | Verify table and index layout. Apply v2 semantics only in staging. Leave the absent Electron digest unknown and fingerprint the frozen SQLite source separately. |
| SQLite v2 | Reconstruct ordered rows. Preserve `source_sha256`, prior mutation status and restricted backup provenance. Read import history from verified metadata. A lock marker alone is insufficient. |
| Existing v3 | Match the manifest, database identity and schema. Resume interrupted activation of that exact generation or open normally. Never reimport. |
| Restored snapshot | Verify lineage and coverage. Stage a fresh generation and rotate the admission epoch before reopening. |
| Divergent sources, unknown version, damage or unexplained missing manifest | Block writes. Show a read-only inventory for explicit source selection or recovery. Never infer freshness from timestamps. |

## Cut over a profile

1. **Drain.** Show source, destination, disk estimate and backup location. Resolve save errors, stop submissions, revoke leases, drain children and close old apps. Disable legacy auto-launch. Electron ignores the locks. Hold the canonical root lock, existing v2 profile lock where applicable and generation lock in that order throughout use. Preserve the v2 lock marker.
2. **Freeze.** Use the [SQLite backup interface](https://sqlite.org/backup.html) or copy closed Electron history and configuration. Restrict access to the owner. Verify readability and record stable content digest, counts, schema and binary digest. Retain recovery sidecars.
3. **Stage.** Write a separate pending-migration record identifying the source and unreferenced `v3/<generation>/ion.sqlite3`. Prepare an independent expected projection. Preserve valid IDs, project-local rosters and historical role snapshots. Assign deterministic namespaced IDs only for legitimate omissions. Map order to one-based sequences. Validate membership, names, routing and pins. Block execution for unverified workspaces.
4. **Transform.** Recursively allowlist fields. Distinguish missing from permitted nulls. Report excluded paths without values. Unknown originals stay only in the restricted backup. Preserve ordered events, decisions and scoped evidence. Leave unsupported claims unverified. Link dependencies only to unique earlier jobs in the same dispatch. Hold ambiguous identities, cycles or exclusions affecting meaning.
5. **Commit.** Enable foreign keys. Insert parents first, operations and jobs in causal order, then dependencies, events and evidence. Compare counts and references and recheck source stability. Commit all rows, `user_version=3`, provenance and null activation and first-write markers together. Preserve an uncertain commit for inspection.
6. **Verify.** Reopen twice without invoking providers. Require `integrity_check` to return `ok` and `foreign_key_check` to return no rows. Compare schema, indexes, ordered projections, exclusions, session eligibility, expired grants, pagination and digests against independent expectations. Recheck the frozen source.
7. **Activate.** Mark pending readiness. Atomically replace the restricted root manifest containing profile and generation IDs, relative path, format, migration ID and source digest. Flush its directory, stamp `activated_at` on the matching target, then admit work. Show counts, exclusions and recovery location. Set `first_write_revision` with the first domain mutation. On subsequent opens detect legacy drift and preserve divergent copies without merging.

In the [base migration fixture](../../crates/ion-storage/tests/fixtures/v3/expected.json), the archived chat has no unread marker. Treat both turns as read. Leave missing turn limits unspecified and review requirements undetermined. A queued job with empty text becomes stopped with a null report. A public final message can supply a missing report. Never substitute private content.

Hold a project, task, turn or job marked private for review before staging. Report the field path without its value. For nested evidence, suppress private summaries and treat malformed privacy flags as private. A public child cannot override a private parent. Retain only unverified labels for withheld checks.

## Preserve session boundaries

Keep proven native thread IDs inactive. A v2 hash cannot establish account, endpoint, adapter, role or workspace continuity. Retain an unverified reference only with known task and provenance. Otherwise preserve local history and disclose the omission. Offer an empty session or editable, opt-in handoff. Never replay prompts or restore credentials, pending requests or grants.

## Recover interrupted work

Before activation, retry only a demonstrably uncommitted conversion from an unchanged verified source. Resume verification of committed staging. If the manifest switched before activation was stamped, reverify that exact generation. After the stamp, finish only pending bookkeeping.

Block admission on failed saves. Reconcile surviving children before reusing a workspace. Stop interrupted jobs, expire live actions and preserve isolated edits for inspection. Never merge them automatically.

### Lost replies and uncertain effects

Decode only documented operation keys. Validate caller and ownership, retain versioned fingerprints and hold unresolved identities. A null result is unknown. A success flag becomes a `legacy_receipt` without a reconstructed reply. Do not invent historical submission IDs. For matching authorized retries return a durable reply or join live work. Reject conflicts. Inspect uncertain effects before authorizing a separate linked recovery.

Suppose an editor writes a file and exits before its reply reaches the scheduler. A retry of the original request is a lookup. It must not cause another edit. The recovery path depends on the last durable record.

```mermaid
flowchart TD
    Retry["Request arrives again"] --> Check{"Caller authorized and fingerprint matches?"}
    Check -->|No| Deny["Reject conflicting request"]
    Check -->|Yes| Recorded{"Durable state"}
    Recorded -->|Complete| Result["Return committed result"]
    Recorded -->|Live owner| Join["Join existing operation"]
    Recorded -->|Effect uncertain| Inspect["Block replay and inspect the destination"]
    Inspect --> Decision{"Inspection recorded and recovery authorized?"}
    Decision -->|No| Unknown["Retain unresolved outcome"]
    Decision -->|Yes| New["Commit one new successor in the same task"]
```

## Choose the restore branch

Drain and snapshot v3. Keep the restricted deletion journal outside restorable generations. Flush intent before deletion, rotate the admission epoch with deletion and flush completion before acknowledgment. Exclude subsequent deletions before normal reads. Quarantine uncertain intents. Incomplete coverage requires restricted preview and explicit selection.

- **Before new writes**, verify unchanged source, known effects and reconciled deletions before selecting the matching old binary and profile. A null marker alone is insufficient.
- **After writes**, validate reverse export into a fresh profile offline using the exact older binary. If required information would be lost, retain v3 and a compatible recovery build. Never substitute ACP IDs for native references.
- **Missing or damaged database**, preserve database and journals together. Restore a verified snapshot separately, disclose the uncovered interval and reconcile workspace effects. History restoration cannot undo edits.

### Interrupted writes

A new imported debug profile can recover a hot `ion.sqlite3-journal` and `revision.witness-journal` together. The rehearsal kills a child process with both journals present and verifies revision zero and the removal of both journals on reopen. A witness journal without an activated witness is refused. An unexpected super-journal also blocks startup to preserve the entire set for diagnosis. Do not remove individual recovery files. The [power fault cases](testing.md#debug-recovery-and-power-faults) inject sector damage after an abrupt exit. Both the isolated process test and the [Linux guest test](../desktop-development.md#disposable-linux-vm-power-cut) use Electron and SQLite v2 sources to interrupt the restore handoff and a subsequent chat edit immediately before and after SQLite removes the super-journal. Preserve the precommit set for inspection. After each commit verify the full history and revision on two opens. Handoff rotates the admission epoch. The later edit preserves it. Physical power loss during a multi-file commit remains a separate release gate.

### Post-write rehearsal scope

The [offline rehearsal](../desktop-development.md#offline-rollback-rehearsal) targets a narrow Electron subset after compatible roster changes or edits to an existing chat’s title, pin or archive state. Archiving clears the pin. The archived reader fixture checks a renamed pinned chat, a changed role and a second chat moved to the archive. It requires the caller to hold both locks, supply the original path and retain a trusted journal head from before writes. It checks an empty journal under lock, applies only the supported metadata edits to the frozen history, reconstructs the candidate in a separate database and compares the rows. It rechecks the original path and bytes before publishing to a new private sibling directory. The old reader receives empty runtime bindings. The active selector never changes.

Both exporters preserve historical member and department mentions as ID and name pairs. They retain the recorded resource mode, agent limit and parallelism when present. Reject unknown nested fields, duplicate recipients and invalid limits. Compare the reconstructed history against the active generation before publishing. A past recipient may have left the team.

An explicitly stopped turn from the frozen source can retain its partial answer after [compatible metadata edits](../../crates/ion-storage/src/v3/rollback.rs#L199). It must have approval access, nonblank answer text, an empty job list and no operation for that turn. A pending turn normalized to stopped during import is ineligible. A stopped label alone gives no assurance about workspace effects. Never resume the turn as part of rollback.

Both exporters preserve completed read-only worker reports from the frozen source when the job has an explicit actor ID, name, role, kind, assignment and nonblank final text. The actor snapshot keeps the role recorded at dispatch even when the member has since been edited. The [importer](../../crates/ion-storage/src/v3/history.rs#L142) recognizes Electron’s `reviewOnly` and v2’s `readOnly`. Conflicting values block activation. Neither flag constitutes a review verdict.

The [export checks](../../crates/ion-storage/src/v3/rollback.rs#L235) require Electron’s original `reviewOnly` flag. For v2, each exported job must link to the Chief’s successful legacy receipt in that turn. Empty criteria and dependency lists are allowed. Nonempty lists, temporary workers, independent reviews, writable or unfinished jobs and unrecognized fields block this downgrade. The archived readers receive the original field names. Every job must compare equal after reimport.

If receipts, jobs, session data, deletions or other unsupported content cannot round trip, keep v3 authoritative. Missing journal history, a changed source or an existing destination also block export. The rehearsal has no installed-profile restore command. The [v2 export](../../crates/ion-storage/src/v3/sqlite_reverse.rs) also supports simple roster and chat edits to a migrated v2 profile. It builds a fresh six-table database from validated fields, retains only compatible legacy receipts, then verifies a new import against all 12 v3 domain tables. A legacy receipt must have a recognized principal, key and fingerprint and exactly one boolean success result. Unknown fields, private data, native bindings, unresolved work and new v3 submissions block export. The v1 source format has no reverse exporter.

The [v2 downgrade rehearsal](../../src-tauri/src/v3_rehearsal.rs#L404) rejects a new native receipt without publishing a candidate. It restores the v3 snapshot, checks two offline opens with sending disabled, then reconnects the controlled inputs and edits a title only in the restored generation. Two more cold reads must preserve that title, the stopped turn, its receipt and the archived chat. The v2 source and held primary must remain byte-identical.

Both exporters stage complete candidates privately. The archived v2 reader ignores the v3 migration marker. Use an exclusive directory rename on macOS and Linux so an incomplete candidate cannot be selected and even an empty destination is protected. If the parent directory sync fails after publication, keep the files together and hold for verification. Signed recovery builds, independent custody of deletion heads and external effects remain open.

### Debug snapshot recovery

This [synthetic rehearsal](../desktop-development.md#debug-snapshot-recovery-rehearsal) evaluates recovery within v3. It does not publish an Electron export or authorize production restore.

When every job is still queued and the native Chief dispatch has no sign of launch, recovery records cancellation with the original references. A committed result survives a lost reply. An interrupted worker or failed writable job with uncertain effects blocks deletion and checkpointing. In a prepared disposable Unix workspace, the [host inspection path](../../crates/ion-storage/src/v3/recovery/inspection.rs) can record one explicitly selected regular file after workers stop. A separate absence check requires a missing name in the same private directory. It rejects dangling links, permission errors, directory changes and reappearance. Absence cannot prove that a file never existed. The host checks ownership, identity and a bounded content digest, then records an unverified observation linked to the operation, job set and turn. The local decision to retain history allows the checkpoint to preserve an unknown outcome with a null result. It cannot establish authorship, grant permission, replay work or enable a fresh send. The [terminal inspection command](../desktop-development.md#inspect-an-interrupted-file-effect) requires a terminal and a separately prepared custody directory. The desktop only explains the steps. The separate offline Recovery package and Unix debug build support inspection. Full, Slim and V3 Lab refuse it.

1. Drain the migrated rehearsal generation. Verify the active selector, revision witness and external deletion journal against an independently retained trusted head. Capture a consistent SQLite snapshot and verify its integrity, foreign keys and lineage. Publish the snapshot and checkpoint record together. Keep the deletion head and checkpoint digest under [independent custody](../../crates/ion-storage/src/v3/recovery/custody.rs) outside the output tree. The record binds the snapshot bytes, lineage, generation, revision, expiry and deletion watermark. The operator supplies the custody path on every probe. Reject missing, substituted or inconsistent records. This local separation cannot protect against coordinated replacement by the same user.
2. Close the snapshot. On a cold read, validate the proof and journal coverage before exposing history. Reject a changed snapshot, mismatched lineage, missing or truncated journal, incomplete intent or conflicting watermark. Never derive the trusted head from the candidate itself.
3. Recover into a private in-memory copy. [Reconcile deletions](../../crates/ion-storage/src/v3/deletion.rs) after the snapshot watermark and reject any already-deleted chat present at that watermark. Rotate the admission epoch so stale sends cannot be accepted. Mark current sessions inactive and retain revocations.
4. Compare surviving history in two cold, read-only previews. Each read locks the journal and verifies the head again. Any intervening deletion or proof expiry invalidates the open preview. Discard each in-memory copy. Never restore grants, resume a session or replay prompts.
5. For the separate debug restore branch, simulate loss of **only the primary `ion.sqlite3`**. Retain the primary profile lock and verify the sealed selector, original revision witness and private root inventory. Require the exact checkpoint revision plus the revision increments for proven later deletions. Any unaccounted ordinary edit, missing proof, unexpected file or competing authority blocks activation. Never infer loss from an empty directory.
6. Publish a reconstructed, inactive candidate by exclusive rename under `profile/restored`. Publish an owner-only `restore.id` alongside the database. It binds the expected checkpoint digest, journal lineage, sequence and head digest for an early mismatch check. This identifier cannot authorize recovery by itself. Keep the snapshot immutable. An interruption after rename or failed parent sync can leave a visible directory without authority. Ordinary reopen must refuse it.
7. For an explicit restore retry, reacquire both locks and revalidate custody, the unexpired proof, deletion coverage and surviving witness. Reconstruct the expected inactive copy from trusted inputs. Require no outstanding journals and compare every row, including chat metadata. Reject any difference. Sync the database file, restored directory and profile root before handoff.
8. In one transaction activate the candidate, assign a fresh generation ID and admission epoch, advance its revision and re-key the existing root `profile/revision.witness` to the restored seal. Before SQLite commits, store the digest of the restored seal in the independent custody head. A commit failure can leave that head ahead of SQLite. Preserve the files and require inspection. Never activate the snapshot itself. If the super-journal survives, retain the whole set for investigation. After SQLite removes it, reopening can verify an already committed handoff despite a lost acknowledgment.
9. For [cold reopen](../../crates/ion-storage/src/v3/recovery.rs), reacquire the root and original generation locks. Verify the private inventory, sealed selector, external checkpoint identity and deletion head before opening either participant for recovery. A single surviving rollback journal is ambiguous and requires a hold. Verify the restored seal against both the root witness and the independent custody head. An older internally consistent database and witness must still match that head. The snapshot and its expiry are no longer inputs. A returned primary cannot reclaim authority. A second loss blocks both reopen and repeat restore.
10. Verify the seal over **every column of all 13 tables**, including chat titles, pins, archive state and profile revision. A matching revision alone cannot detect an older task page. Before a metadata edit, verify the existing seal inside an immediate transaction. Compare the prior seal with independent custody under lock. Sync the replacement head and its directory before committing the new local seal, revision and edit together. A restored directory produced by an older debug exercise with a different seal will be refused. Preserve it and rebuild a fresh lab from the original fixtures.
11. For offline browsing, use the [pinned view](../../crates/ion-storage/src/v3/recovery.rs) of this committed generation. Retain the root, original generation and deletion journal locks. Enable SQLite query-only mode, begin a read transaction, verify the witness again and read every page in that snapshot until the window closes. The old source, project folders and checkpoint can all be disconnected. This mode skips startup repair, provides no admission epoch or provider configuration and blocks opening files, links and workspace media. Close the reader before another writer or deletion can proceed.

**Reviewed debug runtime boundary.** Only a separate, explicitly reconciled empty workspace in the private lab qualifies. It may contain multiple saved native chats. Require completed prior receipts, approval access and no recipients, jobs, sessions, operations, evidence or recorded tool activity. Reject unresolved work. Rotate the admission epoch and allow at most one new receipt under it, in a fresh chat. The witness binds the workspace identity and all history. Every write verifies the old seal and updates the witness in the same transaction. Full verification scans historical bytes and remains unsuitable for unmeasured production workloads.

The [host](../../src-tauri/src/state.rs) shows the approved draft only while available. The [runner](../../src-tauri/src/turns.rs) requires an explicit model and effort, skips classification and sends only that prompt through a new read-only ACP session. It supplies no Ion MCP binding or prior session. Recheck the sealed running turn and workspace immediately before submission. A reported tool call cancels the run. This does not independently establish a provider sandbox. After a cold restart, settle interrupted receipts as stopped before pinning the verified read-only snapshot. An exact retry returns the prior receipt without launching work. Neither a stopped receipt nor an empty directory proves the absence of external effects.

A separate [renewal](../../crates/ion-storage/src/v3/recovery.rs#L548) requires a fresh approved prompt and the exact preceding reviewed epoch. The previous chat must have completed successfully. Reject stale, interrupted, failed and unused approvals. Rotate the epoch atomically before accepting another new chat. Require a new read-only ACP session. Keep all earlier receipts for history. A retry in the current epoch may return its task ID. A request from a superseded epoch must fail.

Reviewed activation must replace the exact prior metadata seal in independent custody. The same head then tracks the latest reviewed seal. Before each durable write, verify both the local witness and external head. Under the custody lock, compare the prior digest again, sync the replacement and its directory, then commit the SQLite pair. A failed commit can leave custody ahead. Hold that generation for inspection even if both SQLite files agree. Never reset custody from a local copy. This check detects a rollback of the pair while custody survives. It cannot detect coordinated replacement of all three files. Ordinary text deltas remain in memory.

This scoped exercise cannot restore an installed profile or authorize a production cutover. Physical power loss, independent long-term custody of deletion heads and reconciliation of external effects remain open.

## Release evidence

Record signed artifact digests, fixture fingerprints, expected and observed projections, exclusions and restore outcomes on macOS and Linux, arm64 and x64. Exercise every entry, both rollback branches, lock contention, source drift, disk exhaustion, interrupted commit and manifest replacement, lost replies, account changes, deletion and damaged snapshots. Hold rollout on unexplained differences, repeated effects or leaked authority. Define supported schema and retention windows before rollout. Show backup location and expiry and warn before early removal. Keep backups, raw frames and journals out of CI artifacts.
