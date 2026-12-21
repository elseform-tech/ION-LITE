# ION-Lite

ION-Lite is a local-first desktop app for coordinating a project’s Chief, workers and reviewers. This branch builds the Tauri 2 alpha with a Rust host, SQLite history and a TypeScript bridge. Codex is the first ACP runtime. Ion provides assignment-scoped orchestration tools over MCP.

[Desktop development](docs/desktop-development.md) · [Technical handbook](docs/refactoring/walkthrough.html) · [Architecture](docs/refactoring/architecture.md) · [Progress and release gates](docs/refactoring/progress.md)

**Storage status.** The default desktop and release builds use six-table SQLite v2. Debug builds can run the [13-table v3 design](docs/refactoring/data-model.md) on a fresh disposable profile or [rehearse migration from a frozen synthetic source](docs/desktop-development.md#rehearse-a-migrated-v3-desktop). The [v3 overview](docs/desktop-development.md#v3-history-paging) initially shows up to 50 active and 50 archived chats per project. Opening a chat loads its newest 10 turns and their jobs, with earlier turns available on demand. Activity stays collapsed until opened and pages in groups of 100. Search includes unloaded chats. The [offline rollback rehearsals](docs/desktop-development.md#offline-rollback-rehearsal) verify compatible metadata edits with the archived Electron and v2 readers. The [v3 recovery rehearsal](docs/desktop-development.md#debug-snapshot-recovery-rehearsal) reconciles later deletions before showing history and tests chat metadata edits after primary database loss. Neither mode switches your default profile or provides production restore or automatic downgrade. See [storage checks](docs/desktop-development.md#check-v3-staging) and [the 16 open gates](docs/refactoring/progress.md#database-readiness). The standalone Ion CLI remains deferred.

## Install and update

Get the [latest release](https://github.com/elseform-tech/ION-LITE/releases/latest) for Apple silicon or Linux x86-64. Full includes Codex. Slim for macOS uses your existing Codex CLI. The v0.2.1 macOS packages use ad hoc signing and are unnotarized. macOS may block them.

Starting with v0.2.1, the app checks for updates after startup. Select **Update** beside Settings to review a newer version. You can also use **Settings → Updates → Check for updates**, including on v0.2.0. Confirm installation, then choose **Restart** when ready. On v0.2.0, quit and reopen manually. Builds older than v0.2.0 need a manual install first. [Update and release details](docs/desktop-development.md#desktop-updates-from-v020)

## Working with departments

Choose a department from the `@` picker to request one representative, or select **Include everyone** beside its chip to require each member. Open **Team** to see assignment counts and dependencies, then select a task to read its report. [Team guide](docs/refactoring/ui-ux.md#calling-an-ion-or-a-department)

**V3 Lab only.** [Department memory](docs/refactoring/department-memory.md) is account-gated and off by default. Opt in through **Memory** for manual notes or automatic observations of local project markers. The first project opt-in upgrades the lab database from v3 to [v4](crates/ion-storage/migrations/004.sql) with 16 tables. Turning memory off leaves v4 in place. The v3-only rollback and recovery tools refuse upgraded databases. The standard desktop stays on v2.

[Hybrid memory and SQLite v5](docs/refactoring/hybrid-memory.md) support [offline migration and learning](docs/desktop-development.md#check-offline-v5) in disposable profiles. The proposed Settings opt-out and shared project memory are documented separately from the current Lab controls.

## Run locally

Install the [platform prerequisites](docs/desktop-development.md#set-up). Use Node 24, npm and stable Rust. To try the app without a model account, run these commands from the repository root and open the sample folder printed by the script.

```sh
npm ci
cargo fetch --locked
scratch="$(mktemp -d)"
mkdir "$scratch/sample"
printf 'Sample project: %s\n' "$scratch/sample"
ION_HOME="$scratch/profile" ION_ACP_EXECUTABLE="$PWD/tests/fixtures/agent.mjs" npm start
```

For real Codex sessions, use `npm start` with a signed-in account. Model requests use account quota. Use disposable projects while the [migration and restore checks](docs/refactoring/migration.md) remain open. Import only a copy of Electron history into an empty profile.

## Customize Chief

Open the pencil beside Ion. **Style** previews a shape, accent, headwear, eyewear, face and seasonal decorations. Choose one item per group and use the crossed circle to clear one accessory. **Profile** contains the name, instructions, personality, animation and chat bubble settings. Choose **Save changes** to keep your selections on this device. Closing without saving cancels the preview.

## Dictation

Select the composer microphone to start, then select it again to finish. Pause and resume speaking as needed. Completed phrases stay in the editable draft, including repetitions. There is no recording timer. Dictation continues past 32,000 characters, but each message you send must fit that limit. Split longer drafts before sending.

Press Escape while listening to restore the previous text and selection. Switching chats or projects, opening Team, Customize or Settings, hiding the page, editing or sending also stops capture. On macOS, grant Microphone and Speech Recognition access and use a language supported for on-device recognition.

### Linux dictation

Linux packages include a native Rust helper, the [Vosk](https://alphacephei.com/vosk/) speech engine and a small US English model. Install the `.deb` with your package manager so it resolves system audio dependencies. Choose your default microphone in Sound settings and click the composer microphone. English dictation works offline on first use. It requires no Python environment, account or model download.

Ion loads the speech engine only when you start dictating and releases it after you stop. Audio stays local. Review the text before sending it to the agent.

An existing [Vosk model](https://alphacephei.com/vosk/models) at `~/.local/share/ion-lite/dictation/model` takes precedence. Move that directory aside to return to bundled English. The app leaves previous models and virtual environments untouched.

See [Linux speech packaging and benchmarks](docs/desktop-development.md#linux-speech-packaging-and-benchmarks) for build prerequisites and the virtual microphone test.

## Build and test

- `npm run build` creates a full native package with Codex included.
- `npm run build:slim` reuses an installed Codex CLI. The smaller package includes Node and the ACP adapter. See [Slim setup](docs/desktop-development.md#slim-package).
- `npm test` stages desktop assets, builds the debug helper for process checks and runs the Rust workspace tests.
- `npm run test:ui` exercises the macOS webview with a scripted agent.
- `npm run lint` and `npm run typecheck` check the renderer and tooling. See [all local checks](docs/desktop-development.md#check-the-active-checkout) for Rust formatting, Clippy and focused tests.

## Original version

The Electron 0.1.0 app, its tests and its dependencies live outside this checkout. See [Compare with Electron](docs/desktop-development.md#compare-with-electron) to run the original suite and compare behavior using the pinned Git revision. The [reference screenshots](docs/refactoring/screens.md) remain here for offline visual comparison.

After [benchmark setup](docs/desktop-development.md#compare-performance), run `node tools/benchmark-stream.mjs` for synthetic backend timings or `node tools/benchmark-desktop.mjs "/path/to/Ion.app" 5` on macOS for launch and memory estimates. These measure backend work and catalog requests. Neither measures time to a usable chat.
