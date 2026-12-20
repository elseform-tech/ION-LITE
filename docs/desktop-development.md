# Desktop development

[Phase and gate tracker](refactoring/progress.md) · [CI workflow](../.github/workflows/desktop.yml)

Use `codex/ion-lite-tauri` for the Tauri rebuild. Electron 0.1.0 remains the reference. The comparisons below cover selected behaviors and screens. Full parity is still unverified.

## Set up

For the CI toolchain use Node 24.24.0 and Rust 1.98.0 with rustfmt and Clippy. Use macOS 14+ or Linux on arm64 or x64, Node 22.12+ with npm, stable Rust with Cargo and a graphical session. Install Xcode Command Line Tools on macOS and verify that the SQLite CLI is available at `/usr/bin/sqlite3` for package smoke. On Linux install a C/C++ toolchain, pkg-config, WebKitGTK 4.1 development files, OpenSSL, librsvg and Ayatana AppIndicator and libxdo development packages. See the workflow for the Ubuntu graphical smoke dependencies.

From the repository root in a clean checkout, run these commands in one shell. Keep optional npm dependencies enabled. [Desktop preparation](../tools/prepare-desktop.mjs) copies the host Node runtime, Codex and its ACP adapter into the app resources.

```sh
git switch codex/ion-lite-tauri
npm ci
cargo fetch --locked
scratch="$(mktemp -d)" || exit 1
mkdir "$scratch/desktop" "$scratch/electron" "$scratch/sample"
printf 'Open this disposable project in Ion: %s\n' "$scratch/sample"
```

## Run Tauri without an account

```sh
ION_HOME="$scratch/desktop" \
ION_ACP_EXECUTABLE="$PWD/tests/fixtures/agent.mjs" \
npm run start:desktop
```

Open the printed sample folder. The [fixture](../tests/fixtures/agent.mjs) must be executable and have Node on PATH. It replaces the adapter for this launch only. Use a fresh chat for each case and match capitalization.

| Prompt | What to check |
| --- | --- |
| `Hello` | Two message chunks combine into “Counted archives”. |
| `Test approval` | Choose Deny and expect “Denied”. Repeat with Allow once for “Approved”. The fixture never runs the displayed copy command. |
| `Test stop` | Press Stop while the fixture waits. Check that the turn ends without a late answer. |
| `@Engineering Test dispatch` | Select Engineering from the mention picker. Check Activity for the read-only “Check release” assignment through `ion_dispatch` and expect “Dispatch complete”. |

Quit and rerun with the same profile to inspect saved history. The dev script disables file watching, so restart after edits. Omitting `ION_ACP_EXECUTABLE` selects the normal Codex path and may require sign-in. `ION_HOME` isolates Ion data only. Keep real projects and credentials out of fixture runs.

## Compare with Electron

Quit Tauri first. Launch Electron with its own profile and open the sample folder. Live Electron requests use the local Codex CLI. Its UI smoke test simulates Codex.

```sh
ION_HOME="$scratch/electron" npm start
```

After quitting Electron, run the checks from the repository root.

```sh
npm run lint
npm test
npm run test:ui
npm run typecheck
npm run prepare:desktop
cargo fmt --all -- --check
cargo build --locked -p ion-lite
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
node tests/oracle.mjs
```

The [command oracle](../tests/oracle.mjs) compares project command results and resulting state between JavaScript and Rust. On macOS run both modes after building.

```sh
node tools/visual-oracle.mjs --smoke
node tools/visual-oracle.mjs
```

The [native smoke](../tools/visual-oracle/smoke.js) exercises chat, stop, permission, denial, Engineering dispatch and history. The [visual comparison](../tools/visual-oracle.mjs) writes captures, differences and `results.json` for [14 reference views](refactoring/screens.md) to the printed directory. Review the differences manually. There is no automatic pixel threshold.

Run `node tools/compare.mjs <captured-output-dir>` with the directory containing `results.json` from the full run. Open `comparison/index.html` inside that directory to inspect the originals, captures and differences. The [comparison builder](../tools/compare.mjs) verifies the baseline checksums first.

## Rehearse a history import

Close both apps after creating a project in the disposable Electron profile. Keep the source unchanged. Launch Tauri with a new empty profile and the fixture.

```sh
mkdir "$scratch/import"
cp "$scratch/electron/projects.json" "$scratch/history.json"
ION_HOME="$scratch/import" ION_ACP_EXECUTABLE="$PWD/tests/fixtures/agent.mjs" npm run start:desktop
```

Before adding any project, choose **Settings → Codex → Import Electron history…** and select the copied `history.json`. Check the roster and chat order. Quit and repeat the launch command twice with the same profile to check for duplicates. This exercises import only. See [migration and recovery](refactoring/migration.md) for rollback requirements.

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

Run `npm run build:desktop` for a host Tauri bundle under `target/release/bundle/` with the default Cargo target directory. Run `npm run build` for Electron in `dist/`. On macOS, run `node tools/package-smoke.mjs` after building the app bundle. The [package smoke](../tools/package-smoke.mjs) checks the bundled versions and initializes the real Codex ACP adapter without sending a prompt. It then uses a synthetic catalog for two cold app launches with the same temporary profile and checks for one saved project each time. To check an extracted bundle, pass its quoted `Contents` path to the script. Authenticated requests and session continuity need separate evidence.

For a local macOS test archive, build an unsigned app and apply an ad hoc signature to a disposable copy. This signs without a developer identity and does not provide notarization. Verify the extracted copy before sharing test results.

```sh
set -e
npm run build:desktop -- --no-sign --bundles app -- --locked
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

To return to Electron, quit both apps, preserve local changes, switch to `main` and rerun `npm ci`. For the preserved 0.1.0 baseline, use `git switch backup/ion-lite-electron-0.1.0` instead. Reuse only the Electron scratch profile. Switching branches does not restore profile data or undo workspace edits.
