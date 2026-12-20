# Desktop rebuild tracker

[Delivery plan](index.md#delivery-order) · [Local commands](../desktop-development.md) · [Acceptance scenarios](testing.md) · [CI and release policy](ci.md)

**Electron remains the reference. No release gate is signed off here.** Update this page with each change. **Planned** means the required check is missing. **Wired** means code or a runner exists for the stated scope. **Tested** refers only to the scoped local results [recorded below](#run-evidence). Require revision-specific artifacts before sign-off. Mark failures and missing evidence open. Reopen affected rows after changes and rerun their checks before advancing.

## Phase exits

| Phase | Current scope | Evidence still required to exit |
| --- | --- | --- |
| 0 · Baseline | Wired · [Electron inventory](electron-0.1.0.md), [screens](screens.md), [scripted agent](../../tests/fixtures/agent.mjs) | Reproduce an account-free denial and saved outcome from a synthetic profile. Archive event traces, asset inventory, packaged performance samples and known failures. |
| 1 · Feasibility | Wired · [ACP](../../crates/ion-acp/src/lib.rs), [MCP](../../crates/ion-mcp/src/lib.rs), [runtime staging](../../tools/prepare-desktop.mjs) | Publish the [capability matrix](runtime.md) with exact versions on both OS families. Demonstrate authenticated caller identity, isolated review, restricted checks and a native alternative to Chromium verification. Block unsupported roles. |
| 2 · One turn | Wired · [host flows](../../src-tauri/src/flows.rs), [storage](../../crates/ion-storage/src/lib.rs), [dispatch](../../src-tauri/src/dispatch.rs) | Repeat send, Activity, denial, stop and cold reopen in a package. Prove zero launches after failed save and one worker after duplicate replies. Repeat Chief-to-worker dispatch with real Codex. |
| 3 · Teams | Wired in part · [roster](../../crates/ion-core/src/roster.rs), [mentions](../../crates/ion-core/src/mentions.rs), [scheduler](../../crates/ion-core/src/scheduler.rs) | Replay [team rules](teams.md) and [orchestration](orchestration.md) including limits, queues, temporary promotion, routing, questions, peer help, dependencies and independent review. Demonstrate partial failures, cancellation and safe parallel rollback. |
| 4 · Upgrade | Wired in part · [import](../../src-tauri/src/main.rs), [settings](../../public/controls.js), [media](../../src-tauri/src/media.rs) | Complete [migration rehearsals](migration.md), both restore branches, account change, paging, recovery messages and keyboard flows. Compare two cold opens and resolve unexplained differences. |
| 5 · Default switch | Planned · [unsigned CI builds](../../.github/workflows/desktop.yml) are a prerequisite | Pass every required gate below on native targets, rehearse halt and rollback, then run limited opt-in trials. Retain the recovery build and backups for the agreed support window. |
| 6 · Portability | Planned · [runtime contract](runtime.md) | Repeat contract, recovery and package checks with a second real ACP agent on a machine without Codex. Publish versions, supported roles and omissions. This gates portability separately. |

## Check register

Use [the development guide](../desktop-development.md#compare-with-electron) for the runnable sequence. For planned checks the linked chapter defines the scenario to implement. Preserve a minimal failing fixture for every regression.

| Family | Rerun and acceptance condition |
| --- | --- |
| Wired · baseline and unit | Run `npm test`, `npm run test:ui`, workspace build and tests, then [command oracle](../../tests/oracle.mjs). Compare accepted and rejected commands and resulting state. Add compiled TypeScript unit cases for rendering and summaries. |
| Wired in part · integration | Replay [ACP fixture](../../tests/fixtures/agent.mjs) and [host tests](../../src-tauri/src/flows.rs). Cover fragmented frames, disconnects, late events, stale sessions, changed arguments, cross-project or revoked calls and lost replies across restart. Require one terminal result and no unauthorized or duplicate effects. |
| Wired in part · persistence | Exercise [SQLite](../../crates/ion-storage/src/lib.rs) with malformed imports, unknown fields, drift, competing writers, disk full, crashes around commit, schema upgrades and missing databases. Verify relationships, session ownership, stopped work and recovery without replay. |
| Wired in Electron · authority | Port [approval](../../approval.test.mjs), [parallel](../../parallel.test.mjs) and [isolation](../../isolation.test.mjs) cases against [authority rules](authority.md). Reject changed patches and late grants. Preserve external changes and roll back partial installs. |
| Wired in Electron · verdicts | Replay [evidence](../../evidence.test.mjs), [quality](../../quality.test.mjs), [verification](../../verification.test.mjs) and [regressions](../../regression.test.mjs). Reopen a passed stage, change a protected input and reload. Require a superseded verdict and incomplete current quality. |
| Wired in part · native UI | Run both [visual oracle](../../tools/visual-oracle.mjs) modes on macOS. Review 14 views. Repeat the [packaged journey](testing.md#packaged-desktop-journey) on both webviews including 125% zoom, keyboard focus, denial, restart, preview privilege boundaries and byte ranges. |
| Wired in part · property and fuzz | Run [dispatch fuzzing](../../fuzz/fuzz_targets/dispatch.rs) with `cargo +nightly-2026-10-12 fuzz run dispatch -- -runs=10000` and inspect [invariants](../../fuzz/check.rs). Generate seeded job, cancellation and path sequences. Check terminal states, capacity and edit conflicts. Fuzz frames, history, tools and paths nightly with resource bounds. Replay minimized failures on PRs. Reject without panic, partial writes or leaks. |
| Wired in part · mutation and coverage | [Scheduled checks](../../.github/workflows/scheduled.yml) target scheduler mutations weekly. Linux CI collects Rust LCOV excluding the desktop host. Publish changed-line Rust and UI coverage on PRs. Run [guard mutations](testing.md#performance-and-test-strength) weekly and before affected releases. Record killed / non-equivalent by area and justify exclusions. Require a named failing test for every approval, ownership, deduplication and rollback guard mutation. |
| Wired in part · performance | **Performance & Optimization** owns [history timings](../../src-tauri/src/performance.rs). Reproduce on an idle host, isolate the slow operation, assign a fix and rerun the same workload. Weekly, compare signed builds on fixed hardware and workloads against agreed budgets. Record sample count, median and p95 for startup, history, event paint, memory and cancellation, plus [workload counts](../../performance.mjs). Investigate regressions. |
| Wired in part · code health | Run typecheck, rustfmt, Clippy and `npm run lint` for ESLint, [line counts and core boundaries](../../tools/health.mjs). Add [size and hotspot review](ci.md#code-health-and-size), flake tracking and review of unsafe code, permissions, processes and paths. |
| Wired in part · automation | [Desktop workflow](../../.github/workflows/desktop.yml) defines PR, main push and manual Ubuntu and macOS jobs with isolated profiles, Electron smoke, oracle, Rust checks and unsigned artifacts. macOS runs PR native smoke and visual comparisons plus packaged launch checks. Verify hosted results, Linux native smoke and clean installs outside the checkout, then enforce required jobs. |
| Wired in part · trust and privacy | Scheduled jobs run cargo-deny advisories, npm audit and license inventories. Add dependency-change and upstream compatibility checks. Keep credentials on trusted runners. Verify [privacy](privacy.md) disclosures, export, deletion, retention, redaction and recovery without restoring deleted content. Resolve root license, contribution and security reporting policy. |
| Planned · promotion | On macOS and Linux × arm64 and x64, verify clean install without global runtimes, upgrades, sandbox resources and executable modes. Set Linux minimum. Verify digests, inventory and notices, macOS signing and notarization, Linux signed checksums and the exact distributed archives. Hold on any missing target or unresolved blocker. |

## Deferred decisions

**Standalone Ion CLI** remains deferred. Define a concrete diagnostic or history use case, single-writer rules and headless approval behavior before adding commands. The packaged Codex executable and Tauri build CLI serve different purposes. External MCP management, remote service, sync and a new UI framework remain [outside this release](index.md#decisions-and-boundaries).

## Run evidence

### 20 December 2026 · macOS arm64

Reported local runs on the `codex/ion-lite-tauri` worktree based on `93d2cf9`. The base identifies Electron 0.1.0. These results include uncommitted changes. Follow the [local reruns](../desktop-development.md#compare-with-electron) and [focused checks](../desktop-development.md#reproduce-focused-checks) on the final revision.

| Scope | Local result and follow-up |
| --- | --- |
| Tested · Electron and oracle | `npm test` passed 187 tests. The hidden-window timeout in `npm run test:ui` also reproduced on the clean original. The smoke rerun passed. Keep the intermittent failure visible. [Command oracle](../../tests/oracle.mjs) matched 16 comparisons. |
| Tested · native WebKit | Native smoke passed. Across [14 views](../../tools/visual-oracle/states.js), mean pixel differences ranged from 0.699 to 1.308 out of 255 for desktop and 6.417 to 6.526 for compact. Ten views used synthetic state. Design and QA still need to review compact differences and real interactions. |
| Tested · local macOS package | [Package smoke](../../tools/package-smoke.mjs) checked Node 24.24.0 and Codex 0.178.0, initialized Codex ACP 2.16.1 without a prompt, then cold-launched the app twice with a synthetic catalog. One persisted project remained. Real account, live delegation and second-provider qualification remain open. |
| Tested · robustness | Dispatch fuzzing completed 10,000 runs without a crash. All eight mutations in [Store::claim and finish](../../crates/ion-storage/src/lib.rs) were killed. Seven new [scheduler guard tests](../../crates/ion-core/tests/scheduler_guards.rs) addressed the initial 33 survivors. The final scheduler campaign recorded 116 caught, one unviable and zero survivors out of 117. |
| Tested · line coverage | Rust workspace excluding the desktop host reached **91.26%** line coverage. The [scheduler](../../crates/ion-core/src/scheduler.rs) reached **99.31%**. Host, UI and changed-line coverage remain separate. |
| Tested · extracted bundle | Seven launches measured **456/475/715 ms** minimum/median/maximum to the first synthetic ACP `session/new`, including adapter startup. This endpoint precedes confirmation of interactive readiness.  |
| Tested · npm dependencies | A clean `npm ci` succeeded. Three audit findings were resolved by updating Mermaid to 13.0.0 and DOMPurify to 3.5.1. Rerun on the final lockfile. Rust advisories and redistribution review remain separate. |
| Tested · durable save | Release mode, 41 samples per run, 1,000 synthetic turns with the working row persisted before measurement. Median/p95 changed from **14.57/20.04 ms** to **0.68/1.03 ms**. A separate loaded-host rerun measured **2.51/5.57 ms** after the change. These local storage measurements exclude webview rendering. Signed package performance gates remain open. |

**Recovery limit.** The [dispatch ledger](../../src-tauri/src/team.rs#L115) persists the operation identity, argument fingerprint and a success boolean. Full replies live in memory. A duplicate after loss of the reply cache can return an unknown outcome. Inspect effects before a separately authorized recovery attempt. Never automatically replay the original prompt. Durable reply recovery remains open.

**Open release evidence** includes hosted workflow results, signed native packages across all four targets, upgrade and rollback rehearsals and the remaining acceptance checks above. Append dated reruns with revision, host, command, versions, expected and observed outcome, sanitized artifact link, remaining gaps and next owner. Retain prior failures alongside their resolutions.
