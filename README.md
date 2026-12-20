# Ion

[Tauri development guide](docs/desktop-development.md) · [Rebuild progress and release gates](docs/refactoring/progress.md)

See the [Ion team technical handbook](docs/refactoring/walkthrough.html) for the architecture and Mermaid diagrams, or browse the [Markdown chapters](docs/refactoring/index.md). The instructions below describe the current Electron app.

Open a folder to give it a chief, team and task history. Ion runs as a desktop app on macOS and Linux. It uses a signed-in local `codex` CLI over `codex app-server`. Open Settings with ⌘, or Ctrl+, to check the connection, choose a local Codex executable, or install Codex. Installation uses the official npm package for your platform and checks its SHA-512 digest. Complete sign-in in the browser if prompted. Model and reasoning choices come from that server.

**Settings → Appearance** follows your system by default. Choose **Light** or **Dark** to keep one theme across projects on this device. Changing the theme also updates diagrams in open conversations.

**Settings → Team limits** applies to the selected project starting with your next request.

- **Teammates per request** limits how many different teammates Chief can involve. Temporary teammates and reviewers count. Chief and its model selector are separate. A teammate who returns counts once.
- **Teammates working at once** limits how many of those teammates can be active together. For example, with limits of 12 and 6, Chief can involve up to 12 people over the request, with at most six working together. Direct consultations use that same capacity.
- **File editing** is automatic. In With approval mode, Chief can give independent files to different teammates at the same time. The limit on teammates working at once still applies. Open an assignment under Activity to see the files and whether the changes were merged or discarded.

| Mode | Teammates per request | Teammates working at once |
| --- | ---: | ---: |
| Auto | Up to 12, adjustable | Up to 6, adjustable |
| Lean | 3 | 2 |
| Balanced | 6 | 3 |
| Swarm | 12 | 6 |
| Custom | 1–12 | 1–6, within the team limit |

In Auto, Chief chooses how many teammates to start together, defaulting to three within your limits. The other modes start as many independent assignments as are ready, up to your limit. Unrelated projects can run independently.

## Parallel editing

For separate deliverables, Chief can list each author's exact relative files in `editFiles` in the same dispatch. Ion prepares private copies of the same starting project for two to six independent authors. Each uses a fresh Codex workspace session without escalation. The copies are temporary. Ion checks all declared files together, compares the original project to the starting snapshot, installs the changes one file at a time and returns the combined result to Chief or the chosen reviewer. An isolated edit cannot delete files, change modes or create directories.

If an author fails, changes an unassigned file, or the original project changes before integration, the group is discarded. Existing files are replaced individually with rollback on installation errors. This is not a filesystem transaction. Avoid external writes during integration. Review and combined tests are still needed to catch incompatible changes across files.

Ion falls back to one editor for Full access, dependencies, overlapping files, unknown scopes, shared configuration or migrations, and projects that cannot be safely copied. The current limit is 32 MiB and 1,024 entries. The copy excludes root Git metadata and rejects hidden files, common secrets, linked files, special files, unsupported names and dependency trees. Separate projects can still run concurrently.

## Team communication

The **Activity** row shows the assigned team size, live assignment or review, and **Team conversations**. Open Activity for progress updates, tool calls and assignment reports. Open Team conversations for individual messages, findings and help requests. Each opens independently. Both start closed. Their headings stay available while scrolling and Escape closes the focused section. Switching chats keeps your place during the session. The final answer stays outside both sections.

Chief starts with the smallest useful team and can expand across departments when a gap appears. Invitations, discussions and reviews have limits. Even Swarm can finish with one teammate.

- A specialist can share up to two findings with sources per assignment. The next assignments receive up to eight recent findings from successful jobs in this turn. These are claims to check, never approvals.
- A teammate can ask a previous contributor a focused question directly. Ion runs a separate, read-only, tool-free consultation under that contributor’s identity using the prior report (up to 4,000 characters), role and question. It does not resume a private conversation. Peer answers use one assignment slot and available parallel capacity. Ion allows one question per assignment and three consultations per turn. Serial mode prevents overlapping consultations.
- A request for help goes to Chief when the batch returns. Chief can assign an existing or temporary specialist or resolve the gap with evidence. An unanswered request leaves the result incomplete. Chief should stop when evidence resolves the material questions. Chief decides whether to involve an independent reviewer.
- Open a new chat for the full communication tools if an older thread cannot see them. Keep sensitive content out of shared findings, questions and reports.

## Working with Ion

- Switch between **Chats** and **Team** in the sidebar. Search works in the selected view. Open a chat’s ··· menu to rename, pin or archive it. Archived chats remain searchable and can be restored. During a task, select the active Ion in Chats to open its department. In Team, expand a department to see members and edit membership. A moon means idle, an hourglass means queued, a spinning arc means working and an exclamation mark means input is needed.
- Departments group teammates within a project. Edit a department to change its name, purpose or members. Removing it keeps the teammates. The sidebar shows each teammate’s status and the combined status of each department, even when collapsed.
- Mention a department to request at least one qualified member. The chief can combine teammates across departments. A person you name can also cover a department you mention. Failed assignments alone cannot fulfill a mention.
- For a missing capability that needs multiple specialists working together, the chief can form a temporary department for one turn. Use **Save department** in activity to keep the group and its specialists with fresh Auto settings. Later workers receive up to three recent successful reports from other members of their department in the same turn, up to 1,500 characters each. Use explicit dependencies for required evidence across departments.
- Type `@` and search by name or role. Press Enter or Tab to insert a teammate. The picker remembers the selected ID through renames and stops a draft addressed to a removed teammate. Type examples such as `@Missing` inside backticks to avoid addressing them. Choose a teammate in the sidebar to edit their role or independent reviewer assignment.
- The chief chooses a small team based on the capabilities described in **Role**. Names and avatars can be arbitrary. A teammate can cover several responsibilities. Expand the activity row and an assignment to see why it went to that teammate. The model label opens the separate model and reasoning choices.
- When a capability is missing, the chief can use a **Temporary** specialist for this turn, even with an empty team. It runs under the same access rules as a permanent teammate. Its assignment and report remain in history. After the turn, **Save to team** opens an editable draft with the name, avatar and role. Saving creates a new teammate with Auto settings and no inherited thread. Temporary roles describe intended work and do not establish professional credentials.
- The chief can declare dependencies within a batch. Each dependent receives the earlier reports, limited to 4,000 characters apiece. Dependent edits run one at a time. A failed prerequisite skips dependent work. After inspecting partial results, the chief can request one recovery per failed or skipped assignment with evidence. A named teammate cannot be silently replaced during recovery. Unresolved dispatch errors, missing requested teammates and unfinished checks leave the task incomplete.
- If no reviewer is configured the chief can choose an uninvolved teammate or use a temporary reviewer. A teammate who edited in the turn cannot provide its independent verdict. Review always runs in a fresh read-only session. The limit is six dispatch calls and twelve assignments per turn, including reviews, consultations and repairs. Older Codex conversations may retain the dispatch tools they started with. Start a new task for all routing fields.
- New tasks start **With approval**. Workers can read, edit and test within the project. Codex can request approval for broader access, such as unsandboxed commands, network access or changes outside the project. Project writes can still be destructive. For recognized commands Ion shows the requested action, affected paths and a shortened agent reason. **Show command** reveals the exact input and full reason. If Ion cannot confidently summarize an action, or additional permissions apply, open **Review command** before choosing **Allow once**. **Deny** is available immediately. The summary describes the request, without guaranteeing what an executable will do.
- **Full access** allows a solo Chief or editing teammate to run commands, modify files outside the project and use the network without further approval. Ion asks for confirmation on the first full-access send for that task. The grant ends when you send in approval mode or quit Ion.
- Chief owns the final answer and can handle small, reversible local edits directly. A solo Chief uses the selected access mode, including any required approvals. Delegation is disabled during solo edits. When coordinating a team, Chief stays read-only. Each teammate owns investigation, implementation and focused checks of their assignment. Read-only assignments and independent reviews stay read-only.
- Teammates choose their own methods. Start with the project's shell commands and tests. Compare actual behavior against the requested result. A successful command that names a file cannot certify its contents. Use registered cases for fixed expectations or offline rendering for browser measurements when useful. Normal questions need no testing workflow.
- With `verification: "team"`, Chief and the assigned teammates decide what to check. With `verification: "independent"`, a fresh non-author checks the relevant result. Request independent review when required by the user or when the consequences and uncertainty warrant it. No dedicated QA role is necessary.
- For an intermediate review, declare the component's files in `outputs` and describe the checkpoint in `stage`. Ion tracks the declared files present at the checkpoint. Adding a later deliverable leaves that review intact if the reviewed files are unchanged. Changing or deleting them, missing fingerprints, unresolved findings and missing required reviews leave the work incomplete. A requested final review still applies. A stage only covers its stated scope.
- Expand **Activity** for owners, action inputs, team conversations and supporting checks. A completed self-check or team check is distinct from a full independent verdict. Unresolved requirements remain visible when Activity is collapsed.
- Chief can specify acceptance criteria. No topic keywords add criteria or trigger a review. All roles can select individual registered checks, reconcile arithmetic, inspect local HTML, run their own permitted commands or use existing evidence. The checks list shows recorded measurements. Omitting a tool does not count as passing it. Agents can correct and recheck failures. Outstanding checks and changes to protected files prevent a verified result.
- QA separates defects that affect the outcome from missing checks and optional suggestions. Expand the status row for prior stages, participants, inputs and reports. Ion groups essential fixes and can ask QA to verify a missing check without edit access. The reviewer can use earlier evidence for unchanged work and in-memory fixtures when disk writes are unavailable. A recheck of an open finding without edits requires new evidence or a different method. Ion rejects identical repeated methods in the same round. Open issues require a fresh check to clear. A verified result ends the review unless the chief identifies new evidence and a material consequence. Unresolved checks leave the turn incomplete.
- For tracked edits Ion fingerprints files under `inputs/` and additional sources and deliverables declared by the chief on the first edit. QA compares inputs against the initial state and outputs against the prior batch. A partial scan or missing baseline leaves preservation unproven. Snapshots can detect changes between scans only. Each scan covers up to 128 files and 1 GiB, skips links, hidden files and common credential filenames, and shares file metadata and SHA-256 digests. Source and output declarations each allow up to 16 relative paths. Earlier threads may lack those fields.
- Chief and teammates can run `verify_html` on a self-contained HTML report up to 2 MB in the project. Ion uses an isolated Chromium view to check layout at four widths, internal links, first Tab focus, accessibility roles and print output. It blocks page scripts and external resources. Interactive behavior, visual design and screen-reader use require separate checks.
- **Auto model** and **Auto effort** in the composer apply to the chief. Pin either independently. When a catalog is available, one short read-only request also selects solo editing or coordination and identifies explicitly required independent checkpoints or final review. This routing step runs even when both model and effort are pinned. It sends the current request and compatible catalog, uses the pinned model or compatible server default at low effort when available, and has a 20-second deadline. If selection fails, Chief stays read-only, keeps manual choices and uses compatible defaults. The routing decision depends on model interpretation. Chief also receives the original request.
- The chief chooses a model and effort for each assignment and independent review. Click a model label in the conversation to see separate reasons for model and reasoning effort. The labels show the settings sent to Codex. Older threads can lack reasons or use catalog defaults when their dispatch tool omits settings. History keeps the choices recorded at the time.
- Select an Ion in **Team** to set **Model** and **Reasoning effort** independently. Each field uses the Ion’s choice first, then its department default, then Chief’s Auto selection. Set either field back to **Auto** to remove that individual override. Expand a department and select its pencil to manage defaults. You can also open **Model settings** from an assignment’s model label.
- Changes apply to queued and future assignments. Running calls and recorded history keep their original settings. Permanent choices stay with the project. Temporary choices last only for the current turn. Saving a temporary team creates fresh Auto settings. Incompatible combinations must be corrected before launch.
- Click a participant above the conversation to open its assignment and report. Use Cmd+K or Ctrl+K to search the current project.
- Select a tool call to see its input, status and any decision. The audit omits raw outputs and answers. Input previews have an 8,192-character limit and common credentials are masked. Agent replies may quote results or user-provided information.
- Replies support Markdown, copyable code, Mermaid diagrams, local media previews and file links. Select a project file to reveal it in your file manager. Remote media stays a link.
- You can switch projects during a task. Each project runs one task at a time. Ion blocks simultaneous tasks in nested project folders.

Project settings, prompts and reports are saved locally in `~/.ion-lite/projects.json`. Codex maintains its own thread history and sends requests to the configured model. Stopping a task leaves any edits already made in place. The desktop UI uses a private app protocol without a listening web server.

## Deterministic regression checks

New chats use shell commands or project tests for arithmetic. Older conversations may retain `verify_totals`. An independent reviewer can also include optional calculations in the verdict. Ion recomputes each total from 2–32 signed safe integers in one unit, such as bytes or cents. A discrepancy leaves the review incomplete until the reviewer supplies a matching recalculation under the same name and resolves the finding. The quality row lists the measured arithmetic checks. The reviewer selects the figures and remains responsible for confirming sources, units and coverage. A correct sum alone cannot establish that its inputs were correct.

Use a trusted Ion profile to register an existing CLI test suite. Put `regressions.json` beside `projects.json` in `~/.ion-lite` or the selected `ION_HOME`. Use the canonical project folder as the key. Keep the profile and fixtures outside editable projects. Ion loads the configuration at the start of each turn.

```json
{
  "/absolute/project/folder": {
    "reports": ["report.html"],
    "command": ["/usr/bin/python3", "-I", "-B", "check.py"],
    "cases": [
      {"name":"Inventory totals","args":["/absolute/fixtures/valid.json"],"expected":0,"expectedJson":{"count":3,"bytes":912}},
      {"name":"Reject empty inventory","args":["/absolute/fixtures/empty.json"],"expected":1}
    ]
  }
}
```

Ion invokes the absolute executable with each argument list through the local Codex app server. It uses read-only, network-disabled command execution even on Full access. Register only commands you trust. Commands can read local files. Keep secrets out of commands and labels. Test scripts and fixtures must be ready for the first edit review. Avoid runners that need to write temporary files.

Each suite accepts 1–32 uniquely named cases and requires a successful control. Use `0`, `1` or `"nonzero"` for the expected exit. Codes 124 and above, missing results, detected Python tracebacks, protocol errors and timeouts are unverified. Each invocation has a 29-second deadline within a 60-second suite deadline. Use distinct fixtures and dependable exit codes. A rejected input alone cannot prove the reason for rejection. Check numeric output, semantics and uncovered behavior separately.

For `expected: 0`, add `expectedJson` to require one complete JSON object on stdout. Ion compares keys, types, values and array order. Object key order and whitespace do not matter. Extra fields, duplicate keys, unsafe numbers or a different result fail the check. Keep each object within 64 KiB and 32 nesting levels. Use integer minor units or strings for exact monetary amounts. Incomplete captures remain unverified. Ion records the case name, comparison type, exit code and verdict without storing either JSON payload in the review. A failed result blocks approval even if the command exits successfully.

For the desktop release workflow, run `python3 -I -B tools/release-checks.py PROJECT NEW_FIXTURE_DIR` with a fresh directory outside the project. It reads the four macOS and Linux target pairs and session exports under `PROJECT/inputs`. Use the emitted list as `cases`, set `command` to the absolute Python executable followed by `"-I","-B"`, and list `footprint.py` and `operations.py` in `dependencies`. The eleven cases include reversed growth, nested dependencies, conflicting archive manifests, conflicting sizes for both archive and file fingerprints, duplicate paths, interval overlap, replay conflicts and unknown runs. Regenerate the fixtures and expectations when the source data or contract changes.

Registration makes checks available. Call `verify_cases` with exact case names or an empty names array for the whole suite. Choose checks that can run against the current workspace. Isolated editors see their own copies, so Chief or a reviewer can run combined tests after integration. To reuse a passing command suite within one turn, optionally set `"dependencies": ["check.py"]` alongside `command`, listing every project file the suite depends on outside the protected inputs. Use only with fixed external fixtures and tools. Changes to protected inputs or dependencies, incomplete fingerprints and earlier failures force a fresh run. The quality row marks reused results. A mismatch prevents a verified result. An unavailable check leaves a gap. Expand the review to see the count and names. The model receives exit evidence without raw output. Register task-specific cases for malformed inputs, such as duplicate keys and impossible values, alongside a valid control. The worker sees the case names before editing. For the three replay workloads, `tools/regression-fixtures.py` generates synthetic fixture files and case arguments from the specified input folder.

The optional `reports` list names up to 16 available project-relative static HTML files. It can also be used alone. Choose these checks by their `Report · path.html` label. Declaring an output alone does not run the browser. At 320 and 390 px, two or more narrow row labels each wrapping onto at least three lines next to three or more numeric cells block a pass. This catches crowded tables even when the page fits. It does not assess all layout defects. Declared report checks reuse the same offline render when the file is unchanged within the turn.

## Development

Use Node.js 22 or newer and npm. From this folder, run `npm ci`, `npm test` and `npm start`. Optionally start with `npm start -- --project="$PWD"`. Set `ION_HOME` to isolate Ion’s local data for testing.

Run `npm run test:ui` in a graphical session to exercise a narrow window at 125% zoom, paged approvals, multiple choices, highlighted code, a chart and local media. It creates a temporary profile with simulated Codex responses. Large histories open on the latest ten turns and load older turns as you scroll. Media and diagrams use two preview slots near the viewport. Zoomed previews support the arrow keys and Escape.

Compare saved turns with `node performance.mjs before/projects.json after/projects.json`. Each JSON line contains a profile number, a workload number for an identical prompt, outcome, distinct agent and department counts, assignment count, review count, elapsed milliseconds, time in QA and time from the first review through the final response. Missing timing data reads as null. Use matching starting files and settings when comparing runs. Validate deliverables separately.

Run `npm run build` to package the host platform. On macOS, `npm run build -- darwin-arm64 darwin-x64 linux-arm64 linux-x64` produces app folders and archives in `dist/`. Mac builds use ad hoc signing and are unnotarized. For Linux, extract the archive and run the enclosed `Ion` executable with a graphical session.

Avatar attribution and license are in [public/AVATAR-LICENSE.txt](public/AVATAR-LICENSE.txt).
