# Testing the Tauri desktop application

[Refactoring index](index.md) · [CI schedules](ci.md)

Treat this as a proposed acceptance plan for Tauri 2, Rust, TypeScript and SQLite. First qualify Codex against the ACP contract. Then repeat the portable scenarios with a second real ACP agent on a machine without Codex. A successful chat proves only that the agent can answer.

## Portable evidence

Build small synthetic fixtures for the Tauri application and Rust integration tests. Each case should include a disposable project tree, synthetic chat history, scripted agent events, user decisions and expected outcomes in JSON. Include two projects with identically named workers, a permanent worker, a temporary worker and distinct Chief sessions. Use relative paths and synthetic secrets. Never copy a personal profile into a fixture.

Compare ordered decisions, worker launches, terminal states, persisted relationships and final file contents. Normalize generated IDs by first occurrence while preserving references. Ignore wall-clock timestamps and independent event ordering. Preserve the seed and minimized event sequence for every reproducible failure. Compare live agent runs by observable actions because wording can vary.

### Proposed offline test rig

```mermaid
flowchart LR
    F[Scenario and decisions] --> T[Tauri TypeScript UI]
    T <-->|Commands and events| R[Rust core]
    R <-->|ACP over stdio| A[Scripted agent]
    A -->|Built-in MCP calls| R
    R --> S[Temporary SQLite profile and workspace]
    S --> C[Check expected outcomes]
    A -->|Recorded calls| C
    T -->|Rendered state| C
```

Give each run its own temporary home and disable external network access. Inject dropped replies and late events at the scripted peer. Check the rendered result, recorded calls and durable state independently against the fixture. Qualify real providers separately.

## Release blockers

### History and thread continuity

Import synthetic Electron 0.1.0 migration fixtures with missing departments, archived chats, completed jobs and interrupted isolated edits. Reopen twice. Require unchanged history and ownership, no duplicate rows, stopped interrupted work and recovery markers for isolated edits. Resume the Chief and permanent worker independently. Check the actual session identifiers sent to the adapter against the expected project, role and provider bindings in the fixture. Temporary sessions must stay out of durable worker mappings.

Require continuity for new durable Codex sessions. For Electron 0.1.0 native IDs test both a proven mapping and the [explicit fresh-session path](migration.md#preserve-session-boundaries). No invisible prompt replay or silent context transfer is acceptable.

Interrupt import before commit. Require intact source files and a clean retry with exactly one copy of each record. Reject malformed history visibly without replacing it with empty history. Hold a SQLite write lock through the busy timeout during turn creation. Require a visible save error, zero launches and no phantom turn in memory or on disk. Release the lock, retry once and reopen. Exactly one turn should remain.

### ACP and built-in MCP contracts

Feed fragmented frames, duplicate completions, late progress and a disconnect into a scripted peer. Require one terminal outcome and no progress replacing the final answer. Check model and effort selection, structured routing, independent review and verification tools separately. Report each unsupported capability and block actions that depend on it. Block qualification if a required Codex capability fails.

Exercise Ion’s built-in MCP tools through the real ACP connection. Drop a dispatch reply after committing the job. Retry the same logical operation with a fresh transport ID, then retry after restart. Require one launch and one applied edit. Reject changed arguments under the original operation identity. If the outcome is uncertain, expose recovery and prohibit automatic replay. Attempt dispatch from a worker, a different project and a resumed session whose role was revoked. Require zero unauthorized jobs. User-managed external MCP servers remain outside this release.

Configure a synthetic runtime with a pre-existing, harmless MCP integration that records invocations. Start and resume a restricted reviewer under Full access. Attempt a prohibited action through both native tools and the inherited integration. Require zero unauthorized calls and unchanged files. Refuse the restricted role before launch if isolation cannot be guaranteed. Repeat with an expired temporary worker and a new connection. This fixture exercises runtime isolation without adding an external server manager to Ion.

### Approvals and concurrent edits

Change a pending patch after display. The original approval must authorize nothing. Cancel while a writer waits for approval and another queues. Deliver late acceptance and completion after reusing the worker slot. Require no queued launch, pending prompt, installed edit or change to the replacement worker.

Run disjoint edits from identical inputs. The reviewer must see both integrated results. Force failure installing the second file and verify rollback of the first. If another process changed that file, preserve its edit and retain the original for recovery.

### Evidence and review verdicts

```mermaid
flowchart TD
    R[Independent review] --> B{Open blocker with impact?}
    B -->|Yes| C[Changes required]
    B -->|No| G{Required evidence missing?}
    G -->|Yes| I[Incomplete]
    G -->|No| P[Pass for reviewed scope]
    P -->|Later edit| S[Mark prior review superseded]
    S --> V[Recheck protected inputs and changed work]
    V -->|Independent| R
    V -->|Team| T[Assess team evidence separately]
```

Apply the verdict only to the reviewed scope. A checkpoint pass cannot certify the entire request. After independent review passes, reopen under team verification and change a protected input. After reload, require the original verdict to remain visible as superseded, the input check to fail and current team quality to remain incomplete.

## Packaged desktop journey

In each supported packaged Tauri build, submit a named assignment through the TypeScript UI and Rust backend, answer a question, deny a write and restart. Verify the agent received one denial, the target stayed unchanged and the reopened chat matches stored history. Repeat with a real second provider before advertising that provider’s support.

At narrow width and 125% zoom, complete the flow by keyboard. Check accessible names, visible focus, initial focus on Deny, reachable command details and focus restoration. Confirm a preview frame cannot invoke privileged commands. On each native webview, refuse previews outside the project and verify that a valid media range returns exactly the requested bytes.

## Proposed test runners

| Scope | Start with | What the test drives |
| --- | --- | --- |
| Unit | Node test runner for compiled TypeScript, Rust built-in tests | Pure policy, model precedence, command summaries and rendering decisions |
| Property | [proptest](https://github.com/proptest-rs/proptest) | Generated job sequences, path collisions and cancellation order with reproducible seeds |
| Integration and migration | Cargo integration tests, actual SQLite files in temporary directories, scripted stdio agent | Reopen, schema upgrade, rollback, busy writer, partial frames, expired grants and lost replies |
| Desktop end-to-end | [Tauri WebDriver options](https://v2.tauri.app/develop/tests/webdriver/) | Use an embedded WebdriverIO test driver on macOS and Linux if validated. Direct tauri-driver alone lacks macOS coverage. Exclude test servers from distribution and repeat smoke on the exact signed package. |
| Fuzzing | [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html) on an isolated pinned toolchain | Protocol frames, history values, tool arguments and path normalization, with resource limits |
| Mutation and coverage | [cargo-mutants](https://mutants.rs/), [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) and UI coverage reports | Detect untested branches and surviving policy changes. Report uncovered decisions with the relevant scenario. |

For each supported database version, open a real on-disk fixture, apply each intervening migration and compare against a fresh database populated with equivalent records. Interrupt each schema step, retry and verify foreign keys, unique operation IDs and ordering. An unsupported newer schema must remain untouched. Rehearse restoring a consistent pre-upgrade snapshot with its matching binary.

## Performance and test strength

Measure cold launch to interactive UI, large-history reopen, event-to-paint latency, peak memory and cancellation to worker exit. Run the signed Tauri package repeatedly on a fixed host with identical synthetic histories and scripted delays. Record workload ID, assignments, distinct workers, departments, review count, review duration and final verdict. Report sample count, median and p95. Set per-platform budgets before measuring the candidate. Investigate any exceeded budget and record the disposition before release.

Generate seeded event sequences and edit paths. Assert that terminal jobs stay terminal, active jobs never exceed the configured cap and overlapping paths never integrate concurrently. Fuzz Rust protocol and history parsers with truncated, oversized and malformed inputs. Require bounded rejection without panic, partial writes or secret disclosure. Keep minimized failures as regression fixtures.

Mutate approval scope checks, session ownership, duplicate suppression and rollback guards individually. Report killed mutations divided by all non-equivalent mutations per area, with exclusions justified. Require a named failing test for every critical guard mutation. A high aggregate score cannot compensate for a surviving authorization bypass.
