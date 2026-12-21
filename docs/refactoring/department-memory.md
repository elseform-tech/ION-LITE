# Department memory and team coordination

**Current v4 reference.** See [hybrid memory](hybrid-memory.md) for the separate Phase 1 design. The proposed project audience, conversational learning and immediate opt-out are future changes.

[Handbook](index.md) · [Teams](teams.md) · [SQLite model](data-model.md) · [Migration](migration.md) · [Test gates](testing.md#department-memory-gates)

V3 Lab keeps a department's notes across chats in the same project. A Release department in a different project starts empty, even if it has the same name and members. The standard desktop uses v2. The Lab database stays on v3 until someone enables memory.

## 1. Calling and following a department

Suppose Release contains Mira and Sam. A plain `@Release` requires a successful representative. Pick Release in the mention menu and select **Include everyone** to require both. Mention `@Mira` directly for one specific owner. A member mentioned twice counts once. The existing Swarm settings still govern team size, concurrent work and the job budget. No new scheduling preset is needed.

The picker supplies the exact member IDs. Rust validates the set against the current roster before admission. Changing membership before send requires reselection. A request over the limit must be narrowed or the budget changed. The accepted recipients become part of the stored submission, so a retry cannot silently change the request.

**Team** groups the current or most recent turn by department. Expand a group to see tasks, dependencies and outcomes. Select a task for its report. Activity stays collapsed until opened. A pending or uncertain write needs independent verification even when a worker returned a report. See the [interaction diagram](ui-ux.md#calling-an-ion-or-a-department).

## 2. Choosing what carries over

Open **Memory** in a permanent department under **Team** or use **Settings → Team limits → Department memory**. One project setting applies to all of its departments. The selected department controls which notes you view and edit.

| Mode | Use eligible notes | Learn from completed work |
| --- | --- | --- |
| Off, the default | No. Existing entries remain available for local review and deletion. | No |
| Saved notes only | Yes, including existing automatic observations | No |
| Automatic | Yes | Yes, after successful work without further approval |

Use **Task access → Skip department memory for this request** to omit both reading and learning for one submission. This local choice clears on successful admission. It does not erase the existing chat or prevent the runtime from seeing project files through its usual permissions.

In an enabled mode, eligible workers can receive note text through the configured model provider. The database is local. Provider history and prior replies may retain information already sent. Do not store credentials or personal data in notes.

![Release department open in the native memory editor](department-memory.png)

Search matches the selected department’s text. **Pinned** narrows the results further. Select **New note** to add a convention or **Edit** to correct it. An in-place confirmation precedes forgetting. Both the search field and the filter remain available while scrolling.

## 3. Learning and recall

The [host](../../src-tauri/src/memory.rs) considers four kinds of evidence. It checks the presence of regular files with exact names in the project root. It skips symbolic links, reads no file contents and runs no extra model turn.

| Key | Observable evidence |
| --- | --- |
| `project.packages` | Exactly one of `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `bun.lockb` |
| `project.build` | `Cargo.toml` |
| `project.checks` | `pyproject.toml` |
| `project.tests` | Present names from `vitest.config.ts`, `jest.config.js`, `playwright.config.ts`, `pytest.ini` |

For example, after Engineering completes a job in Release, the department can learn that the project contains an npm lockfile. The observation says nothing about whether tests passed. A change to pnpm invalidates the old npm fact before the next prompt. Save decisions such as “Use the staging account for checkout tests” manually. Automatic learning does not summarize private conversations, reports or arbitrary instructions.

```mermaid
flowchart TD
    A[Accepted request] --> B{Memory enabled and account verified?}
    B -->|No or skipped| X[Run without memory]
    B -->|Yes| C{Current permanent department worker?}
    C -->|No| X
    C -->|Yes| D[Read pinned then newest notes for this project and department]
    D --> E[Check expiry and current file evidence before counting notes]
    E --> F[Send up to three notes as untrusted reference data]
    F --> G{Automatic and successful native turn?}
    G -->|No| H[Leave notes unchanged]
    G -->|Yes| I[Check worker, membership, dispatch and integration]
    I --> J[Check suppression, pins and capacity]
    J --> K[Commit eligible facts with the terminal result]
```

The [worker launch path](../../src-tauri/src/turns.rs) verifies account binding. Chief, independent reviewers, temporary Ions and temporary departments receive no direct memory injection. Workers with notes use a fresh session that cannot be resumed through the application's worker session cache. This does not isolate a fact a worker repeats to someone else. The tool policy remains authoritative.

The host binds the project to a hash of the connection configuration and verified account. Startup checks account availability for enabled profiles. The bundled adapter can return `unknown` while its identity read is pending. On opt-in, enabled catalog checks and account-bound calls, the host rechecks that state for up to two seconds. It never retries a mismatched identity or a submitted prompt. An unavailable or different scope pauses reuse. Moving existing notes to a newly verified account requires a second confirmation covering every department in the project. Changing the account, mode or project invalidates that confirmation. Finish active work and save pending replies before editing memory.

## 4. Handling many notes

- The panel requests one department at a time. Each holds up to **200 notes**, each at most 512 UTF-8 bytes. At capacity, existing entries remain. New keys wait for space. The host can produce four distinct automatic keys per department and processes at most 48 observations per turn.
- The worker query walks an ordered index. Pinned notes come first, then most recently updated, with the entry ID breaking ties. Expired and invalid observations do not spend the budget. The query stops at **three accepted entries** within **2,048 serialized bytes**. Only the note strings go into the reference block. The surrounding instructions are additional.
- A pin is a priority, never a guarantee. A fourth pinned note can miss the cutoff. Selection uses priority and recency. A large archive would need measured task relevance and paging before lifting the cap. A search in the panel does not change model recall.
- Unpinned automatic entries expire after 30 days without refresh. Reads exclude them immediately. A subsequent edit or learning transaction prunes expired rows. Pinned automatic entries still require current evidence. Editing their text creates a manual override for that key. Manual notes do not expire.
- **Forget** removes the entry for future use. For automatic observations, the latest forgotten digest per key blocks identical relearning. A changed fact can be learned. Deleting the source job removes linked automatic notes. Removing the department cascades to its notes and suppression records. Moving an Ion leaves notes with its former department.

## 5. SQLite v4 and recovery

**Use a disposable Lab profile or preserve a separate closed copy before enabling.** The first successful Save of an enabled mode upgrades the entire Lab database. The selected project alone opts in. Turning it off leaves the database on v4. V3 rollback, reverse export and recovery tools require the exact v3 schema and refuse v4. Restoring a pre-upgrade copy discards later work from that copy. Preserve the newer profile separately.

The [writer](../../crates/ion-storage/src/v3/desktop.rs) checks the schema and activation guard and applies [004.sql](../../crates/ion-storage/migrations/004.sql), the mode and revision in one transaction. Failure leaves the previous committed state. Opening settings and reading notes never initiate the upgrade. The original 13 tables remain. These three additions bring the total to 16.

```mermaid
erDiagram
    PROJECTS ||--o| MEMORY_SETTINGS : configures
    PROJECTS ||--o{ DEPARTMENTS : owns
    MEMORY_SETTINGS ||--o{ DEPARTMENT_MEMORY : scopes
    DEPARTMENTS ||--o{ DEPARTMENT_MEMORY : keeps
    JOBS o|--o{ DEPARTMENT_MEMORY : supports
    DEPARTMENTS ||--o{ FORGOTTEN_FACTS : suppresses
    MEMORY_SETTINGS {
        TEXT project_id PK, FK
        TEXT mode
        TEXT scope_key
    }
    DEPARTMENT_MEMORY {
        TEXT entry_id PK
        TEXT project_id FK
        TEXT department_id FK
        TEXT fact_key
        TEXT content
        INTEGER pinned
        TEXT source_job FK
        TEXT digest
        INTEGER updated_at
    }
    FORGOTTEN_FACTS {
        TEXT project_id PK, FK
        TEXT department_id PK, FK
        TEXT fact_key PK
        TEXT digest
    }
```

All three tables are STRICT. Notes and suppression records reference the composite department key. The unique note key is project, department and fact key. Automatic entries require both a source job and digest. Manual notes have neither. The terminal transaction verifies job ownership, matching historical and current membership, successful Chief dispatch and a successful worker with no pending integration. The job foreign key alone would not prove those conditions.

`memory_order` supports department reads, `memory_expiry` limits expiry scans to unpinned observations, and `memory_source` covers linked jobs. Suppression rows store no note body or job ID. A digest is a matching aid and does not encrypt data.

## 6. Implementation phases and evidence

| Checkpoint | Implemented behavior | Acceptance check |
| --- | --- | --- |
| Phase 3 · Participants | Expand a picked department and preserve the existing budget | Reject stale or oversized selections. Deduplicate individuals and replay the same intent after restart. |
| Phase 3 · Monitoring | Show departmental task state and dependencies in Team | Inspect active and finished tasks. Verify that opening Team leaves Activity closed. |
| Phase 4 · Migration | Opt in under the Lab writer and enforce strict v4 reopening | Verify fresh and activated profiles, unchanged v3 on failure, exact schema and rejection by v3-only tools. |
| Phase 4 · Learning and control | Bind the account, validate facts, cap context, manage entries and forget | Exercise new chats, stale evidence, department isolation, full capacity, account changes and cold restart. |
| Phase 5 · Release gate, open | Keep standard packages on v2 | Require supported v4 backup and recovery, live provider and signed package checks on each supported platform before promotion. |

Run these from the repository root with desktop prerequisites installed. The native rehearsal uses a disposable macOS profile and a simulated authenticated ACP process.

```sh
cargo test --locked -p ion-storage memory
cargo test --locked -p ion-lite memory
npm run prepare:desktop
node tools/visual-oracle.mjs --v3 --department
node tools/visual-oracle.mjs --v3 --memory
```

See [CI](ci.md), [testing](testing.md#department-memory-gates) and [current evidence](progress.md#database-readiness) for release boundaries.

### Opt-in live verification

After [desktop preparation](../desktop-development.md#opt-in-live-codex-checks), run `node tools/visual-oracle.mjs --v3 --live-memory` on macOS. This uses the signed-in Codex account and consumes quota. Keep it out of CI. Northstar is a temporary project created by the test. Its profile and files are separate from Playground.

1. Enable Automatic for the test project. Give Engineering a short arithmetic assignment. Check that the host learns one lockfile and one test configuration observation for Release.
2. Restart and select **Include everyone** for Release. Engineering and Research must both return the three filenames from the memory block. Neither the user prompt nor the Chief’s assignments name the files. Check the two live previews, parallel status and report navigation.
3. Start another chat in Studio. Design should have no Release notes. Studio can learn its own observations after the turn.
4. Skip memory for an Engineering request in another new chat. Require an empty recall despite the saved Release notes.
5. Forget both Release observations. After the same recall question in another chat, require empty recall and check that identical files do not repopulate the two deleted entries.

The test records session reuse and the presence of the department reference prefix in the debug trace. The trace contains neither account identifiers nor note text. Filenames are public test data. These checks cover file observations only. They do not establish that the app learns arbitrary conversational decisions.
