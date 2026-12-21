# Tauri desktop design system and UX acceptance

[Plan](index.md) · [Architecture](architecture.md) · [Desktop tests](testing.md#packaged-desktop-journey)

This guide targets the approved [13-table SQLite v3 model](data-model.md). The debug [v3 sandbox](../desktop-development.md#run-a-fresh-v3-desktop) shares the default v2 renderer. Only sandbox snapshots supply an admission epoch, so retries can reuse the same submission ID while the draft is unchanged.

## Workspace layout

The Tauri main webview keeps navigation separate from the active conversation. The thread scrolls independently so the header and bottom controls remain reachable. In a narrow window, opening the drawer moves focus inside it. Escape closes it and returns focus to the menu button.

```mermaid
flowchart LR
    W[Tauri window] --> N[Sidebar or drawer]
    N --> P[Chats and Team]
    P --> L[Active or archived chat summaries by page]
    N --> S[Settings and connections]
    W --> M[Chat workspace]
    M --> H[Header with project switcher and status]
    M --> T[Thread with activity, evidence and answers]
    T --> V[Latest ten turns or an older page]
    V --> A[Activity pages and expandable evidence]
    M --> D[Bottom controls]
    D --> C[Composer when ready]
    D --> Q[Question or permission request when waiting]
    D --> R[Restore action when archived]
```

## Reference values

Use shared color roles across the composer, settings, approvals and previews.

| Role | Light | Dark | Meaning |
| --- | --- | --- | --- |
| Background | `#fdfdfc` | `#191a1e` | Chat canvas |
| Sidebar | `#f4f4f3` | `#141519` | Workspace navigation |
| Surface | `#ffffff` | `#23252b` | Composer, dialogs and requests |
| Ink | `#212225` | `#eceef3` | Primary text and send control |
| Secondary | `#62656d` | `#b9bfcb` | Readable supporting text |
| Line | `#e6e6e5` | `#34363f` | Quiet dividers |
| Focus | `#416ce5` | `#93b4ff` | Keyboard outline and active indicators |
| Link | `#3159ba` | `#93b4ff` | Inspectable detail and navigation |

- **Type.** Use the system UI stack at 14 px with 1.45 line height. Keep the prompt at 16 px and 1.5, sidebar rows at 13.5 px, supporting labels at 12 px and the welcome heading at 32 px with tight tracking. Check contrast on real backgrounds, especially muted text and focus rings.
- **Notifications.** Use secondary text for chat updates, errors, review results and unavailable previews in both themes. Give composer hints and [stopped replies](v3-stopped.png) 13 px text. Announce routine hints politely. Keep save failures and approval errors visible and announced as alerts. Show a single plain-language hint when a failed command and the saved state report the same error. Omit raw database diagnostics. Keep code diffs, destructive actions and keyboard focus visually distinct. A hint never expands Activity.
- **Geometry.** Use a 244 px sidebar, 60 px header, centered 700 px conversation and composer, 24 px thread gutters, 22 px composer radius, 15 px request radius, 8 px button radius, 34 px circular send control and 2 px focus outline.
- **Small windows.** At 760 CSS px or below, change to a drawer capped at 284 px or 86% of the viewport, use 16 px thread gutters and increase ordinary control heights to 40 px. At heights up to 425 CSS px, reduce the welcome heading to 24 px and its vertical margins to 3 px. Test both sides of the breakpoint and the native 660 × 480 window at 125% zoom.
- **Identity.** Use distinct Ion silhouettes, 30 px faces and 18 px outline icons. Preserve the orbit on the empty screen. Include avatar and icon licenses in every package. User names and roles remain independent of appearance.
- **Appearance.** Apply System, Light or Dark before first paint. Follow system changes only in System mode. Retain the animation preference and honor reduced motion. Provide a visible, named status for idle, queued, working, waiting, failed and stopped. Motion and hue alone cannot convey state.

## Interaction contract

| Surface | Required behavior | Acceptance action |
| --- | --- | --- |
| Workspace | Project switcher, Chats and Team, scoped search, pin, rename, archive, restore and unread activity | Switch projects mid-turn. Return to the same draft, scroll position and expanded details. Archive stays searchable. |
| Team | Collapsible departments, ungrouped Ions, searchable role mentions and independent model and effort settings | Rename a selected member. Delete a different recipient and block their pending mention. Remove a department and keep its Ions. |
| Temporary work | Reason for selection, temporary label, activity report, Save to team and Save department | Promote once. Edit the proposed name or role. Confirm new IDs and Auto defaults. Expired contexts and grants cannot return. |
| Composer | Multiline entry, mention picker, access, model, effort, Send and Stop | Insert by Enter or Tab, dismiss the picker with Escape and preserve draft text. Stop during a queued assignment and reject late output. |
| Activity | A single Activity label and disclosure arrow. Show details only after an explicit expansion or report selection. Keep the final answer and required input outside the panel. | Check initial render, streaming, completion, chat changes and restart. Team conversations stay independently folded. Escape closes the focused area and restores focus. |
| Questions and approvals | Exact action, actor, target, reason, extra permissions and paged details | Focus Deny first. For an unclear command, inspect the exact text before Allow once appears. Changing the patch invalidates the displayed request. |
| Review | Distinct team evidence, independent verdicts, unverified checks and unresolved requirements | Show review details inside Activity. A partial turn cannot claim verification. A new edit invalidates affected evidence. Preserve the prior report after reopening. |
| Previews | Local media, code, diagrams, keyboard expansion and link safety | Open with the keyboard, pan where supported, close with Escape and restore focus. Verify partial media reads, blocked paths and external links. |

[Live v3 example with Activity collapsed](v3-activity-collapsed.png) · Two concurrent departments, one visible final answer. The versioned Electron gallery remains the historical reference.

### Calling an Ion or a department

In **Team**, a collapsed department shows up to three member avatars, a member count and an edit pencil. In the [collapsed Team sidebar](v3-team-collapsed.png), Delivery has three avatars and Performance has one. Empty departments show a folder. Select the row to replace the cluster with a chevron and list the members. Select it again to restore the cluster. The pencil opens the name, description and membership editor. Select an individual Ion to edit its role, avatar, reviewer setting or department. Choose another department to move the Ion, or choose **Ungrouped**. While a task is running, model settings stay available. **Role and department** or **Description and members** opens a read-only view of a permanent entry.

Type `@` to open the [recipient picker](v3-picker.png). A group icon and member count identify departments. An avatar and role identify individual Ions. Selecting an option inserts the original `@Name` text. The [selected recipients](v3-team.png) show their type and open the corresponding editor. Only explicit selections are tracked in the draft. Sent messages use the recipient snapshots resolved by the host. A later rename cannot change the historical recipient label.

Select **Include everyone** beside a department chip to require each current member. The count and selected IDs stay with that chat’s in-memory draft. If membership changes, Send asks you to turn the option off and back on to select the new roster. Turning it off restores the default of one representative.

**Team** shows assignment counts by state on each department for the running or latest turn. Expand the department to see tasks and dependencies. Select a task to open its report. Monitoring leaves Activity collapsed until you choose a report or expand Activity yourself. [Department memory](department-memory.md) covers the separate v4 controls.

### Proposed v5 hybrid memory

In the v5 debug Lab, **Settings → Memory** shows **All projects** and the provider destination. Configure one account-wide mode for current and future projects in this local profile. **Exclude this project** names the active project. Check its folder on hover. The preferences request loads configuration only. There are no notes or audience controls in Settings. The [v4 controls](department-memory.md#2-choosing-what-carries-over) remain separate.

Choose **Memory** in the floating Ion menu to open a dedicated side panel like Team. The panel shows the active project and visible shortcuts for **Project** and each permanent department. Temporary Ions have no shortcut. Team’s department shortcut goes directly to that department. Scroll over the clusters to see more departments while the panel stays docked. Small chevrons show which directions have more rows. With five or more departments, Search departments filters names locally. Enter selects the first match. Escape clears a typed department search before closing the panel. Note search, pinned filtering and paging apply to the selected audience only. Switching projects clears the previous view.

| Mode | Account behavior outside excluded projects |
| --- | --- |
| **Off** · default | Keep local notes available for review and Forget. Stop recall and learning immediately, even during work. |
| **Saved notes only** | Use eligible notes without collecting new ones. |
| **Automatic** | Use eligible notes and learn from enabled sources without routine approvals. |

Show **Project files** and **Decisions & feedback** as independent switches under **Learn from** in Automatic. These switches control new learning only. Saved notes only continues to use existing notes from either source. Preserve existing modes on upgrade. Existing Automatic projects start with Project files alone. Decisions & feedback always requires explicit opt-in, with no scan of past conversations. With both sources off, use Saved notes only.

**Share project memory** starts off and controls shared notes for Chief and permanent members. Turning it off leaves department-only use intact. A failed Off save shows **Memory paused · Retry**. After an interrupted session, keep memory paused until the user selects a mode.

Keep the rows compact and keyboard accessible. Show the provider destination before enabling recall, any irreversible upgrade before committing it and an account change only when it occurs. **Off** takes effect on selection without a Save step. **Task access → Skip memory for this request** excludes both recall and learning for that submission, including retries. Neither action retracts information already sent.

Label notes by audience and source. Keep private notes in their original scope. **Share to project** previews the exact text and audience before creating a separate copy. Later edits and deletions do not sync between copies. Give automatic changes a quiet **Undo** action. For conflicting pins in one scope, withhold the disputed guidance and offer **Resolve**. **Forget** names the affected scope and removes the note from future use. See [v5 privacy boundaries](privacy.md#proposed-v5-hybrid-memory).

## Connection, handoff and recovery states

| State | What the user sees | Action and result |
| --- | --- | --- |
| Recovered history · approved draft | Existing chats are read-only. **New chat** displays the exact approved prompt in a read-only composer. The status message explains the single send and reports an unavailable model connection when necessary. | Explicitly select a model and effort. Keep access on **With approval** and disable mentions. Enable Send only for the unchanged prompt in a fresh chat. Admission consumes the approval. |
| Recovered history · renewed approval | Only an explicit debug relaunch after a successful send can offer a second approved draft. Both older chats remain read-only. | Require the current completed epoch and fresh model and effort selections. Reject stale or consumed approvals. Stopped, failed, interrupted or unused approvals cannot renew. |
| Recovered history · read-only | The [native status](v3-recovered-offline.png) says sending and editing are disabled. The [original chat](v3-recovered-original.png) keeps its prompt, answer and collapsed Activity. The composer is empty. | On cold reopen, browse history offline. Disable New chat, Send, setup, roster and chat edits. Enter cannot submit. Skip provider status checks, sign-in and tool loading. |
| Connection unavailable | Settings → Connections shows Codex setup, sign-in state and the reason Send is unavailable. | Offer the relevant setup or reconnect action. Keep the draft editable and history readable. |
| Provider selection | Show the active connection beside the model. Offer a selector once a second connection is usable. Show the account, supported modes and affected team overrides before switching. | Keep model and effort choices scoped to the connection. Flag unavailable pins and let the user choose a replacement or Auto. Running assignments keep their connection. |
| Session cannot resume | Identify the original and proposed provider and account. Explain why a new session is needed. | **Cancel** keeps the original chat. **Start empty** sends no prior context. **Review handoff** opens an editable preview without transmitting it. |
| Handoff review | Name the destination and show exactly which text and files would be shared. | Let the user remove items before **Send handoff**. A destination change requires fresh confirmation. Mark the new session boundary in history and request fresh permissions. |
| Recovered history · save unconfirmed | Before launch, the alert says no request was sent. If the final save fails, the host marks the visible turn stopped and keeps any partial reply. | Reviewed recovery stays read-only after failure. Keep the copy for review and avoid resending when work may already have run. |
| Send could not be saved | Keep the draft editable and show one save alert. | Retry unchanged with the same operation ID. For a lost Send reply, check the submission receipt first. |
| Ordinary v3 reply could not be saved | Show [**Unsaved reply**](v3-retry-save.png) with the affected chat. Previously streamed text may remain visible. The host holds the final result in memory only and warns before closing. | Pause new sends and edits to stored data. **Retry save** persists the original result without repeating work. An unsent follow-up survives retry but disappears on restart. |
| Profile unavailable | Show a read-only inventory for conflicting sources, damage or an unsupported version. Identify any missing history interval. | Offer source selection or verified recovery where available. Keep writes disabled until activation and recovery checks pass. Never silently create an empty profile. |
| Lost dispatch reply after commit | Keep Activity collapsed on reopen. A stopped Chief can have [two completed reports](v3-reply-recovered.png). | Show the saved results when expanded. Omit the inspection action when the dispatch outcome is known. |
| Edit outcome uncertain | In the debug rehearsal, show [**Outcome unknown**](v3-interrupted-report.png) above the unverified agent report. Keep Activity collapsed. **Inspect changes** explains the offline review. After retention, keep the warning and remove the action. | The target recovery panel still needs affected paths, the last confirmed step and **View recovery copy**. Restoring history leaves workspace edits in place. Require inspection and a recorded disposition before offering a new attempt. A confirmed success cannot be retried. Never automatically repeat an edit. |
| Diagram unavailable | A sandboxed frame fails to report its height before timeout. | Clear the busy state and expose the source. Keep native access disabled. |

When Ion cannot verify the original ACP account, the [failed reply](v3-account-recovery.png) offers **Start empty** without guessing either identity. Tab to the button and press Enter to focus a blank new chat with **With approval** selected. The original conversation and ordinary drafts stay local. Opening the composer sends nothing. Restricted recovery omits this action. Account comparison and handoff review above remain planned.

The [offline recovery package](../desktop-development.md#offline-recovery-package) shows only the read-only state. Approved sends are limited to the [reviewed debug exercise](../desktop-development.md#debug-snapshot-recovery-rehearsal). The [status region](../../public/index.html#L69) describes both the composer and Send. [Chat selection](../../public/app.js#L126) ignores ordinary drafts and moves focus to the transcript on wide screens. The [host](../../src-tauri/src/state.rs#L414) independently rejects changed text, existing chat IDs, mentions and missing pins. A missing recovery proof or a mismatch with the [independently held seal](../../crates/ion-storage/src/v3/recovery/custody.rs) keeps the profile closed, even if the database and witness agree. Ordinary connection setup cannot unlock it.

## Reading long conversations

Open with project summaries and a bounded sidebar page. Page active and archived chats separately using the full order key of pinned first, position and task ID. Keep transcript content out of the sidebar response.

Show the newest ten turns oldest first. **Load earlier** requests up to ten turns strictly before the oldest displayed turn sequence. Keep the first visible message anchored when prepending. Fetch jobs only for the requested turns and page events independently within each turn by event sequence, for example 100 at a time. Provide a keyboard-accessible continuation for truncated activity. Load evidence and long reports on expansion. Preserve open sections by ID across refreshes.

In the [native paging scenario](../../tools/visual-oracle/paging.js), **Earlier messages** keeps the visible row anchored. Completing an Activity page returns focus to its summary when there is no more to load. Entering New chat disconnects the old articles. Reopening the same conversation starts with Activity closed. [View the migrated conversation](v3-paged-history.png).

## Desktop interaction protocol

The TypeScript webview subscribes to each open view through Tauri IPC. The following field names illustrate the proposed contract with Rust.

```mermaid
sequenceDiagram
    participant UI as Chat view
    participant Core as Rust core
    UI->>Core: Subscribe to project and task
    Core-->>UI: Bounded view at subscription sequence 20
    UI->>Core: Submit frozen request with client_operation_id
    opt Reply lost
        UI->>Core: Look up submission by project and client_operation_id
    end
    Core-->>UI: Committed task and turn IDs
    UI->>UI: Clear only the matching draft revision
    Core-->>UI: Update 21
    Core-->>UI: Update 23
    UI->>Core: Gap detected, request fresh snapshot
    Core-->>UI: Snapshot at sequence 24
    UI->>UI: Replace view and resume at 25
```

- **Subscribe.** Send `subscription_id`, `project_id` and `task_id` (null for a new chat). Register the listener before requesting the initial snapshot. Rust captures the view and its sequence together. Buffer updates during the read. Retire the subscription on navigation and ignore its late messages.
- **Submit.** Capture the draft slot and revision. Freeze the project, task or new-chat intent, prompt, typed recipient IDs, access, model and effort with a fresh epoch-scoped `client_operation_id`. Rust validates scope and roster. Match the submission receipt by project and client ID. Render the assigned turn once by ID even if streaming precedes acknowledgement.
- **Retry.** On a lost reply, look up the receipt before offering **Retry send**. Reuse the identical request and client ID for a transport retry. A known receipt opens the existing task and turn without launching work again. Show a conflict for changed input or an expired epoch after deletion or restore. Refresh the view and require a deliberate new Send with a fresh ID. Tool operation IDs belong to execution and recovery.
- **Recover.** Each update carries `subscription_id`, `sequence`, `kind` and `payload`. Number updates consecutively within that subscription, independently of profile revision and turn or event sequence. Ignore duplicates and older sequences. On a gap, pause application and request one bounded snapshot for the affected view. Discard buffered updates through its sequence and apply only the contiguous remainder. Repeat recovery if a gap remains. Preserve the draft, scroll anchor and focused control across replacement. Never resubmit a command to refresh the screen.

### Draft and recipient lifecycle

```mermaid
flowchart TD
    A[Edit local draft] --> B[Pick a recipient by ID]
    B --> C{Roster change}
    C -->|Renamed| D[Refresh label and retain ID]
    C -->|Removed| E[Announce missing recipient and block Send]
    E -->|Replace| B
    E -->|Remove mention| A
    A --> F[Validate on Send]
    D --> F
    B -->|Default| F
    B -->|Include everyone| J[Keep department member IDs]
    J --> F
    F -->|Membership changed| K[Reselect members or turn option off]
    K --> B
    F -->|Recipient missing| E
    F -->|Save failed| A
    F -->|Reply lost| H[Check submission receipt]
    H -->|Found| G
    H -->|Absent and epoch valid| I[Offer retry of unchanged request]
    I --> F
    F -->|Committed| G[Clear matching draft revision]
```

Keep the draft in renderer memory by project and task, with a separate new-chat slot per project. Save text, selection, mention ranges, recipient kind and ID, access, model, effort and a local revision. Increment the revision on edits. A delayed success clears only the submitted revision in its original slot. Keep edits made while waiting, even if the text matches again. Drafts do not survive a renderer restart.

Keep focus in the prompt while arrow keys change the active option via `aria-activedescendant`. Enter or Tab accepts a visible selection. Escape closes the list and restores the caret. On roster removal, retain the unresolved mention and announce the recipient once in a polite live region without moving focus. Associate the error with the prompt via `aria-describedby`. Offer named **Replace** and **Remove mention** controls. Return focus to the edited range after correction. Removing a department leaves its Ions available and requires replacing or removing the department mention.

## Native webview acceptance

Exercise the workspace on macOS WKWebView and Linux WebKitGTK at 760 and 761 CSS px, then at 660 × 480 with 125% zoom. Check theme colors, textarea sizing, request pagination, text wrapping and focus visibility. Verify the bottom controls remain reachable with a long draft and an open error notice.

At 660 × 480 and 125% zoom, the [macOS drawer probe](../../tools/visual-oracle/states.js#L71) verified that opening the drawer moved focus to its close button and made the main view inert. Escape restored focus to **Open sidebar**. Activity stayed collapsed. The probe then explicitly focused **Deny** for both reference comparisons.

Keyboard-test the entire flow, then check announcements with VoiceOver and Orca. Announce completed messages and status changes once, avoiding per-token speech. Closing a modal returns focus to its invoker or the nearest remaining control if that item was removed.


Use the [versioned pixel baseline](screens.md) to compare the candidate against the corresponding reference state at native scale. Keep provider-specific additions isolated to their intended controls.
