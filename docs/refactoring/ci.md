# Contributor checks and release gates

[Refactoring plan](index.md) · [Test scenarios](testing.md)

The target platforms are macOS and Linux on arm64 and x64. The approved [SQLite v3 design](data-model.md) has 13 tables. Its [16 acceptance gates](testing.md#sqlite-v3-acceptance-matrix) remain open. The [desktop store](../../crates/ion-storage/src/lib.rs) upgrades v1 to v2. Workspace tests exercise [v3 offline staging](progress.md#database-readiness). The macOS desktop workflow also runs `--v3 --smoke` with the offline fixture and reopens the same database. The pull request workflow and the manual `migration_smoke` input include a macOS run of `--v3 --migrate --smoke` with synthetic history, a dropped acknowledgement, a cold restart and two disconnected desktop reopens of the restored copy. The visual artifact includes screenshots, comparison outputs and synthetic timing and paging metrics. Live Codex stays opt-in. Passing these workflows does not qualify v3.

The [desktop workflow](../../.github/workflows/desktop.yml) extracts the unsigned Linux Full package and runs it twice under Xvfb. It checks executable permissions, ACP initialization and one saved project. The manual `migration_smoke` input also runs [V3 Lab and Recovery](../desktop-development.md#extracted-linux-packages) on Linux and macOS. Linux rejects overlapping file paths across the three packages. Lab reopens Electron and SQLite v1 and v2 imports twice. Recovery prepares both SQLite fixtures and checks eight refusals per version, including attempted restore and metadata editing before any checkpoint exists. These checks use disposable profiles. Hosted execution, actual installation, upgrades and signed release qualification require separate evidence.

The workspace tests exercise [approval expiry and revocation](progress.md#phase-4--approval-and-dispatch-expiry) offline. The scripted ACP peer must observe cancellation after a late response. The authenticated MCP check drops the Chief binding during a worker approval and checks the terminal SQLite rows and disposable workspace. A split-frame test sends a delayed ping on an accepted Unix socket.

Both macOS pull requests and manual `migration_smoke` runs exercise `node tools/visual-oracle.mjs --v3 --migrate --account`. A scripted account change must block prompt delivery. Two cold reopens verify that Return on **Start empty** opens a blank composer without sending. Only synthetic screenshots from this scenario are uploaded. Event traces, profiles and databases stay on the runner.

Manual macOS `migration_smoke` also runs `--v3 --migrate --renderer` in a private, offline debug fixture. The check requires a new WebKit process and a single accepted turn across a cold reopen. It fails if WebKit lacks the test selectors. Only synthetic screenshots from this check qualify for upload.

The same manual job runs `--v3 --migrate --denied-save` as a non-root user to test an actual directory permission failure before admission. It must observe zero prompt deliveries before retry and a single saved answer after restart. The companion `--v3 --migrate --denied-reply` check denies persistence after launch. Require **Retry save** to fail while permissions remain restricted, then persist exactly one reply after restoration without another scripted Chief request. Verify the turn on cold reopen.

The manual `disk_pages` input in [scheduled checks](../../.github/workflows/scheduled.yml) runs the ignored [disk benchmark](../../crates/ion-storage/tests/desktop_pages.rs) on macOS and Linux. It uses synthetic profiles with warm OS caches and new processes. The job requires three complete fixtures with 100 chats per project. It measures 1,000 and 10,000 turns in one project, then adds 19 projects while keeping the same 10,000 turns in the original project. Each fixture reports the median and p95 of 21 samples per metric. The final fixture checks sidebar, chat and event index seeks for zero full scans and sorts. Only validated numeric summaries of timings, sizes, peak RSS and seek counters reach the run summary. It sets no latency threshold and does not measure rendered startup.

The [scheduled mutation job](../../.github/workflows/scheduled.yml) checks the scheduler, selected storage and migration paths including dispatch cancellation and result references, and a separate set of restored writer, custody and inspection checks. The latter selects 61 mutations in the current revision and runs the recovery tests. Recount after changing these functions. This selection does not measure mutation coverage of the entire storage crate.

The macOS desktop workflow runs `node tools/visual-oracle.mjs --effects` on synthetic interrupted writes. Check pending and retained history, then verify the [committed reports](progress.md#phase-4--dispatch-receipts) separately after a lost reply. Only the fixture screenshots are eligible for visual upload. The UI uses a debug host. By default a separate debug executable handles the terminal prompts. Manual migration smoke passes `ION_RECOVERY_APP` to `--effects` so the offline package handles those prompts. Subprocess success alone cannot establish line coverage.

Linux CI runs Rust workspace coverage including the Tauri host. The [coverage check](../../tools/changed-coverage.mjs) requires records for both desktop state and SQLite recovery. On pull requests it compares the checkout with the base commit and publishes covered and total instrumented changed lines in the job summary. The denominator includes Rust test code under crate and host `src/` directories when instrumented. Changed source files absent from LCOV are counted separately. WebView coverage and minimum thresholds remain open.

The macOS pull request and manual migration jobs in the [desktop workflow](../../.github/workflows/desktop.yml) run `node tools/visual-oracle.mjs --v3 --memory`. This scenario uses synthetic credentials in a disposable profile.

## Proposed hybrid memory qualification

The desktop workspace tests include schema, conversion, interruption, host refusal, learning, promotion, conflict resolution, Undo, Forget and scripted ACP delivery gates for [hybrid memory](hybrid-memory.md). Require account inheritance, legacy opt-outs, exclusion cycles and witness integrity in the offline suite. The desktop workflow runs the keyboard and accessibility tree gate with synthetic profiles. Check configuration-only preferences, side-panel navigation and project isolation. Qualify live providers, spoken VoiceOver and the Linux desktop separately. The existing v4 rehearsal remains the packaged runtime baseline. The broader checks below are planned.

| Trigger | Required evidence before qualification |
| --- | --- |
| Pull request | Run the [mode and isolation matrix](testing.md#proposed-hybrid-memory-gates) offline with synthetic profiles, a scripted ACP peer and SQLite assertions. Include mid-run revocation, retries, promotion, negative controls and v4 upgrade. Exercise the visible controls in the desktop rehearsal. |
| Scheduled, offline | Repeat seeded concurrency and crash cases, rollback refusals, account changes, full-store performance and targeted mutations of consent and scope checks on macOS and Linux. Preserve minimized failures as regression cases. |
| Explicit opt-in only | With an authorized test account, run paired fresh-chat cases on real Codex and separately on a second real ACP agent before claiming portability. Record model and adapter versions, repetitions, omissions and false recall. Keep credentials and live usage out of scheduled and fork jobs. |

Ratchet against the reviewed base by case ID. Fail on missing required cases, newly failing checks or any unauthorized delivery or write. Add a regression case for each confirmed defect. Review changes to expected outcomes and performance budgets separately from candidate results. Report skipped and unavailable checks as unverified. A green offline run cannot qualify real-model behavior.

Publish only sanitized case IDs, revision, platform, fixture version, expected and observed counts, timing summaries and verdicts. Keep prompts, note text, raw provider traffic, credentials and databases out of artifacts. Link the matching scheduled and opt-in evidence before claiming qualification.

## Proposed local workflow

For [department memory](department-memory.md) changes, run the [macOS synthetic provider rehearsal](../desktop-development.md#check-department-memory) on a fresh Lab profile and the [storage and isolation checks](testing.md#department-memory-gates). Keep separate v3 fixtures for rollback and recovery. A successful v4 rehearsal does not qualify a standard v2 package or establish live account behavior.

Pin the Node, npm and Rust toolchains and commit both lockfiles. Document the Linux WebKitGTK and macOS developer prerequisites alongside the first Tauri build. Use root npm scripts for `ui/` and a root Cargo workspace for `crates/ion-core`, `crates/ion-acp`, `crates/ion-mcp`, `crates/ion-storage` and `src-tauri/`. Contributors should be able to reproduce CI from a clean checkout without credentials.

| Proposed root commands | Purpose |
| --- | --- |
| `npm ci`, `npm run typecheck`, `npm run lint`, `npm test` | Install locked dependencies, typecheck, lint, prepare assets and run Rust workspace tests |
| `cargo fmt --all -- --check` | Check Rust formatting |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Reject warnings on the pinned toolchain |
| `cargo test --locked --workspace` | Exercise workspace crates and SQLite with disposable data |
| `npm run tauri build` | Build a host package with the repository’s pinned Tauri CLI |

Use [the desktop guide](../desktop-development.md#check-the-active-checkout) for the current command order. Run original Node tests in a separate external archive. The command oracle needs `ION_ELECTRON_ROOT` pointing to the extracted Electron revision and its installed dependencies.

## Proposed CI stages

| Trigger | Required work |
| --- | --- |
| Pull request | Run local checks on Linux. Compile the desktop host on macOS. Run graphical smoke on both systems for desktop, UI, bridge or packaging changes. Use simulated ACP agents and isolated profiles. |
| Main branch | Build unsigned development packages on both systems. Install into clean environments and launch outside the checkout. Publish short-lived diagnostic artifacts. |
| Scheduled or dependency update | Check Rust and npm advisories, licenses and upstream compatibility. Exercise the pinned Codex pair and evaluate candidate upgrades separately. Keep authenticated checks on trusted runners. |
| Release candidate | Verify all 16 gates. Install, upgrade, restore and launch the exact signed archives offline without a checkout on all four native targets. Test each supported variant and report Slim’s external runtime availability separately. |

On pull requests replay the minimized fuzz corpus, run deterministic migration cases and publish changed-line coverage. Schedule longer parser fuzzing nightly and mutation tests and benchmark comparisons weekly. Run affected critical guard mutations before release. If a scheduled run finds a reproducible security or data-loss defect, stop promotion immediately and add its minimized case to the pull request suite.

The [scheduled workflow](../../.github/workflows/scheduled.yml) fuzzes dispatch and legacy session import nightly. Weekly mutation checks cover the scheduler, v2 claims and completion, and selected v3 guards around backups, versions, sessions, staging, activation, revision checks, admission, reviewed custody comparisons, paged reads and offline export. These checks cover a subset of the release plan.

The [desktop workflow](../../.github/workflows/desktop.yml) checks the archived Electron desktop twice on both platforms, using Xvfb on Linux. A second check builds the pinned v2 reader offline and verifies its candidate twice. The macOS migrated smoke test checks two cold previews, a restored metadata edit and a cold reopen in separate processes. The v3 department probe moves an Ion between two departments, checks both descriptions and verifies the memberships directly in SQLite after restart. Both macOS visual steps set `ION_ELECTRON_ROOT` to the pinned Electron 0.1.0 checkout in `${{ runner.temp }}/electron` so migrated smoke compares the restored chat with the archived reader.

Manual macOS `migration_smoke` builds [V3 Lab](../desktop-development.md#v3-lab-package) without distribution signing. It runs `node tools/package-smoke.mjs --v3` against Electron and both supported SQLite source versions. A subscribed snapshot and read-only database inspection are required on two launches per source. Each must preserve an interrupted job without starting new work and exclude private evidence text. A separate private Electron turn must refuse activation without a panic. No authenticated prompt runs in CI.

The same job builds the unsigned [recovery app](../desktop-development.md#offline-recovery-package) and sets `ION_RECOVERY_APP` for inspection and migrated smoke. It repeats migrated smoke for Electron JSON, SQLite v1 and SQLite v2. The two SQLite cases use `ION_SQLITE_SOURCE=1` and `ION_SQLITE_SOURCE=2` and give the original Electron reader equivalent JSON. A debug desktop performs the scripted writes. After checking bundle identity and runtime absence, the oracle runs `--prepare-recovery`, `--capture-recovery`, `--restore-checkpoint` and `--edit-restored-chat` in the packaged host. It checks the independent head before and after refused premature and duplicate captures. It verifies refusal with an intact primary, missing custody, repeated restore, an unknown task and missing or mistyped metadata flags. It checks source and primary bytes throughout, plus the restored database, witness and independent head after failed edits. Both paths retain debug reopens and detached UI checks.

The packaged read-only UI must refuse missing custody, no arguments and an ACP override. Two cold starts must report offline status and read history after subscription without changing frozen inputs. Ordinary packages must refuse all four write flags and `--recover-offline`. CI does not upload the recovery app or qualify signed installation or Linux recovery.

Manual `migration_smoke` also runs `ION_PAGING_SKEW=1 node tools/visual-oracle.mjs --v3 --migrate --paging`. The visual artifact allowlist includes `paging.json` and `reopen/paging.json` for the first launch and cold reopen. It excludes profiles, journals and raw traces. Live prompts remain opt-in local checks.

The macOS [package smoke test](../../tools/package-smoke.mjs) requires an explicit refusal of partial and complete debug recovery requests before a profile is created. Include an orphaned previous epoch and a complete renewal request. It also checks the bundled ACP handshake and two ordinary launches. The [VM interruption test](../desktop-development.md#disposable-linux-vm-power-cut) requires separate disposable hardware virtualization and is excluded from the default workspace run.

### Proposed promotion gates

Record each numbered gate separately. Start with independent projections for fresh profiles, Electron 0.1.0 and SQLite v1 and v2. Verify two cold reopens, transactional writes and failure cases before rehearsing activation and both rollback branches on disposable copies. Missing evidence or an unresolved critical defect blocks opt-in trials.

```mermaid
flowchart TD
    PR[Required PR checks] --> Main[Main branch package smoke]
    Main --> Read[01–04 Schema, ownership, roster and sessions]
    Read --> Write[05–11 Writes, recovery, scheduling, evidence and privacy]
    Write --> Cutover[12–13 Cutover and restore]
    Cutover --> UX[14–15 UI and performance]
    UX --> RC[Sign release candidate]
    RC --> Mac[16 macOS arm64 and x64]
    RC --> Linux[16 Linux arm64 and x64]
    Mac --> Gate{All 16 gates passed and no blockers?}
    Linux --> Gate
    Schedule[Scheduled defect review] -.-> Gate
    Gate -->|Yes| Publish[Authorize limited opt-in trials]
    Gate -->|No| Hold[Hold and rerun affected gates]
```

## Code health and size

The **Code health and static analysis** job runs on every Desktop workflow. Strict TypeScript, unused declarations, ESLint warnings and violations of the core dependency boundary fail the job. The boundary check includes transitive dependencies across targets and features. Both native jobs also enforce rustfmt and Clippy. The Electron smoke test applies a [timing adjustment](../../tests/electron-scroll.patch) to the extracted test script so disclosure scrolling finishes before the test sets the reading position. The original application and two-pixel tolerance remain unchanged.

The job summary shows physical LOC by area, additions and removals against the previous push or PR base, and the ten highest cyclomatic scores overall and in changed files. Each row includes the function span and cognitive complexity. Complexity covers Rust, JavaScript (including CommonJS and ESM), TypeScript and Python. LOC also includes CSS, HTML, Objective-C and SQL. Inline tests count toward their containing file.

On pushes and pull requests with a comparison base, [function limits](../../tools/complexity.mjs) are **15 cyclomatic complexity, 20 cognitive complexity and 100 lines**. A score equal to its limit passes. Each metric is independent. A function with cyclomatic complexity 25 may stay at 25 or improve. Once it reaches 18 on the base branch, the next change cannot raise it above 18. Functions match by file and enclosing names, so renames and moves can count as new. Same-name siblings match unchanged scores first, then source order. The analyzer subtracts nested complexity and counts the entire source span for length. File and project LOC are informational. Runs without a base report a snapshot.

To reproduce locally from a clean checkout, run these commands after installing the locked project dependencies.

```sh
cargo install rust-code-analysis-cli --version 0.0.25 --locked --debug
node tests/complexity.mjs
BASE_SHA=$(git rev-parse HEAD^) npm run health
```

Track physical source lines including blank lines and comments by module. Exclude dependencies, generated builds, binary assets, documentation and lockfiles. The [versioned source count](electron-0.1.0.md#measured-source-size) defines the migration reference.

Report Rust, UI, tests, fixtures and legacy code separately during the transition. Compare the same file classes between revisions. Flag growth in frequently changed, complex functions, duplicated permission rules, dead paths, public API churn, flaky tests and slow jobs. Ask for a reason and a focused regression test when a change expands a hotspot. Avoid arbitrary file-length gates and compare package size separately from source size.

Use strict TypeScript checks and ESLint for UI boundaries. Run rustfmt and Clippy on the pinned toolchain. Check that the core cannot import Tauri or provider-specific modules. Review every new unsafe block, filesystem escape, subprocess launch and broad desktop permission. Use cargo-deny for dependency policy and advisories, plus npm audit and a license inventory. Time-limit exceptions with an owner and rationale. Keep release logs free of native session IDs, prompts, local paths and raw tool output.

## Package the runtime deliberately

Ship Codex first through ACP. Pin the [Codex adapter](https://github.com/agentclientprotocol/codex-acp) and compatible Codex executable together. The npm adapter includes a Codex dependency and requires a JavaScript runtime. Prefer a verified standalone adapter plus a known Codex executable. Confirm availability for each target before committing to that route. If a target needs Node, bundle and version the runtime explicitly or hold the release. Test with global Node, npm and Codex absent.

Map [Tauri sidecars](https://v2.tauri.app/develop/sidecar/) to host triples separately from Codex archive selection. Verify Linux sandbox resources and executable permissions. Check built-in MCP availability through negotiated ACP capabilities. Add a packaged stdio helper only when a supported agent requires it. Repeat the matrix for the second agent before claiming support. External MCP server management stays outside this release.

### Proposed Codex package and process layout

Solid arrows show runtime calls. Dotted arrows show required resources or platform dependencies. Bundle the compiled UI and local assets on both platforms. The host supplies the webview. Keep the writable SQLite profile outside the installed bundle.

```mermaid
flowchart TD
    UI[System webview] -->|Tauri IPC| Host[Rust host with embedded migrations and built-in MCP]
    Host -->|Active profile manifest| DB[Local SQLite v3 generation]
    Assets[Compiled UI, icons, renderers and notices] -.-> UI
    Mac[macOS system WebKit] -.-> UI
    Linux[Linux WebKitGTK] -.-> UI
    Host -->|ACP over stdio| Bridge[Packaged Codex adapter]
    Node[Bundled Node for npm adapter only] -.-> Bridge
    Bridge -->|Full| CLI[Packaged Codex executable]
    Bridge -->|Slim| External[Installed Codex executable]
    Sandbox[Linux bwrap resource] -.-> CLI
```

## Protect and promote releases

Give fork jobs read-only access and no signing credentials. Pin CI actions by commit and verify downloaded executables against reviewed digests. Record the source revision, app version, dependency inventory, bridge versions and target checksums. Review redistribution licenses and ship required notices.

Embed immutable migrations in each binary. Publish reader and writer compatibility ranges, migration hashes, package digests, fixture fingerprints, sanitized counts, exclusions, cold-open results and rollback evidence. Exclude real profiles, raw databases, backups, user text and session identifiers from CI artifacts.

Sign nested macOS executables before signing and notarizing the app. Verify the distributed archive after extraction. On Linux, test the oldest supported distribution and publish signed checksums. Promote the exact artifacts that passed validation.

A missing runner or failed required job blocks publication. Retry infrastructure failures with the same inputs. Assign reproducible failures to an owner and rerun affected gates after correction. Keep the compatible recovery build and backups. Pause rollout on upgrade failure and follow the [rollback rehearsal](testing.md#migration-and-rollback-rehearsal). After new writes, keep v3 authoritative unless the older binary verifies a lossless reverse export. Default activation requires a separate decision.
