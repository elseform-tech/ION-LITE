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
| 4 · Upgrade | Wired in part · [import](../../src-tauri/src/main.rs), [settings](../../public/controls.js), [media](../../src-tauri/src/media.rs) | Complete [migration rehearsals](migration.md), both restore branches, account change, paging, recovery messages and keyboard flows. Compare two cold opens and resolve unexplained differences. |
| 5 · Default switch | Planned · [unsigned CI builds](../../.github/workflows/desktop.yml) are a prerequisite | Pass every required gate below on native targets, rehearse halt and rollback, then run limited opt-in trials. Retain the recovery build and backups for the agreed support window. |
| 6 · Portability | Planned · [runtime contract](runtime.md) | Repeat contract, recovery and package checks with a second real ACP agent on a machine without Codex. Publish versions, supported roles and omissions. This gates portability separately. |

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
| Wired in part · property and fuzz | Run [dispatch fuzzing](../../fuzz/fuzz_targets/dispatch.rs) with `cargo +nightly-2026-10-12 fuzz run dispatch -- -runs=10000` and inspect [invariants](../../fuzz/check.rs). Generate seeded job, cancellation and path sequences. Check terminal states, capacity and edit conflicts. Fuzz frames, history, tools and paths nightly with resource bounds. Replay minimized failures on PRs. Reject without panic, partial writes or leaks. |
| Wired in part · mutation and coverage | [Scheduled checks](../../.github/workflows/scheduled.yml) target scheduler mutations weekly. Linux CI collects Rust LCOV excluding the desktop host. Publish changed-line Rust and UI coverage on PRs. Run [guard mutations](testing.md#performance-and-test-strength) weekly and before affected releases. Record killed / non-equivalent by area and justify exclusions. Require a named failing test for every approval, ownership, deduplication and rollback guard mutation. |
| Wired in part · performance | **Performance & Optimization** owns [history timings](../../src-tauri/src/performance.rs). Reproduce on an idle host, isolate the slow operation, assign a fix and rerun the same workload. Weekly, compare signed builds on fixed hardware and workloads against agreed budgets. Record sample count, median and p95 for startup, history, event paint, memory and cancellation, plus workload counts (`performance.mjs`). Investigate regressions. |
| Wired in part · code health | Run typecheck, rustfmt, Clippy and `npm run lint` for ESLint, [line counts and core boundaries](../../tools/health.mjs). Add [size and hotspot review](ci.md#code-health-and-size), flake tracking and review of unsafe code, permissions, processes and paths. |
| Wired in part · automation | [Desktop workflow](../../.github/workflows/desktop.yml) defines PR, main push and manual Ubuntu and macOS jobs with isolated profiles, external Electron tests and smoke, command oracle, Rust checks and unsigned artifacts. macOS runs PR native smoke and visual comparisons plus packaged launch checks. Verify hosted results, Linux native smoke and clean installs outside the checkout, then enforce required jobs. |
| Wired in part · trust and privacy | Scheduled jobs run cargo-deny advisories, npm audit and license inventories. Add dependency-change and upstream compatibility checks. Keep credentials on trusted runners. Verify [privacy](privacy.md) disclosures, export, deletion, retention, redaction and recovery without restoring deleted content. Resolve root license, contribution and security reporting policy. |
| Planned · promotion | On macOS and Linux × arm64 and x64, verify clean install without global runtimes, upgrades, sandbox resources and executable modes. Set Linux minimum. Verify digests, inventory and notices, macOS signing and notarization, Linux signed checksums and the exact distributed archives. Hold on any missing target or unresolved blocker. |

## Deferred decisions

**Standalone Ion CLI** remains deferred. Define a concrete diagnostic or history use case, single-writer rules and headless approval behavior before adding commands. The packaged Codex executable and Tauri build CLI serve different purposes. External MCP management, remote service, sync and a new UI framework remain [outside this release](index.md#decisions-and-boundaries).

## Run evidence

### Alpha 2 · 20 December 2026 · macOS arm64

The local build on `codex/ion-lite-tauri` corresponds to `cd2798c`. Both `main` and `backup/ion-lite-electron-0.1.0` retain the original at `93d2cf9`. The external copy contains its source, tests and original packages. The rebuild keeps the reference screenshots and [comparison instructions](../desktop-development.md#compare-with-electron).

**Local package.** The ad hoc signed `dist/tauri/Ion-Lite-0.2.0-alpha.2-macos-arm64.zip` has SHA-256 `cc687cd160c1874075bd1ca27e25b572e60dba21c39f0f6538636a794cbfa38b`. Archive integrity and strict signature verification passed after extraction. The extracted `dist/tauri/Ion Lite.app` initialized Codex ACP 2.16.1 with Node 24.24.0 and Codex 0.178.0 without sending a prompt. Two launches with a synthetic catalog retained one project. Developer ID signing, notarization, packaged live work and Linux qualification remain open.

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

**Recovery limit.** The [dispatch ledger](../../src-tauri/src/team.rs#L115) persists the operation identity, argument fingerprint and a success boolean. Full replies live in memory. A duplicate after loss of the reply cache can return an unknown outcome. Inspect effects before a separately authorized recovery attempt. Never automatically replay the original prompt. Durable reply recovery remains open.

**Open release evidence** includes hosted workflow results, signed native packages across all four targets, upgrade and rollback rehearsals and the remaining acceptance checks above. Append dated reruns with revision, host, command, versions, expected and observed outcome, sanitized artifact link, remaining gaps and next owner. Retain prior failures alongside their resolutions.
