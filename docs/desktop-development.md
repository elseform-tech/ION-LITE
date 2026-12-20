# Desktop development

[Phase and gate tracker](refactoring/progress.md) · [CI workflow](../.github/workflows/desktop.yml)

Use `codex/ion-lite-tauri` for the Tauri rebuild. This checkout runs Tauri. Electron 0.1.0 is an optional external reference. The comparisons below cover selected behaviors and screens. Full parity is still unverified.

## Set up

For the CI toolchain use Node 24.24.0 and Rust 1.98.0 with rustfmt and Clippy. Use macOS 14+ or Linux on arm64 or x64, Node 22.18+ on the 22.x line or Node 24+ with npm, stable Rust with Cargo and a graphical session. Install Xcode Command Line Tools on macOS and verify that the SQLite CLI is available at `/usr/bin/sqlite3` for package smoke. On Linux install the `sqlite3` CLI for fault injection, a C/C++ toolchain, pkg-config, WebKitGTK 4.1 development files, OpenSSL, librsvg and Ayatana AppIndicator and libxdo development packages. See the workflow for the Ubuntu graphical smoke dependencies.

From the repository root in a clean checkout, run these commands in one shell. Keep optional npm dependencies enabled. [Desktop preparation](../tools/prepare-desktop.mjs) copies the host Node runtime, Codex and its ACP adapter into the app resources.

```sh
git switch codex/ion-lite-tauri
npm ci
cargo fetch --locked
scratch="$(mktemp -d)" || exit 1
mkdir "$scratch/desktop" "$scratch/electron" "$scratch/sample"
printf 'Open this disposable project in Ion: %s\n' "$scratch/sample"
```

## Slim package

Choose Slim when a trusted native Codex CLI is already installed. It keeps Node and the ACP adapter in the bundle and shares the installed Codex and its helpers. The developer build still stages the full toolchain. The savings apply to the distributed app. Keep the full edition for machines without Codex or when you need the exact packaged CLI version.

On macOS, run these from the checkout after setup.

```sh
npm run build:slim -- --no-sign --bundles app -- --locked
node tools/package-smoke.mjs --slim "$PWD/src-tauri/runtime/bin/codex"
```

The check uses an isolated home, verifies the runtime file list, tests external CLI discovery and runs the normal package probes. Both build commands reuse the same bundle output directory. Copy the first app elsewhere before building the other edition.

Slim checks the user's local bin directory, standalone Codex installation and Applications folder, then Homebrew, system bin directories and the system Applications folder. It never searches the open project. To override discovery, open **Settings → Codex → Choose Codex executable**. Use **Use automatic detection** to reset the saved choice. Full and Slim share the same Ion profile unless you set `ION_HOME`.

## Run Tauri without an account

Use `npm start` for development and `npm run build` for a native bundle. The aliases `npm run start:desktop` and `npm run build:desktop` remain available.

```sh
ION_HOME="$scratch/desktop" \
ION_ACP_EXECUTABLE="$PWD/tests/fixtures/agent.mjs" \
npm start
```

Open the printed sample folder. The [fixture](../tests/fixtures/agent.mjs) must be executable and have Node on PATH. It replaces the adapter for this launch only. Use a fresh chat for each case and match capitalization.

| Prompt | What to check |
| --- | --- |
| `Hello` | Two message chunks combine into “Counted archives”. |
| `Test approval` | Choose Deny and expect “Denied”. Repeat with Allow once for “Approved”. The fixture never runs the displayed copy command. |
| `Test stop` | Press Stop while the fixture waits. Check that the turn ends without a late answer. |
| `@Engineering Test dispatch` | Select Engineering from the mention picker. Check Activity for the read-only “Check release” assignment through `ion_dispatch` and expect “Dispatch complete”. |

Quit and rerun with the same profile to inspect saved history. The dev script disables file watching, so restart after edits. Omitting `ION_ACP_EXECUTABLE` selects the normal Codex path and may require sign-in. `ION_HOME` isolates Ion data only. Keep real projects and credentials out of fixture runs.

## Check the active checkout

Quit the app and run these checks from the Tauri repository root. `npm test` prepares desktop assets and builds `target/debug/ion-lite` before running `cargo test --workspace --locked`. The [process tests](../src-tauri/src/flows.rs) launch that executable as a stdio helper, even when Cargo uses a custom target directory for tests.

```sh
npm run lint
npm run typecheck
cargo fmt --all -- --check
npm test
cargo clippy --locked --workspace --all-targets -- -D warnings
```

## Compare with Electron

The historical tests, command oracle and backend benchmark need the archived source. From the Tauri root, export the pinned revision into a fresh directory outside the checkout. Use a clone containing that commit. Keep the environment variable set for this shell. The oracle and benchmark execute code from that directory, so use only a trusted archive.

```sh
baseline=93d2cf9ae64bcc75161bb4920d0da6dc9dcbe832
git cat-file -e "$baseline^{commit}" || exit 1
export ION_ELECTRON_ROOT="$(cd "$scratch" && pwd -P)/electron-source"
mkdir "$ION_ELECTRON_ROOT"
git archive "$baseline" | tar -xf - -C "$ION_ELECTRON_ROOT"
(cd "$ION_ELECTRON_ROOT" && npm ci)
node tests/oracle.mjs
```

The [command oracle](../tests/oracle.mjs) compares the archived JavaScript commands and resulting state against Rust. To rerun the original Node tests and graphical smoke, use the external directory. The old smoke harness simulates Codex and can time out on hidden windows. The later harness fixes recorded in [the tracker](refactoring/progress.md#run-evidence) postdate this archive.

```sh
(cd "$ION_ELECTRON_ROOT" && npm test && npm run test:ui)
```

For manual comparison or import rehearsal, quit Tauri, launch Electron below and open the sample folder. Live Electron requests use the local Codex CLI. Quit Electron before resuming Tauri.

```sh
(cd "$ION_ELECTRON_ROOT" && ION_HOME="$scratch/electron" npm start)
```

## Check the native UI

On macOS, run these from the Tauri root after the workspace build. They use checked-in screenshots and the synthetic agent, so no Electron checkout is required. In this checkout, `npm run test:ui` prepares assets and runs the first command.

```sh
node tools/visual-oracle.mjs --smoke
node tools/visual-oracle.mjs
```

The [native smoke](../tools/visual-oracle/smoke.js) exercises chat, stop, permission, denial, Engineering dispatch and history. The [visual comparison](../tools/visual-oracle.mjs) writes captures, differences and `results.json` for [14 reference views](refactoring/screens.md) to the printed directory. Review the differences manually. There is no automatic pixel threshold.

Run `node tools/compare.mjs <captured-output-dir>` with the directory containing `results.json` from the full run. Open `comparison/index.html` inside that directory to inspect the originals, captures and differences. The [comparison builder](../tools/compare.mjs) verifies the baseline checksums first.

### Offline stream timing

On macOS, finish [setup](#set-up) and `npm run prepare:desktop`. Run the Tauri command from the checkout root. For the optional [Electron equivalent](../tools/benchmark-electron.cjs), first extract and install the [external baseline](#compare-with-electron) and keep `ION_ELECTRON_ROOT` exported. Run each separately on the same idle host.

```sh
node tools/visual-oracle.mjs --stream
"$ION_ELECTRON_ROOT/node_modules/.bin/electron" tools/benchmark-electron.cjs
```

Both use disposable projects and simulated responses with 100 timestamps spaced roughly 40 ms apart. Compare the number of DOM updates and median and p95 delay from emission to DOM observation. The measurement excludes screen paint and real model latency. Both print JSON. Tauri also saves `stream.json` in the printed directory.

Run `node tools/visual-oracle.mjs --smooth` separately to type a draft, scroll away from the latest message and press Stop during a long simulated response. Inspect `smooth.json` for animation frame gaps, scroll drift and time to observe cancellation. Frame callbacks approximate responsiveness and cannot prove that every frame reached the screen. The macOS pull request workflow saves both offline reports.

Run `node tools/visual-oracle.mjs --department` to create and rename a department, move a member, retain a selected mention, add a custom Ion and verify identities after restart. This offline test also runs on macOS pull requests.

### Opt-in live Codex checks

**These macOS author checks send real prompts and consume model quota. Keep them out of CI.** Complete [setup](#set-up), run `npm run prepare:desktop` and use a signed-in Codex account. The [runner](../tools/visual-oracle.mjs) creates a temporary Northstar project and Ion profile but retains your home directory and Codex configuration. The agent can execute code locally. Review the task scripts and use an account and environment suitable for that access. Inspect captures and project files before sharing them.

Choose one scenario per run. Append `--slim` to use the installed CLI in the Tauri development host.

| Command | What it exercises |
| --- | --- |
| `node tools/visual-oracle.mjs --live-stream` | Measure 32 identical-format sentences at animation frames in a new chat. Require the exact final answer. |
| `node tools/visual-oracle.mjs --live-team` | Create Revenue and Reliability, assign Research and QA, reconcile a revised ledger and merge outages. Verify the individual reports, overlap and Chief’s adjusted result. |
| `ION_TEAM_CASE=capacity node tools/visual-oracle.mjs --live-team` | Create Demand and Resilience. Compute peak five-minute traffic and capacity after losing a zone, then verify the resulting spare capacity. |
| `node tools/visual-oracle.mjs --live-department` | Create Performance, address the department and verify the sole custom member completed the read-only request in SQLite. Reopen the roster. |
| `node tools/visual-oracle.mjs --live-temporary-department` | Request two temporary localization specialists, check separate file results, save the department and verify both permanent IDs after restart. |
| `node tools/visual-oracle.mjs --live` | Check an arithmetic reply and an Engineering assignment that reads the seeded sample file. |
| `node tools/visual-oracle.mjs --challenge` | Ask Codex to write and test a Python stock ledger. The [verifier](../tools/visual-oracle/challenge.mjs) executes the generated script using Python 3 located by `xcrun`. Only this verification step uses the harness’s macOS `sandbox-exec` policy. |
| `node tools/visual-oracle.mjs --schedule` | Check the exact [schedule solution](../tools/visual-oracle/schedule.mjs) including tie-breaking. Use `/usr/bin/sqlite3` to confirm one completed read-only Engineering assignment. |

For the live Electron comparison, follow [Compare with Electron](#compare-with-electron), then run `"$ION_ELECTRON_ROOT/node_modules/.bin/electron" tools/live-electron.cjs`. Both versions use [the same renderer probe](../tools/visual-oracle/live-stream.js) with GPT-6.3 Astra and low effort. Keep Tauri on the bundled runtime for matching CLI versions. Alternate the order across pairs, keep each window visible and compare the `ION_METRICS` records. The timing starts on Send and includes each app’s normal routing. Only answer text matching the expected prefix contributes to the trace. Frame samples approximate visible text, without measuring physical display paint or separating provider time from host processing.

For the department runs use the same [workloads](../tools/visual-oracle/team-workload.mjs) and [UI driver](../tools/visual-oracle/live-team.js) on both hosts. After setting `ION_ELECTRON_ROOT`, repeat the two Tauri commands above with their Electron counterparts in reverse order.

```sh
"$ION_ELECTRON_ROOT/node_modules/.bin/electron" tools/live-electron.cjs --live-team
ION_TEAM_CASE=capacity "$ION_ELECTRON_ROOT/node_modules/.bin/electron" tools/live-electron.cjs --live-team
```

Record only successful `ION_METRICS` pairs. Keep failed attempts separately and report why they failed. The team driver checks two concurrent, completed read-only jobs against the persisted turn, the pinned settings and expected text in the UI. Compare first worker text (`firstWorkerMs`), first matching Chief answer prefix (`firstFinalMs`) and completion (`endMs`) separately. Earlier Chief narration can appear while workers start.

The live Tauri driver enables `ION_TRACE_LATENCY` in debug builds. Each `ION_PHASE` line reports milliseconds from that ACP process’s own start for initialization, session readiness, prompt submission, first message chunk and completion. Concurrent rows overlap. First chunk may be progress and differs from the first visible answer. The phase trace omits prompt text and account identifiers.

## Rehearse a history import

Close both apps after creating a project in the disposable Electron profile. Keep the source unchanged. Launch Tauri with a new empty profile and the fixture.

```sh
mkdir "$scratch/import"
cp "$scratch/electron/projects.json" "$scratch/history.json"
ION_HOME="$scratch/import" ION_ACP_EXECUTABLE="$PWD/tests/fixtures/agent.mjs" npm start
```

Before adding any project, choose **Settings → Codex → Import Electron history…** and select the copied `history.json`. Check the roster and chat order. Quit and repeat the launch command twice with the same profile to check for duplicates. This exercises import only. See [migration and recovery](refactoring/migration.md) for rollback requirements.

## Compare performance

After [setup](#set-up), run `npm test` and follow [Compare with Electron](#compare-with-electron) to set `ION_ELECTRON_ROOT`. Run the [backend comparison](../tools/benchmark-stream.mjs) from the Tauri root.

```sh
node tools/benchmark-stream.mjs
```

The script loads the archived JavaScript in memory and runs the Rust host benchmark in release mode. It checks matching payload sizes and persisted text for histories of 1 and 1,000 turns with 1,024 bytes of text per turn. Each row reports median and p95 nanoseconds across 41 samples after warmup. Full snapshots, active-turn deltas and synchronous saves measure different work. Electron replaces a JSON file and Rust updates SQLite rows. The comparison excludes IPC, rendering, deferred saves and live model requests.

On macOS, use a packaged Electron 0.1.0 `Ion.app` and the Tauri build under `dist/tauri/Ion Lite.app`. To stage a fresh Tauri bundle after `npm run build`, use the commands below with an empty destination. Replace the example Electron path.

```sh
mkdir -p dist/tauri
ditto "target/release/bundle/macos/Ion Lite.app" "dist/tauri/Ion Lite.app"
node tools/benchmark-desktop.mjs "/path/to/Ion.app" 5
```

The [desktop comparison](../tools/benchmark-desktop.mjs) alternates launch order over five pairs with fresh and reused profiles. Timing ends at the synthetic catalog request. The two apps use different protocol calls, and neither marker establishes when the UI is interactive. Summed process RSS can double-count shared pages. Avoid concurrent WebKit launches because the script attributes newly observed WebKit helpers to Tauri.

## Reproduce focused checks

After desktop preparation, run the [release-mode history benchmark](../src-tauri/src/performance.rs) separately from the normal test suite.

```sh
cargo test --locked --release -p ion-lite performance:: -- --ignored --nocapture
```

Record host load, revision, sample count and median/p95 in nanoseconds. Compare like histories and keep busy-host runs separate. The 1,000-turn case persists the working row before timing. The local channel excludes webview rendering. Send regressions and reproduction details to **Performance & Optimization** for triage against [recorded runs](refactoring/progress.md#run-evidence).

For extended checks, follow the tool versions and installation commands in [scheduled checks](../.github/workflows/scheduled.yml). Keep mutation and benchmark runs separate to avoid distorting timings. For non-host Rust coverage, install llvm-tools-preview and cargo-llvm-cov as in the [desktop workflow](../.github/workflows/desktop.yml).

```sh
cargo llvm-cov --locked --workspace --exclude ion-lite --summary-only
cargo test --locked -p ion-core --test scheduler_guards
cargo +nightly-2026-10-12 fuzz run dispatch -- -runs=10000
cargo mutants --cargo-arg=--locked -p ion-core --file crates/ion-core/src/scheduler.rs
cargo mutants --cargo-arg=--locked -p ion-storage --re 'Store::(claim|finish)'
npm audit
cargo deny --locked check advisories
```

## Package and recover

Run `npm run build` for a host Tauri bundle under `target/release/bundle/` with the default Cargo target directory. On macOS, run `node tools/package-smoke.mjs` after building the app bundle. The [package smoke](../tools/package-smoke.mjs) checks the bundled versions and initializes the real Codex ACP adapter without sending a prompt. It then uses a synthetic catalog for two cold app launches with the same temporary profile and checks for one saved project each time. To check an extracted bundle, pass its quoted `Contents` path to the script. Authenticated requests and session continuity need separate evidence.

For a local macOS test archive, build an unsigned app and apply an ad hoc signature to a disposable copy. This signs without a developer identity and does not provide notarization. Verify the extracted copy before sharing test results.

```sh
set -e
npm run build -- --no-sign --bundles app -- --locked
stage="$(mktemp -d)"
ditto "target/release/bundle/macos/Ion Lite.app" "$stage/Ion Lite.app"
codesign --force --deep --sign - "$stage/Ion Lite.app"
ditto -c -k --keepParent "$stage/Ion Lite.app" "$stage/desktop.zip"
ditto -x -k "$stage/desktop.zip" "$stage/check"
codesign --verify --deep --strict "$stage/check/Ion Lite.app"
node tools/package-smoke.mjs "$stage/check/Ion Lite.app/Contents"
shasum -a 256 "$stage/desktop.zip"
```

For an unknown dispatch outcome, inspect Activity and the workspace before any recovery attempt. [Dispatch](../src-tauri/src/team.rs) caches full replies in memory and saves only a success flag as the result. Do not replay a prompt to recover a missing reply.

To reopen the reference, use the [external Electron launch](#compare-with-electron) and the original disposable Electron profile. Keep the apps closed while switching. The alpha has no reverse export. Reopening the older profile cannot restore workspace edits or subsequent Tauri history.
