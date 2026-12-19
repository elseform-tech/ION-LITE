# Original architecture · Electron 0.1.0

**Versioned reference.** This chapter describes the input to the migration. The target architecture starts in [System overview](system.md). The reference captures are in [Pixel baseline](screens.md).

## Process topology

The current Electron application already coordinates workers, reviews and local history. Its renderer talks to a private application protocol. The JavaScript host speaks directly to Codex App Server. No SQLite migration or ACP agent is needed to run the existing application.

```mermaid
flowchart LR
    UI["Current renderer"] <-->|"Private ion protocol"| E["Electron host"]
    E <--> S["server.mjs"]
    S <--> J[("projects.json")]
    S --> R["run.mjs"]
    R <--> C["codex.mjs"]
    C <-->|"stdio"| A["Codex App Server"]
    A --> F["Native tools and files"]
    A <--> M["Model provider"]
```

The [host](../../desktop.mjs) selects the project and controls privileged operations. The [server](../../server.mjs) checks request identity, keeps active work in memory, saves the profile and returns either a full snapshot or a smaller update. The [orchestrator](../../run.mjs) manages the team. The [Codex client](../../codex.mjs) turns native requests into messages, questions, approvals and tool callbacks.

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

[The host](../../server.mjs#L409-L456) derives a default title from the first prompt line and stores turns under the project. [Persistence](../../server.mjs#L53-L65) writes the project collection under `ION_HOME` or `~/.ion-lite`. A full refresh sends all projects to the renderer, omitting thread references. Archiving leaves the chat in history.

[Pending requests](../../server.mjs#L81-L100) live in memory. [Activity records](../../codex.mjs#L310-L336) can contain commands, paths, tool arguments and searches. Pattern filtering can miss sensitive content. [Workers](../../run.mjs#L404-L435) can receive the original request alongside their assignment.

[Temporary roles](../../run.mjs#L311-L327) keep their thread references in memory. Their reports can survive restart. [Codex session setup](../../codex.mjs#L201-L220) requests ephemeral sessions for selection or isolated work. Neither mechanism guarantees removal of provider records.

## Port by responsibility

| Current source | Destination and first characterization |
| --- | --- |
| [desktop.mjs](../../desktop.mjs), [package.mjs](../../package.mjs) | Host and packaging. Launch from a clean install with no checkout. Check protocol, icons, media and shutdown. |
| [server.mjs](../../server.mjs), [settings.mjs](../../settings.mjs) | Project commands and storage. Save before launch, reject nested workspaces and reopen archived history. |
| [run.mjs](../../run.mjs), [team.mjs](../../team.mjs), [resources.mjs](../../resources.mjs) | Core scheduling and team policy. Extract admission and routing fixtures before porting dispatch. |
| [isolation.mjs](../../isolation.mjs), [evidence.mjs](../../evidence.mjs) | Workspace and evidence. Simulate a changed original between copy and integration. |
| [review.mjs](../../review.mjs), [quality.mjs](../../quality.mjs), [verification.mjs](../../verification.mjs) | Core verdicts and scoped verification. Preserve incomplete results and independent review. |
| [codex.mjs](../../codex.mjs), [setup.mjs](../../setup.mjs) | ACP and runtime setup. Validate identity, event order, cancellation and capabilities. |
| [browser.mjs](../../browser.mjs), [check-command.mjs](../../check-command.mjs), [regression.mjs](../../regression.mjs) | Restricted verification. Prove equivalent controls separately for static HTML and command cases. |
| [public/app.js](../../public/app.js), [public/index.html](../../public/index.html) | TypeScript features. Move the bridge first, then one view at a time with the original CSS. |

## Reproduce the baseline

Use Node 22.12 or newer within a supported Node release line. The [lockfile](../../package-lock.json) includes dependencies with a higher minimum than the [manifest](../../package.json) declares. From the repository root, run `npm ci` and `npm test`. Run `npm run test:ui` in a graphical session. The [smoke harness](../../ui-smoke.cjs) creates a temporary profile and simulates Codex. For manual checks, point `ION_HOME` at a fresh temporary directory before running `npm start`.

Today, `npm run build` packages Electron for the host. The [packager](../../package.mjs) selects individual modules, icons and renderer dependencies. A development launch can succeed even when a shipped asset is missing. Keep the Electron baseline until the replacement passes packaged checks.

## Measured source size

The planning snapshot contains **11,346 physical lines** including blank lines and comments. The count covers root `*.mjs` and `*.cjs`, `public/` JS, HTML and CSS, and `tools/*.py`. It excludes assets, generated builds, dependencies, documentation and lockfiles.

| Area | Lines | First review target |
| --- | ---: | --- |
| Root modules excluding tests | 3,196 | [run.mjs](../../run.mjs) has 916 lines. Separate scheduling from protocol callbacks and persistence. |
| Renderer | 3,269 | [app.js](../../public/app.js) has 1,099 lines. Extract the desktop bridge before moving feature views. |
| Node tests and UI smoke | 4,572 | [ui-smoke.cjs](../../ui-smoke.cjs) has 751 lines. Preserve its journeys as smaller independent cases. |
| Python tools | 309 | Keep deterministic release fixtures reproducible. |
