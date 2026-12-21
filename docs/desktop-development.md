# Desktop development

[Phase and gate tracker](refactoring/progress.md) · [CI workflow](../.github/workflows/desktop.yml)

**Current schema.** Ordinary Full and Slim launches and the Electron import screen use six-table SQLite v2. Debug builds and the separate [V3 Lab package](#v3-lab-package) support an isolated v3 desktop. See [SQLite v3](refactoring/data-model.md) for the approved 13-table design and [readiness](refactoring/progress.md#database-readiness) for outstanding work. There is no in-place v3 upgrade command. The [debug migration rehearsal](#rehearse-a-migrated-v3-desktop) requires a separate disposable profile.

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

## Linux speech packaging and benchmarks

For native Linux x64 and arm64 builds install `curl`, `unzip`, `libportaudio2`, `libasound2-plugins`, `libatomic1` and `libstdc++6` alongside the desktop prerequisites. Build on the target architecture. The macOS build uses Apple Speech and skips the Linux assets.

On the first Linux `npm run prepare:desktop`, [the staging script](../tools/prepare-dictation.mjs) verifies pinned SHA-256 digests for the Vosk 0.3.45 wheel and the small US English 0.15 model. Only the native library is extracted from the wheel. The compiler links [the speech helper](../tools/linux-dictation.rs) against that library and the system PortAudio library. The helper, model, notices and library travel together in `runtime/dictation/`. For offline builds, prefill `$XDG_CACHE_HOME/ion-lite/dictation` (defaults to `~/.cache/ion-lite/dictation`) with both original archives. Setting `CARGO_NET_OFFLINE=true` prevents downloads. A checksum mismatch stops preparation.

To test a Debian package, install `pulseaudio`, `pulseaudio-utils` and `espeak-ng` on a test machine. Run the following as a regular user after installing the package. The benchmark uses a private virtual audio source with generated speech and refuses a non-virtual input.

```sh
node tools/benchmark-dictation.mjs "/usr/lib/Ion Lite/runtime/dictation/ion-dictation" --runs 5 --long
```

Each trial starts a fresh process. OS file caches can carry over. The measurements cover time to the listening event, time from starting playback to first partial text (including audio buffering), the helper's Linux peak RSS, recognized segments and time from Stop to both final text and process exit. The long trial repeats a phrase for at least 65 seconds before the last utterance. The benchmark checks the last word “team” and reports whether a segment arrived before Stop. Human speech accuracy needs a separate evaluation. See the [ARM64 benchmark results](linux-dictation-benchmark.md).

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

## Check v3 staging

After [setup](#set-up), run the storage crate tests from the repository root. They include existing storage checks and synthetic v3 cases. No desktop launch, account or personal profile is needed.

```sh
cargo test --locked -p ion-storage
cargo build --locked -p ion-lite
cargo test --locked -p ion-lite v3_rehearsal
```

To check [approval expiry and revocation](refactoring/progress.md#phase-4--approval-and-dispatch-expiry) offline on Unix after building the helper, run these tests. The successful control copies a disposable file.

```sh
cargo test --locked --offline -p ion-acp expired_approval
cargo test --locked --offline -p ion-mcp accepted_socket
cargo test --locked --offline -p ion-lite -- sandbox_permission revoking_chief chief_dispatch_replay unknown_worker_effect dispatch::
```

To isolate the [interrupted dispatch test](../src-tauri/src/v3_rehearsal.rs#L1158) on Unix, build the debug helper as above and run from the repository root.

```sh
cargo test --locked -p ion-lite v3_rehearsal::interrupted_dispatch_preserves_unknown_effect -- --exact
```

The offline test interrupts dispatch before worker claim (`claim`), after a workspace write (`effect`), before result persistence (`result`) and after commit but before reply (`reply`). Only the synthetic fixture exercises actual writes. A verified queued batch that never launched is cancelled. The write and uncommitted report cases retain an unknown effect. The lost reply preserves both completed reports. A worker-only crash after writing leaves a partial turn, a failed worker, a skipped reviewer and an unknown effect. Duplicate requests must recover the same receipt without repeating work.

The `effect` case also checks reconciliation. Deletion and checkpointing stay blocked pending inspection. Replacing the file with identical bytes invalidates inspection. Recording `retain_history` permits a checkpoint and two read-only previews. After simulated primary loss, two offline opens retain the unknown outcome and refuse fresh dispatch. This exercises process interruption only.

The [staging library](../crates/ion-storage/src/v3/mod.rs) accepts fresh, Electron JSON and SQLite v1/v2 sources. Use disposable fixtures only. The [generation writer](../crates/ion-storage/src/generation.rs) creates a separate `v3/<generation_id>/ion.sqlite3`, checks it twice through fresh read-only connections and records readiness in `pending-migration.json`. Readiness does not switch the desktop to v3. A changed source or incomplete generation requires inspection. Keep the original unchanged.

See [database readiness](refactoring/progress.md#database-readiness) for outstanding integration, restore and release checks. The standalone Ion CLI remains deferred.

### Run a fresh v3 desktop

After setup, use a fresh directory for each experiment. Keep the same path to check a restart. A debug binary requires both variables below. Release builds reject the switch. Launching against a v2 profile, an offline stage or an incomplete sandbox fails closed.

```sh
npm run prepare:desktop
cargo build --locked --workspace
sandbox="$(mktemp -d)" || exit 1
ION_HOME="$sandbox" ION_V3_SANDBOX=1 ./target/debug/ion-lite --project="$scratch/sample"
```

The sandbox writes only `$sandbox/v3/sandbox/ion.sqlite3` for history. Close the window and repeat the last command to reopen. The host checks a private profile lock, identity, schema, integrity and foreign keys, then marks interrupted work stopped. The saved conversation can reopen without restoring a provider session or granting permissions. Use disposable project files too. A live model can act on its project.

For automated checks on macOS, the driver selects a fresh profile and project for each invocation. The first three commands use fixtures. The fourth compares 14 screenshots with the archived Electron reference using the normal visual driver.

```sh
node tools/visual-oracle.mjs --v3 --smoke
node tools/visual-oracle.mjs --v3 --department
node tools/visual-oracle.mjs --v3 --stream
node tools/visual-oracle.mjs --v3
```

Use the [live checks](#opt-in-live-codex-checks) with `--v3` for Codex. These consume quota. The [Electron comparison](#compare-with-electron) uses a separate archive. Keep incomplete turns and missed overlap observations out of timing pairs. Check for one receipt per accepted send, one operation per dispatch and no new turns after reopening.

This path cannot adopt a pending generation, delete a project or chat, import history or switch an existing profile. Independent review needs trusted evidence before completion. The debug host retains the existing in-memory streaming and notification protocol.

### Check department memory

After the debug build above, run these offline checks on macOS. The native driver creates a fresh disposable Lab profile and uses a synthetic provider. It checks automatic learning, reuse in another chat, saved-only mode and forgetting across cold launches.

```sh
cargo test --locked --offline -p ion-storage --lib memory_
node tools/visual-oracle.mjs --v3 --memory
```

In V3 Lab, open **Team → Memory** for a permanent department. The project starts **Off**. Saving **Saved notes only** or **Automatic** upgrades the whole lab database to v4. Keep separate v3 profiles for rollback and recovery. Both enabled modes support manual notes. Automatic also observes local package, build, Python configuration and test markers after successful work. See [department memory](refactoring/department-memory.md) and [acceptance checks](refactoring/testing.md#department-memory-gates).

### Check the offline v5 migration

Run these from the repository root on macOS or Linux with the debug build prepared. Tests create disposable profiles. No model or account is required.

```sh
cargo test --locked --offline -p ion-storage --test v5_schema
cargo test --locked --offline -p ion-storage --lib v3::hybrid
cargo test --locked --offline -p ion-lite v5_rehearsal_refuses_chat_before_provider_setup
```

[Phase 2](refactoring/sqlite-v5.md#version-transition) has no upgrade button or startup conversion. The explicit storage call or an explicit debug Lab upgrade converts the sandbox. Standard chat and downgrade tools still refuse v5. Keep the entire disposable generation together, including its private backup. A snapshot contains chat history and account-scoped notes.

#### Check offline v5

Phases 3 through 5 exercise the [learning writer](../crates/ion-storage/src/v3/hybrid/learning/mod.rs) in disposable SQLite profiles. From the repository root with locked dependencies cached, run the storage integration cases first, then the full learning gate.

```sh
cargo test --locked --offline -p ion-storage --lib v3::hybrid::learning::tests::
cargo test --locked --offline -p ion-storage --lib v3::hybrid::learning::
cargo test --locked --offline -p ion-acp reference::
cargo test --locked --offline -p ion-lite hybrid::
```

Confirm each filter runs tests and reports zero failures. The second command also checks extraction, file evidence, promotion, conflict resolution, Undo and Forget. Run the broader migration gate to verify unpinning across a v4 upgrade. A focused pass cannot clear a failing full gate. The broader `v3::hybrid` command above includes both migration and learning.

The [learning](refactoring/testing.md#phase-3-offline-learning) and [promotion](refactoring/testing.md#phase-4-promotion-and-conflicts) matrices check committed rows and source links. These commands use synthetic inputs and require no account or provider. The final two commands check [Phase 5 delivery](refactoring/testing.md#phase-5-scoped-acp-delivery). On macOS and Linux the debug host starts an isolated Python 3 peer over stdio. Its temporary request captures stay local. The desktop tests also cover v5 settings and opt-out with a scripted account. Real-model recall needs separate qualification.

#### Check the v5 desktop

Use a disposable Mac or Linux debug Lab. **The upgrade is irreversible for this copy.** Older versions cannot open it. No standard profile changes. Run the synthetic tests first. The browser test requires Chrome or an executable path in `CHROME_BIN` and uses a temporary profile with a mock keychain.

```sh
npm run prepare:desktop
node tests/desktop-memory.mjs
cargo test --locked --offline -p ion-lite hybrid::desktop_tests
cargo test --locked --offline -p ion-storage --lib hybrid::learning::dashboard
cargo test --locked --offline -p ion-storage --lib hybrid::learning::account_tests
```

For manual checks, point `ION_ACP_EXECUTABLE` at a trusted test adapter supporting account status. Without an override the app uses the configured provider and can send real prompts. This example creates a new disposable profile and a separate workspace.

```sh
cargo build --locked --offline -p ion-lite --features custom-protocol
lab=$(mktemp -d)
mkdir "$lab/Orchard"
ION_HOME="$lab/profile" ION_V3_SANDBOX=1 ION_V5_SANDBOX=upgrade target/debug/ion-lite --project="$lab/Orchard"
```

Use `ION_V5_SANDBOX=1` on later launches to require an existing v5 database. The debug path refuses migration sources and recovery profiles. In **Settings → Memory**, check that **Off** is the default and the preferences request reads no notes. Select **Automatic**, opt into **Decisions & feedback** and **Share project memory**, then save. This choice applies to current and future projects for the verified account in this local profile. No cloud sync occurs.

Send a synthetic decision through the scripted peer. Open **Memory** in the floating Ion menu. In the side panel, check **Project** and the permanent department shortcuts separately. Open a department directly from Team. Check the source, then compare actual outbound blocks in a fresh chat, with **Task access → Skip memory for this request**, and after selecting **Off**. Answer text alone cannot establish recall.

Re-enable account memory and add another disposable project. Check that it inherits the enabled account policy without inheriting notes. Turn on **Exclude this project**, cycle account memory Off and On and reopen. Check that the exclusion persists and that removing it does not restore an earlier exclusion on restart. The [test matrix](refactoring/testing.md#phase-6-desktop-controls) distinguishes this rehearsal from live provider, spoken VoiceOver and Linux desktop qualification.

### V3 history paging

The [v3 overview](../crates/ion-storage/src/v3/desktop_read.rs) starts with up to 50 active and 50 archived chat summaries per project. Opening a chat loads its newest 10 turns. Request earlier pages to read older turns. Jobs are scoped to the loaded turns. Activity stays closed until clicked. Its continuation fetches 100 display entries at a time without delaying the final answer. Search returns 50 matches per page, including archived and unloaded chats. Scanning for a rare term can still take time. Opened pages can accumulate in the renderer until the window closes.

After the macOS debug build, use this offline scenario to inspect the migrated sidebar and chat page boundaries.

```sh
node tools/visual-oracle.mjs --v3 --migrate --paging
```

The paging probe drops one snapshot and checks the next focus refresh without changing the saved history. It also checks focus after closing Settings and an enlarged project-local PNG in a migrated reply. `paging.json` includes the debug host’s peak resident bytes, time to the WebView handle and probe duration. These measurements exclude memory in WebKit subprocesses. The handle can arrive before visible content.

To add a single 10,000-turn chat, run the offline probe on initial import and a cold process reopen.

```sh
ION_PAGING_SKEW=1 node tools/visual-oracle.mjs --v3 --migrate --paging
```

Compare `paging.json` and `reopen/paging.json` in the output directory. Each `skew` section records the first and second page times and a rare search. Both pages must return 10 turns each. Searching must leave only the 20 loaded turns rendered.

For synthetic disk and memory measurements run `cargo test --locked --offline -p ion-storage --test desktop_pages disk_pages -- --exact --ignored --nocapture` with the locked dependencies already cached. This launches fresh processes on warm OS caches. Compare the database open cost separately from the bounded page reads.

To compare 0, 1, 10, 1,000 and 10,000 turns, run `cargo test --locked --offline -p ion-storage --test desktop_pages projection_sizes -- --exact --ignored --nocapture`. This measures one chat on disk, the serialized response size and 21 warm reads per size. On Linux, readable `/proc/self/io` counters also show process read deltas for the first overview and chat after reopening the connection. The OS may already have the data cached.

### Rehearse a migrated v3 desktop

**Debug builds only. Use synthetic data and disposable workspaces.** After [setup](#set-up), run `npm run prepare:desktop` and `cargo build --locked --workspace`. Create a private parent directory with mode `0700`. Use absolute canonical paths for all three kinds of sibling directly inside it.

- `ION_HOME` must be an existing, empty directory on first launch. Never point it at a personal profile.
- `ION_V3_MIGRATE_FROM` must name a closed, regular Electron `projects.json` or SQLite v1/v2 `*.sqlite3` file. Keep the file frozen. No aliases, hard links or SQLite journal, WAL or SHM sidecars are allowed. Advisory locks cannot prevent an unrelated writer from changing the source.
- Every project’s `cwd` must name its own existing sibling directory, distinct from the profile. See [path validation](../src-tauri/src/migration_scope.rs).

From the repository root, create a minimal synthetic project in a new directory. Keep this shell open for the restart.

```sh
lab="$(mktemp -d)" || exit 1
lab="$(cd "$lab" && pwd -P)" || exit 1
chmod 700 "$lab"
mkdir "$lab/profile" "$lab/Northstar"
node -e 'console.log(JSON.stringify([{id:"sample",name:"Northstar",cwd:process.argv[1],bots:[],departments:[],tasks:[]}]))' "$lab/Northstar" > "$lab/projects.json"

ION_HOME="$lab/profile" ION_V3_SANDBOX=1 ION_V3_MIGRATE_FROM="$lab/projects.json" ./target/debug/ion-lite
```

Quit and rerun **only the launch line** with the exact same profile path, source path and unchanged source. Leave the workspaces in place. Custom runtime changes are disabled in this mode. Keep the source for inspection if reopening fails. There is no automatic profile switch or rollback, and returning to v2 does not reverse workspace edits.

On macOS, use the offline fixture for the automated migration rehearsal.

```sh
node tools/visual-oracle.mjs --v3 --migrate --smoke
node tools/visual-oracle.mjs --v3 --migrate --account
node tools/visual-oracle.mjs --v3 --migrate --renderer
node tools/visual-oracle.mjs --v3 --migrate --denied-save
node tools/visual-oracle.mjs --v3 --migrate --denied-reply
```

The migrated smoke scenario opens imported history before a send, verifies revision zero and reopens for chat, a lost reply and retry, stop, permission denial and dispatch. A third launch checks the same selector and archived reply. Run `node tests/desktop-visibility.mjs` after asset preparation to exercise a hidden window with suspended animation frames.

The account scenario changes the scripted identity after the first answer. It checks that the next request is refused before delivery. On two cold reopens it presses Return on **Start empty** and verifies a focused, blank composer with **With approval** selected and no additional submission.

The renderer check interrupts the disposable WebKit process after the host accepts Send. The replacement must show the running turn, then its reply, with no duplicate after restart. Unsent edits stay in memory and disappear when the renderer exits. This manual CI scenario uses private WebKit test methods linked only into the debug visual oracle. It requires the scripted agent and fails if the methods are unavailable.

Run the denied-save check as an ordinary macOS user. The runner temporarily removes write permission from the disposable generation directory so SQLite cannot create a journal. It requires one save hint, an editable draft, unchanged database and revision witness, and no prompt delivery. It restores write permission before retrying Send with the same operation ID, then checks one completed turn after restart. The runner restores permissions on failure too.

The native macOS denied-reply check passed with the same directory restriction applied after launch. Saving the final reply and the first **Retry save** both failed. After permissions were restored, retrying saved the original reply without another scripted Chief request. The unsent follow-up stayed in the composer until restart. A cold reopen showed one saved turn.

The [Desktop workflow](../.github/workflows/desktop.yml) runs fresh and migrated smoke checks and the account scenario on macOS pull requests. For manual runs enable `migration_smoke`, which defaults to off.

**Optional live runs use the signed-in Codex account and model quota.** Review the [live checks and configuration warning](#opt-in-live-codex-checks) first. These runs can access real user configuration and execute code in the temporary project. Keep them out of CI.

```sh
node tools/visual-oracle.mjs --v3 --migrate --live
node tools/visual-oracle.mjs --v3 --migrate --live-stream
node tools/visual-oracle.mjs --v3 --migrate --live-team
```

Run `npm run prepare:desktop` after frontend changes. The oracle checks copied assets and combined CSS before launch. Each command below starts a separate paid, read-only team run. Choose one interruption point per run.

```sh
ION_INTERRUPT_DISPATCH=claim node tools/visual-oracle.mjs --v3 --migrate --live-team
ION_INTERRUPT_DISPATCH=result node tools/visual-oracle.mjs --v3 --migrate --live-team
ION_INTERRUPT_DISPATCH=reply node tools/visual-oracle.mjs --v3 --migrate --live-team
```

On two offline opens, the runner silently looks up the original receipt using the same request ID. It sends no new prompt. The turn stops in all three cases. Expect cancellation for `claim`, an unknown outcome for `result`, or committed success and both reports for `reply`. The workspace must remain unchanged.

### Inspect an interrupted file effect

Use the separate [offline Recovery package](#offline-recovery-package) or the Unix debug build shown below. Both operator commands run before Tauri starts. Use only a fresh disposable lab, never a production profile. Run these steps from the repository root in an interactive terminal with both standard input and output attached. Keep custody outside the entire output directory.

```sh
out="$(mktemp -d)" || exit 1
out="$(cd "$out" && pwd -P)" || exit 1
lab="$out/lab"
custody="$(mktemp -d)" || exit 1
custody="$(cd "$custody" && pwd -P)" || exit 1
chmod 700 "$out" "$custody"
mkdir -m 700 "$lab" "$lab/profile" "$lab/Northstar"
node -e 'console.log(JSON.stringify([{id:"sample",name:"Northstar",cwd:process.argv[1],bots:[],departments:[],tasks:[]}]))' "$lab/Northstar" > "$lab/projects.json"
lab_host() {
  ION_HOME="$lab/profile" ION_V3_SANDBOX=1 ION_V3_MIGRATE_FROM="$lab/projects.json" ./target/debug/ion-lite "$@"
}
ION_RECOVERY_CUSTODY="$custody" lab_host --prepare-recovery
```

For a frozen synthetic SQLite source, substitute `$lab/closed.sqlite3` for the JSON fixture and source path throughout. Prepare once at revision zero with empty custody, before any edits. If preparation is interrupted, preserve the entire lab and custody directory. Start again with fresh directories and a new copy of the frozen input. Never remove individual journals or trust a partial pair. Run `lab_host` without custody for ordinary debug migration. After an interrupted dispatch with an unresolved file effect, stop all workers and close the desktop. Inspect the same prepared lab before capture. For the debug build, run in the same terminal.

```sh
ION_RECOVERY_CUSTODY="$custody" lab_host --inspect-effects
```

Enter `stopped` only after all workers have stopped. This closes interrupted turns even if you later cancel. Choose one of the oldest 20 pending dispatches and enter a filename in the workspace root. Choose `present` or `absent`, then check the displayed digest or absence before typing `retain`. Leave a prompt blank to cancel. The case stays pending until recorded. Retaining history leaves the effect unknown and grants no permission or retry.

To reproduce the pending, retained and [committed dispatch](refactoring/progress.md#phase-4--dispatch-receipts) states with a scripted worker on macOS, run `node tools/visual-oracle.mjs --effects` after desktop preparation. The operator test uses a disposable file and a pseudo-terminal. It does not approve any real work.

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

### Offline rollback rehearsal

Follow [Compare with Electron](#compare-with-electron) to install the trusted Electron 0.1.0 archive and export its absolute path as `ION_ELECTRON_ROOT`. From the Tauri root, run the oracle with that variable only. Do not supply a personal profile or migration source.

```sh
node tests/rollback-oracle.mjs
# Also launch the archived graphical desktop twice on macOS
node tests/rollback-oracle.mjs --desktop
# Exercise the earlier six-table reader with a separate SQLite v2 fixture
node tests/v2-rollback-oracle.mjs
```

The [reverse export](../crates/ion-storage/src/v3/rollback.rs) supports compatible roster changes and edits to existing chat titles, pin and archive flags. Both readers open separate copies twice before the first v3 write and twice after compatible edits. Check the original recipient lists and resource limits, a changed role, a renamed pinned chat and a second chat that loses its pin on archive. Each archived launch gets a private copy because Electron writes at startup. The desktop check verifies that Activity starts collapsed, then expands the saved assignment and checks its report. Both archived readers must keep the original worker role alongside the edited roster. In the second chat, verify the partial answer and its stopped status before and after archiving. The v2 reader also checks the saved dispatch receipt on a separate completed turn. The [v2 reader check](../tests/v2-rollback-oracle.mjs) builds the storage code from commit `901aac1` outside the checkout. It requires the Git object and cached Cargo dependencies. Run `cargo test --locked -p ion-storage v3::rollback` for the focused cases.

The rehearsal checks the original, activation, revision witness, frozen backup and empty external deletion journal. Both reader passes must preserve the exported bytes and display the expected history. New submissions or incompatible state block export. Keep the original unchanged. There is no production restore, automatic downgrade or undo of workspace edits.

### Debug snapshot recovery rehearsal

Use only the [debug recovery rehearsal](refactoring/migration.md#debug-snapshot-recovery) with disposable synthetic data. It simulates loss by moving the active database. Never point it at a personal profile. After desktop preparation, run the storage checks and, on macOS, the native scenario.

```sh
cargo test --locked -p ion-storage v3::recovery
cargo test --locked -p ion-lite reviewed_recovery
cargo test --locked -p ion-storage --test v3_writable
cargo test --locked -p ion-storage power_loss_
cargo test --locked -p ion-storage publication_fault_boundaries
node tools/visual-oracle.mjs --v3 --migrate --smoke
```

To compare the recovered history directly, set `ION_ELECTRON_ROOT` as described in [Compare with Electron](#compare-with-electron) and repeat the migrated smoke command. The reader opens an identical input copy in a disposable profile with the runtime disabled. The runner compares the six conversation fields on both disconnected opens. Without the variable it skips the external reader.

The [native runner](../tools/visual-oracle.mjs) creates a separate private directory outside the lab output. The [offline recovery probes](../src-tauri/src/capture.rs) and the six reviewed desktop launches receive its absolute path through `ION_RECOVERY_CUSTODY`. Keep the deletion head and checkpoint digest there, separate from the immutable snapshot. The snapshot cannot supply its own proof. Missing or inconsistent custody must stop recovery.

After two cold read-only previews, the runner moves only the original `ion.sqlite3` aside. Retain the primary and generation locks, sealed selector, revision witness and private root inventory. The witness must account for the snapshot revision plus only proven later deletions. Any unexplained write blocks restoration.

An interruption after exclusive rename or a directory sync error may leave an inactive candidate under `profile/restored`. Preserve it. Only an explicit restore retry can complete publication after reconstructing the expected copy, comparing every row and syncing the file, directory and profile root. The joint commit assigns a fresh generation and admission epoch and re-keys `profile/revision.witness`. Never activate the snapshot itself. A returned primary or second loss requires a hold.

The independent head tracks the initial restored seal and every later metadata change. Refuse an older local pair or a stale external head. Raw local writer tests are limited to the unit test build. The metadata probe edits a title, reopens cold, then detaches the checkpoint directory. It checks refusal without custody and reopen with custody, the restored seal and verified journal. The one-hour proof lifetime applies to preview and initial handoff. Committed reopen no longer reads the snapshot or checks its expiry.

The migrated smoke test opens the committed recovery copy twice with the source, workspace and checkpoint detached. The view holds the profile and journal locks until close. It reads a single verified SQLite snapshot. No account is needed. Recreate old disposable fixtures without a bound external seal in a fresh lab. Never derive the missing head from the restored database. Keep any disputed files together.

**Reviewed live exercise.** The full macOS debug runner’s `--v3 --migrate --live-stream` check spends quota on the initial stream and two separately approved arithmetic chats after recovery. The runner uses an empty Northstar workspace. The host also accepts other reconciled, empty lab workspaces with completed native chats and no recorded external operations. The host rotates the admission epoch and locks the journal. Missing flags or custody, a changed workspace, a custom adapter or Slim block the exercise. Ordinary recovery remains limited to chat metadata.

1. Open the pinned transcript. Check the **Recovered history** status, empty composer and collapsed Activity. Choose **New chat** to see the approved read-only draft. Switching back to history must never insert that draft into a reply.
2. Select an explicit model and effort. The [probe](../tools/visual-oracle/recovered.js) uses GPT-6.3 Astra and low effort. Keep **With approval** fixed and mentions disabled. The [host](../src-tauri/src/state.rs#L414) requires both pins, a fresh chat and the exact authorized prompt. Admission consumes the single send. The coordinator runs read-only without an Ion MCP binding or prior session.
3. After each send, reopen cold twice and inspect all replies as separate chats. The [connection handler](../src-tauri/src/connection.rs#L123) returns offline status locally without querying the provider or loading its tools. New chat, Send and edits stay disabled. Enter must leave history unchanged. Require collapsed Activity, stable receipt IDs and unchanged completed database bytes.
4. The first approval (`activate`) produced **846** for 357 + 489. After its two reopens, the runner explicitly requests [renewal](../crates/ion-storage/src/v3/recovery.rs#L548) with `ION_REVIEWED_PREVIOUS` set to the completed epoch and a new `ION_REVIEWED_PROMPT`. Repeat steps 1–3 for 831 − 247, which produced **584**. Check four distinct admission epochs across the original, restoration, activation and renewal.

A consumed approval cannot send again. Renewal rejects stale epochs and unused, stopped, failed or interrupted attempts. [Independent custody](../crates/ion-storage/src/v3/recovery/custody.rs) retains the latest reviewed seal digest in `head.json`. A mismatch blocks reopen and renewal even if the database and revision witness were rolled back together.

This narrow exercise cannot authorize general prompt replay, workspace recovery or production rollout.

The [fault cases](refactoring/testing.md#debug-recovery-and-power-faults) simulate torn writes, missing journals, interrupted publication and exit immediately before and after the SQLite super-journal unlink. A surviving super-journal, an unmatched participant journal or a missing or mismatched `profile/restored/restore.id` requires a hold. Preserve the files together. Recreate older disposable labs from their fixtures if they predate this identifier. Physical power loss and production restore remain open release gates.

### Disposable Linux VM power cut

Run the [ignored storage test](../crates/ion-storage/src/v3/recovery.rs#L1534) alone in a disposable Linux guest with a dedicated blank ext4 disk mounted at `/data`. Keep the checkout and build cache on a separate disk. Use no persistent profiles or shared host folders. Route test output to the guest serial console. Run each row once per source using a fresh disk for every cut. Edit cases first commit the restore, close the writer and reopen it. Each cut happens immediately before or after SQLite unlinks the super-journal.

| Electron point | SQLite v2 point | Transaction | Required result with intact files |
| --- | --- | --- | --- |
| `precommit` | `v2-precommit` | Initial restore | Hold. Preserve both journals and the super-journal. |
| `postcommit` | `v2-postcommit` | Initial restore | Read **Keep this**, pinned, at revision 2 with a fresh admission epoch. |
| `edit-precommit` | `edit-v2-precommit` | Change the title, clear the pin and archive | Hold. Preserve both journals and the super-journal. |
| `edit-postcommit` | `edit-v2-postcommit` | Change the title, clear the pin and archive | Read **Edited after restore**, archived and unpinned, at revision 3 with the same restored admission epoch. |

```sh
export TMPDIR=/data ION_TEST_PUBLISH_POINT=precommit  # Select a point from the table.
unset ION_TEST_EXPECT ION_TEST_REMOVE_JOURNALS
cargo test --locked -p ion-storage --lib v3::recovery::virtual_power_loss -- --exact --ignored --nocapture --test-threads=1
```

1. On the host, save the entire comma-separated value after `ION_READY`. At the matching `ION_CUT`, externally hard-stop **only the disposable VM**. Preserve the raw disk image untouched before any remount or journal replay.
2. Make three independent writable clones from that image. Boot each separately with its clone at `/data`, the same build, `TMPDIR=/data` and the same `ION_TEST_PUBLISH_POINT`. Export `ION_TEST_EXPECT` with the exact host-recorded value. Rerun only the Cargo line above.
3. Leave `ION_TEST_REMOVE_JOURNALS` unset for the first two clones. On the third, export `ION_TEST_REMOVE_JOURNALS=1` before verification. Require refusal with either participant journal missing. With intact journals verify the result in the table twice. The eight cuts require 24 verification boots across the two sources.

This exercises guest filesystem recovery under virtual power loss. Physical device caches, controller behavior and host power failure remain unverified.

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
| `node tools/visual-oracle.mjs --live-stream` | Measure 32 identical-format sentences at animation frames in a new chat. Require the exact final answer. Compare frame timings only when both runs report `hidden: false` and `timerSamples: 0`. A timer keeps the functional check bounded when frames pause. |
| `node tools/visual-oracle.mjs --live-team` | Create Revenue and Reliability, assign Research and QA, reconcile a revised ledger and merge outages. Verify the individual reports, overlap and Chief’s adjusted result. |
| `ION_TEAM_CASE=capacity node tools/visual-oracle.mjs --live-team` | Create Demand and Resilience. Compute peak five-minute traffic and capacity after losing a zone, then verify the resulting spare capacity. |
| `node tools/visual-oracle.mjs --v3 --live-memory` | Run five fresh chats across process restarts. Verify automatic file observations, both members of Release, overlapping task previews, independent reports, department isolation, one skipped request and forgetting. Requires verified ACP account status. |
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

Record only successful `ION_METRICS` pairs. Keep failed attempts separately and report why they failed. A suspended renderer can finish the functional probe using one-second timer callbacks. Any timer sample or hidden document disqualifies the team run for timing. The team driver checks two concurrent, completed read-only jobs against the persisted turn, the pinned settings and expected text in the UI. Leave Activity collapsed. Measure first matching Chief answer prefix (`firstFinalMs`) and completion (`endMs`) separately. The first worker data in the renderer (`firstWorkerDataMs`) is hidden. Earlier probes opened reports and measured visible text (`firstWorkerMs`), so these fields are not interchangeable. Earlier Chief narration can appear while workers start.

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

For the complete weekly mutation selection, copy the storage command from the workflow. The shorter command below checks v2 only. For extended checks, follow the tool versions and installation commands in [scheduled checks](../.github/workflows/scheduled.yml). Keep mutation and benchmark runs separate to avoid distorting timings. For Rust workspace coverage including the desktop host, install llvm-tools-preview and cargo-llvm-cov as in the [desktop workflow](../.github/workflows/desktop.yml).

```sh
cargo llvm-cov --locked --workspace --lcov --output-path coverage.lcov
# Compare working-tree Rust source with the current commit. Use the PR base SHA in CI.
node tools/changed-coverage.mjs coverage.lcov HEAD
cargo test --locked -p ion-core --test scheduler_guards
cargo +nightly-2026-10-12 fuzz run dispatch -- -runs=10000
cargo +nightly-2026-10-12 fuzz run session_import -- -runs=10000 -max_len=4096
cargo mutants --cargo-arg=--locked -p ion-core --file crates/ion-core/src/scheduler.rs
cargo mutants --cargo-arg=--locked -p ion-storage --re 'Store::(claim|finish)'
npm audit
cargo deny --locked check advisories
```

## Package and recover

Full and Slim still use SQLite v2. The separate [offline recovery package](#offline-recovery-package) reads an already restored v3 profile. [Halt publication](refactoring/ci.md#protect-and-promote-releases) if any required qualification check fails or cannot run, and retain the compatible recovery build and backups.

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

### Extracted Linux packages

After [setup](#set-up), install `dpkg` (for `dpkg-deb`), Xvfb and `xauth`. Run from the repository root in Bash. Full uses `ion-lite`. The second `--config` gives V3 Lab and Recovery distinct executable and icon paths. Without it, `dpkg` refused to install Recovery alongside Full because both packages owned the same files. Extract each unsigned package into its own disposable directory without installing it. Use only the temporary profiles created by the smoke scripts.

```bash
(
  set -e
  stage="$(mktemp -d)"
  stage="$(cd "$stage" && pwd -P)"
  export CARGO_TARGET_DIR="$stage/target"
  for variant in full v3 recovery; do
    config=()
    if [ "$variant" != full ]; then
      config=(--config "src-tauri/tauri.$variant.conf.json"
              --config "{\"mainBinaryName\":\"ion-lite-$variant\"}")
    fi
    npm run build:desktop -- "${config[@]}" --no-sign --bundles deb -- --locked
    mv "$CARGO_TARGET_DIR"/release/bundle/deb/*.deb "$stage/$variant.deb"
    dpkg-deb -x "$stage/$variant.deb" "$stage/$variant"
  done
  xvfb-run -a node tools/package-smoke.mjs "$stage/full"
  xvfb-run -a node tools/package-smoke.mjs --v3 "$stage/v3"
  node tools/package-smoke-recovery.mjs "$stage/recovery/usr/bin/ion-lite-recovery"
)
```

Full and V3 Lab open packaged webviews under Xvfb. The [Recovery check](../tools/package-smoke-recovery.mjs) exercises offline preparation and refusal paths on SQLite v1 and v2 fixtures without opening a window.

### V3 Lab package

Build the [separate Full desktop](../src-tauri/tauri.v3.conf.json) on macOS. Its bundle ID is `app.ionlite.desktop.v3lab`. It includes Codex and uses the existing v3 writer. It cannot be combined with Slim or Recovery.

```sh
npm run build:desktop -- --config src-tauri/tauri.v3.conf.json --no-sign --bundles app -- --locked
node tools/package-smoke.mjs --v3
```

The [smoke test](../tools/package-smoke-v3.mjs) creates private, disposable labs with synthetic Electron and SQLite v1 and v2 histories. It checks refusal before opening a profile, launches the packaged webview twice per source and waits for a subscribed snapshot containing a chat. It checks the active generation, all 13 tables by count, imported prompt and answer, unchanged source bytes, database integrity, foreign keys and absence of new work. It also requires the queued job to reopen stopped without a report and excludes a private quality summary while retaining public evidence. A private turn must fail before activation without a panic or private text in diagnostics. It sends no prompt. For an extracted copy, append the path to its `Contents` directory.

On macOS, launch the executable from its physical app path. For example, resolve the directory with `pwd -P` when working under `/var`. Tauri rejects paths through symbolic links. For an interactive check, use the [fixture setup](#rehearse-a-migrated-v3-desktop) through the creation of `projects.json` in a fresh directory. Skip the debug launch line. The [launch guard](../src-tauri/src/main.rs#L327) requires a canonical private lab containing `profile`, sibling workspaces and either `projects.json` or `closed.sqlite3`. Use only these three Ion variables with no desktop arguments. The ordinary app keeps its existing v2 default. A live send uses the signed-in Codex account and consumes quota.

```sh
ION_HOME="$lab/profile" ION_V3_SANDBOX=1 ION_V3_MIGRATE_FROM="$lab/projects.json" \
  "target/release/bundle/macos/Ion Lite V3 Lab.app/Contents/MacOS/ion-lite"
```

### Offline recovery package

Build the macOS recovery app separately. It shares the desktop UI, omits the provider runtime and uses its own bundle identifier. The recovery app prepares and captures its own checkpoints. The [Electron oracle](#compare-with-electron) and debug migration runner supply the scripted workload and independent history checks. Never use an installed profile. The runner needs the archived Electron checkout with its installed dependencies in `ION_ELECTRON_ROOT`.

```sh
npm run build:desktop -- --config src-tauri/tauri.recovery.conf.json --no-sign --bundles app -- --locked
recovery="$PWD/target/release/bundle/macos/Ion Lite Recovery.app"
ION_RECOVERY_APP="$recovery" node tools/visual-oracle.mjs --v3 --migrate --smoke
for version in 1 2; do
  ION_RECOVERY_APP="$recovery" ION_SQLITE_SOURCE="$version" node tools/visual-oracle.mjs --v3 --migrate --smoke
done
ION_RECOVERY_APP="$recovery" node tools/visual-oracle.mjs --effects
```

The first run imports Electron JSON. The loop imports a fresh closed SQLite v1 or v2 copy. Each test checks the source bytes and the imported source kind. The archived Electron reader receives the equivalent JSON fixture for comparison. The debug webview writes synthetic history. The supplied Recovery package handles preparation, capture, restore and metadata editing. See the [separate live runs](refactoring/progress.md#phase-4--post-write-recovery-from-sqlite-v1-and-v2) for packaged writer evidence.

The final command runs the [interrupted file review](#inspect-an-interrupted-file-effect) with the packaged terminal inspector. The debug desktop checks pending and retained states without access to custody. A separate interrupted reply verifies that **Stopped** can coexist with both committed worker reports.

Run the [recovery executable](../src-tauri/src/main.rs#L268) at `Contents/MacOS/ion-lite` with exactly one flag. The oracle supplies disposable `HOME` and `TMPDIR`. All commands require `ION_HOME` and `ION_RECOVERY_CUSTODY`. [Scope validation](../src-tauri/src/migration_scope.rs#L65) requires a canonical `ION_HOME` ending in `profile` inside a private mode `0700` lab and a canonical `ION_RECOVERY_CUSTODY` directory outside the lab’s parent directory. Keep the independently held custody record. Extra `ION_*` settings, including an alternate adapter, are refused.

For preparation, inspection and capture only, also supply `ION_V3_SANDBOX=1` and `ION_V3_MIGRATE_FROM` pointing to the lab’s frozen `projects.json` or `closed.sqlite3`. Keep the custody path outside the desktop environment.

- `--prepare-recovery` activates the disposable import at revision zero, initializes the deletion journal and publishes its independent head. It prints `verified`. Run this before the first desktop write. Do not initialize a replacement journal later.
- Open the [V3 Lab desktop](#v3-lab-package) on that prepared profile, finish the workload, stop all workers and quit. If a file effect is unresolved, run [`--inspect-effects`](#inspect-an-interrupted-file-effect) before capture in an interactive terminal with the same four inputs as `--capture-recovery`. Inspection records an observation and never retries work.
- `--capture-recovery` requires a written generation and the original source bytes. It publishes one checkpoint and prints `verified`. The rehearsal uses a one-hour expiry. Premature and duplicate captures are refused.

Remove both migration variables for the following commands. Preserve the active selector, witness, journal and independent custody record throughout.

- `--restore-checkpoint` restores a verified checkpoint after primary loss and prints `restored`. It refuses an intact primary or a repeated restore.
- `--edit-restored-chat` reads one JSON object from standard input through EOF, at most 8,192 bytes. Supply exactly `{"project":"project-id","task":"task-id","title":"Review","pinned":true,"archived":false}` with the actual restored IDs and desired metadata. All strings must be nonempty and trimmed, without control characters. Titles allow up to 120 UTF-16 code units. The two booleans cannot both be true. Success prints `edited`.
- `--recover-offline` opens the separate read-only UI for verified restored history. It cannot edit metadata, change accounts or start agents.

Command refusal exits with status 1. A failed write does not prove rollback. If commit status is ambiguous, preserve the database, journal, witness and external custody record. Stop and verify the committed generation before any further write. Never retry blindly or replace the custody head to force a reopen.

Without `ION_RECOVERY_APP`, the debug host restores and edits the fixture. With the absolute app path, the oracle validates the bundle, checks premature and duplicate capture against the unchanged custody head, runs restore and edit in separate processes and checks six further refusals, including missing custody, an unknown task and invalid metadata flags. Both paths retain the independent debug reopens and detached desktop comparisons. The package adds three invalid viewer launches and two cold reads after detaching source, workspace and checkpoint. Each read must report offline status and retrieve history after subscription without changing frozen inputs. These signals do not prove visible text or qualify an installed upgrade.

For an unknown dispatch outcome, inspect Activity and the workspace before any recovery attempt. [Dispatch](../src-tauri/src/team.rs) caches full replies in memory and saves only a success flag as the result. Do not replay a prompt to recover a missing reply.

To reopen the reference, use the [external Electron launch](#compare-with-electron) and the original disposable Electron profile. Keep the apps closed while switching. The alpha has no production reverse export. Reopening the older profile cannot restore workspace edits or subsequent Tauri history.

## Desktop updates from v0.2.0

Starting with v0.2.1, the desktop requests the latest GitHub release manifest over HTTPS once after the workspace appears. A newer version adds an **Update** button beside Settings. A small dot marks the sidebar button when collapsed. Offline failures stay quiet. Startup never downloads an installer or interrupts a conversation.

Choose **Update** to review the version or open **Settings → Updates → Check for updates** manually. The original v0.2.0 release checks only on request. Finish active tasks and save replies first. Choose **Install** and confirm the native prompt. From v0.2.1, the button shows the download percentage when the file size is known, then verification and installation. Select **Restart** in the sidebar or Settings after installation. Finish dictation and send or clear drafts first. On v0.2.0, quit and reopen manually. Linux may ask for permission to install the Debian package. Builds older than v0.2.0 need a manual install first.

Full and Slim on Apple silicon and Full on Linux x86-64 each select their own package. Debug, Lab and Recovery builds cannot update into the standard app. The updater verifies the package and its signed version against the bundled public key. The update signature is separate from Apple Developer ID and notarization.

### Publishing the next version

1. Increment the same three-part version in package.json, package-lock.json, src-tauri/Cargo.toml, Cargo.lock and src-tauri/tauri.conf.json. Preserve the updater public key. Run desktop CI and inspect both package tests for this exact revision.
2. Stage the tested Debian file and two macOS archives in an empty private directory. Use one top-level `Ion Lite.app` per tar.gz. Preserve executable modes and verify each extracted app. Follow the [distribution checks](refactoring/ci.md#protect-and-promote-releases).
3. Name the files `ion-lite-VERSION-darwin-aarch64.app.tar.gz`, `ion-lite-VERSION-darwin-aarch64-slim.app.tar.gz` and `ion-lite-VERSION-linux-x86_64.deb`. Substitute the version without a leading v.
4. Set `TAURI_SIGNING_PRIVATE_KEY_PATH` to the protected release key outside the checkout, keep the matching .pub next to it, and provide `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` through the signing environment. Run `node tools/release.mjs /absolute/staging/directory`. Keep the private key and its backup outside release assets, logs and source control.
5. Attach the complete staged set, including latest.json, SHA256SUMS and signatures, to a draft GitHub release tagged `vVERSION` at the tested revision. Verify the downloads and publish it as Latest. Check the previous client against the live manifest. Test the updated app with a disposable profile. Never reuse a version number.
