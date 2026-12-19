# Departments and Ions

[Refactoring index](index.md) · [Orchestration](orchestration.md) · [Testing](testing.md)

A **turn** covers one user request, including follow-up assignments and reviews. Chief coordinates the turn and owns the final answer.

## Build a project team

In **Team**, create a department with a name and purpose, then select existing Ions. Each permanent Ion has a project identity, a role describing its capabilities and at most one department. Selecting a member of another department moves that Ion. Removing a department leaves its members on the roster. Keep references keyed by ID so renaming a member preserves ownership.

Chief first looks for a matching role on the roster. A missing skill can justify a temporary Ion even when the roster is empty. A temporary department requires at least two new specialists for a shared gap in the same dispatch. Existing members keep their memberships. Temporary Ions follow the same access rules as permanent ones.

```mermaid
flowchart TD
  A[Capability needed] -->|Roster match| B[Assign permanent Ion]
  A -->|Missing skill| C[Create temporary Ion]
  C -->|Two or more new specialists share a gap| D[Optional temporary department]
  C --> E[Turn ends]
  D --> E
  E -->|No save| F[Keep reports in history]
  E -->|Save to team or Save department| G[New permanent IDs and Auto settings]
```

A temporary Ion can resume its work within the turn. Afterward, **Save to team** opens an editable draft with the name, avatar and role. **Save department** creates a group and one member per distinct temporary Ion in its recorded assignments. Repeated jobs do not create duplicate members. The server rejects a second promotion of the same group from the same turn. Neither path transfers a thread, routing override or reviewer appointment. Historical assignments retain their original identities.


## Resolve a request

> @Mira and @Docs, check whether the README setup instructions match the package scripts. Ask @Platform to check the Linux prerequisites. Report gaps without editing.

Suppose Mira belongs to Docs and Lin belongs to Platform. The minimum is **two distinct Ions**. Mira covers both her own mention and Docs. Lin can cover Platform. A one-member limit blocks submission before a turn starts. A concurrency limit of one allows both to run sequentially.

The picker preserves a selected ID through renames and blocks a draft if its recipient was removed. Put literal examples such as `@Docs` inside backticks in the prompt to prevent addressing the group. Each named Ion must succeed. Each named department needs at least one successful member. An unrelated success cannot cover a failed mention. For edits, include requested participants before allowing writes. A qualified independent reviewer can represent a department. Recovery cannot silently substitute another Ion for a named owner.


## Resolve model and reasoning effort

Run this lookup separately for model and effort. Auto leaves that field available for inheritance. Chief uses the composer settings separately.

```mermaid
flowchart LR
  A{Ion pins field?} -->|Yes| B[Use Ion value]
  A -->|No| C{Department pins field?}
  C -->|Yes| D[Use department value]
  C -->|No| E[Chief selects from catalog]
  B --> F{Compatible pair?}
  D --> F
  E --> F
  F -->|Yes| G[Record choice and reasons]
  F -->|No| H[Check saved pins and catalog]
```

For example, Docs pins model A and high effort. Mira leaves her model on Auto and selects low effort. She runs model A at low effort if A supports it. If the saved combination is unavailable, stop and identify the settings to update. When a proposed Auto choice conflicts with a valid pin, resolve against the compatible catalog entries while preserving the pin.

On a new chat with an unpinned reasoning model, supply `model`, `effort`, `modelReason` and `effortReason` for the assignment. Select actual catalog values and give short public explanations. The same rule applies to independent review. Omit effort for a model without adjustable reasoning.

Permanent changes apply to queued and future assignments. Temporary member and department overrides apply only to remaining assignments this turn. Active calls retain their settings.

## Budget and coordinate work

Project limits take effect on the next request. Keep three counts separate.

| Count | Rule |
| --- | --- |
| Distinct Ions | Up to 12, including temporary Ions and reviewers. Chief is separate. Reusing an Ion consumes no new seat. |
| Concurrent work | Up to six within the team limit. Auto defaults to three within the configured limits. Peer answers need free capacity. |
| Turn work | At most six dispatch calls and 12 jobs total. Repeat assignments, peer answers, repairs and independent reviews consume jobs. Reserve room for required review. |

In the example, Lin can ask Mira about an earlier setup finding after Mira finishes. If capacity permits, the answer brings the total to three jobs and two distinct Ions. It cannot certify the README independently.

| Need | Mechanism and boundary |
| --- | --- |
| Give another assignment context | Later department members receive up to three recent successful reports from other members, capped at 1,500 characters each. Use `dependsOn` for required evidence, including across departments. A failed prerequisite skips dependent work. |
| Share evidence across teams | `ion_share_finding` accepts up to two sourced findings per assignment. Later assignments receive up to eight recent findings from successful jobs this turn. Treat them as claims to check. |
| Clarify a completed report | `ion_ask_peer` opens a fresh read-only, tool-free consultation using the role, question and up to 4,000 characters of the report. Allow one question per assignment and three consultations per turn. Serial execution prevents overlap. |
| Obtain missing expertise | Use `ion_request_help` once and report the gap. After the batch, Chief dispatches help with `helpFor` set to the requesting job ID or uses `ion_resolve_help` with evidence. An unanswered request leaves the result incomplete. |

Test department handoffs, help limits and capacity. Assert the participating IDs, launch counts, recorded choices and final status even when report wording changes.
