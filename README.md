# ION-Lite

ION-Lite is a local-first desktop app for coordinating a project’s Chief, workers and reviewers. This branch builds the Tauri 2 alpha with a Rust host, SQLite history and a TypeScript bridge. Codex is the first ACP runtime. Ion provides assignment-scoped orchestration tools over MCP.

[Desktop development](docs/desktop-development.md) · [Technical handbook](docs/refactoring/walkthrough.html) · [Architecture](docs/refactoring/architecture.md) · [Progress and release gates](docs/refactoring/progress.md)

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

## Build and test

- `npm run build` creates a full native package with Codex included.
- `npm run build:slim` reuses an installed Codex CLI. The smaller package includes Node and the ACP adapter. See [Slim setup](docs/desktop-development.md#slim-package).
- `npm test` stages desktop assets, builds the debug helper for process checks and runs the Rust workspace tests.
- `npm run test:ui` exercises the macOS webview with a scripted agent.
- `npm run lint` and `npm run typecheck` check the renderer and tooling. See [all local checks](docs/desktop-development.md#check-the-active-checkout) for Rust formatting, Clippy and focused tests.

## Original version

The Electron 0.1.0 app, its tests and its dependencies live outside this checkout. See [Compare with Electron](docs/desktop-development.md#compare-with-electron) to run the original suite and compare behavior using the pinned Git revision. The [reference screenshots](docs/refactoring/screens.md) remain here for offline visual comparison.

After [benchmark setup](docs/desktop-development.md#compare-performance), run `node tools/benchmark-stream.mjs` for synthetic backend timings or `node tools/benchmark-desktop.mjs "/path/to/Ion.app" 5` on macOS for launch and memory estimates. These measure backend work and catalog requests. Neither measures time to a usable chat.
