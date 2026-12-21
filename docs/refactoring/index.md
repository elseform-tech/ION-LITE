# Delivery plan and open decisions

**[Rebuild in progress · phase and gate tracker](progress.md)** Use the versioned Electron 0.1.0 profile only for migration and comparison. See the [Tauri setup and optional Electron archive](../desktop-development.md). Start with one project, one Chief, one worker and a decision that survives restart. Expand only after that path works in a packaged build.

[Ion team technical handbook](walkthrough.html) · [Current app and development instructions](../../README.md)

## Decisions and boundaries

| Decision | Consequence |
| --- | --- |
| **Agreed** · Local-first desktop, Tauri 2, Rust, TypeScript, SQLite | Each device owns its profile. The app can show saved history without a runtime or account. Keep project files on disk. |
| **Agreed** · [SQLite v3, 13 tables](data-model.md) | One Rust writer, scoped sessions, durable submission and tool receipts, ordered events and independent evidence. The default remains v2. The [debug sandbox](../desktop-development.md#run-a-fresh-v3-desktop) exercises a fresh v3 desktop. A [migrated desktop rehearsal](../desktop-development.md#rehearse-a-migrated-v3-desktop) uses a closed synthetic source. See [database phases](#database-implementation-phases). |
| **Lab memory rehearsal** · [Hybrid memory](hybrid-memory.md) | [SQLite v5](sqlite-v5.md) keeps shared decisions and private practices in separate scopes. Off by default. Configure account-wide use in Settings and review one project or permanent department at a time in Memory. |
| **Agreed** · Agent Client Protocol (ACP) for every runtime, Codex first | Ion schedules and reviews work. A separately managed agent runs the model and its native tools. Keep provider details behind the adapter. |
| **Agreed** · Model Context Protocol (MCP) for built-in Ion tools | Expose only the actions allowed for this assignment. Keep user-defined departments, individual Ions and temporary teams first-class. |
| **Deferred** · External MCP management | No server registry, credentials screen, marketplace, per-server grants or forwarding gateway. A runtime may have its own integrations. Verify isolation before using it for restricted work. |
| **Proposed** · Preserve the current desktop design and replace one behavior at a time | Reuse the renderer styles and assets. Keep the existing Codex path as a controlled comparison build until the new one is accepted. |
| **Deferred** · Standalone CLI, remote service, sync and new UI framework | Consider a local diagnostic or history command only after a concrete need, single-writer rules and headless approval behavior are defined. |

## Technical chapters

| Chapter | What it covers |
| --- | --- |
| [System overview](system.md) | Target architecture, domain vocabulary and worked example |
| [Teams](teams.md) | Include everyone, department monitoring, temporary Ions and model choices |
| [Department memory](department-memory.md) | V3 Lab project opt-in, account checks, automatic observations and manual notes |
| [Hybrid memory](hybrid-memory.md) | Phase 1 decisions, opt-out, learning, promotion, conflicts and delivery |
| [SQLite v5](sqlite-v5.md) | 17-table target, scoped keys, evidence, indexes, revocation and migration |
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
| 6 · Prove portability (skipped) | On a machine without Codex, qualify a second real ACP agent against the shared contract. | Publish supported roles, omissions and exact versions before claiming cross-runtime support. This gates the portability claim separately from the Codex launch. |

Before activation a failed phase leaves the previous build in charge. After activation follow the [restore decision](migration.md#choose-the-restore-branch). Prevent concurrent writers and never switch providers, reopen a live workspace in the legacy app or resend a prompt automatically.

## Hybrid memory implementation phases

The [seven hybrid phases](hybrid-memory.md#7-implementation-phases) form a separate workstream. [Phase 1](progress.md#hybrid-memory) freezes the design. Phase 2 implements offline conversion. Phase 3 adds the offline learning writer. Phase 4 adds verified promotion, conflict resolution, Undo and Forget. Phase 5 adds scoped retrieval and scripted ACP delivery. Phase 6 adds one local account setting for current and future projects, persistent project exclusions, Task access and a dedicated Memory side panel. Settings reads no notes. No desktop profile upgrades automatically.

```mermaid
flowchart LR
    A["1 · Design"] --> B["2 · SQLite v5"]
    B --> C["3 · Learning"]
    C --> D["4 · Promotion and conflicts"]
    B --> E["5 · Retrieval"]
    B --> F["6 · Settings and Off"]
    D --> G["7 · Qualification"]
    E --> G
    F --> G
```

## Database implementation phases

Track the optional [department memory](department-memory.md) extension separately from the v3 phase exits. See the [synthetic rehearsal status](progress.md#database-readiness) and [memory gates](testing.md#department-memory-gates).

**Delivery scope ends at Phase 5.** The diagram retains Phase 6 as a separate future option. No second runtime is being qualified in this delivery.

V3 Lab stays on v3 until you opt a project in through **Memory**. The first opt-in applies the [v4 migration](../../crates/ion-storage/migrations/004.sql) to the lab database, bringing the total to 16 tables. The additions are `memory_settings`, `department_memory` and `forgotten_facts`. The latter retains a suppression key and digest without the forgotten text. Other projects stay opted out. Turning memory off leaves v4 in place. The v3-only rollback and recovery tools refuse upgraded databases.

The [v3 schema](data-model.md) is approved. The [tracker](progress.md#database-readiness) records storage, debug desktop and isolated package results. Production activation, default adoption and release remain open. The phase numbers match the product roadmap above. Each row says when a team may rely on a capability. Keep all 13 tables, their keys and the format version in one atomic schema definition. Never publish an intermediate subset as v3.

```mermaid
flowchart TD
    P0["0 · Freeze v2 and Electron expectations"] --> P1["1 · Prove the 13-table schema on disposable profiles"]
    P1 --> P2["2 · Commit one turn and replay its receipts"]
    P2 --> P3["3 · Prove teams, dependencies and evidence"]
    P3 --> P4["4 · Rehearse migration and both rollback branches"]
    P4 --> Local{"Disposable migration and rollback gates passed?"}
    Local -->|No| Hold["Keep previous authority and resolve failures"]
    Local -->|Yes| P5["5 · Qualify signed builds and recovery packages"]
    P5 --> Check{"All 16 gates passed on supported packages?"}
    Check -->|No| Hold
    Check -->|Yes| Pilot["Limited opt-in, then default only after review"]
    Pilot --> P6["6 · Qualify another ACP runtime separately"]
```

| Phase and owner | Storage deliverable | Evidence to advance |
|---|---|---|
| 0 · Docs, QA, Review | Freeze the six-table v2 baseline. Prepare independent expectations for empty, Electron, SQLite v1 and v2 profiles, including historical role snapshots and exclusions. | Fixture inventory, stable IDs, counts, order, known omissions and query workloads for gates 01 and 15. |
| 1 · Engineering, Review | Prove all 13 STRICT tables with primary and unique keys, composite references, eight conditional unique keys and 15 query indexes. Verify writer ownership, journal settings and reader compatibility. | Inspect schema inventory and query plans. Reject bad references, future versions and competing writers. Gates 01–02 and contention cases from 08. |
| 2 · Engineering, UX/UI, Research | Read bounded projections. Exercise Chief and one permanent worker. Commit submissions, operations, jobs and visible events in their respective transactions. Revalidate session scope and fence stale sends. | Gates 04–08. Exercise lost acknowledgements and crashes before and after effects. Demonstrate ten-turn paging and preservation of a newer draft from gate 14. |
| 3 · Engineering, Security, QA | Add roster changes, promotion, peer work, dependencies, independent review, superseded evidence and restricted decision history. | Gates 03 and 09–11. Repeat 04–08 with multiple callers. Demonstrate same-turn ownership and inspect an uncertain effect without replay. |
| 4 · Review, Security, UX/UI, Performance & Optimization | Stage each supported source separately. Verify two cold reopens and the manifest switch, reconcile deletions, rehearse rollback before and after new writes. Compare restored views with the Electron oracle. | Gates 12–15 plus the full regression set on disposable copies. Report p50/p95, memory, query plans, file growth and every unexplained difference. |
| 5 · DevOps, QA | Qualify exact signed builds, retention policy, compatible recovery artifacts and a halt procedure. Run limited opt-in trials before considering a default switch. | All 16 gates on supported packages. Review pilot results separately. An incompatible reverse export keeps v3 authoritative after activation. |
| 6 · Research, Engineering (skipped) | Qualify another ACP provider against the same schema with Codex absent. | Recheck gates 04–08, 11 and 13–16 with the second provider. Publish the exact capability matrix before claiming portability. |

Phase 4 now includes [bounded native history](../desktop-development.md#v3-history-paging), [Electron and SQLite v2 rollback with compatible metadata edits and completed read-only reports](migration.md#post-write-rehearsal-scope) and [read-only previews, verified metadata edits, disconnected desktop history and separately approved synthetic chats](migration.md#debug-snapshot-recovery). Phase 5 checks the [packaged migration](../desktop-development.md#v3-lab-package) and [offline recovery](../desktop-development.md#offline-recovery-package) on macOS and in [extracted Linux packages](../desktop-development.md#extracted-linux-packages). Signed recovery and general reverse export remain open.

Follow the [readiness tracker](progress.md#database-readiness), [16 acceptance gates](testing.md#sqlite-v3-acceptance-matrix) and [release policy](ci.md). An opt-in trial, default switch and portability claim each require their own decision.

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
| Performance & Optimization | Query plans, bounded reads, write costs and responsiveness budgets |
| Docs | User-defined teams, temporary Ions and configuration resolution |

All nine departments contributed. The roster describes authorship of this handbook. It imposes no department names on users or projects.
