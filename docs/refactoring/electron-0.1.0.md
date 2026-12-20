# Original architecture · Electron 0.1.0

**Versioned reference.** All source paths and line numbers here refer to the external Electron archive at `93d2cf9ae64bcc75161bb4920d0da6dc9dcbe832`. The target architecture starts in [System overview](system.md). The reference captures are in [Pixel baseline](screens.md).

## Process topology

The original Electron application coordinates workers, reviews and local history. Its renderer talks to a private application protocol. The JavaScript host speaks directly to Codex App Server. No SQLite migration or ACP agent is needed to run the existing application.

```mermaid
flowchart LR
    UI["Electron renderer"] <-->|"Private ion protocol"| E["Electron host"]
    E <--> S["server.mjs"]
    S <--> J[("projects.json")]
    S --> R["run.mjs"]
    R <--> C["codex.mjs"]
    C <-->|"stdio"| A["Codex App Server"]
    A --> F["Native tools and files"]
    A <--> M["Model provider"]
```

The host (`desktop.mjs`) selects the project and controls privileged operations. The server (`server.mjs`) checks request identity, keeps active work in memory, saves the profile and returns either a full snapshot or a smaller update. The orchestrator (`run.mjs`) manages the team. The Codex client (`codex.mjs`) turns native requests into messages, questions, approvals and tool callbacks.

## Data paths and exposure

```mermaid
flowchart LR
  UI[Renderer] -->|Prompt| I[Ion host]
  I -->|Full refresh| UI
  I -->|Project history| J[Local projects.json]
  I -->|Instructions and context| C[Codex app-server]
  C -->|Reports and activity| I
  C -->|Depending on configuration| P[Model and tool services]
```

The host (`server.mjs:409–456`) derives a default title from the first prompt line and stores turns under the project. Persistence (`server.mjs:53–65`) writes the project collection under `ION_HOME` or `~/.ion-lite`. A full refresh sends all projects to the renderer, omitting thread references. Archiving leaves the chat in history.

Pending requests (`server.mjs:81–100`) live in memory. Activity records (`codex.mjs:310–336`) can contain commands, paths, tool arguments and searches. Pattern filtering can miss sensitive content. Workers (`run.mjs:404–435`) can receive the original request alongside their assignment.

Temporary roles (`run.mjs:311–327`) keep their thread references in memory. Their reports can survive restart. Codex session setup (`codex.mjs:201–220`) requests ephemeral sessions for selection or isolated work. Neither mechanism guarantees removal of provider records.

## Port by responsibility

| Archived source | Destination and first characterization |
| --- | --- |
| `desktop.mjs`, `package.mjs` | Host and packaging. Launch from a clean install with no checkout. Check protocol, icons, media and shutdown. |
| `server.mjs`, `settings.mjs` | Project commands and storage. Save before launch, reject nested workspaces and reopen archived history. |
| `run.mjs`, `team.mjs`, `resources.mjs` | Core scheduling and team policy. Extract admission and routing fixtures before porting dispatch. |
| `isolation.mjs`, `evidence.mjs` | Workspace and evidence. Simulate a changed original between copy and integration. |
| `review.mjs`, `quality.mjs`, `verification.mjs` | Core verdicts and scoped verification. Preserve incomplete results and independent review. |
| `codex.mjs`, `setup.mjs` | ACP and runtime setup. Validate identity, event order, cancellation and capabilities. |
| `browser.mjs`, `check-command.mjs`, `regression.mjs` | Restricted verification. Prove equivalent controls separately for static HTML and command cases. |
| `public/app.js`, `public/index.html` | TypeScript features. Move the bridge first, then one view at a time with the original CSS. |

## Reproduce the baseline

Follow [Compare with Electron](../desktop-development.md#compare-with-electron) to extract the archive with `git archive`, export `ION_ELECTRON_ROOT`, install its locked dependencies and run the oracle. Use Node 22.12 or newer within a supported Node release line.

Inside `$ION_ELECTRON_ROOT`, `npm test` runs the original Node tests, `npm run test:ui` launches the graphical smoke harness and `npm run build` packages Electron for the host. The archived `package.mjs` selects individual modules, icons and renderer dependencies. Verify packaged assets separately. Run manual checks with an isolated `ION_HOME`.

## Measured source size

The planning snapshot contains **11,346 physical lines** including blank lines and comments. The count covers root `*.mjs` and `*.cjs`, `public/` JS, HTML and CSS, and `tools/*.py`. It excludes assets, generated builds, dependencies, documentation and lockfiles.

| Area | Lines | First review target |
| --- | ---: | --- |
| Root modules excluding tests | 3,196 | `run.mjs` has 916 lines. Separate scheduling from protocol callbacks and persistence. |
| Renderer | 3,269 | `public/app.js` has 1,099 lines. Extract the desktop bridge before moving feature views. |
| Node tests and UI smoke | 4,572 | `ui-smoke.cjs` has 751 lines. Preserve its journeys as smaller independent cases. |
| Python tools | 309 | Keep deterministic release fixtures reproducible. |
