# Tauri desktop design system and UX acceptance

[Plan](index.md) · [Architecture](architecture.md) · [Desktop tests](testing.md#packaged-desktop-journey)

## Workspace layout

The Tauri main webview keeps navigation separate from the active conversation. The thread scrolls independently so the header and bottom controls remain reachable. In a narrow window, opening the drawer moves focus inside it. Escape closes it and returns focus to the menu button.

```mermaid
flowchart LR
    W[Tauri window] --> N[Sidebar or drawer]
    N --> P[Chats and Team]
    N --> S[Settings and connections]
    W --> M[Chat workspace]
    M --> H[Header with project switcher and status]
    M --> T[Thread with activity, evidence and answers]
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
| Activity | Collapsed Activity and Team conversations, reachable sticky headings, separate final answer and evidence | Expand one without opening the other. Escape closes the focused area and restores focus. Streaming cannot steal the reading position. |
| Questions and approvals | Exact action, actor, target, reason, extra permissions and paged details | Focus Deny first. For an unclear command, inspect the exact text before Allow once appears. Changing the patch invalidates the displayed request. |
| Review | Distinct team evidence, independent verdicts, unverified checks and unresolved requirements | Leave required gaps visible when collapsed. A new edit invalidates affected evidence. Preserve the prior report after reopening. |
| Previews | Local media, code, diagrams, keyboard expansion and link safety | Open with the keyboard, pan where supported, close with Escape and restore focus. Verify partial media reads, blocked paths and external links. |

## Connection, handoff and recovery states

| State | What the user sees | Action and result |
| --- | --- | --- |
| Connection unavailable | Settings → Connections shows Codex setup, sign-in state and the reason Send is unavailable. | Offer the relevant setup or reconnect action. Keep the draft editable and history readable. |
| Provider selection | Show the active connection beside the model. Offer a selector once a second connection is usable. Show the account, supported modes and affected team overrides before switching. | Keep model and effort choices scoped to the connection. Flag unavailable pins and let the user choose a replacement or Auto. Running assignments keep their connection. |
| Session cannot resume | Identify the original and proposed provider and account. Explain why a new session is needed. | **Cancel** keeps the original chat. **Start empty** sends no prior context. **Review handoff** opens an editable preview without transmitting it. |
| Handoff review | Name the destination and show exactly which text and files would be shared. | Let the user remove items before **Send handoff**. A destination change requires fresh confirmation. Mark the new session boundary in history and request fresh permissions. |
| Save failed | A persistent notice beside the composer names the unsaved work. | Keep the draft. **Retry save** retries persistence only. If commit status is unknown, check the operation ID first. |
| Edit outcome uncertain | Show the affected paths and last confirmed step in a recovery panel. | Offer **Inspect changes** and **View recovery copy**. Require reconciliation before another attempt. Never automatically repeat an edit. |
| Diagram unavailable | A sandboxed frame fails to report its height before timeout. | Clear the busy state and expose the source. Keep native access disabled. |

## Desktop interaction protocol

The TypeScript webview subscribes to each open view through Tauri IPC. The following field names illustrate the proposed contract with Rust.

```mermaid
sequenceDiagram
    participant UI as Chat view
    participant Core as Rust core
    UI->>Core: Subscribe to project and task
    Core-->>UI: Snapshot at sequence 20
    UI->>Core: Submit turn with operation ID
    Core-->>UI: Committed task and turn IDs
    Core-->>UI: Update 21
    Core-->>UI: Update 23
    UI->>Core: Gap detected, request fresh snapshot
    Core-->>UI: Snapshot at sequence 24
    UI->>UI: Replace view and resume at 25
```

- **Subscribe.** Send `subscription_id`, `project_id` and `task_id` (null for a new chat). Register the listener before requesting the initial snapshot. Rust captures the view and its sequence together. Buffer updates during the read. Retire the subscription on navigation and ignore its late messages.
- **Submit.** Send `operation_id`, project and task IDs, `prompt`, typed recipient IDs, `access`, `model` and `effort`. Rust validates scope and roster before committing. Match the reply by operation ID, with assigned `task_id` and `turn_id` on success or an error code and affected field on rejection. A stream update may precede the reply. Render the turn once by ID. If the reply is lost, check the operation outcome before offering a retry.
- **Recover.** Each update carries `subscription_id`, `sequence`, `kind` and `payload`. Number updates consecutively within that subscription. Ignore duplicates and older sequences. On a gap, pause application and request one snapshot for the affected view. Discard buffered updates through its sequence and apply only the contiguous remainder. Repeat recovery if a gap remains. Preserve the draft, scroll anchor and focused control across replacement. Never resubmit a command to refresh the screen.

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
    B --> F
    F -->|Recipient missing| E
    F -->|Save failed| A
    F -->|Committed| G[Clear matching draft revision]
```

Keep the draft in renderer memory by project and task, with a separate new-chat slot per project. Save text, selection, mention ranges, recipient kind and ID, access, model, effort and a local revision. Increment the revision on edits. A delayed success clears only the submitted revision in its original slot. Keep edits made while waiting.

Keep focus in the prompt while arrow keys change the active option via `aria-activedescendant`. Enter or Tab accepts a visible selection. Escape closes the list and restores the caret. On roster removal, retain the unresolved mention and announce the recipient once in a polite live region without moving focus. Associate the error with the prompt via `aria-describedby`. Offer named **Replace** and **Remove mention** controls. Return focus to the edited range after correction. Removing a department leaves its Ions available and requires replacing or removing the department mention.

## Native webview acceptance

Exercise the workspace on macOS WKWebView and Linux WebKitGTK at 760 and 761 CSS px, then at 660 × 480 with 125% zoom. Check theme colors, textarea sizing, request pagination, text wrapping and focus visibility. Verify the bottom controls remain reachable with a long draft and an open error notice.

Keyboard-test the entire flow, then check announcements with VoiceOver and Orca. Announce completed messages and status changes once, avoiding per-token speech. Closing a modal returns focus to its invoker or the nearest remaining control if that item was removed.


Use the [versioned pixel baseline](screens.md) to compare the candidate against the corresponding reference state at native scale. Keep provider-specific additions isolated to their intended controls.
