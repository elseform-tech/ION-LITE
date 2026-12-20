# Contributor checks and release gates

[Refactoring plan](index.md) · [Test scenarios](testing.md)

The target platforms are macOS and Linux on arm64 and x64. Commands, jobs and distribution policies in this chapter are proposed. Use only commands defined in the checkout you are building.

## Proposed local workflow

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
| Release candidate | Build, install and launch each of the four platform and architecture combinations on matching hardware or native runners. Verify upgrade from the previous supported SQLite schema and clean first launch. |

On pull requests replay the minimized fuzz corpus, run deterministic migration cases and publish changed-line coverage. Schedule longer parser fuzzing nightly and mutation tests and benchmark comparisons weekly. Run affected critical guard mutations before release. If a scheduled run finds a reproducible security or data-loss defect, stop promotion immediately and add its minimized case to the pull request suite.

### Proposed promotion gates

Each solid arrow requires a passing result. A failed or missing required check stops the chain at that stage. Scheduled findings can also block an otherwise green candidate.

```mermaid
flowchart TD
    PR[Required PR checks] --> Main[Main branch package smoke]
    Main --> RC[Build and sign release candidate]
    RC --> Mac[macOS arm64 and x64 validation]
    RC --> Linux[Linux arm64 and x64 validation]
    Mac --> Gate{All four passed and no blockers?}
    Linux --> Gate
    Schedule[Scheduled defect review] -.-> Gate
    Gate -->|Yes| Publish[Promote verified artifacts]
    Gate -->|No| Hold[Hold and rerun affected gates]
```

## Code health and size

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
    UI[System webview] -->|Tauri IPC| Host[Rust host with SQLite and built-in MCP]
    Assets[Compiled UI, icons, renderers and notices] -.-> UI
    Mac[macOS system WebKit] -.-> UI
    Linux[Linux WebKitGTK] -.-> UI
    Host -->|ACP over stdio| Bridge[Packaged Codex adapter]
    Node[Bundled Node for npm adapter only] -.-> Bridge
    Bridge -->|App Server| CLI[Packaged Codex executable]
    Sandbox[Linux bwrap resource] -.-> CLI
```

## Protect and promote releases

Give fork jobs read-only access and no signing credentials. Pin CI actions by commit and verify downloaded executables against reviewed digests. Record the source revision, app version, dependency inventory, bridge versions and target checksums. Review redistribution licenses and ship required notices.

Sign nested macOS executables before signing and notarizing the app. Verify the distributed archive after extraction. On Linux, test the oldest supported distribution and publish signed checksums. Promote the exact artifacts that passed validation.

A missing runner or failed required job blocks publication. Retry infrastructure failures with the same inputs. Assign reproducible failures to an owner and rerun affected gates after correction. Keep the previous release available and pause rollout on upgrade failure. Restore a compatible database backup before downgrading across an incompatible migration.
