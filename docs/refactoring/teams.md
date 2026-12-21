# Departments and Ions

**Future v5 team context.** [Access by role](hybrid-memory.md#2-who-can-see-what) follows stable project and department IDs. Include everyone and swarm size change who works, never which private memories can be read.

[Refactoring index](index.md) · [Orchestration](orchestration.md) · [Testing](testing.md)

This chapter describes the [SQLite v3 design](data-model.md). See the [tracker](progress.md) for alpha limitations. A **turn** covers one user request, including follow-up assignments and reviews. Chief coordinates the turn and owns the final answer.

## Build a project team

In **Team**, create a department with a name and purpose, then select existing Ions. Each permanent Ion has a project identity, a role describing its capabilities and at most one department. Selecting a member of another department moves that Ion. Removing a department leaves its members on the roster. Keep references keyed by ID so renaming a member preserves ownership.

The writer checks normalized names and IDs across `members` and `departments` within each project. Different projects can reuse default member IDs. A project may designate one permanent independent reviewer. Revoke affected session bindings on department removal. Drain active work and remove session references before deleting a member. Retained jobs keep their launch-time `actor_snapshot` without a live roster reference.

See [calling an Ion or a department](ui-ux.md#calling-an-ion-or-a-department) for the sidebar, picker and editor behavior. The department pencil is available even when collapsed. Membership changes remain disabled while the project has active work.

Chief first looks for a matching role on the roster. A missing skill can justify a temporary Ion even when the roster is empty. A temporary department requires at least two new specialists for a shared gap in the same dispatch. Existing members keep their memberships. Temporary Ions follow the same access rules as permanent ones.

```mermaid
flowchart TD
  A[Capability needed] -->|Roster match| B[Assign permanent Ion]
  A -->|Missing skill| C[Create temporary Ion]
  C -->|Two or more new specialists share a gap| D[Optional temporary department]
  C --> E[Turn ends]
  D --> E
  E -->|No save| F[Keep reports in history]
  E -->|Save to team or Save department| G{Known promotion origin?}
  G -->|No| H[Commit fresh roster IDs and promotion event together]
  G -->|Yes| I[Return saved IDs or disclose removal]
```

Temporary identities live in job snapshots. Use distinct `temp:slug` IDs for the group and each specialist. Reuse an authorized temporary session only in memory during that turn. **Save to team** opens an editable draft with the name, avatar and role. **Save department** commits the group and one member per distinct specialist together. Both actions create fresh IDs with Auto settings, no reviewer appointment, session or grants.

Validate the source project and turn. Derive each `promotion_key` from project, source turn, entity kind and temporary ID. Record the ID mapping in a promotion event in `turn_events`. A retry returns the surviving result. A removed result requires explicit new creation. Deleting the source chat removes the event and clears surviving origin keys while preserving the roster.

## Resolve a request

> @Mira and @Docs, check whether the README setup instructions match the package scripts. Ask @Platform to check the Linux prerequisites. Report gaps without editing.

Suppose Mira belongs to Docs and Lin belongs to Platform. The minimum is **two distinct Ions**. Mira covers both her own mention and Docs. Lin can cover Platform. A one-member limit blocks submission before a turn starts. A concurrency limit of one allows both to run sequentially.

If Docs also includes Sam, choose **Include everyone** beside the Docs chip to require Mira and Sam. Mira still counts once. With Lin the minimum becomes three. The option starts off for each department. A typed `@Docs` alone still calls for one representative. See [department monitoring](ui-ux.md#calling-an-ion-or-a-department).

Validate each picker ID and name before admission. Ask for reselection after a rename or removal. Snapshot accepted recipients and limits in `turns`. Put literal examples such as `@Docs` inside backticks in the prompt to prevent addressing the group. Each named Ion must succeed. Each named department needs at least one successful member. An unrelated success cannot cover a failed mention. For edits, include requested participants before allowing writes. A qualified independent reviewer can represent a department. Recovery cannot silently substitute another Ion for a named owner.


## Resolve model and reasoning effort

Run this lookup separately for model and effort. Auto leaves that field available for inheritance. Chief uses the composer settings separately.

```mermaid
flowchart LR
  A{Ion pins field?} -->|Yes| B[Use Ion value]
  A -->|No| C{Department pins field?}
  C -->|Yes| D[Use department value]
  C -->|No| E[Compatible Chief choice or catalog default]
  B --> F{Compatible pair?}
  D --> F
  E --> F
  F -->|Yes| G[Record choice and reasons]
  F -->|No| H[Check saved pins and catalog]
```

For example, Docs pins model A and high effort. Mira leaves her model on Auto and selects low effort. She runs model A at low effort if A supports it. If the saved combination is unavailable, stop and identify the settings to update. When a proposed Auto choice conflicts with a valid pin, resolve against the compatible catalog entries while preserving the pin.

Chief can propose `model` and `effort`. The scheduler records each effective choice, pin source and reason with the catalog revision in `jobs.routing`. Omit effort for a model without adjustable reasoning. Recompute queued jobs after eligible changes and freeze routing at launch.

Permanent changes apply to queued and future assignments. Temporary member and department overrides apply only to remaining assignments this turn. Active calls retain their settings.

## Budget and coordinate work

Project limits take effect on the next request. Keep three counts separate.

| Count | Rule |
| --- | --- |
| Distinct Ions | Up to 12, including temporary Ions and reviewers. Chief is separate. Reusing an Ion consumes no new seat. |
| Concurrent work | Up to six within the team limit. Auto caps concurrency at three within the configured limits. Peer answers need free capacity. |
| Turn work | At most six dispatch calls and 12 jobs total. Repeat assignments, peer answers, repairs and independent reviews consume jobs. Reserve room for required review. |

In the example, Lin can ask Mira about an earlier setup finding after Mira finishes. If capacity permits, the answer brings the total to three jobs and two distinct Ions. It cannot certify the README independently.

| Need | Mechanism and boundary |
| --- | --- |
| Give another assignment context | The earlier design for automatically forwarding three recent department reports is inactive. See [v4 department memory](department-memory.md) for cross-chat context. Use `dependsOn` for required evidence, including across departments. A failed prerequisite skips dependent work. |
| Share evidence across teams | `ion_share_finding` accepts up to two sourced findings per assignment. Later assignments receive up to eight recent findings from successful jobs this turn. Treat them as claims to check. |
| Clarify a completed report | `ion_ask_peer` opens a fresh read-only, tool-free consultation using the role, question and up to 4,000 characters of the report. Allow one question per assignment and three consultations per turn. Serial execution prevents overlap. |
| Obtain missing expertise | Use `ion_request_help` once and report the gap. Chief can assign help or resolve it with evidence. Link the resolution event to the earlier help event via `relates_to_id`. An unanswered request leaves the result incomplete. |

Test department handoffs, help limits and capacity. Assert the participating IDs, launch counts, recorded choices and final status even when report wording changes.
