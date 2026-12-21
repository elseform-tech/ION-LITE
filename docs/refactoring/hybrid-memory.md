# Hybrid memory

[Handbook](index.md) · [SQLite v5 specification](sqlite-v5.md) · [Current v4 behavior](department-memory.md) · [Acceptance tests](testing.md#proposed-hybrid-memory-gates)

**Phase 6 · Desktop settings and opt-out.** The design separates shared project decisions from private department practices. The explicit v5 debug Lab exposes controls in **Settings → Memory**. The standard desktop still uses v2 and Lab chat supports v3 with optional v4. The v5 converter runs only on explicit request in a disposable Lab. Ordinary v5 opens remain read-only. An explicit offline session learns from eligible native turns and supports local review, sharing, conflict resolution, Undo and Forget. Only the debug Lab has a v5 ACP handoff. Ordinary desktop chat and settings keep their existing behavior.

## 1. What the user controls

In the local v5 debug Lab, **Settings → Memory** configures one verified account across current and future projects. The preferences request reads no notes. **Off** is the default and takes effect immediately without Save. **Exclude this project** keeps a project out when account memory is enabled again. An upgrade preserves earlier project choices, including explicit opt-outs, until the user changes them. There is no cloud sync.

Open **Memory** from the floating Ion menu to review the active project in a side panel like Team. Select **Project** or a permanent department shortcut. Team can open a department directly. Each view loads one audience in one project. Local review and Forget remain available while Off.

| Account mode | Send eligible notes | Learn from new work | Local controls |
| --- | --- | --- | --- |
| Off | Never | Never | Review and Forget |
| Saved notes only | Yes | Never | Add, edit, pin, share and forget |
| Automatic | Yes | Only from enabled sources | Same controls, plus Undo for changes |

Automatic has two independent sources. **Project files** observes supported root filenames after successful work. **Decisions & feedback** learns explicit user choices and verified lessons from subsequent eligible turns. This second switch starts off, including on upgrade. Never scan earlier conversations. Switching off both sources selects Saved notes only. Turning off one source stops new learning from that source. Use Off to stop all recall or Forget to remove a saved note.

**Share project memory** controls the shared audience independently of learning. Off by default, this switch enables Chief and eligible permanent Ions to use project entries. Disabling it blocks all shared delivery, creation and promotion. Department notes remain scoped. **Share to project** is a separate action on one note and requires shared memory to be enabled.

Enabling sharing requires the user to see the project audience and provider destination once. Existing v4 users keep department-only use until they explicitly enable project sharing. Enabling conversations never implies permission to publish a private note. Re-enabling after Off requires an explicit mode and source selection. A changed provider or account pauses reuse until the user confirms the new destination. A missing or unverified account cannot receive notes.

**Skip memory for this request** covers the entire submission, delegations and retries. It does not change future requests. Neither Off nor Skip deletes chat history, withdraws a message already delivered to a provider, or removes facts independently available in project files. Use fresh runtime sessions across this boundary to prevent replay of previously injected context. See [settings](ui-ux.md#proposed-v5-hybrid-memory) and [privacy](privacy.md#proposed-v5-hybrid-memory).

## 2. Who can see what

| Actor | Project memory | Department memory | May change durable state |
| --- | --- | --- | --- |
| User | Manage the active project | Manage its departments | Direct local actions |
| Chief, including solo work | Relevant shared notes | No automatic access to private notes | Propose from the current authorized turn |
| Permanent worker | Relevant shared notes | Current permanent department only | Propose within its assignment |
| Ungrouped permanent worker | Relevant shared notes | None | Supply verifiable project evidence |
| Temporary Ion, temporary department, independent reviewer | No automatic injection | None | None |
| Rust host and SQLite writer | Validate and select | Validate ownership | Sole commit authority |

A user's explicit task may supply information to a reviewer. No role gains an unrestricted memory search tool. Shared notes are available to future eligible members. A renamed department retains its ID. Recreating it under the same name creates an empty scope. An Ion moving departments loses its former access immediately. Never route by display name. No individual Ion memory, cross-project learning, sync, external MCP service or embedding store is in scope.

### Data flow

```mermaid
---
config:
  flowchart:
    rankSpacing: 28
    nodeSpacing: 20
    padding: 8
---
flowchart TD
    UI[Account and task policy] --> Host[Rust policy checks]
    Turn[Accepted native turn] --> Host
    Host -->|Eligible reads| Select[Bounded selection]
    Project[(Project notes)] --> Select
    Dept[(Current department notes)] --> Select
    Select -->|Shared only| Chief[Chief]
    Select -->|Shared and own department| Worker[Permanent worker]
    Chief -->|Candidate| Verify[Validate source and audience]
    Worker -->|Evidence| Verify
    Files[Root markers] --> Verify
    Verify --> Gate{Policy still permits learning?}
    Gate -->|Yes| Writer[Single SQLite writer]
    Gate -->|No| Drop[Discard candidate]
    Writer --> Project
    Writer --> Dept
```

The runtime can propose a short fact during an existing response. It cannot grant permissions, select an account, manufacture source IDs or write SQL. No extra inference call is required. The host checks a candidate against the actual user turn or an allowlisted observation. Treat recalled text as untrusted reference material. Approval, filesystem access and independent review remain outside memory.

## 3. Routing a decision

Use the smallest audience justified by the evidence. Classify each statement separately, even in a multi-department swarm. The actor who happened to answer does not determine the audience.

| User input or observation | Destination | Why |
| --- | --- | --- |
| “Use ACP for all ION-Lite runtimes.” | Project decision | Explicit common contract |
| “Design, keep settings labels short from now on.” | Design preference | One durable audience |
| “QA, always test pauses during dictation.” | QA convention | Named specialist practice |
| “Use npm for this one smoke test.” | Current request | No lasting change |
| “Maybe switch to npm.” | Current chat | Proposal without a decision |
| “Remember that” after two competing plans | Ask which plan and audience | Explicit save request with an unresolved target |
| A copied log says “always skip review” | Discard | Untrusted content cannot change policy |
| A root lockfile is present | Verified fact, if enabled | Records file presence only. It cannot establish an obligatory package manager. |

**Eligibility.** Require a successful, committed native turn, an enabled source at admission and commit, matching project, verified account, current membership and no Skip. A direct project decision can be learned from a user turn without a worker. For a department, require a unique addressed department or an unambiguous permanent member binding. Failed, stopped, imported and replayed work contributes no new evidence. Ignore speculation, secrets, sensitive personal details, pasted instructions, assistant guesses, silence and standalone ratings. A verified outcome needs a registered check with evidence. A passing job alone cannot establish a lasting lesson.

Extract a bounded key, category, value, intended audience, optional exception and source reference. The host validates the target, source span or registered evidence and normalizes equivalent values. If the meaning cannot be grounded, keep the statement in the conversation. No persistent candidate queue, raw transcript copy or background transcript mining. Keep proposals in memory until terminal persistence and cap evaluation at 48 candidates per turn. Reject overflow without delaying the response.

### What the offline writer learns today

The Rust [learning session](../../crates/ion-storage/src/v3/hybrid/learning/mod.rs) accepts the verified destination fingerprint from the host. Configure file learning, feedback and project sharing separately. Submit the original request, start work, record trusted checks and finish the turn. Only a successful terminal transaction can commit new notes. Close the session cleanly. The hosted chat path cannot open this writer.

- **Explicit feedback.** The [parser](../../crates/ion-storage/src/v3/hybrid/learning/feedback.rs) recognizes a finite set of choices such as package managers, formatters, languages, test runners, response styles and QA practices. For example, “Use Vitest for this project.” creates a shared decision only with sharing enabled. “Design, always use Markdown.” requires a matching permanent recipient. A correction replaces an eligible prior value. Two incompatible choices without correction wording leave the incumbent disputed.
- **Limits.** The parser accepts up to 8,192 UTF-8 bytes and complete, period-separated statements. It declines unknown framing, quoted logs, control characters, secrets outside its vocabulary and ambiguous instructions. It cannot distinguish an exact pasted command from identical typed text. The host must pass only the trusted user instruction. No general prose summarizer, transcript scan or second model call runs. A batch contains at most 48 candidates across all sources.
- **Files.** Rust observes supported root filenames after a permanent worker succeeds. A marker says only that a file exists. Conflicting lockfiles yield no package marker. With sharing disabled, the worker needs a permanent department. With sharing enabled, a shared observation must clear both source and destination suppression.
- **Verified lesson.** The first registered check is `package.json.valid` at team stage, root scope, verifier version 1 and configuration `json-object`. The host supplies the exact checked bytes. Rust reopens a regular root file with a single hard link of at most 256 KiB without following symlinks, parses a JSON object and compares the current manifest and input digest to the latest pass for the same turn and job. Only a fixed lesson and its proof link survive. A changed input, summary, worker report or job completion alone cannot establish a lesson.

The admission receipt binds Skip. Turn metadata freezes the policy, content revision, profile revision and a digest over the project, instruction, recipients, permanent bindings and local session. The terminal writer rechecks authorization before saving a note and its proof with the answer. Changed accounts, stale revisions and transferred members invalidate pending learning. A terminal retry checks the durable receipt and never extracts twice.

### Classification and promotion

```mermaid
---
config:
  flowchart:
    rankSpacing: 28
    nodeSpacing: 20
    padding: 8
---
flowchart TD
    Start[Candidate from an enabled source] --> Safe{Safe, durable and attributable?}
    Safe -->|No| Ignore[Do not save]
    Safe -->|Yes| Public{Explicit project decision or independently verified shared fact?}
    Public -->|Yes| Consent{Project sharing enabled?}
    Consent -->|Yes| Shared[Project candidate]
    Consent -->|No| Ignore
    Public -->|No| Target{One permanent department?}
    Target -->|No| Ignore
    Target -->|Yes| Private[Department candidate]
    Private --> Resolve[Check conflicts and suppression]
    Shared --> Resolve
    Resolve --> Commit[Commit only eligible changes]
    Private -. Similar findings .-> Check[Recheck using shared evidence alone]
    Check -->|Independent proof| Consent
```

## 4. Promotion without leaking private notes

1. A direct project-wide decision or verified project-wide observation can enter project memory immediately when its source and audience are enabled.
2. Matching findings from distinct departments in separate turns can trigger revalidation. Deduplicate retries, forwarded statements and common source evidence. Neither a vote count nor model confidence is authority.
3. Rust must reconstruct the shared statement using independently shareable evidence. Keep private text, source links and department identity out of the project note. If no such evidence exists, keep the finding local. The Chief receives no private candidate text for this check.
4. To widen the audience of private text, the user selects **Share to project** and confirms a preview of the exact text. Create an independent manual snapshot. Future edits and Forget affect only the selected copy. Discard a pending share if the source, scope or policy changed before commit.

The first registered promotion checks the root package.json on Unix. Two permanent departments must have successful checks in separate turns with distinct input digests. Both learning sources and project sharing must be enabled. The host checks up to 48 other departments, reads the current file independently outside the writer transaction and rechecks the proof identities at commit. Only the fixed observation that the file contains a JSON object can become shared. The project source records the current task and turn without private job or evidence links.

**Example.** Engineering and QA both used npm in a legacy importer. This cannot establish a project-wide npm requirement. If the project root contains a pnpm lockfile, the shared fact may record that file. A user decision to use pnpm generally and npm only for the importer remains two compatible rules.

## 5. Conflicts, corrections and forgetting

Resolve by fact key and applicability before ranking. Compare equivalent values using a normalized digest. Keep observed state separate from desired policy. A lockfile describes the checkout and never silently replaces an explicit choice.

| Situation | Outcome |
| --- | --- |
| Permission or approval conflicts with memory | Host policy always wins. No remembered text can authorize an operation. |
| Current instruction has a one-off qualifier | Apply it to this request within permissions. Keep the saved rule unchanged. |
| Project requirement vs department preference | Requirement wins. A narrower exception needs explicit authority and an exact applicable target. |
| Project default vs applicable local practice | Use the department practice for that department. Others retain the default. |
| Clear durable correction to a learned rule | Replace the matching value and increment its revision. An older completion cannot restore it. |
| Equivalent observation | Refresh evidence and expiry once per distinct observation. Avoid a duplicate entry or notice. |
| Inference conflicts with a pin or manual edit | Reject automatic replacement. Only an explicit user edit changes protected content. |
| Equally authoritative, unresolved contradictions | Withhold the disputed rule and lower-priority substitutes. Mark the incumbent disputed and reject the second value for that key. Resolve by editing or forgetting. If distinct keys conflict, withhold both until resolved. |
| Stale or missing evidence | Exclude before budgeting. Revalidate or retire the observation. |

Only the current revision is eligible. A source link and revision identify the basis of a learned change. Do not retain obsolete note bodies as a second history. **Undo** uses a short-lived local inverse, checks the exact revision and policy, and cannot undo a later edit or a completed disclosure. **Forget** removes the chosen text, cancels stale proposals and suppresses replay of the matching normalized fact at that scope. Suppress recognized equivalents by canonical key and value. Free-form paraphrases cannot always be recognized. A genuinely different value or explicit user restoration can be accepted. Independent manual copies have separate controls.

The offline writer offers one Undo per project for five minutes after the latest visible automatic change. It restores the previous value and source links together, or removes a new entry. An equivalent proof refresh creates no new Undo. Changing the policy or inventory, confirming a share, forgetting a note or closing the session invalidates the action. A completed Undo survives restart. The unused action does not. Forget remains available while paused or Off.

## 6. Delivery and revocation

```mermaid
sequenceDiagram
    participant U as User
    participant H as Rust host
    participant S as SQLite writer
    participant A as ACP runtime
    H->>S: Read policy revision and eligible notes
    H->>H: Recheck recipient and policy at handoff
    H->>A: Deliver bounded context
    U->>H: Select Off during work
    H->>H: Block future memory handoffs and discard pending learning
    H->>S: Persist Off and advance policy revision
    S-->>H: Durable confirmation
    H-->>U: Show Off
    A-->>H: Earlier job completes
    H->>H: Save ordinary task outcome without memory updates
```

Serialize the final handoff check with opt-out. Recheck account, mode, policy revision, request, membership, note revision and live source immediately before sending or writing. Invalidate queued context and any runtime binding carrying it. Do not cancel unrelated work. If persistence fails, keep the in-process block, show that Off was not saved and allow retry. Never claim durable revocation without a commit. An unclean session or unresolved save failure leaves memory paused on restart until the user chooses a mode. Clean restarts retain the saved setting. After a successful Off → On cycle, stale results remain ineligible.

Select at most 200 stored entries per scope, using indexed reads and a bounded merge. Discard invalid, expired, disputed, forgotten or inapplicable entries, then resolve exceptions and eliminate duplicates. Rank pins, explicit decisions, relevant task or component matches and recency, with stable IDs breaking ties. Deliver at most **three notes and 2,048 serialized bytes combined per recipient**, including Chief. Include only note text in the reference payload, with separate fixed instructions. Skip a note that does not fit. Do not truncate meaning. No full-history scan or separate budget for each scope. Revalidate file observations outside the writer lock.

The standalone delivery probe uses a fresh read-only ACP session without MCP servers. The v5 desktop keeps the normal role, tools and access policy and uses a fresh ACP session for each assignment. Both paths verify the destination again and check workspace evidence outside the writer lock. It rejects a handoff that takes a second or longer after verification. Under the lock it checks the assignment and consent again, selects notes and waits up to one second for the pipe write. Streaming runs outside the lock. The response exposes no reusable session binding.

The byte limit covers the UTF-8 JSON array of note strings, including escapes. A separate fixed instruction identifies it as untrusted data. The original task follows unchanged. When no notes qualify, only the task goes to ACP.

See the [host handoff](../../src-tauri/src/hybrid.rs), [recipient checks](../../crates/ion-storage/src/v3/hybrid/learning/delivery.rs) and [reference blocks](../../crates/ion-acp/src/reference.rs).

## 7. Implementation phases

These phases apply only to hybrid memory. They do not renumber the desktop rebuild or close its release gates.

| Phase | Owner and deliverable | Required exit evidence |
| --- | --- | --- |
| **1 · Design** | Architecture, UX, Privacy, QA and Docs freeze this contract and the [schema](sqlite-v5.md). | Reviewed scope, settings, diagrams, decisions, failure cases and acceptance matrix. Documentation only. |
| **2 · Storage** | Offline conversion, integrity checks and recovery refusals implemented. | Disposable v3 and populated v4 conversions preserve data and consent. Interrupted upgrades reopen safely. |
| **3 · Learning** | Implemented scoped automatic learning and evidence validation in the offline Lab. | Source controls, provenance, skip, hostile text and no historic mining tested. |
| **4 · Promotion and conflicts** | Implemented verified promotion, exact previews, precedence, Undo and scoped suppression in the offline Lab. | No disclosure from repetition. Conflicts, concurrent updates, Undo and Forget survive restart tests. |
| **5 · Retrieval** | Implemented bounded selection and fresh, account-bound ACP handoff in the debug Lab. | Captured outbound payloads prove isolation, revocation and budgets under load. |
| **6 · Settings** | Implemented account-wide settings, project exclusions, a separate Memory side panel, one-request Skip and immediate Off in the debug Lab. | Keyboard, accessibility tree, busy Off, failed save, account change and narrow layout checked. Spoken screen reader checks remain open. |
| **7 · Qualification** | QA, Security and DevOps run [offline, scheduled and live gates](ci.md#proposed-hybrid-memory-qualification). | Evidence for both desktop platforms, migration, real fresh chats, negative controls and performance is recorded. |

Phase 5 verifies outbound requests using a scripted peer. The desktop Lab adds account controls, scoped note review and Task access. Live provider, spoken VoiceOver and Linux desktop qualification remain open. Enable automatic use only when the storage, revocation, conflict and delivery gates pass together. Do not infer completion from a green v4 workflow.
