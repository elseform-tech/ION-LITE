# Delivery plan and open decisions

**[Rebuild in progress · phase and gate tracker](progress.md)** Use the versioned Electron 0.1.0 profile only for migration and comparison. See the [Tauri setup and optional Electron archive](../desktop-development.md). Start with one project, one Chief, one worker and a decision that survives restart. Expand only after that path works in a packaged build.

[Ion team technical handbook](walkthrough.html) · [Current app and development instructions](../../README.md)

## Decisions and boundaries

| Decision | Consequence |
| --- | --- |
| **Agreed** · Local-first desktop, Tauri 2, Rust, TypeScript, SQLite | Each device owns its profile. The app can show saved history without a runtime or account. Keep project files on disk. |
| **Agreed** · Agent Client Protocol (ACP) for every runtime, Codex first | Ion schedules and reviews work. A separately managed agent runs the model and its native tools. Keep provider details behind the adapter. |
| **Agreed** · Model Context Protocol (MCP) for built-in Ion tools | Expose only the actions allowed for this assignment. Keep user-defined departments, individual Ions and temporary teams first-class. |
| **Deferred** · External MCP management | No server registry, credentials screen, marketplace, per-server grants or forwarding gateway. A runtime may have its own integrations. Verify isolation before using it for restricted work. |
| **Proposed** · Preserve the current desktop design and replace one behavior at a time | Reuse the renderer styles and assets. Keep the existing Codex path as a controlled comparison build until the new one is accepted. |
| **Deferred** · Standalone CLI, remote service, sync and new UI framework | Consider a local diagnostic or history command only after a concrete need, single-writer rules and headless approval behavior are defined. |

## Technical chapters

| Chapter | What it covers |
| --- | --- |
| [System overview](system.md) | Target architecture, domain vocabulary and worked example |
| [Teams](teams.md) | Custom departments, temporary Ions and model choices |
| [Turn orchestration](orchestration.md) | Scheduling, dependencies, recovery and evidence |
| [Assignment authority](authority.md) | Approvals, revocation and filesystem integration |
| [Local data model](data-model.md) | SQLite entities, constraints, indexes and retry identity |
| [Privacy](privacy.md) | Data transfers, retention and deletion |
| [Architecture and file structure](architecture.md) | Component ownership, source map, scheduling, teams, isolation and local state |
| [Runtime contract](runtime.md) | Codex App Server, ACP, MCP tools, authorization and capability tests |
| [UI and design system](ui-ux.md) | Target visual language, navigation, interaction states, accessibility and parity checks |
| [Profile migration](migration.md) | Import, crash recovery, session continuity, data handling and rollback |
| [Testing](testing.md) | Fixtures, integration, end-to-end, fuzzing, mutation and performance |
| [CI and releases](ci.md) | Proposed commands, automation, code health, packaging and distribution |

## Versioned references

- [Electron 0.1.0 architecture and source inventory](electron-0.1.0.md)
- [Electron 0.1.0 pixel baseline](screens.md)

## Delivery order

Each row describes a demonstrable outcome. Split the work at the indicated checkpoints. Keep experimental builds on disposable profiles until the import and restore gates pass.

| Phase | Change sequence | Evidence required to advance |
| --- | --- | --- |
| 0 · Establish the baseline | Run the existing suite. Capture reference screens, scripted events, a synthetic JSON profile and packaged performance samples. Inventory manually packaged assets. | A contributor without a Codex account can reproduce a denied action and inspect the saved result. Record known failures separately. |
| 1 · Retire the largest uncertainties | In disposable experiments, try a pinned Codex ACP pair, built-in MCP, a read-only reviewer, restricted checks and a native WebKit preview. Probe packaging on both OS families. | Publish a capability matrix with versions and failures. Block the affected role on missing isolation, approval or caller identity. Decide how to replace Chromium-only verification before promising parity. |
| 2 · Build one vertical slice | Bring up a Tauri window with the existing visual shell. Add a Rust turn and SQLite admission, then a scripted ACP subprocess. Wire one real Codex Chief to one worker through MCP. | Send, expand Activity, deny, stop and reopen. A failed save starts no process. Duplicate replies create no second worker. No global installation is required for the scripted path. |
| 3 · Restore team behavior | Add mentions and department editing, queues, questions, temporary Ions, peer help, independent review and finally parallel edits. Compare each behavior against Electron 0.1.0 as it lands. | Preserve explicit recipients and review independence. Show partial outcomes. Prove cancellation, protected file handling and rollback on a combined edit. |
| 4 · Rehearse upgrades | Import copies, validate reconstruction and restore an older profile. Finish settings, history paging, previews, keyboard flows and recovery messages. | Two cold opens agree. Test both rollback branches and account changes. Resolve unexplained history or visual differences before opt-in trials. |
| 5 · Switch the default | Validate native packages and upgrades on each target. Offer a limited opt-in release, collect reproducible failures and rehearse a halt. | Release Codex support only after required gates pass. Keep the rollback build and snapshots through the declared support window. Retire legacy code only after users have a tested recovery route. |
| 6 · Prove portability | On a machine without Codex, qualify a second real ACP agent against the shared contract. | Publish supported roles, omissions and exact versions before claiming cross-runtime support. This gates the portability claim separately from the Codex launch. |

A failed phase leaves the previous build in charge. Prevent concurrent writers and never switch providers, reopen a live workspace in the legacy app or resend a prompt automatically.

## First contribution

1. Follow the [Electron 0.1.0 baseline](electron-0.1.0.md#reproduce-the-baseline). Work outside your personal profile. In `$ION_ELECTRON_ROOT`, begin with `approval.test.mjs` and `ui-smoke.cjs`.
2. Pick one behavior, such as a late approval after cancellation. Describe the starting profile, events and expected history. Use a disposable folder and fake credentials. Prove the example against the archived app before using it to judge the port.
3. Propose a small change with the scenario, affected boundary, reproduction command, expected and observed results, limitations and rollback. Include both themes and keyboard evidence for UI changes. Request an independent reviewer for authority or data changes.
4. Keep a test until its replacement catches the same failure. Document deliberate changes in the relevant chapter. Update reference images only with a reviewed reason.

## Decisions still needed

- **Maintainers** should choose a root license and contribution policy before inviting public distribution. Check avatar, icon and bundled binary terms separately. Add a short contribution guide and private security reporting route before public launch.
- **Engineering and Security** should record the tested adapter pair, enforcement mechanisms, supported platforms and restricted verifier. No provider capability is guaranteed by this plan.
- **Design and Quality** should approve reference differences and performance budgets on named hardware. Rust and Tauri alone establish no performance result.
- **Release and privacy reviewers** should set backup expiry, supported schema window, minimum Linux distribution and a halt procedure before trials with real profiles.

## Department contributions

| Agent Office department | Technical responsibility in this edition |
| --- | --- |
| Engineering | Turn lifecycle, scheduling, dependency resolution and worker sequence |
| UX/UI | Desktop contracts, accessible draft handling and subscription recovery |
| QA | Test topology, release scenarios and review evidence |
| Security | Assignment authority, isolation and approval safety, plus a separate privacy and GDPR review |
| Research | ACP negotiation, capability gaps and built-in MCP transport |
| Review | Data model, migration integrity and rollback |
| DevOps | Native distributions, dependency packaging and CI gates |
| Docs | User-defined teams, temporary Ions and configuration resolution |

All eight departments contributed. The roster describes authorship of this handbook. It imposes no department names on users or projects.
