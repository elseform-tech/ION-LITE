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

**Recovery limit.** The [dispatch ledger](../../src-tauri/src/team.rs#L115) persists the operation identity, argument fingerprint and a success boolean. Full replies live in memory. A duplicate after loss of the reply cache can return an unknown outcome. Inspect effects before a separately authorized recovery attempt. Never automatically replay the original prompt. Durable reply recovery remains open.

**Open release evidence** includes hosted workflow results, signed native packages across all four targets, upgrade and rollback rehearsals and the remaining acceptance checks above. Append dated reruns with revision, host, command, versions, expected and observed outcome, sanitized artifact link, remaining gaps and next owner. Retain prior failures alongside their resolutions.
