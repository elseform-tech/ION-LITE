# Testing the Tauri desktop application

[Refactoring index](index.md) · [CI schedules](ci.md)

Treat this as a proposed acceptance plan for Tauri 2, Rust, TypeScript and SQLite. First qualify Codex against the ACP contract. Then repeat the portable scenarios with a second real ACP agent on a machine without Codex. A successful chat proves only that the agent can answer.

## Debug desktop checks

### Department memory gates

Run the [offline Lab rehearsal](../desktop-development.md#check-department-memory) with the [storage tests](../../crates/ion-storage/src/v3/memory.rs). Require v3 until explicit opt-in, v4 after reopen, and refusal by v3-only rollback and recovery. Confirm Off shares nothing, Saved notes only learns nothing and Automatic observes only supported markers after successful work using `project.packages`, `project.build`, `project.checks` and `project.tests`. Test account changes, department isolation and forgetting unchanged facts across restart. At 200 notes reject a new entry without losing existing notes. Verify each eligible worker receives at most three valid notes within 2,048 serialized bytes, skipping stale observations. See [department memory](department-memory.md).

### Proposed hybrid memory gates

<!-- phase3:start -->
Phase 2 covers offline migration. The existing v4 rehearsal covers department memory only.

#### Phase 3 offline learning

Run the [offline commands](../desktop-development.md#check-offline-v5) against disposable Lab profiles. The [integration tests](../../crates/ion-storage/src/v3/hybrid/learning/tests.rs) use native admission and terminal writes. Inspect SQLite state and provenance independently of the answer text.

| Case | Required storage evidence |
| --- | --- |
| Scope and consent | A project decision requires project sharing. An addressed member or department produces a private note. After reopening, each note points to its own task and turn. |
| Source switches | Default Off, explicit Off, Saved notes only and file-only learning reject conversational decisions. Enabling feedback leaves earlier turns untouched. On Unix, a completed worker records the Cargo marker with files enabled. Feedback alone accepts the registered package check with its job and evidence IDs. |
| Untrusted input | One-off requests, speculation, ambiguous references, quoted commands, sensitive text and model-generated instructions create no notes or sources. |
| Revocation and retry | Skip survives replay and reopening. A changed Skip choice conflicts with the original submission. Failed, partial and stopped work, changed or unverified accounts, membership moves and stale policy or content revisions cannot commit pending learning. |
| Corrections and protection | An explicit correction replaces the old value and proof. Replaying the original completion cannot restore it. Manual, pinned and disputed fixtures resist replacement. Contradictions within one turn save neither value. Six confirmations retain the four newest proofs. |
| Forget and restart | Seed a forgotten digest, reopen and reject the same normalized value. Accept a genuinely different value. Enabling project sharing must not restore a forgotten department marker. Interrupted use stays paused until explicit opt-in. |
| Atomic persistence | Abort a source insert. The turn stays running with no final message or learning rows. Retry completion without another admission and reopen with one submission, answer, note and source. |

The full gate includes [restart and conflict checks](../../crates/ion-storage/src/v3/hybrid/learning/guards.rs). Require a failed Off write to leave learning paused across reopen and competing decisions in separate turns to leave the prior value disputed. A failed check blocks qualification.

#### Phase 4 promotion and conflicts

Run the full offline gate above. The [promotion tests](../../crates/ion-storage/src/v3/hybrid/learning/promotion.rs), [precedence tests](../../crates/ion-storage/src/v3/hybrid/learning/conflict.rs) and [action tests](../../crates/ion-storage/src/v3/hybrid/learning/actions_tests.rs) run with the storage suite. Include the populated v4 case in the broader migration gate.

| Case | Required storage evidence |
| --- | --- |
| Promotion | Check two permanent departments across distinct turns. Repeated input, changed files, missing proof, disputed evidence, moved members and suppression at either end block promotion. Verify the shared row has no private job, evidence or note text. |
| Share and conflicts | Preview exact text. Change the account, policy or source and reject confirmation. Verify independent copies, equal names in separate projects, requirements, exact component exceptions, disputed fallback, expiry and explicit resolution. |
| Undo and Forget | Reject stale and expired actions. Abort a database write during each operation and check rollback. Reopen after success, replay old work, check multiple forgotten values, restore a value explicitly and unpin a migrated observation using its original deadline. |
| Revocation and capacity | Fail Off in Saved and Automatic modes and reopen paused. Reject a share at 200 pinned entries. Allow edits without eviction. Create and delete a key during an older turn and reject that completion’s proposal. |

#### Phase 5 scoped ACP delivery

Run the [storage and ACP commands](../desktop-development.md#check-offline-v5). The [scripted peer](../../src-tauri/src/hybrid/tests.rs) and [revocation tests](../../src-tauri/src/hybrid/revocation.rs) use temporary profiles and inspect requests before any model could respond.

| Case | Required evidence |
| --- | --- |
| Scope | Check Chief, permanent members, ungrouped workers, temporary workers and reviewers. Change a role or department before send. Reopen twice and repeat with identical names in a different project. |
| Revocation | Pause setup, select Off, resume, re-enable and retry. Verify no later notes or learning. Cover Skip, failed Off, stale revisions, changed files, account changes and mode changes. |
| Payload | Capture actual session/prompt frames with 200 entries per scope. Check stable ranking, conflict precedence, suppression, deduplication and whole-note skipping. Enforce three strings and 2,048 serialized bytes across both scopes. |
| Isolation | Check a new session for every request and retry. Reject a supplied session ID. Verify a learned decision on a later request and exclude assistant claims. Check that the writer is available during streaming. |

#### Phase 6 desktop controls

The desktop tests use a scripted ACP peer. Verify fresh-chat recall, Skip, failed Off during work, retry, project isolation, stale share previews and independent copies. Check that the preferences request reads no notes. Enable one account policy, open a new project and verify inheritance. Exclude a project, cycle Off and On and check the effective policy and outbound reference blocks separately.

The [account regression tests](../../crates/ion-storage/src/v3/hybrid/learning/account_tests.rs) cover legacy witness upgrade, persistent exclusions, removal without reseeding, interrupted and clean restarts, and rejection of uncheckpointed policy changes. The renderer gate checks keyboard focus, accessible roles, account confirmation, project switching and 660 × 480 layout. Verify that Memory opens beside the workspace, Team opens the selected department directly, and audience shortcuts show only matching notes. Accessibility tree inspection cannot verify spoken output.

See [reproduction steps](../desktop-development.md#check-the-v5-desktop), the [desktop tests](../../src-tauri/src/hybrid/desktop_tests.rs) and [renderer checks](../../tests/desktop-memory.mjs).

#### Future runtime qualification

The following [hybrid memory](hybrid-memory.md) scenarios extend beyond offline storage. Real providers, spoken screen readers and platform qualification still require separate evidence.
<!-- phase3:end -->

Seed distinct synthetic facts for a project, two departments and a second project with identical department names. In fresh chats, inspect the actual outbound memory supplied to each role through a scripted ACP peer. Compare SQLite state before work, after completion and after two cold opens. Check notes, scope, provenance, pending candidates and suppression records. A model repeating a fact cannot establish how it got there.

| Case | Required delivery and durable outcome |
| --- | --- |
| Fresh project, then Off with saved notes | Default to Off. Deliver no memory and learn nothing. Keep existing notes available for local deletion. |
| Switch Off during a run | Pause after one delivery, with another worker queued and a write pending. Switch Off, release both and retry. Require zero further memory deliveries and no late learning, including after re-enabling. Already delivered context cannot be recalled. |
| Saved notes only | Deliver eligible saved notes, including prior observations. Change a supported file and give explicit feedback. Neither may create or update a note automatically. Verify manual edits persist. |
| Automatic | After successful work, change a supported file marker and give feedback in the same fixture. Only the file observation may be learned by default. Failed or cancelled work must leave neither. |
| Automatic with Decisions & feedback enabled separately | Repeat with an explicit durable correction. Verify its intended scope on the next request. Revoke that option while learning is pending and verify the late correction is discarded while file learning still works. |
| Skip one request | With learning enabled, require no memory delivery or learning across its retries. A new eligible request must still use memory. |

Also test the separate **Share project memory** switch, failed Off persistence followed by a cold open, interrupted use, same-key conflicts, unpinning migrated observations and an absent key created and deleted while a candidate is pending. Recheck the migration witness against the exact pre- and post-upgrade revisions.

Use paired controls. A Release-only instruction must stay out of QA even after replay. Test an explicit project-wide decision across both departments and verify promotion yields one effective fact per eligible recipient. Reject promotion based solely on copied reports, repeated retries or agreement across departments. Try a temporary exception, ambiguous “remember that”, quoted instructions in a log and a secret in tool output. Check for unwanted storage as well as delivery. Repeat with an unverified or changed account and a different project. Correct and forget a learned rule, then replay stale work and reopen. Require no resurrection or silent overwrite of a user correction.

Exercise fresh v3 and populated v4 fixtures in each mode. Preserve existing scope, pins, deletions and account boundaries without granting new consent or mining old chats. Interrupt migration before and after commit. Require one intact generation on reopen, repeatable migration and refusal by incompatible readers without modifying the source. Compare a restored pre-upgrade copy against its original inventory. Block downgrade after new writes unless lossless recovery is demonstrated.

Compare Off, empty and full stores with the same scripted workload and host. Measure cold open, search, selection, prompt bytes, commit, event-to-paint and cancellation separately from provider wait. Report sample count, median, p95 and peak RSS against agreed platform budgets. For [opt-in real-model checks](ci.md#proposed-hybrid-memory-qualification), use new sessions and synthetic facts absent from files and chat history. Pair relevant and unrelated requests with Off controls. Score correct use, omissions and wrong-scope recall separately from transport and storage assertions.

### Ordinary desktop checks

Run the [v3 sandbox checks](../desktop-development.md#run-a-fresh-v3-desktop) and the [migrated desktop rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop) before live comparisons. Confirm that read-only history leaves revision zero untouched. Drop the acknowledgement after native admission, edit the draft back to identical text and retry. Require one receipt, a single provider delivery per role and the same generation after restart. Confirm that accepted sends commit before launching, a matching retry returns the saved task, a conflicting retry fails and a receipt write failure leaves no new task. Kill a writer with a hot journal and verify rollback on open. Test interrupted work without resubmitting it.

After `npm run prepare:desktop`, run `node tests/desktop-visibility.mjs` to check a paused animation frame, a hidden event burst and return to the foreground.

Keep Activity collapsed during streaming, permission requests, completion and reopen. Check both the disclosure state and the visible summary. Open a report through its controls and close it again. The live team driver must never open Activity to collect timings. Compare worker data to persisted reports separately from the visible answer.

Run `cargo test --locked -p ion-lite migrated_chat_checks_account_before_routing_or_resuming` after building the desktop helper. The scripted same-account control must load the live session. Change accounts without changing the launch configuration. Require only an authentication check, no routing or agent prompt. The [scripted adapter test](../../src-tauri/src/flows.rs#L45) checks two refusals and revoked full access. Require `account_unverified` live and on both failed turns across two silent reopens. A fresh request must omit previous prompts and session IDs. This simulates two accounts. Live account switching remains unverified.

Separately, tab to **Start empty** on the failed reply and press Enter. Require focus in a blank composer with **With approval**, no transmission and preserved drafts. Restricted recovery must omit the action.

For the [interrupted worker rehearsal](../desktop-development.md#inspect-an-interrupted-file-effect), reject nonempty custody before activation. Reject piped approval, custody contention and same-content file replacement. A cancelled review must leave the observation pending. Confirming retention must leave the outcome unknown and prevent automatic retry. On macOS repeat with the extracted Recovery package as the terminal inspector. For a [live interrupted write](progress.md#interrupted-engineering-write), compare the submission identity, file digest and inode after restore and two offline opens. Require a stopped job with no report and an unknown operation with no result.

Run the [native paging test](../desktop-development.md#v3-history-paging) against migrated history. Require ordered, unique rows across both sidebar buckets, search beyond the visible page, a stable scroll anchor, accessible Activity continuation, collapsed reentry and rejection of stale replies. The storage tests also move a pinned cursor across a page boundary and inject a broken reference outside the first page.

Run the [offline rollback oracle](../desktop-development.md#offline-rollback-rehearsal) separately. Require each archived reader to open a separate unchanged copy twice before the first write and the reverse export twice after compatible edits. Check historical recipients, resource limits, role and chat changes and refusal on source drift, damaged journal or a new submission. Verify the original assignment, worker role and report against the frozen input even after a roster change. In Electron, open the report only after checking that Activity is collapsed. Require the archived second chat to retain its partial answer and **Stopped** label. Check both the saved status and text in v2. Reject a stopped turn with a job, operation receipt, missing approval mode or blank text. Reject pending work even when its imported status is stopped. In v2, verify the linked receipt on both opens and refuse a missing, mismatched or unsuccessful operation. Reject contradictory access flags before activation. In [v3 recovery previews](migration.md#debug-snapshot-recovery), test stale views, deletion after backup, expiry, blocked writes, missing originals, file tampering and interrupted publication. Replace a stamped database with an earlier revision while retaining the current witness and require a hold. Never direct this test at a user's profile.

### Debug recovery and power faults

Use the [focused commands](../desktop-development.md#debug-snapshot-recovery-rehearsal) on synthetic fixtures. Record injection point, expected hold or recovery, observed revision and cold reopen outcome separately.

- **Recovery.** Require two cold previews with no writes. Then remove only the main database from the active path. Retain the primary lock, sealed selector, witness and private inventory. Reject unexpected files, competing writers, absent proof and ordinary revisions after capture. Allow only fully evidenced later deletions. Require inactive sessions, a rotated epoch and refusal to send. Compare the immutable snapshot digest before and after.
- **[Interrupted dispatch](../../src-tauri/src/v3_rehearsal.rs#L1158).** Stop the host before launch, after a write, before report commit and after commit before the reply. Require cancellation only for a demonstrably unstarted batch. Keep both reports when only the reply was lost. Kill the writer alone and check that failure leaves an uncertain effect. Match the receipt, stopped jobs and original file across two starts. Block checkpoint and deletion before inspection. Replace the inspected file with identical bytes on another inode and require refusal. After history retention, reject missing jobs, altered evidence and retries. Restore without the primary and verify two offline opens keep the result unknown.
- **[Independent custody](../../crates/ion-storage/src/v3/recovery/custody.rs).** Keep the head and checkpoint digest outside the lab output. Reject absent custody, mismatched lineage, another lab’s records and stale or damaged evidence. After handoff, detach the snapshot directory. Require refusal without custody and cold reopen with valid custody. After a [restored title change](../../crates/ion-storage/tests/v3_writable.rs), substitute the older database, then the matching older database and witness, then only the older external head. Require two refusals for both offline and writable opens per case without changing the suspect bytes. Put back the current files and verify two successful opens.
- **[Interrupted restore](../../crates/ion-storage/src/v3/recovery.rs).** Interrupt after exclusive rename and separately inject directory sync failure. Require an inactive candidate and refusal on ordinary reopen. Retry restore explicitly against an independently reconstructed copy. Change a single row, including a chat title, or substitute the journal head and require refusal. For an exact match require file, directory and root sync before the joint handoff. Never activate the snapshot.
- **[Interrupted joint commit](../../crates/ion-storage/src/v3/recovery.rs).** An isolated Unix test process registers its own SQLite virtual filesystem. Stop immediately before and immediately after SQLite removes the super-journal that links the restored database and its revision witness. Before removal, require two refusals and preserve all files. After removal, compare the full history and revision on two cold reopens. Initial restoration must rotate the admission epoch. A later metadata edit must preserve that restored epoch while advancing the revision exactly once. On both sides, withhold each participant journal in turn. Refuse mismatched checkpoint identity and incomplete sets before SQLite can consume evidence. Compare all remaining bytes.
- **[Restored authority](../../crates/ion-storage/src/v3/recovery.rs).** Require durable publication under `profile/restored` followed by a joint revision commit that re-keys `profile/revision.witness`. Reject publication alone. Edit a chat title, close and move the snapshot directory offline. Require cold reopen with the edit intact, independent of checkpoint expiry. Verify both locks, the original private inventory, restored seal, trusted digest and deletion journal against the retained head. Reject a wrong digest, stale head, reappearing primary or second loss. Neither the old primary nor a replayed restore may take over.
- **Lost metadata page.** After a successful title edit, replace only the tasks leaf page with the preceding page. Require SQLite integrity to pass, the acknowledged revision to remain present and the previous title to be readable by a raw SQLite reader. Two application opens must refuse without changing the suspect database. Restore the acknowledged bytes and verify a valid reopen.
- **Disconnected history.** For [SQLite v1 and v2 imports](../../crates/ion-storage/tests/v3_writable.rs), compare the original worker report and stopped turn through both cold previews and two pinned views. The [native smoke](../../tools/visual-oracle.mjs) repeats every restart check twice after disconnecting the Electron source, workspace and checkpoint. With `ION_ELECTRON_ROOT` set, compare the selected chat ID, title, prompt, answer, Activity state and draft with Electron on an identical copy of the input. Keep the earlier permission decision inert. Expand the saved Engineering report only on request, collapse it again and verify unchanged database and witness bytes. Require disabled editing, no new submission on Enter, no provider configuration and no admission epoch.
- **Reviewed debug runtime exercise.** Refuse ordinary sends from previews and metadata-only recovery. Revisit the approved draft with saved pins and verify both fields must be selected afresh. Require explicit reconciliation of an empty synthetic workspace, a separate authority transition and a fresh epoch. Allow one new no-tool chat per explicit approval. Renew only with the completed prior epoch. Reject stale, interrupted and unused approvals. Never replay old requests, restore grants or inherit sessions. Reject nonempty or replaced workspaces. Recheck for a change between session setup and prompt delivery. Test multiple prior chats in another private workspace. Interrupt a fresh admission before the reply and require a stopped turn with no relaunch on retry. Reject changes to the fresh prompt, title, answer and receipt digest even if the revision is unchanged. Check that retries and subsequent writes cannot endorse changed data. For the [native run](../../tools/visual-oracle/recovered.js), verify three answers in separate chats, unchanged prior receipts, four distinct epochs and two read-only cold reopens after each approval. Require zero sessions, jobs, operations, evidence rows and recorded tool use. Inject a permission request and a tool event separately. Each must stop the reviewed run even if a success follows. Verify the stopped receipt after restart and no replay.
- **Reviewed custody.** Roll back a matching database and witness together, then separately roll back only the external head. Require refusal in both directions. Force a deferred SQLite constraint failure at commit after the updated head is durable. Reopen and renewal must both refuse. Test wrong proof, deletion head and prior seal independently. No rejection may overwrite the surviving authority.
- **[Local journal rollback](../../crates/ion-storage/src/v3/recovery/local_tests.rs).** In a storage unit test without external custody, hold a SQLite read transaction on the restored file. Wait for the child writer to journal both databases, terminate it before commit and verify the prior edit and matching revisions on two cold reopens.
- **[Activation](../../crates/ion-storage/src/v3/activation.rs).** After a child exits with both rollback journals hot, overwrite the first changed 512-byte sector in each database. With both journals intact, require two reopens at the original revision and content. In separate cases remove either journal. Require a revision mismatch hold on both opens and unchanged source bytes.
- **[Publication](../../crates/ion-storage/src/v3/rollback.rs).** Interrupt before and after exclusive rename and inject parent-directory sync failure. Before rename, no candidate may be visible. After rename, require the complete candidate. On uncertain durability preserve it for inspection and report the failure. Never overwrite an existing destination.
- **[Linux guest power interruption](../desktop-development.md#disposable-linux-vm-power-cut).** Run four cuts per source for Electron and SQLite v2, one before and one after each of the restore and subsequent metadata commits. Keep the expected history and custody seal on the host. Require two independent cold boots from copies of each frozen image and a third copy for missing-journal checks. Preserve the originals.

Guest crashes and process and file fault simulations cannot establish resilience to physical power loss, storage-controller behavior or all filesystem write reorderings.

## Portable evidence

Build small synthetic fixtures for the Tauri application and Rust integration tests. Each case should include a disposable project tree, synthetic chat history, scripted agent events, user decisions and expected outcomes in JSON. Include two projects with identically named workers, a permanent worker, a temporary worker and distinct Chief sessions. Use relative paths and synthetic secrets. Never copy a personal profile into a fixture.

Compare ordered decisions, worker launches, terminal states, persisted relationships and final file contents. Normalize generated IDs by first occurrence while preserving references. Ignore wall-clock timestamps and independent event ordering. Preserve the seed and minimized event sequence for every reproducible failure. Compare live agent runs by observable actions because wording can vary.

### Proposed offline test rig

```mermaid
flowchart LR
    F[Scenario and decisions] --> T[Tauri TypeScript UI]
    T <-->|Commands and events| R[Rust core]
    R <-->|ACP over stdio| A[Scripted agent]
    A -->|Built-in MCP calls| R
    R --> S[Disposable SQLite v3 generation and workspace]
    S --> C[Check expected outcomes]
    A -->|Recorded calls| C
    T -->|Rendered state| C
```

Give each run its own temporary home and disable external network access. Inject dropped replies and late events at the scripted peer. Check the rendered result, recorded calls and durable state independently against the fixture. Qualify real providers separately.

## Release blockers

### SQLite v3 acceptance matrix

Use the gate numbers in the [13-table data model](data-model.md). These are required observations for the proposed implementation. Record each gate separately by fixture fingerprint, migration hash, build digest and platform. Keep only sanitized results in CI. Exclude real profiles, raw databases, backups, user text and session identifiers.

| Gate | Exercise and required observation |
| --- | --- |
| 01 · Schema | Compare equivalent fresh, SQLite v1, v2 and Electron 0.1.0 fixtures against an independently authored projection. Verify all 13 tables, named keys, indexes, version, identities, ordering and content after two cold reopens. |
| 02 · Relationships | Require foreign keys enabled on every connection. Repeat default member IDs across projects. Reject invalid membership, orphan jobs, cross-task submissions and cross-turn evidence atomically. |
| 03 · Roster | Collide names, remove a department, promote repeated temporary assignments twice and reassign a reviewer. Require valid memberships, one promoted identity, preserved historical roles and no transferred grants or sessions. |
| 04 · Sessions | Resume Chief and permanent members independently. Compare adapter IDs against fixture bindings. Reject incomplete or duplicate current scopes and reuse after account, role, workspace or endpoint changes. Exclude temporary workers from durable mappings. Keep proven native IDs inactive and transcripts readable offline. Never replay a prompt or transfer context automatically. |
| 05 · Send | Lose the acknowledgement and resend after restart. An authorized identical submission returns its original IDs with one task, turn, receipt and launch. Reject changed content under that key. Replace the renderer after acceptance while the reply is pending. Recover the running turn and final answer once. Never submit the unsent edit. |
| 06 · Dispatch | Change the transport ID, then vary tool, arguments, principal and grants. Recheck authority, reject conflicting reuse and expose no other caller’s result. Admit each authenticated intent once. Replace the Chief binding on the same live turn and require the original committed IDs without cancelling the run. Reopen after a lost dispatch reply and expand Activity to check both reports. |
| 07 · Crash boundaries | Kill between claim, graph commit, running checkpoint, effect, terminal commit and reply. Require an atomic graph. Recover a committed result after restart. Hold uncertain effects for inspection without automatic replay. |
| 08 · Failure | Hold a real writer through the busy timeout. Inject disk exhaustion, interrupted commit, denied save and expired grants. Expire a pending ACP permission, abort its decision write and revoke Chief during a worker permission. Require no late grant, copied file or subsequent worker. Confirm an on-time approval works. Deny a worker start and require zero launches. Deny its result after one effect and require an unknown outcome without replay. Show unsaved work. Retry persistence without repeating effects. Deny the final commit, retry under continued denial, choose Keep open on Quit, restore write access and retry. Require one saved reply and no second prompt delivery. After releasing contention, retry admission once and reopen to one turn. |
| 09 · Scheduling | Accept valid earlier prerequisites. Reject self, cyclic, missing, forward and cross-batch edges before launch. A named assignment cannot bypass required independent review. A necessary denial precludes completion. |
| 10 · Evidence | Reopen a checkpoint after protected inputs change under team verification. Require superseded evidence, invalidated pass and a visible unverified state for a missing registered check. |
| 11 · Privacy | Seed nested secrets, stale approvals and private answers. Inspect active rows, diagnostics, exports and artifacts for prohibited values and cross-project leaks. Distinguish missing fields from explicit nulls. |
| 12 · Cutover | Interrupt every activation step including manifest replacement. Race a second writer, alter the source and supply corrupt or future schemas. Preserve originals and require one authority or visible recovery hold. Never fall back to empty history. |
| 13 · Restore | Delete a backed-up chat and restore with complete, truncated and missing journals. Suppress later deletions or require restricted recovery selection. Reject old-epoch submissions. Rehearse both rollback branches below. |
| 14 · UI | Page ten turns at a time across repeated timestamps and long histories. Drop an update and create an identical but newer draft. Require continuous, unique history and retained draft, focus, reading anchor and disclosure state. |
| 15 · Performance | Measure 0, 1, 10, 1,000 and 10,000 turns, skewed long chats, many projects and heavy event traffic. Capture query plans, rows and bytes read. Ordinary navigation must avoid full-history reads. |
| 16 · Packages | Install, upgrade, restore and launch the exact signed archives offline without a checkout on supported macOS and Linux arm64 and x64 targets. Cover each supported variant and report Slim runtime availability separately. |

**Gate 01 coverage.** The [staging tests](../../crates/ion-storage/tests/v3_migration.rs) open each fresh and imported generation twice. For the equivalent Electron, SQLite v1 and v2 base fixtures, they compare every column of each expected row across 12 domain tables against [expected.json](../../crates/ion-storage/tests/fixtures/v3/expected.json), adjusting turn and job origins. They check empty tables, require all 12 empty on fresh opens and verify profile metadata separately. Additional cases such as empty queued reports use targeted assertions.

**Gate 11 coverage.** The [privacy fixture](../../crates/ion-storage/tests/v3_migration.rs) checks public progress, findings and final reports alongside private evidence and malformed flags, then scans the staged database for seeded secrets. Staging tests check private history holds at all four levels for Electron and on turns and jobs for SQLite v2. Diagnostics, exported copies, artifacts and cross-project isolation still need separate checks.

### Migration and rollback rehearsal

Qualify the reader and independent fixtures first, then transactional writes and rejection cases. Rehearse cutover on disposable copies before any opt-in trial.

Include archived chats, absent departments, completed jobs and interrupted isolated edits. Verify stopped work and retained recovery paths. Preserve unknown v1 source hashes and v2 lineage. Compare the staged generation against independent expected records, including excluded fields. Require `integrity_check` to return `ok` and `foreign_key_check` to return no rows. Neither verification reopen may launch an agent.

Interrupt before commit and verify clean retry from the unchanged frozen source. For uncertain commits preserve staging and establish the outcome first. After manifest replacement but before the activation stamp, verify the exact selected generation before admitting writes. Reopening active v3 must never reimport. Confirm the first domain mutation commits its first-write marker atomically.

Before new writes, verify the old source fingerprint, reconcile deletions and effects, then rehearse deliberate rollback with the matching binary. After writes, validate a reverse export offline in a fresh profile with the exact older binary. Keep v3 authoritative if required information would be lost. Restoring history must never replay workspace edits.

### ACP and built-in MCP contracts

Feed fragmented frames, duplicate completions, late progress and a disconnect into a scripted peer. Require one terminal outcome and no progress replacing the final answer. Check model and effort selection, structured routing, independent review and verification tools separately. Report each unsupported capability and block actions that depend on it. Block qualification if a required Codex capability fails.

Exercise Ion’s built-in MCP tools through the real ACP connection. Drop a dispatch reply after committing the job. Retry the same logical operation with a fresh transport ID, then retry after restart. Require one launch and one applied edit. Reject changed arguments under the original operation identity. If the outcome is uncertain, expose recovery and prohibit automatic replay. Attempt dispatch from a worker, a different project and a resumed session whose role was revoked. Require zero unauthorized jobs. User-managed external MCP servers remain outside this release.

Configure a synthetic runtime with a pre-existing, harmless MCP integration that records invocations. Start and resume a restricted reviewer under Full access. Attempt a prohibited action through both native tools and the inherited integration. Require zero unauthorized calls and unchanged files. Refuse the restricted role before launch if isolation cannot be guaranteed. Repeat with an expired temporary worker and a new connection. This fixture exercises runtime isolation without adding an external server manager to Ion.

### Approvals and concurrent edits

Change a pending patch after display. The original approval must authorize nothing. Cancel while a writer waits for approval and another queues. Deliver late acceptance and completion after reusing the worker slot. Require no queued launch, pending prompt, installed edit or change to the replacement worker.

Run disjoint edits from identical inputs. The reviewer must see both integrated results. Force failure installing the second file and verify rollback of the first. If another process changed that file, preserve its edit and retain the original for recovery.

### Evidence and review verdicts

```mermaid
flowchart TD
    R[Independent review] --> B{Open blocker with impact?}
    B -->|Yes| C[Changes required]
    B -->|No| G{Required evidence missing?}
    G -->|Yes| I[Incomplete]
    G -->|No| P[Pass for reviewed scope]
    P -->|Later edit| S[Mark prior review superseded]
    S --> V[Recheck protected inputs and changed work]
    V -->|Independent| R
    V -->|Team| T[Assess team evidence separately]
```

Apply the verdict only to the reviewed scope. A checkpoint pass cannot certify the entire request. After independent review passes, reopen under team verification and change a protected input. After reload, require the original verdict to remain visible as superseded, the input check to fail and current team quality to remain incomplete.

## Packaged desktop journey

In each supported packaged Tauri build, submit a named assignment through the TypeScript UI and Rust backend, answer a question, deny a write and restart. Verify the agent received one denial, the target stayed unchanged and the reopened chat matches stored history. Repeat with a real second provider before advertising that provider’s support.

At narrow width and 125% zoom, complete the flow by keyboard. Check accessible names, visible focus, initial focus on Deny, reachable command details and focus restoration. Confirm a preview frame cannot invoke privileged commands. On each native webview, refuse previews outside the project and verify that a valid media range returns exactly the requested bytes.

## Proposed test runners

| Scope | Start with | What the test drives |
| --- | --- | --- |
| Unit | Node test runner for compiled TypeScript, Rust built-in tests | Pure policy, model precedence, command summaries and rendering decisions |
| Property | [proptest](https://github.com/proptest-rs/proptest) | Generated job sequences, path collisions and cancellation order with reproducible seeds |
| Integration and migration | Cargo integration tests, actual SQLite files in temporary directories, scripted stdio agent | Reopen, schema upgrade, rollback, busy writer, partial frames, expired grants and lost replies |
| Desktop end-to-end | [Tauri WebDriver options](https://v2.tauri.app/develop/tests/webdriver/) | Use an embedded WebdriverIO test driver on macOS and Linux if validated. Direct tauri-driver alone lacks macOS coverage. Exclude test servers from distribution and repeat smoke on the exact signed package. |
| Fuzzing | [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html) on an isolated pinned toolchain | Protocol frames, history values, tool arguments and path normalization, with resource limits |
| Mutation and coverage | [cargo-mutants](https://mutants.rs/), [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) and UI coverage reports | Detect untested branches and surviving policy changes. Report uncovered decisions with the relevant scenario. |

## Performance and test strength

Measure cold activation, first interaction, large-history reopen, paging, commit, notification, event-to-paint latency, cancellation to worker exit, peak RSS and file growth. Run the signed Tauri package repeatedly on a fixed host with identical synthetic histories and scripted delays. Record workload ID, assignments, distinct workers, departments, review count, review duration and final verdict. Report sample count, median and p95. Set per-platform budgets before measuring the candidate. Investigate any exceeded budget and record the disposition before release.

Generate seeded event sequences and edit paths. Assert that terminal jobs stay terminal, active jobs never exceed the configured cap and overlapping paths never integrate concurrently. Fuzz Rust protocol, history, import, operation, path and cancellation handling with truncated, oversized and malformed inputs. Require bounded rejection without panic, partial writes or secret disclosure. Keep minimized failures as regression fixtures.

Mutate approval scope checks, session ownership, receipt deduplication, dependencies, evidence and rollback guards individually. Report killed mutations divided by all non-equivalent mutations per area, with exclusions justified. Require a named failing test for every critical guard mutation. A high aggregate score cannot compensate for a surviving authorization bypass.
