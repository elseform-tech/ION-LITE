# Desktop rebuild tracker

[Delivery plan](index.md#delivery-order) · [Local commands](../desktop-development.md) · [Acceptance scenarios](testing.md) · [CI and release policy](ci.md)

**Electron remains the reference. No release gate is signed off here.** Update this page with each change. **Planned** means the required check is missing. **Wired** means code or a runner exists for the stated scope. **Tested** refers only to the scoped local results [recorded below](#run-evidence). Require revision-specific artifacts before sign-off. Mark failures and missing evidence open. Reopen affected rows after changes and rerun their checks before advancing.

## Phase exits

| Phase | Current scope | Evidence still required to exit |
| --- | --- | --- |
| 0 · Baseline | Wired · [Electron inventory](electron-0.1.0.md), [screens](screens.md), [scripted agent](../../tests/fixtures/agent.mjs) | Reproduce an account-free denial and saved outcome from a synthetic profile. Archive event traces, asset inventory, packaged performance samples and known failures. |
| 1 · Feasibility | Wired · [ACP](../../crates/ion-acp/src/lib.rs), [MCP](../../crates/ion-mcp/src/lib.rs), [runtime staging](../../tools/prepare-desktop.mjs) | Publish the [capability matrix](runtime.md) with exact versions on both OS families. Demonstrate authenticated caller identity, isolated review, restricted checks and a native alternative to Chromium verification. Block unsupported roles. |
| 2 · One turn | Wired · [host flows](../../src-tauri/src/flows.rs), [storage](../../crates/ion-storage/src/lib.rs), [dispatch](../../src-tauri/src/dispatch.rs) | Repeat send, Activity, denial, stop and cold reopen in a package. Prove zero launches after failed save and one worker after duplicate replies. Repeat live Chief-to-worker dispatch in the packaged app. |
| 3 · Teams | Wired in part · [roster](../../crates/ion-core/src/roster.rs), [mentions](../../crates/ion-core/src/mentions.rs), [scheduler](../../crates/ion-core/src/scheduler.rs) | Replay [team rules](teams.md) and [orchestration](orchestration.md) including limits, queues, temporary promotion, routing, questions, peer help, dependencies and independent review. Demonstrate partial failures, cancellation and safe parallel rollback. |
| 4 · Upgrade | Wired in part · [debug activation](../../crates/ion-storage/src/v3/activation.rs), [import](../../src-tauri/src/main.rs), [settings](../../public/controls.js), [media](../../src-tauri/src/media.rs) | Complete the [remaining migration checks](migration.md), including live account continuity, external effects and physical power loss in a dedicated lab. Resolve unexplained history and visual differences before any trial. |
| 5 · Package qualification | [Local macOS rehearsal](#phase-5--local-macos-package-rehearsal) passed on v2, V3 Lab and the separate recovery package. Signed v3 packages remain open. | Pass every required gate below on native targets, rehearse halt and rollback, then run limited opt-in trials. Retain the recovery build and backups for the agreed support window. |
| 6 · Portability | Skipped for this delivery | No claim of support for another runtime. The [runtime contract](runtime.md) remains available for future work. |

## Hybrid memory

**Phase 6 · Desktop memory controls implemented in the debug Lab.** [Hybrid rules and seven phases](hybrid-memory.md) · [SQLite v5 contract](sqlite-v5.md) · [Settings and opt-out](ui-ux.md#proposed-v5-hybrid-memory) · [Privacy](privacy.md#proposed-v5-hybrid-memory) · [Test gates](testing.md#proposed-hybrid-memory-gates) · [CI evidence](ci.md#proposed-hybrid-memory-qualification).

[Reproduce the storage checks](../desktop-development.md#check-the-offline-v5-migration). Local macOS tests passed for direct v3 and populated v4 conversion, restored snapshot inventory, forced exits on both sides of commit, a full database, rejected tampering, retry and cold reopen. All nine index plans were exercised. The normal desktop refuses v5 before starting chat. No live profile was converted.

The [Phase 3 checks](testing.md#phase-3-offline-learning) passed locally on macOS, including native dispatch, host-verified evidence, private and shared audiences, failed opt-out, interrupted writer setup, replay, and atomic retry. The normal desktop still refuses v5. No provider was called to qualify learning.

The Phase 3 workspace run passed 228 tests, including 30 learning cases. Six existing opt-in checks were skipped. In an isolated copy, the baseline passed and the suite detected all eight targeted changes to Skip, audience, account, policy revision, content revision, proof integrity, forgotten values and temporary worker exclusion. This was a local mutation exercise. Hosted Linux and scheduled qualification remain open.

The [Phase 4 gates](testing.md#phase-4-promotion-and-conflicts) passed on macOS with disposable profiles. The workspace passed 257 tests, including 58 learning cases. Six opt-in adapter, comparison and benchmark checks were skipped. The suite caught two regressions during development. Saved projects now stay paused after a failed Off write and restart. Expired preferences no longer block a fresh decision. The migration test verifies the extra revision for arming Saved mode and confirms the note survives.

A local mutation run in a disposable copy detected all ten changes across independent inputs, source identity, exact exceptions, authority ties, Saved opt-out, share previews, Undo revision and expiry, suppression and expired preferences. The [offline actions](../../crates/ion-storage/src/v3/hybrid/learning/actions.rs) remain separate from desktop delivery.

The [Phase 5 gates](testing.md#phase-5-scoped-acp-delivery) passed locally on macOS. The workspace passed 288 tests, including 82 learning and retrieval cases and six scripted ACP tests. Six existing opt-in checks were skipped in that run. The bundled Codex 0.178.0 adapter handshake then passed separately with an isolated home and no account. With 200 project and 200 department entries, the worker received three intact notes totaling 1,999 JSON bytes. Chief received only shared notes. The peer captured three distinct sessions across Chief, worker and retry. A paused setup verified that Off blocks later delivery and learning.

In an isolated copy the suite detected nine changes to role, reviewer, membership, note count, byte limit, suppression, failed Off, content revision and Skip checks. Phase 7 retains platform and live provider qualification.

**Phase 6 · Account settings and scoped notes.** The explicit v5 debug Lab defaults to Off. Settings → Memory configures current and future projects for one local account without reading notes. Exclusions survive account-wide changes. The floating Ion menu opens a dedicated Memory side panel for the active project or one permanent department. Team links directly to the chosen department. There is no cloud sync.

The [Phase 6 desktop checks](testing.md#phase-6-desktop-controls) use a disposable profile and a scripted ACP peer. The local workspace run passed 302 tests with six ignored. The account regressions cover preservation of earlier opt-outs, exclusion removal without reseeding, paused restart, clean restart and rejection of changed witness data. Live v5 provider tests, spoken VoiceOver and Linux desktop qualification remain open.

In the macOS side panel check, the local peer received one prompt block for the initial decision, three for fresh-chat recall and one for the skipped conflicting decision. Orchard retained the original project note. Excluding Orchard survived a clean restart with the account still in Automatic mode. After including it again, the tester created Studio, Platform and Insights. A private Studio note stayed out of Platform and the project view. Cancelling the sharing preview left one department note and one project note in SQLite.

In the earlier macOS scripted-peer rehearsal, two same-named projects kept separate note inventories and busy states. Four native chats completed. The first decision produced one note. A fresh request sent the reference block, a skipped conflicting decision left the original note intact, and selecting Off took effect without Save. The final request had no reference block. The peer observed 1, 3, 1 and 1 prompt blocks respectively. SQLite retained one original note with learning and sharing disabled. Keyboard and accessibility tree checks passed at 660 × 480.

## Database readiness

**Live department check · macOS debug build, December 21, 2026.** The [five-chat rehearsal](department-memory.md#opt-in-live-verification) used GPT-6.3-Astra in a disposable Northstar profile. After Engineering completed a task, Release had two automatic observations. In a new chat, Engineering and Research each reported all three filenames. Their jobs overlapped for 4.739 seconds, with two task previews and two accessible reports. Neither assignment named the files. Studio, Skip and the request after Forget each returned no filenames. Only the two recall workers received department context. All eleven runtime traces showed fresh sessions. SQLite passed integrity and foreign-key checks. This covers recognized project files on one account. Account changes were simulated separately.

**Phase 4 · Optional [department memory](department-memory.md).** The [native macOS rehearsal](../desktop-development.md#check-department-memory) passed with a synthetic provider. It filled one department with 200 notes, searched and pinned a filtered result, checked keyboard focus, cleared the test data, learned a lockfile observation, skipped a request, reused the observation in a new chat and kept it forgotten after restart. The storage tests checked indexed reads, stale evidence, the retrieval budget and refusal by the v3 rollback path. This is separate from signed package qualification. Recheck live account isolation and v3 tool refusals against the final build using the [memory checks](testing.md#department-memory-gates). No v3 gate closes on this evidence.

**V2 remains the default.** The [initial schema](../../crates/ion-storage/migrations/001.sql) and [v2 update](../../crates/ion-storage/migrations/002.sql) underpin the historical alpha results below. The [13-table schema](../../crates/ion-storage/migrations/003.sql) and [staging library](../../crates/ion-storage/src/v3/mod.rs) implement part of [phases 0–4](index.md#database-implementation-phases). Phase 5 still requires release evidence. Phase 6 is skipped for this delivery.

**All 16 gates remain open.** Every gate has partial local evidence. Gate 16 still needs signed v3 packages. Each tested row covers a local subset of the [acceptance matrix](testing.md#sqlite-v3-acceptance-matrix). Run the [staging checks](../desktop-development.md#check-v3-staging) on disposable fixtures. The debug desktop supports a [fresh profile](../desktop-development.md#run-a-fresh-v3-desktop) or a [migrated desktop rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop). Neither mode discovers or upgrades an installed profile.

| Gate | Current scope | Evidence still needed |
| --- | --- | --- |
| 01 · Schema | Tested · [Schema inventory](../../crates/ion-storage/tests/v3_schema.rs) and [four source paths](../../crates/ion-storage/tests/v3_migration.rs). All 169 names, types and nullability flags matched the dictionary. | The [base fixtures](#queued-jobs-and-private-evidence) now compare every domain row twice. Extend full projections to richer session, dependency, evidence and exclusion cases. |
| 02 · Relationships | Tested · Invalid ownership, cross-chat receipts, cross-turn references and graph rollback. | Verify production connection settings and invalid graph combinations across all entry points. |
| 03 · Roster | Tested · [Temporary promotion](../../crates/ion-storage/src/v3/promotion.rs) retries, conflicts and retained history. Custom and temporary teams reopened in the native sandbox. | Exercise live collisions, removal and reviewer reassignment. |
| 04 · Sessions | Tested · [Inert imports and scoped lookup](../../crates/ion-storage/src/v3/sessions.rs). The [migrated desktop](../../src-tauri/src/flows.rs#L45) rejects a simulated account change before routing. | Verify live ACP continuity across account, endpoint, workspace, adapter and role changes. |
| 05 · Send | Tested · [Admission](../../crates/ion-storage/src/v3/admission.rs) and [host retries](../../src-tauri/src/v3_rehearsal.rs) before and after restart, stale IDs and failed receipt rollback. [WebKit replacement](#phase-4--interrupted-send) passed locally. | Repeat on supported packages and verify that accepted work remains distinct from unsent edits. |
| 06 · Dispatch | Tested · [Dispatch](../../crates/ion-storage/src/v3/dispatch.rs) retries, result retention and failure rollback. The desktop fixture repeats a tool call over stdio with a fresh transport ID. | [Chief revocation](#phase-4--approval-and-dispatch-expiry) passed over an authenticated local socket. [Chief retries](#phase-4--dispatch-receipts) passed with changed callers, tools and arguments on macOS. Repeat on supported packages. |
| 07 · Crash boundaries | Tested · Hot journals, generation commit, [host exit and worker-only failure](../../src-tauri/src/v3_rehearsal.rs#L1158), three read-only Codex interruptions, [one live file write](#interrupted-engineering-write) and guest power cuts. | Exercise additional filesystems and physical power loss in a dedicated lab. |
| 08 · Failure | Tested · [Writer contention and SQLite page limit](../../crates/ion-storage/tests/v3_failures.rs) roll back admission. [Native save denial](#phase-4--denied-send) retained the draft and blocked delivery. | [Retry after a failed final save](#phase-4--retry-save) passed locally. [Expired approvals](#phase-4--approval-and-dispatch-expiry) passed locally. Worker checkpoint and report failures passed with synthetic effects. Repeat on supported packages. |
| 09 · Scheduling | Tested · [Real scheduler with scripted worker and independent review](../../crates/ion-storage/tests/v3_migration.rs), receipt replay after reopen. Two live Codex departments ran concurrently on each of two workloads. | Verify named coverage and all invalid dependency cases through the v3 host. |
| 10 · Evidence | Tested · [Protected input changes](../../crates/ion-storage/src/v3/evidence.rs), stale observations and premature completion refused. | Show supersession and missing checks in the desktop after restart. |
| 11 · Privacy | Tested · [Filtered history](../../crates/ion-storage/src/v3/history.rs) and [events](../../crates/ion-storage/src/v3/events.rs), including null activity from the host. | Private evidence and private parent checks passed on [synthetic data](#queued-jobs-and-private-evidence). Complete the exclusion report and cross-project, export and diagnostic checks. |
| 12 · Cutover | Tested · [Generation lock, drift checks and two cold reads](../../crates/ion-storage/src/generation.rs). [Debug activation](../../crates/ion-storage/src/v3/activation.rs), incomplete verification, interrupted stamping and older stamped or unstamped replacement covered for new imports with a revision witness. | Six process exits passed on macOS and Linux arm64. A full Linux guest volume blocked two interrupted activations safely. Other filesystem faults, physical power loss and production cutover remain open. |
| 13 · Restore | Tested · [Older readers](migration.md#post-write-rehearsal-scope) verified compatible edits. [Recovery](migration.md#debug-snapshot-recovery) reconciled deletions and rejected unaccounted writes. A restricted metadata writer preserved a new edit after cold reopen and an interrupted follow-up edit. [Both SQLite imports](#phase-4--post-write-recovery-from-sqlite-v1-and-v2) retained a new live reply after primary loss. | Private external custody, explicit publication retry and Linux guest crash checks passed locally. Qualify long-term custody, effects, retention and signed recovery builds. |
| 14 · UI | Tested · [Host rehearsal](../../src-tauri/src/v3_rehearsal.rs) with 11 turns across two pages and [bounded queries](../../crates/ion-storage/src/v3/pages.rs). Native [paging](../../tools/visual-oracle/paging.js), missed refresh, newer same-text draft, keyboard recovery and collapsed Activity verified. | Check memory across long sessions and worst-case search latency. Compare interaction and focus across supported packages. |
| 15 · Performance | Tested · Indexed seeks, 20-project benchmark, debug host RSS, a 100-chunk fixture and real-model comparisons. | The 10,000-turn desktop sample below separates startup from paging. Measure repeated runs, first paint and whole-app memory on supported packages. |
| 16 · Packages | Tested on macOS arm64 with v2 Full and Slim, a writable [V3 Lab package](../desktop-development.md#v3-lab-package) and separate offline recovery. Slim found the external login probe. Also tested [unsigned Linux packages](#phase-5--linux-package-checks). | Install, upgrade, restore and launch exact signed v3 variants offline across supported targets. |

### Phase 4 · Dispatch receipts

The [authenticated desktop test](../../src-tauri/src/v3_rehearsal.rs) completed an Engineering write, dropped the Chief binding and created another for the same live turn. Originally the new binding had no cached reply. The host tried to admit the operation again, treated SQLite’s existing receipt as a failed save and stopped the run. This reproduction explicitly replaces the binding. It does not show how often a provider reconnects.

| Retry or interruption | Verified result |
| --- | --- |
| New request ID and reordered JSON on the original connection | The same reply returned. The fixture had one operation, one job and one file. |
| Replacement Chief on the same live run | The [host](../../src-tauri/src/team.rs) checked the active assignment and returned the [stored status and ordered job IDs](../../crates/ion-storage/src/v3/dispatch.rs). No new write, global save error or second launch occurred. |
| Changed arguments, different tool, worker caller, invalid token or stopped run | No previous report was disclosed. Tools with a closed input schema also refused undeclared top-level fields before calling the handler. |
| Worker exited after writing and before reporting | A cached retry originally returned a failed job as a successful tool response. Both original and replacement connections now require inspection. The local rehearsal kept one job and one unknown operation with no result. |
| Host exited after committing both reports and before replying | The [reopened chat](v3-reply-recovered.png) showed **Stopped**. Activity started collapsed. Expanding it showed the Engineering report and QA review without an unknown-effect warning. The next open verified the same receipt, job IDs, reports, revision and file identity. |

**Live capacity exercise.** With GPT-6.3 Astra at low effort, Research in Demand calculated a five-minute peak of 492 requests. QA in Resilience found 369 units of capacity per minute after losing a zone. Both matched an independent calculation over the input files. Rust exited deliberately after committing the dispatch. Two offline opens kept the two completed reports, one submission, a stopped parent and unchanged inputs. Recovery previews, restoration and a reopen without the checkpoint passed. Original Electron 0.1.0 completed the same task and returned 1,353 spare units. The interrupted Rust run had no final Chief answer, so these runs cannot establish a speed ratio.

The local suite passed 165 tests with six opt-in checks skipped. Strict Clippy, formatting, lint, type checks, workflow lint and release checks for all three variants passed. The native `--effects` test also covered uncertain and retained history using the extracted recovery inspector. The rebuilt unsigned macOS arm64 V3 Lab app (474.26 MiB) reopened Electron, SQLite v1 and SQLite v2 histories twice each with no source changes or new work.

### Phase 4 · Approval and dispatch expiry

The [ACP peer](../../crates/ion-acp/tests/stdio.rs) received a positive decision after its request deadline even though the host reported a timeout. The [desktop rehearsal](../../src-tauri/src/v3_rehearsal.rs) also showed a two-second request still pending at 15 seconds. The read loop could only check its deadline after the blocking callback returned. The desktop now waits against the same monotonic deadline. It rejects late decisions and the adapter checks again before returning an option.

| Offline check | Result after the change |
| --- | --- |
| Expiry or Stop during one-time approval | The prompt disappears before turn cleanup. A delayed acceptance fails and no file is copied. |
| SQLite aborts the authorization event | The agent gets no grant. No accepted event or file survives. The successful control records one acceptance and copies the fixture file. |
| Chief drops its authenticated MCP binding while Engineering awaits approval | Previously the listener waited for the worker and a late acceptance copied the file. Revocation now interrupts the dispatch before the listener joins. The turn and worker stop, the operation stays unknown with no stored result and the file is absent. |
| SQLite refuses the worker start or result | The [dispatch tests](../../src-tauri/src/dispatch.rs) force each failure separately. A failed start records cancellation with zero launches. A failed result after one simulated effect leaves an unknown operation. Looking up the same operation returns its stored status without a second launch. |
| Revocation between dependent jobs | The [scheduler test](../../src-tauri/src/dispatch.rs) blocks Research, revokes the assignment and releases Research. Engineering has no start time and no worker launch. |

The authenticated test also exposed an intermittent macOS socket close on the first write. An accepted stream inherited nonblocking mode. The [bridge](../../crates/ion-mcp/src/lib.rs) keeps the listener nonblocking and restores bounded blocking reads and writes for each connected stream. A delayed, split ping passed and the in-flight revocation scenario passed ten consecutive runs. These are local scripted checks. No live model received permission to copy a file.

**Live comparison on macOS arm64.** The [two-department task](../../tools/visual-oracle/team-workload.mjs) used GPT-6.3 Astra at low effort. An independent pass over the CSV files selected 29 posted rows worth 73,710 cents. Merging production outages gave 14 runs and 346 minutes, leaving **59,578 cents**. Activity stayed collapsed.

| Host | Observed outcome | Timing qualification |
| --- | --- | --- |
| Rust v3 after Electron import | Revenue and Reliability ran concurrently. Both worker reports and the final answer matched. SQLite recorded one submission and a completed turn. | The first attempt stalled before admission. The second used 23 timer callbacks while the WebView was hidden. The timing gate rejected it. |
| Original Electron 0.1.0 | Both workers failed on the first attempt. On a fresh retry both reports and the answer matched, but the original host recorded incomplete review and a partial turn. | Both attempts were excluded. There is no paired speed result. |

**Local checks.** The workspace passed 163 tests with six opt-in checks skipped. Formatting, strict Clippy, lint, type checking, workflow lint and release checks for all three variants passed. Native chat, Stop, permission denial, Engineering dispatch and offline recovery passed. Two offline opens matched the original Electron conversation. The unsigned 474.25 MiB V3 Lab app opened the Electron, SQLite v1 and SQLite v2 fixtures twice each with 13 tables, unchanged sources and no new work. Signed upgrades and release rollback remain open.

### Phase 4 · Retry save

The [two-project test](../../src-tauri/src/v3_rehearsal.rs#L1706) reproduced a failure after the agent finished. SQLite rejected the final commit. The run had been removed but the chat still said it was working. The host now marks the turn stopped and unsaved in the snapshot and history. It keeps the original result in memory. New sends and edits pause while any save is pending. A repeated submission ID can still retrieve its receipt without launching work.

[Retry save](../../src-tauri/src/state.rs#L357) accepts the project, chat and turn IDs. It uses the retained result, never a new answer from the renderer. The [storage check](../../crates/ion-storage/src/v3/desktop.rs) verifies an already committed result without rewriting it, refuses a mismatched reply and preserves uncertain dispatch effects. A successful retry for one project leaves another pending result intact.

In the [native macOS fixture](../../tools/visual-oracle/denied-reply.js), removing directory write permission after the Chief received the prompt blocked the final save and a second save attempt. The database and witness bytes stayed unchanged. The original Quit menu item exited without warning. The v3 app now routes that item through the window close check. Choosing **Keep open** retained the [reply and draft](v3-retry-save.png). After restoring permission, **Retry save** saved one message with one receipt and no further agent requests. A cold reopen showed the same answer and an empty composer.

Pending replies are memory-only. Discarding, forcing termination or losing power before a successful retry can lose that content. Restart settles incomplete work without replaying it. Reviewed recovery remains a separate read-only hold after save failure.

**Local verification after the fix.** The workspace passed 157 tests with six ignored. The default, Recovery and V3 Lab release configurations compiled. The unsigned macOS arm64 Lab reopened all three import formats twice. Two offline recovery views matched the Electron conversation. Fourteen WebKit views differed from the Electron reference by 0.72 to 6.49 mean absolute RGB units on a 255-point scale, highest in the compact light theme. The save hint is an additional v3 state.

The [live comparison](#phase-4--recovered-chats-with-suspended-frames) again matched the exact answer on both desktops. The Rust probe recorded eight timer samples in a hidden window. Four cold reopens verified the two approved follow-ups. The write denial used a scripted agent in a separate disposable profile.

### Phase 4 · Denied Send

On macOS arm64, [the scripted desktop](../../tools/visual-oracle/denied-save.js) attempted Send while its active generation directory was read-only. The first run exposed a raw SQLite diagnostic beside the save hint. The host now returns the same plain-language message as its snapshot. The renderer suppresses the duplicate while leaving distinct errors visible.

Two corrected runs each showed one muted alert, the editable draft and no chat. Database and revision witness bytes matched the original and the agent received no prompt. Restoring write permission and retrying the same request ID produced one routing request, one Chief request and one completed turn with a matching receipt. A cold restart preserved the answer. This failure preceded admission. A retry after a side effect needs separate verification.

**Local checks.** The renderer replacement test passed again. The workspace passed 155 tests with six ignored. The unsigned macOS Lab app reopened each of the three import formats twice. Hosted CI and signed upgrades remain open.

### Phase 4 · Recovered chats with suspended frames

An initial streaming probe timed out with zero submitted turns. The [shared probe](../../tools/visual-oracle/live-stream.js) had waited for a frame before checking its own readiness deadline. The [recovery probe](../../tools/visual-oracle/recovered.js) also waited on frames for state checks. Readiness and recovery now poll independently and stream reports count timer samples.

With GPT-6.3 Astra at low effort, the migrated Rust debug desktop and the original Electron 0.1.0 both returned the required 1,887 characters. The Rust window reported hidden with eight timer samples. Electron reported visible with none. Exclude these runs from frame latency comparisons.

After restoration, the original answer remained intact. The approved chat answered 846 and a separate renewal answered 584. Each had two cold reopens. Read-only inspection verified all three messages, three completed turns, three receipts, no jobs, operations or sessions, clean integrity and no foreign key violations. These were isolated, read-only model requests with no external actions.

### Phase 4 · Interrupted send

On macOS arm64, two consecutive [scripted runs](../../tools/visual-oracle/renderer.js) withheld the Send acknowledgement after native acceptance, edited the composer and terminated the WebKit content process. The host stayed open. A replacement process showed the running turn before the scripted agent could finish. Its answer appeared without resending. Activity stayed collapsed. The unsent edit was absent from the new composer, agent requests and database, consistent with the [draft policy](ui-ux.md).

After a full restart each database had one chat, one completed turn, one matching receipt, zero jobs and zero operations. Integrity and foreign keys passed. The agent saw one routing request and one Chief request. This checks an isolated debug build with a scripted agent. It does not simulate power loss.

### Queued jobs and private evidence

**Phase 4 · Gates 01 and 11.** The [fixture](../../crates/ion-storage/tests/fixtures/v3/expected.json) previously covered selected fields in six tables. The [staging tests](../../crates/ion-storage/tests/v3_migration.rs) now check all columns of eight expected rows, five empty domain tables, profile provenance and schema on each of two opens. Fresh databases require all 12 domain tables empty. Source identities vary by format. Additional histories have targeted checks.

| Reproduced issue | Change and verification |
| --- | --- |
| The original Electron worker queue stores an empty string before a report exists. The v3 writer stored SQL null but the verifier looked for an empty string. The previous Lab aborted during setup. | [Verification](../../crates/ion-storage/src/v3/mod.rs) uses the same public final report selection as the writer. Two archived Electron server opens and both Lab opens agreed on a stopped job without a report. A separate test preserved a public final message followed by private messages. |
| A private quality summary reached active evidence. A project marked private exposed its job assignment. | [Event filtering](../../crates/ion-storage/src/v3/events.rs) retains an unverified check label without the private summary. Ambiguous privacy markers cannot make a message public. Private project, task, turn or job records stop before staging. |
| A rejected private turn triggered a Tauri setup abort. A subsequent macOS launch waited on the system window restoration prompt before accessing the profile. | The packaged Lab exits 1 with generic review guidance. The [smoke test](../../tools/package-smoke-v3.mjs) checks for an empty profile, unchanged input and no private text or panic in diagnostics. The macOS harness isolates saved window state. |

**Phase 5 · Local macOS arm64.** The unsigned Lab and its extracted, ad hoc signed copy each opened Electron JSON, SQLite v1 and SQLite v2 histories twice. The original source remained unchanged. The imported job stayed stopped, the public observation stayed unverified and the private sentinel was absent. The extracted Recovery package passed eight refusals on each SQLite source. Both archives passed strict signature and file comparison checks.

| Local archive | Bytes | SHA-256 |
| --- | ---: | --- |
| V3 Lab | 186656274 | `34cc6d28fc11568c2afb9cf1de4978d9afdfece1fc23ded278f15b8a14179958` |
| Recovery | 5742205 | `22ffc4c42322f168b3346a6c120cf30520c8505607a9771392b21ecf9361db42` |

**Live comparison.** The extracted Lab migrated a prepared SQLite v2 copy with the queued job and private quality note. GPT-6.3 Astra at low effort returned the same exact 1,887 characters as a fresh run in the archived Electron 0.1.0 app. The Lab recorded 16.301 seconds from turn creation to completion. The visible Electron renderer recorded 9.432 seconds to first answer and 17.929 seconds total. Lab accessibility sampling found no answer at 7.826 seconds and visible text at 10.894 seconds. The different clocks and single sequential runs cannot establish a speedup.

**Recovery.** Capture at revision 3 refused a duplicate. Restore rejected an intact primary and wrong custody. After simulated primary loss, revision 4 retained the two answers, one stopped job and two unverified checks. A title and pin edit reached revision 5. Two cold offline opens with the source, workspace and checkpoint detached left the restored data unchanged. The private sentinel remained absent. These checks cover newly imported disposable profiles. They do not sanitize earlier experimental copies or qualify a production upgrade.

**Reproduction.** Working tree based on `901aac1`. The [migration SQL](../../crates/ion-storage/migrations/003.sql) SHA-256 remains `3d72796273ccf50d38b2c3a385508c366ba4b178f038a9f1940e8e015b98b1f5`. The updated [fixture set](../../crates/ion-storage/tests/fixtures/v3) digest is `ec934c51495fd048953fa0df64198fb500edf68027733bff3f8f9976c1f70ec2` using the initial rehearsal command. The workspace passed 155 tests with six opt-in checks skipped. Formatting, strict Clippy, frontend lint, type checks, desktop visibility and workflow lint passed locally. The archived Electron and v2 readers each reopened the original and the compatible edited export twice.

### Interrupted Engineering write

**Reproduced on macOS arm64.** The extracted V3 Lab used a disposable Electron JSON import with a prepared recovery journal. A real Engineering worker ran GPT-6.3 Astra at low effort with approval access. When the five-byte `release.txt` appeared in the empty workspace, the harness killed the desktop process. No tracked process or open workspace file remained. Revision 5 still recorded a running dispatch with no report or result. The previous Recovery package refused both capture and interactive inspection, leaving a debug build as the only way to review the write.

The rebuilt [offline Recovery package](../desktop-development.md#offline-recovery-package) accepted the same terminal review on the original prepared lab. Its locally ad hoc signed ZIP measured 5,741,454 bytes with SHA-256 `dac0fe7fc737754318263bf35ff1cbc01b6281e1a277d24ac5c15895362ee9a7`. Extraction, signature and byte checks passed.

| Step | Verified result |
| --- | --- |
| Review | Piped input failed. Confirming workers stopped closed the turn at revision 6. Cancelling left capture blocked. |
| Retain | The displayed digest matched the file. Revision 7 kept one inspection record and an unknown outcome without a result or retry. |
| Recover | Capture succeeded once. Restore refused the intact primary. After setting it aside, restore reached revision 8 and a title and pin edit reached revision 9. |
| Reopen | Two offline starts with source, workspace, checkpoint directory and held primary detached left the restored data unchanged. The submission identity, file inode and digest matched the post-crash values. Integrity and foreign key checks passed. |

**Package checks.** Both debug and packaged terminal tests passed refusal, cancellation, contention, replacement and retention checks. The scripted SQLite v2 recovery matched Electron history on two offline opens. The rebuilt V3 Lab refused `--inspect-effects` before profile creation for Electron JSON, SQLite v1 and SQLite v2. Each valid launch imported 13 tables and preserved history on two opens. The workspace passed 151 tests with six opt-in checks skipped.

This covers a single local file and an application crash. It cannot prove who wrote a file, undo external changes or establish physical power-loss safety.

### Phase 4 · Stopped replies in rollback candidates

**Reproduced.** A frozen chat with one explicitly stopped partial reply prevented both exports after unrelated metadata edits. Both old readers could open the original fixture. The [shared check](../../crates/ion-storage/src/v3/rollback.rs#L199) previously admitted only completed turns. It now also accepts [eligible stopped replies](migration.md#post-write-rehearsal-scope). A SQLite metadata refusal now names SQLite v2.

**Verified.** The [Electron desktop](../../tools/rollback-electron.cjs) showed the partial answer and **Stopped** twice before editing and twice after export. The [archived v2 reader](../../tests/v2-reader.rs) preserved the same status, text and the completed turn’s separate receipt across both pairs of opens. Each exporter still refused a new v3 submission without publishing a candidate. This covers historical data from the frozen source only.

All seven focused rollback tests passed. In an isolated source copy they detected five deliberate changes allowing full access, worker jobs, blank text, a same-turn receipt or a waiting turn. The workspace passed 151 tests with six opt-in tests skipped. Formatting, strict Clippy, lint and type checking passed.

### Phase 4 · Post-write recovery from SQLite v1 and v2

**macOS arm64, local ad hoc packages.** The V3 Lab ZIP starting `5571c472` and the Recovery ZIP starting `526d5b3d` passed independent re-extraction, file comparison and signature checks. For each closed SQLite source, Recovery prepared custody before any desktop write. The extracted Lab then sent one prompt to GPT-6.3 Astra at low effort. The original Electron 0.1.0 oracle matched all 104 tracked backup files.

| Run | First visible answer | Completion | Result |
| --- | --- | --- | --- |
| Electron, exact prompt | 10.908 s | 19.388 s from Send | 21 visible updates, expected 1,887 characters |
| Lab, SQLite v2, exact prompt | Absent at 8.433 s, visible at 12.097 s | 18.948 s from turn creation to end in SQLite | Exact answer, Activity collapsed while streaming |
| Lab, SQLite v1 | Absent at 5.934 s, visible at 11.734 s | 17.127 s from creation to end | Exact answer with a shorter final instruction |

The v1 prompt omitted the last two words of the formatting instruction. Electron sampled frames and the Lab used intermittent accessibility observations. These timings include the provider and have different boundaries. They do not establish a speedup.

**Recovery result.** Both packaged runs captured revision 3. Duplicate capture and restore with an intact primary failed safely. After moving the primary aside, the other lab’s custody record was refused. Correct custody restored revision 4 exactly once. Renaming and pinning the native chat advanced to revision 5. With source, workspace, held primary and checkpoint detached, the packaged viewer reported offline status and history twice per source. Lab and custody bytes were stable across both opens. Read-only SQL verified the archived and live answers, one submission, no sessions, jobs or operations, the edit, integrity and foreign keys. Both original source hashes matched. The recovery profile records `restored` while the imported turn keeps its original source. This preserves v3 history. General reverse export to an older writer remains open.

**Regression check.** The [native rehearsal](../desktop-development.md#offline-recovery-package) originally stopped at preview for SQLite v1. The debug probe accepted only `projects.json` after the shared lab validator had already admitted a closed SQLite copy. Selecting the validated source format fixed the probe. The scripted debug writer and packaged Recovery then passed all three imports, including two offline comparisons to the equivalent archived Electron conversation. The separate preparation check passed eight refusal cases per SQLite version. No hosted run or production profile was involved.

### Phase 5 · Linux package checks

**Debian 13 arm64.** The unsigned 0.2.0-alpha.4 Full package installed with its declared dependencies in a disposable container without a checkout. The installed and [extracted](../desktop-development.md#extracted-linux-packages) apps each reached the synthetic ACP catalog twice under Xvfb with one saved project. The bundled adapter initialized separately without a prompt. In two additional launches without an adapter override or global Node or Codex on the search path, the host started the bundled Codex executable and preserved the project. These checks used no account.

**Why installation matters.** The original Recovery executable passed its extracted smoke test. Installing the package beside Full failed because both claimed the same icon and `/usr/bin/ion-lite`. The [workflow](../../.github/workflows/desktop.yml) gives the Linux variants their own executable and icon names. Its file comparison found both conflicts in the original pair. The rebuilt Recovery package installed alongside Full and left the Full executable hash unchanged. The [installed Recovery check](../../tools/package-smoke-recovery.mjs) prepared SQLite v1 and v2 at revision zero. Six invalid requests per source left all fixture and custody files unchanged.

**Offline check.** Full, V3 Lab and Recovery installed together with zero overlapping files. With networking disconnected, all three passed again as a non-root user. For this disposable install only, a temporary copy of the extraction harness allowed the installed root. Lab opened each synthetic Electron, SQLite v1 and SQLite v2 history twice with 13 tables, the same generation, no new work and unchanged sources. Removing both optional packages left Full byte-identical and able to reopen a project twice. This tests package removal. It does not roll back v3 user data.

**Debian 13 x64.** The cross-built Full package used x64 Node, Codex, helpers and WebKit media plugin. Under Rosetta, the extracted package initialized ACP and opened the saved project twice. No native x64 timing, installation or v3 claim follows from this run.

| Local unsigned package | Bytes | SHA-256 |
| --- | ---: | --- |
| Full arm64 | 209571256 | `5240d3191ea079e0b056ca542ad5c883a8bc1d3fb6c21fc639e579cf33fa96a4` |
| V3 Lab arm64 | 209865496 | `44e59883928b4a3a28ebfe4b8e46d488068876668ae287e0b406a827f01983a9` |
| Recovery arm64 | 6723106 | `62e6ab95731a9967cca1d0cfd32b354b82580a78a1fb9dbcb232116870eda685` |
| Full x64 | 206642548 | `96c3fb07bb3169c4a30ae10c825eb5b38b674053cb0ab0d0aea680280abb1cf2` |

**Still open.** Verify hosted CI and native targets, the minimum supported distribution, actual upgrades, signed release artifacts, post-write restore and the release halt procedure. Full still uses v2. These checks do not authorize a default change.

### Phase 5 · Local macOS package rehearsal

#### macOS launch path and rollback verification

Launching the extracted app through the `/var` symlink aborted during runtime discovery. The same executable reached its subscribed snapshot through `/private/var`. Tauri rejects symbolic links in executable paths. The host now reports an unavailable resource path and exits with status 1. The [package smoke](../../tools/package-smoke-v3.mjs) reproduced the abort before the change. The first cold retry hit a five-second timeout. The test allows 15 seconds for this startup path. The rebuilt app and its extracted copy refused a symlink without creating a profile. Launch through `/var` also returned status 1 with the existing live lab’s logical dump unchanged.

The updated V3 Lab app measured 474.19 MiB. Its ad hoc signed ZIP measured 186,656,471 bytes with SHA-256 `5571c472f5dad7b62df5f14652cf829aa9db4adb0a93726f1ddff592e3392878`. Strict signature verification, byte comparison and the three source-format checks passed after extraction. The live exercises below used the preceding V3 Lab build. The archived Electron graphical and SQLite v2 readers each passed two opens before and after compatible edits on separate fixtures. The workspace passed 151 tests with six opt-in checks skipped, strict Clippy, release checking, lint, type checking and workflow validation.

#### Recovery of a live packaged chat

The previous unprepared chat had one v3 submission and two chats. Its Electron source had one chat and no deletion journal was established before writing. Both [Electron](../../crates/ion-storage/src/v3/rollback.rs) and [v2](../../crates/ion-storage/src/v3/sqlite_reverse.rs) export eligibility queries returned zero rows. No exporter was invoked and the intact v3 profile stayed in place. Reopening its source would omit the native reply.

A new private lab exercised the [packaged checkpoint commands](../desktop-development.md#offline-recovery-package) with the extracted V3 Lab desktop. The macOS arm64 recovery package measured 13.05 MiB before ad hoc signing. Its extracted copy passed signature and byte comparison checks. The ZIP measured 5,719,392 bytes with SHA-256 `526d5b3d9cbb7b32d0da6e78f93e79fba29d00fae9383ff83615c1849f4784f2`.

1. The recovery executable activated the Electron fixture at revision zero and initialized custody. Separate SQLite v1 and v2 fixtures also preserved their source bytes and initialized matching journal heads and witnesses. Ten invalid attempts across these two SQLite fixtures left lab and custody bytes unchanged. Those initial SQLite checks ended before the first write. The [later packaged runs](#phase-4--post-write-recovery-from-sqlite-v1-and-v2) exercised recovery after live replies.
2. The extracted V3 Lab desktop ran the same GPT-6.3 Astra low-effort prompt as the Electron comparison below. No answer text was observed in the accessibility tree at 11.990 seconds. It was present at 15.805 seconds and grew while the turn remained active. SQLite recorded 23.501 seconds from creation to completion. The 1,887-character answer matched exactly. These sparse observations cannot establish a precise first-token time or a speedup.
3. At revision 3, appending one newline to the source prevented capture without altering any other lab bytes. Restoring those exact source bytes allowed capture. The package refused duplicate capture and restore while the primary was present. With the primary moved aside, it restored once at revision 4 and refused repeat restore. Renaming and pinning the native chat advanced to revision 5.
4. Two cold recovery launches reported offline status and history retrieval with the source, workspace and checkpoint detached. All lab and custody bytes stayed unchanged. Read-only SQL verified the imported and live answers, one submission, no sessions, operations or jobs, and clean integrity and foreign keys. This verifies recovery within v3, without handing the native chat back to a legacy writer.

The scripted desktop test also used the extracted recovery package for preparation through editing. The debug host supplied the scripted workload and comparison reads. Two offline opens matched the archived Electron conversation. Ordinary Full and Slim packages refused both exact and prefixed capture requests before creating profiles.

#### Packaged v3 migration and live chat

The [V3 Lab build](../desktop-development.md#v3-lab-package) runs the migrated Rust desktop with bundled Codex under its own bundle identifier. It uses a disposable profile only. The unsigned macOS arm64 app measured 474.22 MiB. An ad hoc signed copy passed strict signature and file comparison checks after extraction. The local ZIP measured 186,657,643 bytes with SHA-256 `a569e7430ad0596db357156bfb3783fa0df5ff2d52ba0b4e594525f36afe206d`.

- **Migration.** Both the unsigned app and extracted copy passed the [package test](../../tools/package-smoke-v3.mjs). Each refused seven invalid launches per source and reached the subscribed project snapshot twice per source. Electron, SQLite v1 and SQLite v2 each kept their own original source bytes, active generation and archived answer. Each database had 13 application tables, zero new submissions, jobs, operations or sessions, revision zero, a clean integrity check and no foreign key failures.
- **Live chat.** All 104 tracked Electron 0.1.0 files matched the backup. Electron and the unsigned V3 Lab app each answered the [32-sentence prompt](../../tools/visual-oracle/live-stream.js) with GPT-6.3 Astra at low effort. The V3 Lab UI showed the reply. A read-only query confirmed the exact prompt and 1,887-character answer. Two subsequent cold launches with isolated homes returned subscribed snapshots. After each launch the logical database dump matched the pre-restart dump, including the imported answer and one completed native submission at profile revision 3. No extra work appeared.
- **Timing limits.** Electron measured 10.966 seconds to the first visible text and 20.249 seconds to completion with 21 updates. The packaged UI monitor reset during the run. The database recorded 26.347 seconds from native turn creation to completion. The measurement boundaries differ, so this pair establishes output parity only.
- **Local checks.** The workspace passed 151 tests with six opt-in checks skipped. Strict release Clippy passed for Full, Slim, Recovery and V3 Lab. The manual macOS workflow now includes the lab test. Hosted execution, signed distribution, clean-machine upgrades and supported Linux packages remain unverified.

#### Native notification checks

Composer notices, stopped replies, activity results, review outcomes, preview failures and connection messages use neutral text in both themes. New hints use a polite status region. Failed saves and request errors retain alert semantics. The [stopped reply](v3-stopped.png) and the [account notice](v3-account-recovery.png) show the updated chat. The account notice was byte-identical across two synthetic cold starts. Keyboard recovery opened the blank composer without another delivery.

The [native checks](../../tools/visual-oracle/states.js) verified the secondary color on ordinary notices, save errors, request failures and error text in both themes. The 14 screenshots compared against Electron 0.1.0 had mean absolute RGB differences of 0.72 to 6.53 on a 255-point scale. Neutral hints are intentional. The previously noted cross-engine layout differences remain. No screen-reader output was measured.

The first packages predated the last edits to progress dots and unavailable previews. After rebuilding, all nine embedded stylesheets matched the staged UI byte-for-byte in Full, Slim and Recovery. Both ordinary builds refused the two write commands before creating a profile, initialized the packaged ACP adapter and reopened one persisted project. Slim found the external Codex probe. The latest workspace run passed 151 tests with six opt-in checks skipped.

#### Packaged v3 restore and metadata edit

The [recovery package](../desktop-development.md#offline-recovery-package) now performs the restore and a separate metadata edit. The UI remains read-only. The ordinary app still uses v2. The macOS arm64 recovery build measured 12.71 MiB before ad hoc signing. After extraction, the signature and byte comparison passed. The final local ZIP measured 5,594,743 bytes with SHA-256 `5d5c7ad88261824c934ae61ca47f0d6eb7814e5e4b7025575fe92ed37746cae6`.

- With the primary present, restore was refused. After simulated loss the package required custody, restored the verified checkpoint and refused a repeat restore. Subsequent processes refused an unknown task and missing or mistyped metadata flags without changing the database, witness or custody head. A valid request renamed and pinned the intended chat. The original source and held primary stayed unchanged.
- The independent debug reader compared the entire restored history with the expected edit. Two cold desktop opens matched Electron on the archived conversation. The extracted package refused three invalid viewer starts and read history twice after source, project and checkpoint were detached.
- A separate local check rejected 12 malformed or out-of-scope edits and refused all three commands with custody from another lab. The restored database, witness, custody head, held primary, source, deletion journal and delivery log retained their hashes. SQLite integrity and foreign key checks passed.
- **Interrupted restore.** On the first writer build, before the final two CSS adjustments, a disposable witness reader blocked SQLite commit. A temporary harness stopped only the packaged restore process with SIGTERM after the external custody head advanced. Both participant journals were present. The viewer, restore and valid metadata edit each refused twice. The divergent head, database, witness, held primary, source and recorded delivery trace stayed unchanged. Preserve this state for inspection. This test did not interrupt power to a physical device.

This earlier restore used a debug-prepared checkpoint. The packaged sequence above supersedes that dependency. Production activation, distribution signing, clean installation, supported Linux packages and physical power-loss qualification remain open.

#### Offline v3 recovery viewer

The separate [macOS arm64 app](../desktop-development.md#offline-recovery-package) opens a verified, already restored v3 generation. The app measured 12.70 MiB before ad hoc signing. Its extracted archive passed strict signature verification and file comparison. The ZIP measured 5,592,984 bytes with SHA-256 `3b868e281562fabe534bdf1bd0c34dbd2f6b8b58b527f1d049b3f6a9a37adcf2`. It contains no Node, Codex or ACP runtime.

- The first probe reached history even though Settings panicked while resolving application resources through the macOS `/var` alias. The identical executable launched through `/private/var` succeeded. [Connection setup](../../src-tauri/src/connection.rs#L104) now resolves the runtime only on automatic detection. Both path spellings returned offline status and history without a panic. The [smoke test](../../tools/visual-oracle.mjs) now requires both responses.
- After the debug host restored a synthetic profile, the extracted package rejected missing custody, missing launch arguments and an adapter override. Two cold opens succeeded without the source, workspace or checkpoint. The debug viewer matched the original Electron conversation on both opens.
- In the extracted app, the original prompt **Original history** and reply **Archived answer** were visible. The Engineering conversation showed **Dispatch complete** with Activity collapsed on first open and on return. New chat, chat management and Send were disabled. The database, witness, independent head, held primary and original source matched their initial hashes after closing. The manual check did not establish pixel equality or test Activity expansion.
- The workspace passed 151 tests with six opt-in checks excluded. Strict Clippy passed for the workspace and the release viewer. The [manual CI step](ci.md) was validated locally. No hosted job ran.

This earlier viewer-only build could not restore a missing database, accept edits or resume agents. The newer package adds explicit restore and metadata commands. No installed profile, publication or default selection changed.

#### Earlier Full and Slim archives

**v2 packages only.** On 20 December 2026, the working tree based on `901aac1` produced two unsigned macOS arm64 builds of 0.2.0-alpha.4. The [package checks](../desktop-development.md#package-and-recover) ran on each fresh bundle and again after ad hoc signing a disposable copy, archiving it and extracting it. Strict signature verification and file comparisons passed on both extracted copies. No developer identity, notarization, installation, upload or default change was involved.

| Variant | Unsigned app | Local ZIP bytes | ZIP SHA-256 |
|---|---:|---:|---|
| Slim | 132.54 MiB | 45,702,773 | `6fa24fff4d47eda2f743bb4780c78ea26379a035b93fca4a125c6ca933194f33` |
| Full | 473.55 MiB | 186,386,393 | `d5f6bd99a654c4d9761880bf1d05c8ef6ba6db5fa784aee7261f670044bb0438` |

Full adds Codex, its code-mode host and ripgrep. Both variants rejected debug recovery requests before opening a profile. Node 24.24.0 and Codex 0.178.0 reported the expected versions. The packaged ACP adapter 2.16.1 initialized without a prompt. Slim discovered an external login probe. Each smoke run used a synthetic catalog for two launches and verified one persisted project after each launch. These checks do not prove authenticated packaged chat.

**Publication remains on hold.** The [ordinary release host](../../src-tauri/src/main.rs#L575) refuses v3 rehearsal. Gate 16 still needs production v3 activation, distribution-signed builds, clean-machine upgrade and rollback on supported targets, and [the other release checks](ci.md#protect-and-promote-releases). Phase 6 remains skipped.

### Phase 4 · Local migration and rollback checks

The macOS arm64 workspace passed 151 tests with six opt-in checks skipped. A clean Linux arm64 guest passed 92 storage tests with four skipped. The archived Electron and pinned SQLite v2 readers each reopened the original and the compatible edited export twice. The Rust exporter also refused an incompatible rollback. Both workflows passed syntax checks locally. Hosted CI and signed recovery remain open.

- **Busy deletion journal.** A parallel checkpoint test failed on a busy lock. A [focused test](../../crates/ion-storage/src/v3/deletion.rs#L318) reproduced contention by keeping a duplicate descriptor alive after the owner exited its scope. The journal now uses the profile guard's explicit unlock. The test verifies that a competing open fails while the owner is active and succeeds immediately after drop. The checkpoint test passed too. The original process timing is unknown.
- **Full disk.** In a temporary test harness on a disposable 24 MiB ext4 volume, the first reopen ran out of space after each of two activation interruptions, at directory sync and sealing. Source digest, pending record and selected manifest stayed unchanged. After freeing space, two cold reopens per case recovered the original answer and excluded a competing writer. This tested volume exhaustion, not a physical power cut.
- **Desktop parity.** The macOS probe compared 14 views with Electron 0.1.0. Mean absolute RGB differences ranged from 0.72 to 6.53 on a 255-point scale. The largest was the compact light theme at 125% zoom. The path ends about 11 pixels farther right and Deny shifts about 3 pixels. The team composer reserves 34 pixels for its recipient chip and gap. Escape now restores focus to the drawer opener. Both compact Rust screenshots were byte-identical before and after the focus fix. Cross-engine pixel parity remains open.

#### One long conversation

The [native paging check](../desktop-development.md#v3-history-paging) added one 10,000-turn conversation with 1 KiB replies to the migration fixture. Each process loaded 10 turns, then 10 more. A search for the oldest reply left 20 turns rendered. The original source stayed unchanged.

| macOS arm64 debug host | First import | New process after import |
|---|---:|---:|
| Launch to WebView handle | 10,935 ms | 1,039 ms |
| First page | 27 ms | 25 ms |
| Next page | 18 ms | 18 ms |
| Rare search including debounce | 202 ms | 200 ms |
| Peak host RSS | 201.3 MiB | 143.5 MiB |

These are single observations. The handle can precede paint. Interaction timings end at an animation frame with matching content in the DOM. RSS excludes WebKit subprocesses. Restart used warm OS caches. The initial import remains the largest measured delay in this fixture.

### Phase 4 · Restored edits and the original desktop

On 20 December 2026 the team reproduced an older title reappearing on both SQLite v1 and v2 imports. After a successful edit from **Saved** to **Later**, replacing only the database failed. Replacing the database and its matching witness together silently restored **Saved** on two cold opens. The metadata writer had left the independent head unchanged.

The [recovery writer](../../crates/ion-storage/src/v3/recovery.rs#L351) now binds the first restored generation to that head and checks it on every desktop reopen, edit and transition to an approved chat. Only storage unit tests can open a writer without independent custody. The [regression](../../crates/ion-storage/tests/v3_writable.rs) rejected all three stale combinations twice for each source, both offline and writable. The current three files then reopened twice with the new title and original report. The [power cut matrix](#phase-4--power-interruption-during-a-restored-edit) passed again with custody enabled. If the external record advances and SQLite cannot commit, the app holds the generation for inspection. Coordinated replacement of all three files remains undetectable by this mechanism.

The [archived desktop probe](../../tools/rollback-electron.cjs) used a byte-identical copy of the input. All 104 tracked Electron files matched backup `93d2cf9`. On two disconnected Rust opens, the [restored view](v3-recovered-original.png) matched Electron on the selected chat ID, title, prompt, answer, collapsed Activity and empty draft. Both Rust screenshots were byte-identical. The recovery notice and disabled controls are intentional. The comparison did not measure pixel differences between engines. The original Electron and pinned v2 readers also reopened twice before and after the compatible rollback edits.

#### Live stream and recovery

One visible macOS arm64 run per app used the same GPT-6.3 Astra low-effort prompt, Rust first. Both returned the expected 1,887 characters. These measurements include provider and routing time.

| App | First visible answer | Last text | Done | Updates | Median / p95 gap |
| --- | ---: | ---: | ---: | ---: | ---: |
| Migrated Rust debug | 8.696 s | 16.646 s | 16.729 s | 28 | 317 / 349 ms |
| Electron 0.1.0 | 9.242 s | 17.310 s | 18.110 s | 21 | 400 / 418 ms |

Rust routing took 5.602 seconds. Chief submitted at 5.604 seconds and received its first chunk at 8.661 seconds. The matching answer appeared 35 ms later. A single pair cannot establish a typical speedup. Two fresh approvals after restore returned **846** and **584**. Two read-only restarts after each kept the receipts and custody intact. The final database contained three completed submissions and zero sessions, jobs, operations or evidence rows.

The workspace passed 150 tests with six ignored. Both archived reader checks, strict Clippy, release compilation checks, formatting, desktop visibility, lint, type checking and workflow lint passed locally. Physical power loss, real account changes, external effects and signed builds still require separate evidence.

### Phase 4 · Activation and navigation

On macOS arm64 and a Linux arm64 ext4 guest, the [activation test](../../crates/ion-storage/src/v3/activation.rs#L480) stopped a child process at six points while importing the v2 fixture. The original source digest and pending record matched after each of two retries.

| Process stopped | Result on both retries |
| --- | --- |
| After syncing the temporary manifest, before rename | Opening stopped. The staged database, unpublished manifest and revision witness stayed unchanged. No active manifest appeared. |
| After rename, directory sync, seal sync, database stamp or completion sync | The selected generation reopened with the original “Median 18 ms” reply. A concurrent writer was refused. |

These exits test process loss. They do not simulate device write failures or power cuts.

In the native macOS [paging rehearsal](../../tools/visual-oracle/paging.js) the Command-comma shortcut opened Appearance in Settings and closing it returned focus to the composer. Another migrated chat loaded and decoded a project-local PNG. Opening and closing its viewer returned focus to **Enlarge Pixel** in the same chat. The script focused and clicked the controls. It did not send a native Escape key. Returning to the original chat restored all 23 turns.

### Phase 4 · Gate 15 by history size

The [projection test](../../crates/ion-storage/tests/desktop_pages.rs#L72) reopened a database containing one chat with 1 KiB of answer text per turn. The first read measured the overview plus chat on Linux arm64. The latency columns show 21 subsequent warm reads on each platform. Rendering and JSON serialization were excluded from the timers.

| Stored turns | Returned turns | Chat JSON bytes | Linux process read bytes (`rchar`) | Linux p50 / p95 (µs) | macOS p50 / p95 (µs) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 0 | 101 | 86,048 | 177 / 280 | 131 / 145 |
| 1 | 1 | 1,419 | 102,432 | 247 / 282 | 240 / 307 |
| 10 | 10 | 13,301 | 118,816 | 1,068 / 1,250 | 942 / 1,114 |
| 1,000 | 10 | 13,340 | 147,488 | 1,052 / 1,175 | 1,002 / 1,226 |
| 10,000 | 10 | 13,361 | 155,680 | 1,054 / 1,246 | 1,026 / 1,647 |

The Linux guest reported zero `read_bytes` for all five sizes on the warm filesystem cache. The `rchar` delta includes cached reads and subtracts the initial proc sample length. It measures the test process and cannot establish physical disk traffic. The macOS run returned the same payload sizes. The hosts differ, so use the columns to assess scaling within each run.

### Phase 4 · Gate 15 across projects

The [disk benchmark](../../crates/ion-storage/tests/desktop_pages.rs#L212) held 10,000 turns and 20,000 events constant. One chat contained 9,901 turns and two turns each carried 5,000 activity events. Each project had 100 chats. The 19 additional projects contained chat metadata only. Each case used 21 fresh debug processes and SQLite connections with a warm OS cache.

| Metric | 1 project | 20 projects |
|---|---:|---:|
| Open, p50 / p95 (ms) | 152.523 / 188.734 | 155.134 / 169.021 |
| Overview and chat, p50 / p95 (ms) | 3.226 / 4.022 | 7.315 / 8.268 |
| Combined, p50 / p95 (ms) | 155.734 / 192.756 | 162.212 / 178.238 |
| Process peak RSS, p50 / p95 (bytes) | 8,847,360 / 9,256,960 | 9,863,168 / 10,207,232 |
| SQLite file (bytes) | 18,735,104 | 18,952,192 |
| Growth from empty 327,680-byte database (bytes) | 18,407,424 | 18,624,512 |
| Serialized overview and chat (bytes) | 26,209 | 130,545 |

The overview returned 50 summaries per project. The selected chat returned 10 turns and the latest turn showed 100 activity items. Separate SQLite probes on the 20-project fixture returned 51 sidebar rows, 11 turns and 101 events including lookahead. Each recorded zero full-scan steps and zero sorts. Those counters cover only the isolated seeks. Payload size measures serialized JSON. Physical reads were unmeasured. Timings exclude serialization, rendering and desktop startup.

The [native paging test](../../tools/visual-oracle/paging.js) suppressed one snapshot, delivered a marked copy on focus, then reloaded the unchanged host response. The first test incorrectly expected the sidebar to reset to 50 chats. The host retains loaded pages. The corrected test verified all 54 active rows in order, 23 turns, all 103 Activity entries, focus and disclosure. The maximum measured prepend drift was 0.5 CSS px. The [smoke test](../../tools/visual-oracle/smoke.js) separately kept a newer draft with identical text after a lost acknowledgment.

One macOS debug run recorded 148,537,344 bytes peak host RSS before screenshot capture. The WebView handle arrived 1,404 ms after process start. The scripted interaction took 1,598 ms and finished 3,519 ms after start, including a capture delay. The handle timestamp does not measure first paint. RSS excludes WebKit subprocesses. No speed comparison is inferred.

### Phase 4 · Account refusal and writable recovery

The [account regression](../../src-tauri/src/flows.rs#L45) first reproduced a missing explanation. The live host reported an account mismatch. After a cold reopen, the failed turn had a null error. The writer now stores only the fixed reason `account_unverified` for this failure. Two attempts after the scripted identity change reached authentication only and cleared the full-access grant.

The [macOS WebView rehearsal](../../tools/visual-oracle/account.js) used two simulated accounts. On two cold opens the [failed reply](v3-account-recovery.png) explained the block. Return on **Start empty** focused a blank composer with **With approval**. **New chat** recovered the separate unsent draft. Neither action added a submission or delivered a prompt. The database contained two submissions, one accepted and answered and one refused before prompt delivery. The original source and selected generation stayed unchanged. The check is wired into the macOS pull request and manual migration workflows. Hosted execution and real cross-account continuity remain unverified.

After a [v2 downgrade refusal](../../src-tauri/src/v3_rehearsal.rs#L404), the restored v3 writer changed one title. Two offline opens matched the full expected history, archived chat and original submission receipt. The held primary and old source kept identical bytes. A separate [process interruption test](../../crates/ion-storage/src/v3/recovery.rs#L1330) now verifies the restored edit before and after commit with both Electron and v2 sources. The Linux guest checks below also cover both sources.

The [interrupted-write view](v3-interrupted-report.png) put the warning above the unverified report with Activity collapsed. **Inspect changes** opened the offline guide. The warning remained after retention and the action disappeared. The migrated desktop smoke check passed after the draft changes. The final local workspace run passed 150 tests with six ignored. The projection benchmark ran separately on both platforms. Formatting, strict Clippy, release compilation checks, frontend lint and type checking, desktop visibility checks and workflow lint passed.

**Unresolved test failure.** One parallel run refused the temporary profile during a scripted account test at [send](../../src-tauri/src/flows.rs#L92). The same test passed in isolation and in the full workspace rerun without edits. The [migration guard](../../src-tauri/src/migration_scope.rs) uses one message for several path, sidecar and lock checks. The failing branch is unknown. Test builds now report the send number, failing source line and, for I/O failures, the error kind. The deliberate lock conflict reported `WouldBlock`. This verifies the diagnostic only. The original failure did not identify a lock conflict.

### Phase 4 · Both rollback branches with historical recipients

The original storage, Electron and v2 checks passed. Adding just Electron’s empty recipient lists and default resource limits to the saved turn made all three fail at reverse export. The [shared field check](../../crates/ion-storage/src/v3/rollback.rs#L177) allowed only jobs as nested turn data. The same three fixtures passed after validating recipient records and resolved limits.

| Reader | Before the first v3 write | After compatible edits |
| --- | --- | --- |
| [Electron 0.1.0 desktop](../../tools/rollback-electron.cjs) | Two cold launches showed Original history under Recent and Prior release under Pinned. | Two cold launches showed Release history pinned and Prior release archived with the composer hidden. |
| [v2 storage at 901aac1](../../tests/v2-reader.rs) | Two opens of a copy preserved both chats and the successful receipt. | Two opens preserved the edited role, archived and unpinned second chat, original report and receipt. |

All 104 tracked Electron files matched backup commit `93d2cf9`. Both readers preserved the QA member and Delivery department records and the auto and balanced budgets. The Electron desktop showed the literal prompt. The reader assertions checked recipient identities separately. The [pre-write fixture](../../src-tauri/src/v3_rehearsal.rs#L249) verified revision zero, no new submissions, only finished read-only jobs, no sessions, an empty deletion journal and an empty workspace. Both branches preserved the input bytes. A new v3 submission still prevented downgrade.

All seven rollback checks passed. The workspace passed 149 tests with five ignored before adding the pre-write reader checks. Both expanded oracle commands, formatting, Clippy and targeted lint passed afterward. These are isolated synthetic histories. General recovery after external writes and production cutover remain open.

### Phase 4 · Failed save of an approved chat

Run `cargo test --locked --offline -p ion-lite reviewed_` to exercise the debug host on disposable profiles. A deferred foreign key forces SQLite to reject the commit after the external recovery record advances. Two assertions failed before the host correction.

| Injected failure | Observed cause | Verified after correction |
| --- | --- | --- |
| [First approved send](../../src-tauri/src/v3_rehearsal.rs#L642) | [Save handling](../../src-tauri/src/state.rs#L326) returned `FOREIGN KEY constraint failed` to the caller. | The host reports that no request was sent. No run started and the approval is gone. |
| [Final reply](../../src-tauri/src/v3_rehearsal.rs#L647) | [Finish](../../src-tauri/src/state.rs#L742) removed the run but only updated the visible turn on a successful commit. Its snapshot still said `working`. | The snapshot reports `stopped`, preserves the partial stream and warns against resending. |

All six focused tests passed. In both failure cases the database and revision witness retained their pre-commit bytes. The external record stayed ahead. Retry, two cold reopens and renewal were refused. These are host observations under fault injection. They establish neither the frequency of commit failure in use nor the rendered appearance of the alert.

Before this error-path fix, the [native rehearsal](../../tools/visual-oracle.mjs) completed two separately approved chats on a restored copy. The database, revision witness and external record changed on each reviewed cycle and stayed byte-identical across two cold reopens per chat. In one paired streaming run with GPT-6.3 Astra on low effort, Rust showed the first answer at 7.797 s and finished at 16.097 s. Original Electron showed it at 10.830 s and finished at 18.915 s. Both timings include provider wait.

### Phase 4 · Power interruption during a restored edit

The [Unix crash test](../../crates/ion-storage/src/v3/recovery.rs#L1330) and the [Linux guest rehearsal](../desktop-development.md#disposable-linux-vm-power-cut) now interrupt two transactions. The first activates the restored database. The second edits a previously pinned chat after closing and reopening the restored writer. The test checks the entire expected history, the revision and the admission epoch, independently of the interrupted database.

Across the Electron and SQLite v2 runs, all 24 verification boots passed on Linux arm64 with SQLite 3.50.2 and disposable ext4 disks. The controller stopped only the guest process and kept each original disk image. Each row used three independent copies per source, including one that withheld each participant journal in turn.

| Interruption | Verified outcome | Electron boots | SQLite v2 boots |
| --- | --- | ---: | ---: |
| Before handoff commit | Two opens refused and preserved the nine files. | 3/3 | 3/3 |
| After handoff commit | Original title and pin, revision 2 and a fresh epoch stable across two opens. | 3/3 | 3/3 |
| Before edit commit | Two opens refused and preserved the nine files. | 3/3 | 3/3 |
| After edit commit | New title, archived and unpinned state, revision 3 and the unchanged restored epoch across two opens. | 3/3 | 3/3 |

Each case refused the wrong proof, a different deletion head and a missing journal without consuming the remaining evidence. Local storage tests passed 90 with two ignored benchmarks. Formatting and strict storage Clippy passed. These checks cover one virtual storage configuration. Physical power loss and general writable recovery remain open.

### Phase 4 · Post-write rollback with worker reports

The [Electron fixture](../../src-tauri/src/v3_rehearsal.rs#L277) and [SQLite v2 fixture](../../src-tauri/src/v3_rehearsal.rs#L404) now contain a completed read-only assignment. After migration the roster role changed from **Check** to **Verify releases**. Both archived readers preserved **Check** on the assignment and **Three checks passed** as its report on two cold opens. The [original Electron desktop](../../tools/rollback-electron.cjs) showed the saved assignment and report after explicit expansion. Activity started collapsed. The [pinned v2 reader](../../tests/v2-reader.rs) also read the original Chief receipt on both opens. Candidate bytes stayed unchanged.

The [seven rollback checks](../../crates/ion-storage/src/v3/rollback.rs) passed. Contradictory access flags prevented activation without changing the source. A missing, mismatched or unsuccessful v2 job receipt prevented publication. A changed report or actor snapshot also blocked export. The [supported subset](migration.md#post-write-rehearsal-scope) excludes general write history and new v3 submissions. These offline checks did not invoke a model.

The first workspace run stopped when the scripted ACP agent disconnected before the intended dispatch interruption. The isolated test passed, then the workspace rerun passed 147 tests with five ignored. Three additional desktop test runs passed 33 tests each with two ignored. The initial disconnect remains unexplained. Formatting, Clippy, release compilation, frontend lint and type checks, visibility and workflow lint passed locally.

### Phase 4 · Account changes and interrupted work

**Account check.** The [desktop regression](../../src-tauri/src/flows.rs#L45) starts with a closed v2 chat and migrates it into a disposable v3 home. Before the fix, switching the scripted account let the classifier see the next prompt before the Chief refused to resume. The host now binds routing and new roles to the known chat account. With the original account the session loaded and an unrelated classifier failure still allowed the Chief to answer. With a different account the adapter saw only an authentication check. The turn failed locally and the cached full-access decision was cleared. The transcript survived two cold opens. After restart a fresh request omitted all previous prompts and the old session ID.

These were synthetic accounts. Cold opens still discard live bindings. Live cross-account continuity, explicit handoff and durable resume remain open. The earlier real-model comparisons below used one account.

**Interrupted work.** A scripted worker exited after writing a file. The Rust host immediately marked the outcome pending. The [terminal review](../desktop-development.md#inspect-an-interrupted-file-effect) rejected a pipe, lock contention and file replacement with identical bytes. Cancellation preserved the pending case. Explicit retention kept the outcome unknown. Nonempty custody failed before activation or journal creation. An unsigned macOS arm64 bundle refused both debug commands without opening a profile. This checks command refusal only. A subsequent native check confirmed the warning precedes the report in both states.

**Power interruption.** A second Linux arm64 guest run interrupted the joint commit before and after the commit point. All three independent disk copies per cut passed. This covers virtual storage only.

**Local verification.** The workspace suite passed 146 Rust tests with five ignored. The separately run offline Electron 0.1.0 oracle matched 16 project commands and resulting states. Its archived server read the compatible export twice and the exporter refused an incompatible rollback. The archived v2 reader also passed both opens. Formatting, Clippy, release compilation, frontend lint, visibility, type checks and workflow lint passed locally.

### Dispatch and recovery checks · 20 December 2026

The Rust host started a fresh migrated sandbox per interruption. The [offline fixture](../../src-tauri/src/v3_rehearsal.rs#L1158) used an exclusive file creation. The [live runs](../desktop-development.md#rehearse-a-migrated-v3-desktop) used read-only Codex workers from Revenue and Reliability. Two offline starts returned the original submission after each live interruption. The revision advanced once for recovery. Neither startup launched another worker or changed the input files.

| Interrupted point | Durable outcome after recovery | Evidence |
| --- | --- | --- |
| Dispatch saved before any launch | Cancelled with the two original job IDs. Late launch refused. | Scripted and live. The cancelled live batch passed checkpoint, restore and cold edit checks. |
| File written before report | Unknown with stopped jobs. A duplicate could not repeat the write. | Scripted writer. |
| Worker returned before host committed the report | Unknown, with no fabricated report. | Scripted and live. Explicit absence inspection also rejected a reappearing file and a dangling symlink. |
| Reports committed before Chief received the reply | Stopped parent turn, succeeded operation, same two reports and durable result references. | Scripted and live. Both live reports matched the independent calculation. |
| Worker alone exited after a write | Partial turn, failed job and skipped review. The unknown effect blocked deletion and checkpoint. | Scripted. Before the fix a failed writable job incorrectly produced a settled failure receipt. |

The full team run returned **59,578 adjusted cents** on both hosts. Research reported 29 posted rows totalling 73,710 cents. QA found 14 outages totalling 346 minutes. The running app and model together contributed to these sequential GPT-6.3 Astra low-effort measurements on macOS arm64. Each value represents one run per app. The probes sampled rendered text while the windows were visible.

| Probe | Migrated Rust | Original Electron |
| --- | ---: | ---: |
| Team first worker text | 15.678 s | 27.742 s |
| Team completion | 27.111 s | 32.176 s |
| Stream first answer | 7.295 s | 10.998 s |
| Stream completion | 15.445 s | 18.665 s |
| Visible updates over 1,887 characters | 30 | 19 |
| Median / p95 update gaps | 316 / 367 ms | 400 / 418 ms |

The first recovery UI run detected an older staged frontend that inherited saved model settings. After rebuilding, both approved chats required fresh model and effort selections even after leaving and returning to New chat. Both chats passed two read-only reopens each. The oracle now compares copied public files and combined CSS before launch. The transformed HTML and TypeScript outputs still require the documented preparation command.

An earlier ARM64 Linux guest run cut power to the VM at each initial handoff commit boundary and passed all six checks on independent disk copies. The host stayed online.

That local workspace run passed 143 Rust tests and ignored five. The external command oracle matched all 16 commands and states. Electron reopened the compatible export twice and refused an incompatible rollback. The five focused storage dispatch tests caught four selected mutations to cancellation and result sealing. The stale-frontend check rejected a modified copy of `ui/dist/app.js` in a separate sandbox. Formatting, workspace Clippy, release compilation, frontend lint, visibility, type checks, workflow lint and the archived v2 reader passed locally.

### Phase 4 writable recovery and fault injection

**Remaining migration work.** Prove recovery across the remaining write and publication boundaries, including power interruption on representative storage. Preserve trusted recovery records independently through retention and deletion. Reconcile interrupted external changes and explain unresolved work in the desktop. Finish the reverse exports and account-change checks in the phase table. Signed installation and rollback qualification belong to Phase 5. Phase 6 is outside this delivery.

The [interrupted dispatch rehearsal](../../src-tauri/src/v3_rehearsal.rs#L1158) stopped the Rust host after a scripted worker wrote a file and before it returned a result. Two startups recovered the same receipt and stopped jobs. After explicit inspection, two previews and two offline opens following simulated primary loss kept the original unknown outcome and unchanged file. A duplicate request launched no worker. This covers one selected file in a private debug workspace. General reconciliation and user-facing recovery remain open.

On 20 December 2026 the macOS arm64 debug build restored a disposable generation after loss of its main database. The original source, detached primary and immutable checkpoint remained separate. The [recovery writer](../../crates/ion-storage/src/v3/recovery.rs) allows chat metadata edits only. It cannot send a prompt or reconnect a session. The root witness survives loss of the restored directory and blocks a second restore. Missing evidence, a reappearing primary, an unknown revision and divergent history all require investigation.

| Check | Observed outcome |
| --- | --- |
| [Fault injection](testing.md#debug-recovery-and-power-faults) | Two torn 512-byte sectors recovered with intact journals. Removing either journal blocked split revisions. Killing a writer with both files journaled retained the prior chat edit across two opens. Exclusive rename and directory sync failures never selected a partial candidate. |
| [Desktop](ui-ux.md#calling-an-ion-or-a-department) | Moved Engineering from Performance to Delivery, reopened both department descriptions and checked the SQLite membership rows after restart. Verified two cold previews, a title and pin edit and a separate cold writer reopen. Activity stayed collapsed. |
| [Bounded history](../desktop-development.md#v3-history-paging) | Native paging covered 54 active and 54 archived chats, 23 turns, 103 activities and 53 search matches. Scroll drift was 0.5 px. In 21 warm debug samples with 10,000 turns the overview and latest ten took 1.932 ms median and 2.499 ms p95. Full reconstruction took 1,345.838 ms median and 1,595.254 ms p95. These projection timings exclude disk, rendering and model latency. |

The [private custody probe](../../crates/ion-storage/src/v3/recovery/custody.rs) rejected missing evidence and reopened without the checkpoint after handoff. Explicit retry after interrupted publication rechecked all 13 tables and refused a changed inactive candidate. The [reviewed recovery test](../../src-tauri/src/v3_rehearsal.rs) rejected the previous admission epoch, changed prompts, a nonempty workspace and a replacement directory. A fresh admitted turn interrupted before completion reopened as stopped. Retrying its receipt launched no work.

A Unix child process stopped immediately before and immediately after SQLite removed the joint commit’s super-journal. Before removal, repeated opens refused and preserved nine checked files. After removal, two cold reopens verified one committed generation and the same fresh epoch without repeating the handoff. With either participant journal missing, both restore and reopen refused on both sides of the boundary. An incorrect proof could not consume the surviving files. Physical power loss remains untested.

A [disposable Linux VM](../desktop-development.md#disposable-linux-vm-power-cut) repeated both interruptions on separate 96 MiB ext4 disks with SQLite 3.50.2, ARM64 LinuxKit 6.12.76 and Apple Virtualization on macOS arm64. The data disk used virtio block, uncached host I/O and full synchronization. The host retained the expected history digest, original epoch and a seal covering the interruption point, checkpoint proof, deletion head and input files. At the serial marker the host killed the VM process without a guest shutdown. It preserved both images before mounting copies.

All six verification boots for the initial handoff passed. Two independent clones per boundary checked recovery without removing journals. Before commit the app refused twice and preserved the nine files. After commit two reopens matched the expected history and the same fresh epoch. Wrong proofs and mismatched deletion heads failed without consuming evidence. A third clone per boundary tested each missing journal separately. This covers the restore handoff on one virtual storage configuration. Physical power loss remains open.

A simulated lost task page reproduced a silent data-loss bug after an acknowledged title edit. Restoring a single previous SQLite leaf kept the new revision and passed SQLite integrity checks, yet the original metadata seal accepted the older title. The [fixed writer](../../crates/ion-storage/src/v3/recovery.rs) now verifies every column in all 13 tables, including the revision and mutable metadata, and refreshes the witness atomically on edits. Two opens refused the stale page without changing it. The acknowledged copy reopened cleanly.

The [disconnected native desktop](v3-recovered-offline.png) opened the committed history twice after detaching the Electron source, project directory and checkpoint. The host retained the deletion journal and both profile locks, pinned a verified SQLite snapshot and omitted provider launch configuration. The [restart probe](../../tools/visual-oracle/restart.js) revisited five chats, including a stopped request and a denied approval, expanded a saved Engineering report and collapsed it again. Enter left recovered history unchanged. Database, witness, held primary, source and fixture delivery log bytes matched. This runs as part of the migrated smoke test. Hosted CI is pending.

[SQLite v1 and v2 fixtures](../../crates/ion-storage/tests/v3_writable.rs) retained a new chat edit, an imported worker report and a stopped turn through both previews and two offline views. The v2 host test also recovered the new v3 receipt’s chat after the older format refused it. A synthetic Harbor workspace with two existing native chats exercised the separately authorized fresh send. The host rejected an altered workspace immediately before delivery, and both reviewed desktop reopens pinned read-only snapshots after settling interrupted work.

The reviewed writer verifies and updates the full seal in one SQLite transaction with each durable write. A test changed the prompt, chat title and final event independently and flipped a byte of the immutable receipt digest on a closed database. The host refused the modified generations. A replay lookup or subsequent edit could not endorse the changed live rows.

The independent [custody head](../../crates/ion-storage/src/v3/recovery/custody.rs) now records the latest reviewed seal digest. Replacing the database and matching witness together with the prior chat generation blocked reopening and approval renewal. Replacing only the custody head also blocked access. A deferred foreign key violation forced a commit failure after custody advanced. The app held that generation for inspection. This preserves safety at the cost of availability during a failed commit. Coordinated rollback of all copies remains outside the local guarantee.

#### Disk and memory measurements

Each row uses 21 fresh debug processes with warm OS caches on Apple M1. The [benchmark](../../crates/ion-storage/tests/desktop_pages.rs) uses 100 chats. The larger fixture concentrates 9,901 turns in one chat. Times are median / p95 in milliseconds. Peak RSS is in decimal MB.

| Turns | Database open | Overview and chat | Combined | Peak RSS | Growth in bytes | First page JSON in bytes |
| --- | --- | --- | --- | --- | --- | --- |
| 1,000 | 74.954 / 78.782 | 4.881 / 5.205 | 79.798 / 83.509 | 9.24 / 9.29 | 2,703,360 | 26,088 |
| 10,000 | 328.738 / 363.273 | 4.945 / 5.562 | 333.783 / 369.139 | 9.22 / 9.31 | 18,407,424 | 26,209 |

Opening the larger database dominated the measured delay. The bounded read stayed near five milliseconds. These runs exclude the WebView, rendering and model latency. The manual workflow has yet to run on hosted runners.

A separate paired run kept all integrity and foreign key checks enabled. Compiling just the bundled SQLite dependency at optimization level 2 in the development profile cut the 10,000-turn open median / p95 from 309.045 / 335.572 ms to 138.112 / 142.693 ms across 21 samples per configuration. Combined open and bounded read fell from 313.580 / 340.349 ms to 141.029 / 145.610 ms. Median process peak RSS rose from 8.98 to 9.14 MB. Release compilation is unchanged.

#### Live model runs with writable recovery

GPT-6.3 Astra at low effort used synthetic prompts and isolated profiles. The migrated app verified recovery offline after each completed workload. Values are seconds from Send to first final text and completion. Samples include model wait and varying machine load.

| Workload | Electron 0.1.0 | Migrated Rust v3 |
| --- | --- | --- |
| 32-sentence stream | 10.972 / 19.845, 14 updates | 7.511 / 15.661, 26 updates. Repeat 10.561 / 18.728, 32 updates. |
| Demand and Resilience | Correct totals, partial turn with incomplete review. Retry timed out at the picker. No passing timing. | 26.228 / 26.312 and 25.937 / 26.037. Peak 492, surviving capacity 369, spare capacity 1,353. Both runs overlapped workers. |
| Revenue and Reliability | No new paired sample | 28.846 / 29.145. Correct 59,578 adjusted cents with 12.712 seconds of worker overlap. |

A later recovery comparison measured Electron at 9.566 / 18.050 seconds with 21 updates. Rust measured 8.511 / 16.361 with 27 updates and 7.826 / 15.960 with 29 updates. In the latter run the first Chief chunk arrived at 7.786 seconds. The 40 ms difference to first visible text spans host and renderer clocks. Both Rust runs then sent a separate arithmetic question from the reviewed restored generation. Both returned 846 and reopened with two chats and collapsed Activity. The second probe also verified unchanged database bytes across reopen. No tool actions or jobs were recorded. These runs cannot establish a stable speedup.

A separate live v3 test created Performance, selected its custom Latency Analyst and verified a read-only assignment against a synthetic file. The department description and member were visible but locked during the task. The result, membership, saved role and department attribution survived restart. The renderer opened Activity only after the test selected its disclosure.

With the two-reopen probe and full reviewed seal, a paired 32-sentence run measured 7.814 / 16.045 seconds for Rust and 9.064 / 17.546 for Electron. The median visible update gap was 300 ms across 36 Rust updates and 401 ms across 20 Electron updates. A Rust rerun after journal preflight changes measured 7.628 / 16.695 seconds with 32 updates. The two independent chats survived both cold reopens with unchanged completed database bytes, one additional receipt, three distinct admission epochs and no recorded tool activity. The archived graphical Electron reader opened the compatible export twice and refused incompatible work.

The Revenue and Reliability rerun used the same live model and two read-only workers in each app. The first Rust attempt stopped with Activity open during dispatch. The cause was unresolved. The probe now distinguishes a summary click from other openings and rejects either. On retry Activity stayed closed, the workers overlapped for 11.942 s, and the saved reports matched 29 postings, 73,710 net cents, 14 outage runs and 346 down minutes. Chief showed commentary at 6.590 s, final text at 31.454 s and completed at 31.705 s with 59,578 adjusted cents. Cold recovery checks passed. Electron returned the same answer and both workers finished, but its review remained incomplete and the turn was partial. There is no passing paired timing for this workload.

The next 32-sentence comparison measured 8.596 / 16.728 s for Rust (30 updates, 316 ms median gap) and 9.566 / 17.650 s for Electron (21 updates, 400 ms median gap). A Rust rerun with the additional delivery check and concurrent local verification measured 10.661 / 18.794 s (31 updates, 300 ms median gap). First Chief data arrived at 8.557 and 10.622 s respectively. The trace and UI use different clock origins, so subtraction cannot isolate rendering latency. The streamed prompt precedes recovery. Both approved follow-ups returned 846 and survived two cold reopens. Provider delay and machine load varied, so these runs cannot establish a consistent speedup.

After tightening reviewed ACP handling, the same stream measured 7.359 / 15.526 s with 27 updates on Rust and 9.026 / 17.510 s with 21 updates on Electron. Median visible gaps were 300 and 400 ms respectively. The Rust Chief recorded the first chunk at 7.319 s. Both apps displayed 1,887 characters. The fresh reviewed chat and original receipt survived two cold reopens with no recorded tool activity. The sample includes provider latency.

The two-approval run measured 8.495 / 17.711 s on Rust and 9.796 / 19.079 s on Electron, with 28 and 21 visible updates. A Rust repeat with stricter read-only status checks measured 7.863 / 16.013 s. In both Rust exercises, separate approvals produced **846** and **584** after the original stream. Each reviewed chat survived two cold reopens. The runner verified three chats, preserved prior receipts, four distinct admission epochs, collapsed Activity and no tool events, jobs, operations or persisted sessions. This evidence covers synthetic no-tool work in an empty workspace.

#### Local verification for writable recovery

- After adding interrupted dispatch recovery, 142 Rust tests passed and five were ignored. Workspace Clippy, release storage Clippy, release compilation checks, UI visibility, lint, type checking, workflow lint and the archived v2 reader passed locally. The first inspection mutation run caught 16 of 17. A focused test now swaps in an identical file between hashing and the final identity check. The single surviving mutation was caught on rerun. The scheduled recovery selection now lists 61 mutations across the writer, custody and inspection paths.

- 140 Rust tests passed with five optional checks ignored by the default command. This count excludes two nested child-process reports. The separate account-free ACP handshake passed with Codex CLI 0.178.0 in a clean home. An explicit path to a nonexistent Codex home failed initialization. Creating that directory with private permissions and repeating the check passed. The archived Electron reader and pinned v2 reader each checked two cold opens. All 16 project command comparisons matched.
- Local macOS workspace LCOV included the desktop host and SQLite recovery. Relative to `901aac1`, 8,559 of 9,091 instrumented changed lines under Rust source directories ran (94.15%). This includes instrumented tests. The test-only `paged_tests.rs` file had no LCOV records. Hosted Linux coverage and UI coverage remain unverified.
- Workspace formatting, strict Clippy, release compilation, UI type checking, lint, visibility checks, workflow syntax and whitespace checks passed. The native comparison generated 14 light and dark results. The Team screens intentionally differ from Electron where they show the department count, persistent edit pencil and typed recipient labels.
- [Reviewed ACP](../../crates/ion-acp/src/lib.rs) now stops on an active permission request before an approval callback can run. Scripted permission and tool events produced stopped turns after restart, retained their submission receipts and did not replay or modify the synthetic workspace.
- The fresh Rust [Team](v3-team-collapsed.png) capture showed one Performance avatar and three Delivery avatars after restart. Compared with the saved v3 reference, both department rows matched exactly in the 244 × 90 region starting at y = 240. The full sidebar differed at 140 pixels in the two individual Ion rows.
- A local unsigned macOS ARM64 bundle rejected recovery twice on each extracted fixture after ext4 journal replay. The 27 precommit and 26 postcommit files and directories retained their contents and paths. No v2 fallback appeared. The [package smoke test](../../tools/package-smoke.mjs) also rejected partial and full debug requests with a clean home, including a previous epoch alone and a complete renewal. Normal startup initialized the bundled ACP adapter and preserved a project through two launches. This tests refusal and ordinary v2 startup only.
- The eight additional custody mutations in the scheduled selection were all caught locally. One instrumented run of `exclusive_checkpoint_and_verified_pair` failed to acquire a lock. A full coverage rerun and 30 consecutive runs of the four custody tests passed without modifying the locking rules. The source of the intermittent failure remains unresolved.
- Dispatch and legacy session import completed 10,000 fuzz cases each. A targeted follow-up caught all 10 selected custody mutations. The restored writer and materialization tests initially caught 23 of 24. A new check removes just the restored database while retaining the marker and witness, then requires a hold before SQLite can open the pair. The rerun caught 24 of 24. After adding the full metadata seal and updating the scheduled selection, the combined run caught all 36 selected mutations. The earlier writer and restore mutation run caught 15 of 15 after adding a deletion before capture as well as a deletion after it. The first run with a zero watermark missed a change from subtraction to addition. A loaded baseline also exposed a short deadline for starting the child process. The test now allows 30 seconds to observe the journals and still requires the blocked commit before killing the writer.

Physical power interruption during commit, durable independent custody of trust records, workspace effect reconciliation and signed recovery packages remain open. No installed profile was switched.

### Earlier Phase 4 rollback and recovery

Local macOS arm64 debug tests on 20 December 2026 used disposable profiles on `codex/ion-lite-tauri`. The archived Electron source and earlier Rust reader stayed outside the checkout. The default writer remains SQLite v2.

| Case | Local evidence | Scope |
| --- | --- | --- |
| [Electron 0.1.0](../../tests/rollback-oracle.mjs) | The actual desktop at `93d2cf9` read two independent copies. A changed role, renamed pinned chat, second archived chat, cleared pin, original prompts and answers and closed Activity passed. | Strict metadata changes on an existing simple history. The legacy app rewrites files, so only copies are opened. |
| [Earlier SQLite v2](../../tests/v2-rollback-oracle.mjs) | Built the reader from `901aac1` offline. Two cold opens matched the expected history and left the database bytes unchanged. The current desktop v2 reader also reopened the export twice. | The earlier reader ignores migration markers. Exclusive directory publication now prevents partial destinations. V1 reverse export remains unsupported. |
| [Refusal and recovery](../../src-tauri/src/v3_rehearsal.rs) | Both downgrade paths rejected a new v3 submission. With the migrated v2 profile and source moved aside, the v3 preview still displayed the original answer and stopped request twice. | The current v3 database remains authoritative. No new writer or session is started from a backup. |
| [Snapshot](../../crates/ion-storage/src/v3/recovery.rs) | Compared all 13 tables. Verified two jobs, two evidence rows, the submission, operation outcome, inactive session, rotated admission epoch and blocked writes. Tampered bytes, expired proof, missing or truncated journal, wrong seal and stale views were refused. | The reader copies the checkpoint into memory for offline verification. Normal history paging is separate. |
| [Deletion](../../crates/ion-storage/src/v3/deletion.rs) | Deleted one chat after capture. A previously open preview could no longer read it. Reopening with the latest head excluded it while keeping the other project readable. A divergent journal prefix was refused. | The test parent retains trust material independently of the files. It cannot provide durable custody after the parent exits. |

#### Live model and recovery checks

The same signed-in GPT-6.3 Astra runtime at low effort ran against disposable synthetic fixtures. Timings are seconds from Send to first final text and completion. Early department commentary is excluded from first final text.

| Workload | Electron first / complete | Migrated v3 first / complete | Observation |
| --- | --- | --- | --- |
| 32-sentence stream | 9.189 / 18.072 | 7.030 / 15.180 | Exact answer on both hosts. Electron showed 21 updates, v3 showed 32. Median visible gaps were 400 and 316 ms. |
| Demand and Resilience | 30.260 / 30.260 | 28.369 / 29.253 | Both returned peak 492, surviving capacity 369 and spare capacity 1,353. Worker overlap measured 10.754 and 12.328 seconds. |
| Revenue and Reliability | No passing timing | 28.943 / 29.209 and 27.282 / 27.565 | Both v3 runs returned 29 postings, net 73,710, 14 outage runs, 346 down minutes and 59,578 adjusted cents. Electron opened Activity without input on both attempts. |

The initial v3 comparison runs verified two separate in-memory recovery reads. The final ledger run additionally used two cold processes, each receiving the external digest and deletion head from the parent. Both compared the whole display history with the active generation offline. A WebKit repeat timed out while selecting Revenue before Send. SQLite showed both departments and zero turns. The driver now waits for dialog closure and a frame before typing. The rerun passed. The number of samples is small and includes provider delay. No application-only speedup follows.

#### Phase 4 verification

The workspace passed 124 Rust tests with four opt-in checks excluded from the default command. The archived readers, 16 project command comparisons, migrated smoke, cold restart, lost reply, paging, strict Clippy, release check, typecheck, lint and workflow syntax were checked locally. Dispatch and legacy session import completed 10,000 fuzz cases each. The final targeted recovery and rollback mutation run caught 26 of 26. Hosted CI, power loss during publication, signed packages, writable recovery cutover and recovery of external workspace effects remain open.

### Earlier Phase 4 desktop results

Local macOS arm64 debug checks on 20 December 2026 used temporary projects and a frozen synthetic source. Installed profiles were excluded. The original Electron 0.1.0 at `93d2cf9` remained outside the checkout. Release builds still use v2.

| Gate | Result | Remaining limit |
| --- | --- | --- |
| 12 · Cutover | Replacing a stamped database with either a pre-write or older post-write copy failed with the current [revision witness](migration.md#detecting-a-stale-generation). Tests rejected missing, corrupt and altered witness schemas and checked failed writes. A child process exited after flushing uncommitted changes. Both hot journals rolled back on reopening. An injected unknown super-journal put recovery on hold. | Restoring the matching witness with the entire sandbox is outside this check. New debug imports only. |
| 13 · Restore | A role edit survived a cold v3 reopen. The [original app](../../tests/rollback-oracle.mjs) opened the new candidate twice, displayed the original prompt and answer, and preserved the bytes. A changed input, missing or damaged journal, existing target and new v3 submission blocked export. The admitted turn remained readable after restart. | Only a strict Electron subset with an empty verified deletion journal. General downgrade, external effects and signed builds remain open. |
| 14 · UI | [Native history](v3-paged-history.png) covered 54 active and 54 archived chats, 23 turns, 103 Activity entries and 53 search matches. Prepending moved the anchor at most 0.5 CSS px. A delayed reply was ignored. Opening New chat then returning left Activity closed. Reads left revision zero intact. | Compared 14 light and dark views with the Electron references. Mean absolute RGB differences ranged from 0.70 to 6.53, highest at compact width. Pixel parity is open. |
| 15 · Reads | [10,000-turn fixture](../../crates/ion-storage/tests/desktop_pages.rs) with 100 chats and 1 KiB of answer text per turn. The overview plus first 10 turns serialized to 18,582 bytes versus 12,936,825 bytes for full reconstruction. | Page size limits rows. Large reports, accumulated pages, sparse searches and full integrity checks can still be expensive. |

The 21 warm in-memory debug samples measured 1.729 ms median and 1.772 ms p95 for the overview plus first chat. The full projection took 1,379.855 ms median and 1,609.096 ms p95. This repeat ran after the other local checks stopped. It excludes disk, serialization, IPC, rendering and model latency. The two paths fetch different amounts of data.

In a separate fresh-v3 simulated stream, the native smoothness driver measured 193 frame intervals with a 17 ms median, 22 ms p95 and 35 ms maximum. The reading position stayed fixed and Stop took 228 ms. This single local run does not establish a performance budget.

#### Live model comparisons

Both hosts ran GPT-6.3 Astra at low effort with the same signed-in CLI and task fixtures. The 32-sentence [stream](../../tools/visual-oracle/live-stream.js) and [capacity task](../../tools/visual-oracle/team-workload.mjs) used foreground native windows. Times start at Send and include routing, provider delay and rendering.

| Workload | Electron first final / complete | Migrated v3 first final / complete |
| --- | --- | --- |
| 32-sentence stream | 10.155 / 18.234 s | 8.377 / 15.211 s |
| Demand and Resilience, first successful pair | 86.943 / 86.943 s | 30.585 / 30.634 s |
| Demand and Resilience, repeat | 35.088 / 35.088 s | 25.735 / 25.851 s |

The first Electron team attempt failed when Activity opened without input. The table retains its successful retry. Both successful pairs had overlapping Research and QA work, with peak 492, surviving capacity 369 and spare capacity 1,353. V3 displayed early commentary at 4.285 and 4.585 seconds. The repeat exercised the new witness, added after the initial live runs.

The stream matched the required answer on both hosts. Electron showed 20 updates with a 400 ms median gap and v3 showed 28 with a 284 ms median gap. The v3 Chief trace recorded its first chunk at 8.338 seconds from process start, while the renderer measured 8.377 seconds from Send. Those clocks have different origins. These few observations cannot isolate a SQLite speedup.

#### Local verification

The workspace passed 118 Rust tests. Four opt-in checks passed separately, covering the archived reader, ACP handshake and two history benchmarks. All 16 Electron command comparisons matched. Native smoke covered stop, permission denial, Engineering dispatch, a lost acknowledgement, retry, newer draft and restart. Default v2 and fresh v3 smoke passed too.

Dispatch and session import each completed 10,000 fuzz cases. Tests caught all 13 selected paging and export mutations. The activation run caught 32 of 34. Two survivors led to explicit seal prefix validation and a final source check in the publication branch. The focused rerun caught all seven affected mutations. Both additional journal guard mutations were caught. Formatting, strict Clippy, release compilation, typecheck, lint and workflow syntax checks passed locally. These are targeted checks. Hosted CI and signed installation were not run.

### Earlier migrated desktop · 20 December 2026

The [native rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop) used a debug build on macOS arm64 and a synthetic Electron 0.1.0-format source. It never selected an installed profile. The original Electron server reopened a separate copy with the same four-member roster and archived reply. All 16 independent project command comparisons passed.

| Check | Local evidence | Remaining limit |
| --- | --- | --- |
| Source and recovery | SQLite v1 and v2 histories reopened twice with interrupted work stopped. The desktop verified 11 old v2 turns, opened a separate pre-write fallback copy, appended turn 12 to v3 and reopened twice. Receipt replay launched no second run. | The fallback uses the current v2 reader. Reverse export and recovery in a signed earlier binary remain open. |
| Native UI | Chat, stop, permission denial, read-only Engineering dispatch, retry, newer draft preservation and cold history passed. The [old reply after restart](v3-reopened-history.png) was readable. Activity stayed collapsed until explicitly opened. | A lost acknowledgement was injected after the native commit. This does not simulate loss of the renderer process. The 14 fresh-profile reference views still have visible differences, especially at compact width. |
| Local reads | [Projection benchmark](../../crates/ion-storage/tests/desktop_pages.rs) with 100 tasks and 10,000 turns. Across 21 warm in-memory samples, 50 sidebar rows plus 10 turns and their events took 302 µs median and 367 µs p95. Full reconstruction took 359 ms median and 372 ms p95. | Different amounts of data. No disk, serialization or rendering time included. This earlier desktop build still reconstructed the full snapshot. |

#### Verification and failures

- The final local Rust workspace run passed 105 tests. Three opt-in checks passed separately, covering the isolated adapter handshake, desktop history timing and v3 page reads. Formatting, strict Clippy, release compilation, TypeScript, lint and workflow syntax passed locally. No hosted workflow was invoked.
- The eight additional custody mutations in the scheduled selection were all caught locally. One instrumented run of `exclusive_checkpoint_and_verified_pair` failed to acquire a lock. A full coverage rerun and 30 consecutive runs of the four custody tests passed without modifying the locking rules. The source of the intermittent failure remains unresolved.
- Dispatch and legacy session import completed 10,000 fuzz inputs each. The initial storage mutation run caught 45 of 47, with one unbuildable mutation and one surviving change to a partial seal check. After simplifying the source guard and testing both invalid and valid partial seals, all 20 selected activation mutations were caught. The other 26 selected storage mutations passed in the first run. This selection covers specific guards only.
- An early test counter missed a JSON-quoted routing prompt. After correcting it, the smoke test verified exactly one router call and one Chief call. Two rapid cold launches then timed out after admission. A diagnostic run showed a hidden WebKit document with a completed native turn but a stale sidebar. The [desktop bridge](../../ui/shared/desktop.ts) now coalesces hidden updates on a 250 ms timer and refreshes on visibility changes. The [visibility regression](../../tests/desktop-visibility.mjs) passed. Two consecutive migrated rehearsals completed all three launches, including read-only history at revision zero. Fresh v3 and default v2 smoke also passed.

#### Live comparison after migration

One matched pair per task, recorded before the later background refresh and generation-lock changes. Both hosts used the same signed-in Codex executable, GPT-6.3 Astra at low effort and identical synthetic workloads. The original Electron 0.1.0 ran first. Both team runs kept worker reports closed. Timings start at Send and include provider variability.

| Workload | Original Electron | Migrated debug desktop | Result |
| --- | --- | --- | --- |
| 32-sentence stream | First answer 10.672 s, done 19.149 s, 20 updates | First answer 9.077 s, done 17.294 s, 29 updates | Both matched 1,887 characters. Median visible update gap was 400 ms and 316 ms respectively. |
| Demand and Resilience | First final answer 29.711 s, done 30.527 s | First final answer 28.027 s, done 28.077 s | Both returned peak 492, surviving capacity 369 and spare 1,353. Both recorded overlapping Research and QA work. |

V3 recorded the first Chief stream chunk at 9.044 s and displayed the answer at 9.077 s. The interval includes delivery and rendering. The team run showed early commentary at 4.344 s. Only the final answer is compared above. This sample cannot establish a storage speedup.

After the final lock and background refresh changes, `--v3 --migrate --live` returned the expected arithmetic answer and delegated one read-only file check to Engineering. The UI showed the expected file value. SQLite retained two completed turns and one successful, read-only job with that value. This separate functional check has no paired timing result.

### Fresh desktop sandbox · 20 December 2026

Working tree based on `901aac1`, macOS arm64, Tauri debug build. The [desktop writer](../../crates/ion-storage/src/v3/desktop.rs) stores the roster, turn receipts, dispatch graph, worker reports and final replies. An explicit [sandbox profile](../../crates/ion-storage/src/v3/desktop_profile.rs) owns the lock. The [reader](../../crates/ion-storage/src/v3/desktop_read.rs) rebuilds local history in one read transaction. No personal profile was migrated.

- 96 workspace tests passed with two opt-in tests omitted from this run. Formatting, strict Clippy, release compilation checks, TypeScript, lint and workflow syntax passed locally. The two fuzz targets ran 10,000 inputs each and the weekly selection caught 26 storage mutations. Neither figure measures coverage of every desktop path.
- The external Electron 0.1.0 command oracle matched all 16 core cases. Native v3 smoke passed chat, stop, permission, denial, dispatch, explicit Activity expansion and cold reopen. All 100 synthetic stream chunks arrived with 12 ms median and 20 ms p95 delay. A separate scrolling run measured zero pixels of drift and 233 ms to stop. One earlier stream harness run timed out at new chat before submitting.
- The 14 reference views have visible pixel differences against Electron. Mean absolute RGB differences ranged from 0.70 to 6.53 on the 0–255 scale, highest on compact views. The collapsed Activity summary intentionally hides action counts and assignment details. The test driver uses synthetic snapshots for some views.

#### Live Codex comparison

Same bundled Codex executable, GPT-6.3 Astra, low effort, synthetic project files. Each row represents one successful run per host where available. Times start at Send and include routing, provider and display waits. They do not isolate SQLite costs.

| Workload | Original Electron | V3 desktop | Observed outcome |
|---|---|---|---|
| 32 sentences | 32.69 s first answer and completion, one visible update | 7.12 s first answer, 15.20 s complete, 29 updates | Both matched all 1,887 characters. |
| Demand and Resilience | 29.49 s first final answer, 30.69 s complete | 26.89 s first final answer, 27.23 s complete | Both reported peak 492, surviving capacity 369 and spare 1,353. An earlier Electron attempt missed visible overlap despite overlapping stored job times. |
| Revenue and Reliability | Two attempts saved as partial despite correct reports | 27.60 s complete with reports open, 25.51 s in the separate [collapsed run](v3-activity-collapsed.png) | Both returned 59,578 adjusted cents. No qualifying Electron timing pair. |

The initial comparison opened worker reports in both apps. The revised live probe preserves collapsed Activity and reads worker data without opening reports. The dedicated UI smoke still explicitly operates the disclosure. Additional runs are needed before attributing any timing change to storage.

The sandbox does not restore provider sessions after exit. A required independent review stays partial without trusted evidence. Deletion, full export and production cutover stay blocked. Keep activated profile recovery, four signed targets and a second provider as separate gates.

### Initial offline v3 rehearsal · 20 December 2026

Working tree based on `901aac1`, macOS arm64, debug builds, synthetic data only. No signed package, hosted workflow or live model was tested for v3. Reproduce with the [local commands](../desktop-development.md#check-v3-staging).

- The locked offline Rust workspace passed 88 tests including 42 storage tests. The two opt-in checks passed separately with an isolated adapter and the v2 desktop history workload. Formatting, strict Clippy, TypeScript, lint and workflow syntax checks passed.
- The eight additional custody mutations in the scheduled selection were all caught locally. One instrumented run of `exclusive_checkpoint_and_verified_pair` failed to acquire a lock. A full coverage rerun and 30 consecutive runs of the four custody tests passed without modifying the locking rules. The source of the intermittent failure remains unresolved.
- Dispatch and legacy session import completed 10,000 fuzz inputs each. The weekly storage selection caught all 26 changes locally, including 8 v2, 4 staging, 5 admission, 3 session and 6 source mutations. An earlier exploratory run also generated an unbuildable receipt default, excluded from the weekly selection. These results cover selected guards only.
- [Migration SQL](../../crates/ion-storage/migrations/003.sql) SHA-256 `3d72796273ccf50d38b2c3a385508c366ba4b178f038a9f1940e8e015b98b1f5`. [Fixture set](../../crates/ion-storage/tests/fixtures/v3) SHA-256 `b0b54626411ef2b8189b4d86168bcfce6d3477d59a1af9ad4428db82eb590a31` from `shasum -a 256 electron.json expected.json graph.sql v1.sql v2.sql | shasum -a 256` in that directory.

Require separate opt-in and default-switch decisions. Qualify another provider independently before claiming portability.

For a failure record the affected phase and gate, revision, sanitized reproduction, expected and actual outcome, owner and required rerun. Keep the prior source authoritative before cutover. After activation use the [rollback decision](migration.md#choose-the-restore-branch).

## Check register

Use [the development guide](../desktop-development.md#check-the-active-checkout) for the runnable sequence. Root JavaScript filenames below refer to the [external Electron archive](electron-0.1.0.md#reproduce-the-baseline). For planned checks the linked chapter defines the scenario to implement. Preserve a minimal failing fixture for every regression.

| Family | Rerun and acceptance condition |
| --- | --- |
| Wired · baseline and unit | Run the [Tauri checks](../desktop-development.md#check-the-active-checkout), then the [external Electron baseline](../desktop-development.md#compare-with-electron) and [command oracle](../../tests/oracle.mjs). Compare accepted and rejected commands and resulting state. Add compiled TypeScript unit cases for rendering and summaries. |
| Wired in part · integration | Replay [ACP fixture](../../tests/fixtures/agent.mjs) and [host tests](../../src-tauri/src/flows.rs). Cover fragmented frames, disconnects, late events, stale sessions, changed arguments, cross-project or revoked calls and lost replies across restart. Require one terminal result and no unauthorized or duplicate effects. |
| Wired in part · persistence | Exercise [SQLite](../../crates/ion-storage/src/lib.rs) with malformed imports, unknown fields, drift, competing writers, disk full, crashes around commit, schema upgrades and missing databases. Verify relationships, session ownership, stopped work and recovery without replay. |
| Wired in Electron · authority | Port `approval.test.mjs`, `parallel.test.mjs` and `isolation.test.mjs` cases against [authority rules](authority.md). Reject changed patches and late grants. Preserve external changes and roll back partial installs. |
| Wired in Electron · verdicts | Replay `evidence.test.mjs`, `quality.test.mjs`, `verification.test.mjs` and `regression.test.mjs`. Reopen a passed stage, change a protected input and reload. Require a superseded verdict and incomplete current quality. |
| Wired in part · native UI | Run the [offline visual oracle](../../tools/visual-oracle.mjs), smoke, stream and smoothness checks on macOS. Review 14 views. Repeat the [packaged journey](testing.md#packaged-desktop-journey) on both webviews including 125% zoom, keyboard focus, denial, restart, preview privilege boundaries and byte ranges. |
| Wired in part · property and fuzz | Run [dispatch fuzzing](../../fuzz/fuzz_targets/dispatch.rs) with `cargo +nightly-2026-10-12 fuzz run dispatch -- -runs=10000` and inspect [invariants](../../fuzz/check.rs). Also run [session import](../../fuzz/fuzz_targets/session_import.rs) against both legacy formats. Generate seeded job, cancellation and path sequences. Check terminal states, capacity and edit conflicts. Fuzz frames, history, tools and paths nightly with resource bounds. Replay minimized failures on PRs. Reject without panic, partial writes or leaks. |
| Wired in part · mutation and coverage | [Scheduled checks](../../.github/workflows/scheduled.yml) target scheduler mutations, v2 claims and selected v3 guards weekly. The Linux workflow now includes the desktop host in LCOV and reports instrumented changed Rust lines on PRs. Verify hosted execution and add UI coverage. Run [guard mutations](testing.md#performance-and-test-strength) weekly and before affected releases. Record killed / non-equivalent by area and justify exclusions. Require a named failing test for every approval, ownership, deduplication and rollback guard mutation. |
| Wired in part · performance | **Performance & Optimization** owns [history timings](../../src-tauri/src/performance.rs). Reproduce on an idle host, isolate the slow operation, assign a fix and rerun the same workload. Weekly, compare signed builds on fixed hardware and workloads against agreed budgets. Record sample count, median and p95 for startup, history, event paint, memory and cancellation, plus workload counts (`performance.mjs`). Investigate regressions. |
| Wired in part · code health | Desktop runs typecheck, rustfmt, Clippy, ESLint and [core dependency checks](../../tools/health.mjs). Review [LOC changes and complexity](ci.md#code-health-and-size) in the job summary. Flake tracking and targeted review of unsafe code, permissions, processes and paths remain open. |
| Wired in part · automation | [Desktop workflow](../../.github/workflows/desktop.yml) defines PR, main push and manual Ubuntu and macOS jobs with isolated profiles, external Electron tests and smoke, command oracle, Rust checks and unsigned artifacts. macOS runs PR native smoke and visual comparisons plus packaged launch checks. Verify hosted results, Linux native smoke and clean installs outside the checkout, then enforce required jobs. |
| Wired in part · trust and privacy | Scheduled jobs run cargo-deny advisories, npm audit and license inventories. Add dependency-change and upstream compatibility checks. Keep credentials on trusted runners. Verify [privacy](privacy.md) disclosures, export, deletion, retention, redaction and recovery without restoring deleted content. Resolve root license, contribution and security reporting policy. |
| Planned · promotion | On macOS and Linux × arm64 and x64, verify clean install without global runtimes, upgrades, sandbox resources and executable modes. Set Linux minimum. Verify digests, inventory and notices, macOS signing and notarization, Linux signed checksums and the exact distributed archives. Hold on any missing target or unresolved blocker. |

## Deferred decisions

**Standalone Ion CLI** remains deferred. Define a concrete diagnostic or history use case, single-writer rules and headless approval behavior before adding commands. The packaged Codex executable and Tauri build CLI serve different purposes. External MCP management, remote service, sync and a new UI framework remain [outside this release](index.md#decisions-and-boundaries).

## Run evidence

### Alpha 4 · 20 December 2026 · macOS arm64

#### Why the first answer took so long

A traced alpha 3 run spent 5.036 s routing, 1.428 s preparing Chief and 2.277 s waiting for Chief’s first message chunk. Another 38 ms elapsed across the remaining host and UI work before the matching text appeared at 8.779 s. The largest avoidable delay was starting the read-only coordinator only after the router finished.

Fresh Codex chats with both model and effort pinned now prepare the read-only session during classification. In the three measured runs it took 1.610–2.046 s and was ready before classification finished each time. The router uses a shorter request, low effort where supported and a 20 s overall budget. In automatic selection it still picks from compatible options before Chief starts. Explicit department mentions already skipped classification on Tauri.

Chief cannot submit a prompt or execute an Ion tool until the routing decision is saved. An approved direct edit discards the read-only session and starts a separate author. Required review overrides direct mode. Speculative setup has its own 20 s limit. A failed setup can still delay a direct edit up to that limit. The regression tests check early dispatch denial, independent review, a setup failure and exactly one answer prompt. Reusable sessions can use ACP resume with matching account scope and advertised support. That path was tested with a protocol fixture and has no live timing claim.

#### Matched live runs

The [reproduction steps](../desktop-development.md#opt-in-live-codex-checks) use Electron 0.1.0 at `93d2cf9` and the Tauri development host on the same Mac with fresh disposable projects, the same signed-in account, Codex 0.178.0 and GPT-6.3 Astra at low effort. Timing starts at Send and samples the visible DOM on animation frames. It includes routing, provider, network and host costs. The timings do not measure physical display paint or isolate model inference. See the local replay in `dist/tauri/checks/ttft/index.html`.

| Identical 1,887-character paragraph | Electron | Tauri |
| --- | ---: | ---: |
| First matching text, pair 1 (Tauri first) | 9.032 s | 7.914 s |
| First matching text, pair 2 (Electron first) | 8.646 s | 6.095 s |
| First matching text, pair 3 (Tauri first) | 9.044 s | 7.177 s |
| Median first matching text | 9.032 s | 7.177 s |
| Median full text | 17.124 s | 15.225 s |
| Median completion | 17.525 s | 15.295 s |
| Median updates | 21 | 28 |
| Typical gap between updates | 400 ms | 316 ms |
| Median per-run p95 gap | 417 ms | 380 ms |

All six responses matched. Median time to first answer fell by 1.855 s (20.5%) versus Electron. The first matched Tauri text arrived 28–38 ms after its first ACP message chunk. This small sample does not predict speedups for automatic selection, direct edits, other models or release binaries.

#### Cross-department work

The shared driver created departments through People, selected both mentions, and pinned Chief, Research and QA. Each app completed two verified read-only assignments per scenario with overlapping intervals. First worker measures text from either worker. Chief’s initial progress message is excluded from the final-answer time.

| Scenario and host | Dispatch visible | First worker text | First final answer text | Complete | Worker overlap |
| --- | ---: | ---: | ---: | ---: | ---: |
| Revenue + Reliability · Electron | 14.629 s | 23.478 s | 27.109 s | 27.911 s | 9.272 s |
| Revenue + Reliability · Tauri | 9.856 s | 14.556 s | 23.006 s | 23.256 s | 10.414 s |
| Demand + Resilience · Tauri | 9.619 s | 13.637 s | 22.921 s | 23.021 s | 11.448 s |
| Demand + Resilience · Electron | 13.428 s | 21.892 s | 25.527 s | 25.927 s | 8.873 s |

- Revenue reconciled duplicate and revised ledger entries to 29 posted rows and 73,710 net cents. Reliability clipped and merged outages to 14 runs totaling 346 minutes. Both Chiefs returned 59,578 adjusted cents.
- Demand found a five-minute peak of 492 requests. Resilience found 369 units per minute after losing the largest active zone. Both Chiefs returned 1,353 spare units.
- One pair per workload. The differences include the hosts’ existing orchestration behavior. An earlier Electron pilot used a different worker model and was excluded. After adding startup safeguards, separate Tauri confirmations reached the paragraph at 7.146 s and completed Revenue + Reliability in 25.256 s with both reports correct. These unpaired checks are outside the tables.

#### Verification and local packages

The workspace suite passed 53 tests with two opt-in checks ignored. Formatting, Clippy on both variants, lint, type checking and all 16 Electron project command comparisons passed. Native checks covered chat, cancellation, permissions, refusal, dispatch, history and department persistence across restart. A separate scripted stream recorded 22 ms p95 frame spacing and zero scroll drift. The 14 Electron comparisons still show rendering differences. Against alpha 3, 12 captures were identical and each start view differed by 40 pixels at the input caret.

Both local arm64 archives passed ZIP integrity, ad hoc signature checks after extraction, ACP initialization and two webview launches with a persisted project. Slim uses an external Codex install. The packaged smoke test makes no live request. These are local test builds without notarization.

| Package | App | ZIP | SHA-256 of archive |
| --- | ---: | ---: | --- |
| Slim | 132.5 MiB | 43.6 MiB | `47fb39ca5d3e98d30e8affb089e490cf2003f8bbb5740fc251126d5150e48acf` |
| Full | 473.4 MiB | 177.7 MiB | `ee2d6abdeb64e9a3fd2019242e4611b077cfe0cc97563142393c5f6965c54e98` |

### Alpha 3 · 20 December 2026 · macOS arm64

At `ca840ce`, the Alpha 3 full and [Slim packages](../desktop-development.md#slim-package) passed archive integrity, strict ad hoc signature verification after extraction, real ACP initialization without a prompt, two synthetic catalog launches and a persisted-project check. Slim also passed a packaged discovery check with a disposable external login probe. The app staged under `dist/tauri/Ion Lite.app` is Slim. Both editions lack Developer ID signing and notarization.

| Package | Installed app | ZIP | Codex location |
| --- | ---: | ---: | --- |
| Electron 0.1.0 | 257.3 MiB | 115.4 MiB | External |
| Tauri full | 473.3 MiB | 177.7 MiB | Bundled |
| Tauri Slim | 132.3 MiB | 43.5 MiB | External |

The Rust executable accounts for about 12 MiB. Slim keeps the pinned Node runtime (117 MiB), ACP adapter and notices. Sharing Codex, its code-mode host and ripgrep saves about 341 MiB in the app. A separate CLI installation still uses disk. No provider components were stripped or modified to achieve this reduction.

| Local archive | SHA-256 |
| --- | --- |
| `Ion-Lite-0.2.0-alpha.3-slim-macos-arm64.zip` | `9396f0b142269d1a68d1ef39369528e6227f897022cd027cc17077017da643d9` |
| `Ion-Lite-0.2.0-alpha.3-full-macos-arm64.zip` | `4bcfd949038c226c4f0c3c2c776fe77f4a88aabd0e3f55fe899a1bc536ee1812` |

#### Real response timing

The [shared probe](../../tools/visual-oracle/live-stream.js) measured three pairs in visible development webviews on the same Mac. The original source was Electron `93d2cf9`. Tauri used the alpha 2 host during alpha 3 development, before department changes. Both used the same Codex 0.178.0 executable and signed-in account, GPT-6.3 Astra at low effort, fresh temporary projects and one fixed 32-sentence prompt. The run order was Tauri/Electron, Electron/Tauri, Tauri/Electron. All six responses matched the expected 1,887 normalized characters. See [rerun instructions](../desktop-development.md#opt-in-live-codex-checks) and the local interactive replay in `dist/tauri/checks/live-stream/index.html`.

| Median across three runs | Electron | Tauri |
| --- | ---: | ---: |
| Send to first answer text | 8.282 s | 9.239 s |
| Send to all answer text | 16.363 s | 17.289 s |
| Send to completion | 16.763 s | 17.389 s |
| Answer updates | 21 | 28 |
| Typical gap between updates | 400 ms | 317 ms |
| Per-run p95 gap | 417 ms | 367 ms |

Tauri showed more updates in every pair. Electron reached first text and completion earlier in two pairs. The sample shows smoother delivery once text begins and no reliable end-to-end speedup. Timing includes each host’s routing, system instructions, network and model variability. Animation-frame DOM samples do not measure screen paint. These runs cannot establish provider latency separately or predict another model, prompt or packaged build.

#### Department checks

- The four starter entries are individual Ions. The [native test](../../tools/visual-oracle/department.js) created Profiling with Engineering, added a custom Latency Analyst, selected a mention, renamed the department to Performance and moved Engineering back out. The mention retained its identity. With installed Codex 0.174.0 and the Slim development host, the only member returned a seeded file value and Chief relayed it. SQLite verified one completed read-only job for the requested department. The IDs and settings survived a cold restart.
- The first live temporary department request failed because the model omitted the required `temp:` prefix on the group ID. The turn was incorrectly marked done. The tool schema and Chief brief now explain the shared ID. Rejected dispatches flag an incomplete turn. The rerun created Localization with separate French and German Editors. Both read-only workers returned the correct codes from separate fixtures. Saving the group created new permanent identities, verified after restart. See local screenshots in `dist/tauri/live/departments/`. No test roster was inserted into a personal project.
- **Provider scope remains open.** During the failed temporary request the signed-in provider also searched its own memory file. Disposable Ion projects do not isolate the provider home. Use a dedicated test account and environment where stronger separation is required.
- The workspace passed 50 Rust tests with two opt-in checks excluded, 16 reference commands, formatting, strict Clippy, lint, typecheck and workflow lint. The two new stdio tests cover rejection with zero jobs and persisted temporary membership. Native smoke passed. The Slim stress run streamed 12,203 characters with no scroll drift, 17 ms median frame interval and 21 ms p95. All 14 views retained the prior changed-pixel counts. Pixel differences remain. Hosted CI and signed release qualification remain open.

### Alpha 2 · 20 December 2026 · macOS arm64

The local build on `codex/ion-lite-tauri` corresponds to `cd2798c`. Both `main` and `backup/ion-lite-electron-0.1.0` retain the original at `93d2cf9`. The external copy contains its source, tests and original packages. The rebuild keeps the reference screenshots and [comparison instructions](../desktop-development.md#compare-with-electron).

**Local package.** The ad hoc signed `dist/tauri/Ion-Lite-0.2.0-alpha.2-macos-arm64.zip` has SHA-256 `cc687cd160c1874075bd1ca27e25b572e60dba21c39f0f6538636a794cbfa38b`. Archive integrity and strict signature verification passed after extraction. The extracted alpha 2 app, since archived outside the checkout, initialized Codex ACP 2.16.1 with Node 24.24.0 and Codex 0.178.0 without sending a prompt. Two launches with a synthetic catalog retained one project. Developer ID signing, notarization, packaged live work and Linux qualification remain open.

#### Responsiveness

Use the [benchmark commands](../desktop-development.md#compare-performance) and [offline streaming harness](../desktop-development.md#offline-stream-timing). Results below are local to an Apple M1. Reports are in `dist/tauri/checks/`, outside Git.

| Measurement | Original Electron | Tauri alpha 2 |
| --- | ---: | ---: |
| Synthetic chunk to DOM, median of three run medians | 1,205.5 ms | 12 ms |
| Chunk delay p95 range | 3,001–3,111 ms | 19 ms |
| DOM updates per 100 emitted chunks | 4–5 | 100 |
| Median synchronous save, 1 turn | 4.902 ms | 0.428 ms |
| Median synchronous save, 1,000 turns | 6.086 ms | 0.296 ms |
| Fresh profile to catalog request | 718 ms | 633 ms |
| Reopened profile to catalog request | 531 ms | 493 ms |
| Fresh profile estimated RSS | 461 MiB | 222 MiB |
| Reopened profile estimated RSS | 443 MiB | 219 MiB |
| App bundle size | 257 MiB | 473 MiB |

The packaged launch comparison used five pairs in alternating order, each with a fresh profile and a reopen. Times are medians to the first synthetic catalog request (`model/list` in Electron and `session/new` in Tauri). These markers precede confirmation of an interactive chat. Summed process RSS sampled 1.5 seconds later includes helpers and can count shared pages twice.

Each desktop stream used 100 emissions about 40 ms apart. Electron received cumulative text via its original callback and polling loop. The instrumented Tauri debug webview received a scripted ACP stream over stdio. The roughly 100× improvement measures delivery to the DOM, including the original polling delay. It excludes screen paint and model generation. The host now sends changes to the active turn and the renderer groups updates by animation frame. A separate 12,031-character stress run retained the draft through Stop with zero scroll drift. Across 203 frame intervals the median was 17 ms, p95 was 24 ms and maximum was 28 ms. The harness observed Stop after 219 ms including its polling time.

The storage test ran 41 samples after warmup and checked persisted text. SQLite updates were 11.5× and 20.6× faster than replacing the JSON file for the respective histories. Some small operations took longer. For 1,000 turns, median stream payload construction was 5.6 µs in Rust versus 2.3 µs in JavaScript. The Tauri bundle includes Node and Codex, increasing disk usage.

#### Functionality and review

- Clean install, desktop preparation, lint, typecheck, formatting and strict Clippy passed. npm audit reported zero findings. The external Electron suite passed 187 tests, the comparison passed 16 cases and the Rust workspace passed 48 tests with two opt-in checks excluded. The macOS PR workflow now runs offline streaming and smoothness tests. Hosted execution remains unverified. Earlier fuzzing, coverage and mutation results below apply to alpha 1.
- Native scripted chat, Stop, permission, denial, Engineering dispatch and history passed. Across 14 [reference states](screens.md), mean absolute RGB differences were 0.699–1.308 out of 255 on desktop and 6.417–6.526 in compact mode. Pixel parity remains open. See `dist/tauri/comparison/index.html`. The new launch view uses the original Ion and department artwork, respects reduced motion and adds no minimum wait. See `dist/tauri/loading/` for both themes and compact captures.
- [Real Codex tests](../desktop-development.md#opt-in-live-codex-checks) ran through development webviews. A failed dispatch led to a fix correlating assignments with the observed tool call in the same turn. The rerun verified a delegated file read. A generated stock ledger passed 23 independent sandboxed checks. Progress text initially leaked into the final answer. After separating ACP message IDs, the scheduling test returned the exact optimum `T=14 X=ACFG Y=BEDH` and persisted one completed read-only Engineering assignment. First text arrived at 3.76 s and completion at 30.28 s in that run. This single sample establishes no model speedup.
- **Isolation remains open.** Live runs used temporary Ion profiles with the signed-in provider home. A failed ledger-task command referenced `.codex` alongside project files. The available evidence cannot establish whether anything outside the project was read. Only the independent ledger verification ran under the harness sandbox. Use disposable projects and inspect evidence before sharing.

### Alpha 1 · 20 December 2026 · macOS arm64

This historical run predates the Tauri-only checkout. The Electron commands and smoke fixes below refer to the combined tree. The local alpha used `codex/ion-lite-tauri` at `2e37f8f`. Electron 0.1.0 at `93d2cf9` is the reference. Tests, packaging and a clean install were checked on the committed build. Fuzz, mutation and performance figures come from development runs. See [local reruns](../desktop-development.md#compare-with-electron) and [focused checks](../desktop-development.md#reproduce-focused-checks).

The first unsigned package failed strict signature verification. The local replacement `dist/tauri/Ion-Lite-0.2.0-alpha.1-macos-arm64.zip` passed after ad hoc signing, extraction and launch. Its SHA-256 is `7d659276caf4b2a950aecce279963624293791d9816c2fc5cd4878d2656040cd`. It has no Developer ID signature or notarization. The alpha 1 bundle, ZIP and old check reports were moved to the external backup when alpha 2 replaced them.

| Scope | Local result and follow-up |
| --- | --- |
| Tested · Electron and oracle | `npm test` passed 187 tests. The hidden-window timeout in `npm run test:ui` also reproduced on the clean original. After disabling test-window throttling, allowing the diagram load budget and waiting for pending scroll adjustments, all 19 smoke groups passed. [Command oracle](../../tests/oracle.mjs) matched 16 comparisons. |
| Tested · Rust and persistence | 45 passed, zero failed. Adapter initialization and performance are two separate opt-in runs. Formatting and strict Clippy passed. A forced SQLite write failure started no worker and left no phantom turn. One retry saved a single turn. Three launches of the extracted app with the same project preserved its ID, retained partial text and stopped interrupted work. SQLite integrity and foreign-key checks passed. |
| Tested · native WebKit | Six scripted steps passed for chat, stop, permission, denial, dispatch and history. Across [14 views](../../tools/visual-oracle/states.js), mean pixel differences ranged from 0.699 to 1.308 out of 255 for desktop and 6.417 to 6.526 for compact. Ten views used synthetic state. UX checked both compact themes. Text widths, avatar positions and focus rings still differ. A separate 660 × 480 native run at 125% zoom verified Deny focus, command expansion, a wrapped path and denial using Return after programmatic focus. Tab order and VoiceOver remain open. |
| Tested · local macOS package | [Package smoke](../../tools/package-smoke.mjs) checked Node 24.24.0 and Codex 0.178.0, initialized Codex ACP 2.16.1 without a prompt, then cold-launched the app twice with a synthetic catalog. One persisted project remained. Real account, live delegation and second-provider qualification remain open. |
| Tested · robustness | Dispatch fuzzing completed 10,000 runs without a crash. All eight mutations in [Store::claim and finish](../../crates/ion-storage/src/lib.rs) were killed. Seven new [scheduler guard tests](../../crates/ion-core/tests/scheduler_guards.rs) addressed the initial 33 survivors. The final scheduler campaign recorded 116 caught, one unviable and zero survivors out of 117. |
| Tested · line coverage | Rust workspace excluding the desktop host reached **91.24%** line coverage. The [scheduler](../../crates/ion-core/src/scheduler.rs) reached **99.31%**. Host, UI and changed-line coverage remain separate. |
| Tested · extracted bundle | Seven launches measured **456/475/715 ms** minimum/median/maximum to the first synthetic ACP `session/new`, including adapter startup. This endpoint precedes confirmation of interactive readiness.  |
| Tested · npm dependencies | A clean `npm ci` succeeded. Three audit findings were resolved by updating Mermaid to 13.0.0 and DOMPurify to 3.5.1. The clean checkout reported zero npm audit findings. Rust advisories and redistribution review remain separate. |
| Tested · durable save | Release mode, 41 samples per run, 1,000 synthetic turns with the working row persisted before measurement. Median/p95 changed from **14.57/20.04 ms** to **0.68/1.03 ms**. A separate loaded-host rerun measured **2.51/5.57 ms** after the change. These local storage measurements exclude webview rendering. Signed package performance gates remain open. |

**Functional limits.** The alpha serializes writers. Concurrent staged edits with rollback, full peer consultations and registered case and HTML verification remain open. Approvals that lack a supported scope fail closed. Use a disposable profile for the one-way import of a trusted copy of Electron history. The import filters fields and cannot export subsequent changes back to Electron. Retain the source. Provider isolation still needs live verification.

**V2 recovery limit.** The [dispatch ledger](../../src-tauri/src/team.rs#L141) persists the operation identity, argument fingerprint and a success boolean. Full replies live in memory. A duplicate after loss of the reply cache can return an unknown outcome. Inspect effects before a separately authorized recovery attempt. Never automatically replay the original prompt. For the v3 behavior, see [dispatch receipts](#phase-4--dispatch-receipts).

**Open release evidence** includes hosted workflow results, signed native packages across all four targets, upgrade and rollback rehearsals and the remaining acceptance checks above. Append dated reruns with revision, host, command, versions, expected and observed outcome, sanitized artifact link, remaining gaps and next owner. Retain prior failures alongside their resolutions.
