# SQLite v5 storage contract

[Hybrid memory](hybrid-memory.md) · [Base data model](data-model.md) · [Migration plan](migration.md#hybrid-memory-upgrade) · [Release evidence](testing.md#proposed-hybrid-memory-gates)

**Phase 6 · Desktop settings and opt-out.** SQLite v5 has **17 application tables**. Keep the 13 tables from [003.sql](../../crates/ion-storage/migrations/003.sql) unchanged. Replace the three optional [v4 tables](../../crates/ion-storage/migrations/004.sql) with four strict tables. Rebuild `memory_settings` and `forgotten_facts`, replace `department_memory` with `memory_entries`, and add `memory_sources`. The converter, learning writer and debug Lab retrieval path use this schema. Ordinary desktop chat still refuses v5.

## 1. Ownership and relationships

Every entry belongs to a project. A non-null department ID restricts the audience to that permanent department. A null department ID means the project audience. Require a project foreign key even when the department is null. Separate partial unique indexes enforce one fact per owner because SQLite treats nulls as distinct in ordinary unique keys. A shared table provides one set of checks for both audiences.

```mermaid
erDiagram
    PROJECTS ||--o| MEMORY_SETTINGS : configures
    PROJECTS ||--o{ DEPARTMENTS : owns
    MEMORY_SETTINGS ||--o{ MEMORY_ENTRIES : governs
    DEPARTMENTS o|--o{ MEMORY_ENTRIES : restricts
    MEMORY_SETTINGS ||--o{ FORGOTTEN_FACTS : governs
    DEPARTMENTS o|--o{ FORGOTTEN_FACTS : restricts
    MEMORY_ENTRIES ||--o{ MEMORY_SOURCES : supported_by
    TASKS ||--o{ MEMORY_SOURCES : scopes
    TURNS ||--o{ MEMORY_SOURCES : originates
    JOBS o|--o{ MEMORY_SOURCES : observes
    EVIDENCE o|--o{ MEMORY_SOURCES : verifies
    MEMORY_SETTINGS {
        TEXT project_id PK,FK
        TEXT mode
        TEXT scope_key
        INTEGER share_project
        INTEGER learn_files
        INTEGER learn_feedback
        INTEGER policy_revision
        INTEGER content_revision
        INTEGER use_open
    }
    MEMORY_ENTRIES {
        TEXT entry_id PK
        TEXT project_id FK
        TEXT department_id FK
        TEXT fact_key
        TEXT category
        TEXT authority
        TEXT origin
        TEXT content
        TEXT digest
        INTEGER pinned
        TEXT state
        INTEGER revision
        INTEGER updated_at
        INTEGER expires_at
    }
    MEMORY_SOURCES {
        TEXT entry_id PK,FK
        TEXT source_key PK
        TEXT project_id FK
        TEXT task_id FK
        TEXT turn_id FK
        TEXT job_id FK
        TEXT evidence_id FK
        INTEGER observed_at
    }
    FORGOTTEN_FACTS {
        TEXT project_id FK
        TEXT department_id FK
        TEXT fact_key
        TEXT digest
        INTEGER forgotten_revision
    }
```

The diagram shows logical relationships. The composite keys and nullability below are authoritative. All fields are required unless marked optional. Text IDs are nonempty and stable. Reuse the base format's integer timestamp unit. All timestamps are nonnegative. Booleans are integers restricted to 0 or 1. Digests and account keys are 64 hexadecimal characters. Validate on read as well as write. Use foreign keys on every connection.

## 2. Table dictionary

### memory_settings

One row per configured project. `project_id` is the primary key referencing `projects` with cascade deletion. Without an effective row the project cannot use notes. A new project can inherit the active verified account policy unless excluded. Preserve the row when disabled so local notes survive.

| Field | Constraint and interpretation |
| --- | --- |
| `mode` | One of `off`, `saved`, `auto`. Off disables delivery and learning for both audiences. |
| `scope_key` | Existing connection and verified account fingerprint. No token, account name or credentials. Off can be set offline without replacing this binding. |
| `share_project` | Default 0. Only an explicit project-sharing choice enables shared reads and writes. Department-only upgrades retain 0. |
| `learn_files`, `learn_feedback` | Default 0. An automatic mode requires at least one source. In other modes both are 0. Recall of an existing eligible note is independent of its learning switch. |
| `policy_revision` | Positive integer. Advance on each change of mode, source, sharing or account. Commit under the profile revision witness. Never reuse an earlier value when switching back. |
| `content_revision` | Nonnegative project counter. Advance on each transaction changing notes, evidence or suppression, including cascades and expiry. Reject stale candidate batches even if a key was created and deleted between reads. |
| `use_open` | Default 0. Persist 1 under the writer lock before first use in a session. A new process finding 1 must pause memory until the user explicitly chooses a mode. Clear it on durable Off or a clean shutdown with no unresolved policy write. Failure to arm this guard blocks use. |

### memory_entries

`entry_id` is a stable text primary key. Also require a unique pair `(project_id, entry_id)` for scoped source references. `project_id` references settings. Optional `(project_id, department_id)` references the matching department. Both cascade on deletion. No automatic conversion to project scope upon deletion.

| Field | Constraint and interpretation |
| --- | --- |
| `fact_key` | 1–96 characters. Host-controlled subject and applicability, such as `package.manager` or `package.manager.legacy-importer`. An explicit exception binds to the parent rule and a registered component through the key. Unstructured manual notes get stable unique keys. Never use free-form model text as an ownership key. |
| `category` | One of decision, convention, preference, fact, lesson, constraint. |
| `authority` | One of default, requirement, exception. Requirements and exceptions require explicit user authority. A narrower default cannot override a requirement. |
| `origin` | One of manual, user, file, check. A manual share is a new manual entry. A user correction learned from chat has origin user. |
| `content`, `digest` | Nonblank text of 1–512 UTF-8 bytes and a digest over the canonical key and normalized value. Preserve the existing v4 marker digest algorithm for imported keys. Canonicalization uses typed values where available. Never claim arbitrary paraphrases are equivalent without validation. |
| `pinned`, `state` | Pin protects the stored content and raises priority. State is active or disputed. Neither a pin nor a timestamp can validate stale evidence. For an unresolved conflict retain the incumbent as disputed and withhold both claims. |
| `revision`, `updated_at` | Positive revision allocated from the committed profile revision, plus last accepted update time. Compare revisions for ordering. Never use wall-clock time to arbitrate competing writes. |
| `expires_at` | Optional. Unpinned automatic facts, preferences and lessons expire 30 days after the last independent confirmation. Explicit decisions, constraints and conventions persist until superseded or invalidated. Pins and manual entries have no timed expiry. Unpinning restores the original evidence-based expiry. |

At most 200 live or disputed rows per audience, including pins. Prune expired rows before admitting a new key. Updates to existing keys still work at capacity. Suppression records do not consume slots. Never silently evict user notes. Keep the current value only. A durable correction advances the revision and replaces its evidence atomically. Editing content manually converts the row to a protected manual entry while retaining its key. Pinning alone preserves provenance.

### memory_sources

Primary key `(entry_id, source_key)`. Reference `memory_entries(project_id, entry_id)` with a composite foreign key. Each learned entry requires at least one valid source at commit. Manual entries have none. Retain up to four distinct current proofs per entry, replacing superseded evidence. Use the existing base keys to enforce the complete chain.

| Required relationship | Check |
| --- | --- |
| `(project_id, task_id)` → tasks | Same project as entry |
| `(task_id, turn_id)` → turns | Same task and actual native user turn |
| `(turn_id, job_id)` → jobs | Job optional for direct user decisions. Required for department file observations. Verify permanent worker, recorded department, successful integration and current membership at learning time. |
| `(turn_id, evidence_id)` → evidence | Evidence optional except for a check. Verify the check belongs to the named job when present, uses approved inputs and has not been superseded. |

`source_key` is a deterministic digest of the evidence identity and fact key. Deduplicate replay of one event. `observed_at` records the observation time. For user decisions reference the original turn and validate the user's statement there. A project observation needs independently shareable evidence. Never link a private note to a public note as evidence or expose raw source identifiers to an agent.

Source deletions cascade to their links. The writer removes a learned entry when its final valid source disappears, in the same transaction. Reject orphaned or invalid entries during reads and integrity checks. Manual snapshots survive loss of the original source. Permission to inspect the original chat is checked independently. The scope of a note never grants chat access.

### forgotten_facts

`project_id` and optional `department_id` use the same parent keys and cascades as entries. Store only `fact_key`, `digest` and a positive `forgotten_revision` alongside ownership. Apply the same key and digest checks. Keep a separate record for each forgotten value, including A → B → A. Do not retain the body, prompt or report. Deduplicate with the partial unique indexes below.

Check suppression for both the source and proposed destination during automatic promotion. An old proposal cannot recreate the same normalized value after deletion. A new explicit save can clear the matching suppression at that scope. A different value needs fresh proof. A department's independent private note remains private when a project note is forgotten. Deleting the project or department removes the corresponding suppression records.

## 3. Index and query plan

| Index | Columns and predicate | Purpose |
| --- | --- | --- |
| `memory_project_key` | Unique (project_id, fact_key) where department_id is null | One shared value |
| `memory_department_key` | Unique (project_id, department_id, fact_key) where department_id is present | One local value |
| `memory_order` | (project_id, department_id, state, pinned DESC, updated_at DESC, entry_id) | Two separate audience reads and deterministic tie breaking |
| `memory_expiry` | (project_id, expires_at) where expires_at is present | Prune expired entries without scanning history |
| `memory_source_task` | (project_id, task_id, turn_id) | Source removal and project verification |
| `memory_source_job` | (turn_id, job_id) where job_id is present | Job invalidation |
| `memory_source_evidence` | (turn_id, evidence_id) where evidence_id is present | Invalidate superseded checks |
| `forgotten_project_value` | Unique (project_id, fact_key, digest) where department_id is null | Suppress shared replay |
| `forgotten_department_value` | Unique (project_id, department_id, fact_key, digest) where department_id is present | Suppress local replay |

Use index-backed lookups for the exact project and at most one eligible department. Resolve disputed keys and overrides before filtering to the three-note budget. Inspect at most 400 current candidates per worker. A project-only reader sees at most 200. Load sources for the selected scope only. Search in the Memory side panel covers one bounded audience at a time. Settings reads configuration only. Verify plans on populated stores including deleted, renamed and empty departments. Do not scan transcripts, other projects or the suppression ledger during recall.

## 4. Transactions and recovery

### Commit and revoke

```mermaid
---
config:
  flowchart:
    rankSpacing: 28
    nodeSpacing: 20
    padding: 8
---
flowchart TD
    A[Snapshot policy and profile revision at admission] --> B[Collect bounded proposals in memory]
    B --> C{Native outcome successful?}
    C -->|No| Drop[Discard proposals]
    C -->|Yes| D[Acquire writer and recheck policy]
    D --> E{Same audience, account and authorization?}
    E -->|No| Drop
    E -->|Yes| F{Current entry revision and no later Forget?}
    F -->|No| Drop
    F -->|Yes| G[Validate source, duplicate and conflict]
    G --> H[Commit eligible rows and source links with outcome]
    Drop --> J[Preserve ordinary task result]
```

Freeze the per-request Skip decision with the existing versioned submission intent and turn metadata. Persist the policy revision and profile revision seen at admission. Capture the project content revision at admission, before any work. Validate it once per atomic batch under the writer lock. Discard on mismatch, even for an unrelated note edit. Treat a missing eligibility snapshot as ineligible. A retry reuses that snapshot. A lost response after commit returns the durable receipt without extracting again. No persisted queue of candidate text.

Use the single writer and the existing profile witness. Validate each proposal against the entry revision observed for its key, including expected absence. Reject an intervening creation, edit, deletion or later suppression. A stale completion cannot win by finishing last. Serialize policy changes with the runtime handoff. On revocation fence pending use immediately and persist the new policy in a short writer transaction. Keep file and model work outside the lock. A rejected candidate cannot change the user-visible outcome. A storage failure follows the normal save and retry path without resending prompts.

### Learning session and recovery

A verified `learning::Session` attaches a private SQLite revision witness at `memory-v5/learning.sqlite3`. It sits outside the 17 application tables. The migration receipt stays immutable. An interrupted first initialization leaves only disposable staging. Once published, the witness binds the receipt to the current revision and memory inventory. SQLite commits the profile and attached witnesses together. Reopening refuses missing, stale or inconsistent evidence after a write.

The attached witness has two additional STRICT tables outside the main schema. **learning.account_policy** stores the verified scope key, mode, file and feedback switches, project sharing, policy revision and open-session guard. **learning.project_exclusions** stores excluded project IDs. The [account writer](../../crates/ion-storage/src/v3/hybrid/learning/account.rs) applies an explicit choice to current projects and lets new projects inherit it. Effective policy and all note ownership stay project-specific.

On first attachment of a new or legacy witness, create both tables and seed exclusions only from existing explicit Off rows in one transaction. Never reseed on later opens. Account-wide Off can pause all projects without adding exclusions. The [inventory digest](../../crates/ion-storage/src/v3/hybrid/snapshot.rs) covers both tables in key order. Empty tables preserve the previous digest. The main database still has 17 application tables.

Arm enabled accounts and projects before use. An interrupted session stays paused until the user chooses a mode. Clean shutdown clears only guards owned by the session with no unresolved policy failure. Changing the verified destination requires explicit confirmation. Measure the cost of hashing all four memory inventories and the account tables before rollout.

The [local actions](../../crates/ion-storage/src/v3/hybrid/learning/actions.rs) bind a reviewed note to its session, project, policy, content revision and entry revision. The writer checks those values again before commit. Manual changes and [Undo](../../crates/ion-storage/src/v3/hybrid/learning/undo.rs) each advance the project content revision once. The inverse stays in memory. Forget inserts the scoped digest and removes the entry and source links in one witnessed transaction.

### Version transition

See [005.sql](../../crates/ion-storage/migrations/005.sql), the [migration writer](../../crates/ion-storage/src/v3/hybrid/mod.rs) and [offline checks](../desktop-development.md#check-the-offline-v5-migration).

The Rust entry point is `ion_storage::v3::hybrid::upgrade(&mut profile, true)`. Only use a disposable profile. The flag authorizes the format change alone. A direct v3 conversion creates no settings rows. On v4, prior file learning survives only for Automatic projects. Unsupported automatic facts abort conversion. Manual overrides retain their original keys.

The writer reserves the database, checks space for three database copies plus 1 MiB, and verifies a closed copy in `memory-v5/before.sqlite3` beside the active database. The private directory also holds a pending receipt with the source identity, revisions, backup digest and converted inventory digest. SQLite commits the schema and revision together with the existing imported-profile witness. A verified reopen discards uncommitted staging on v3 or v4, or publishes the matching receipt as `committed.json` on v5. Missing or inconsistent evidence blocks a v5 open. Only a verified learning session can start a writer. The v5 debug Lab opens one explicitly. Standard chat refuses v5.

The restore test compares a separate snapshot copy against the original v4 inventory. Phase 2 provides no in-place restore, downgrade or permission to replace a newer generation. The recovery conditions below are required before any future restore tool can ship.

```mermaid
---
config:
  flowchart:
    rankSpacing: 28
    nodeSpacing: 20
    padding: 8
---
flowchart TD
    V2[Standard v2] -->|Existing separate rehearsal| V3[Lab v3]
    V3 -->|Existing opt-in| V4[Lab v4]
    V3 --> Agree{Explicit upgrade?}
    V4 --> Agree
    Agree -->|No| Stay[Original format and controls]
    Agree -->|Yes| Pre[Verify source and closed backup]
    Pre --> Tx[One migration transaction]
    Tx --> OK{Counts, keys and consent valid?}
    OK -->|No| Abort[Rollback and retain previous authority]
    OK -->|Yes| V5[Lab v5 with verified witness]
```

1. **Preflight.** Verify authority, original version, expected schema, profile identity, witness, integrity, foreign keys, space, backup readability and idle writer. Refuse an unknown version, active work or inconsistent source. Opening Settings, choosing Off or declining the upgrade never initiates migration.
2. **Consent.** Separate the database-wide format upgrade from account opt-in and project exclusions. Show rollback limits first. A fresh v3 upgrade creates four empty memory tables and grants no account consent. No intermediate v4 commit. The standard desktop and other profiles stay untouched.
3. **Copy v4.** Keep all 13 base tables and their identities. Preserve modes and account fingerprints. Initialize the policy and entry revisions to the new profile revision. Initialize content revision to 0 and use_open to 0. Set project sharing and feedback to 0 for existing rows. Enable file learning only for prior Automatic. Copy every note into its original department with its ID, key, content, timestamps and pin. Prior manual notes stay manual. Assign them category convention and authority default, preserve their keys and derive their missing value digests. Map known automatic root markers to file facts with default authority. Reconstruct each automatic source through its actual job, turn and task. Retain the v4 update timestamp for display. Pin changes could update it without confirming evidence. For migrated file facts use the earlier of the recorded successful job end and the v4 update time as the evidence time. If the end is unknown, withhold until revalidated. Never reset a 30-day clock on migration. Keep expired rows in the conversion inventory and exclude them at recall. Retain all forgotten digests. Never infer consent from existing notes or manufacture a source.
4. **Validate and commit.** Compare per-project and per-department counts, keys, content digests, source chains, modes, pins and suppression. Fail on invalid ownership, unsupported origin or collision. Build indexes, check foreign keys and integrity, then commit the profile revision and user version 5 atomically. Complete the existing witness protocol. No writes by a second version.
5. **Reopen.** Before commit, an interruption leaves the original database authoritative. After commit, recognize the verified v5 generation and finish witness reconciliation without reimporting. Ambiguous authority blocks writes and provider access. Older readers must refuse v5 before changing it. The v3 rollback and reverse-export tools remain incompatible.
6. **Recovery.** Verify the closed pre-upgrade snapshot separately. Bind the closed backup digest, profile and generation IDs, pre-upgrade revision R and post-commit revision R+1 to the migration witness. Immediate restore requires the original snapshot at R, the active profile still at R+1, an unchanged deletion record and no subsequent writes. Restore with memory paused. After new writes, preserve the current generation and require a verified lossless path or explicit informed data-loss recovery. Never silently resurrect deleted notes, undo revocation or fall back to another profile. No v5 downgrade is promised.

See [implementation phases](hybrid-memory.md#7-implementation-phases) for ownership and the [qualification matrix](testing.md#proposed-hybrid-memory-gates) for release evidence.
