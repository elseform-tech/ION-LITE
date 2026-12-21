# Connecting runtimes and exposing Ion tools

**Debug Lab v5 memory boundary.** [Scoped delivery](hybrid-memory.md#6-delivery-and-revocation) supplies untrusted reference data through ACP. No general memory MCP tool is exposed. Discard context-bearing bindings on revocation, narrower access or changed identity.

[Plan](index.md) · [Architecture](architecture.md) · [Acceptance tests](testing.md)

**Two directions, one policy owner.** Ion is the ACP client when it asks an agent to work. Ion is the MCP server when the agent asks to dispatch, share a finding or run a registered check. Both paths use the same Rust policy and scheduler. An ordinary reply can complete a chat without any MCP call.

## Codex App Server and Ion responsibilities

The [Codex ACP adapter](https://github.com/agentclientprotocol/codex-acp) starts [Codex App Server](https://developers.openai.com/codex/app-server/). Ion speaks ACP to the adapter. A missing adapter produces a connection error. It must never trigger a silent change of protocol or provider.

```mermaid
sequenceDiagram
    participant I as Ion core
    participant A as ACP adapter
    participant C as Codex App Server
    participant P as Provider
    I->>A: Start configured runtime and initialize
    A->>C: Start App Server
    A-->>I: Negotiated capabilities
    I->>A: Create authorized session
    A->>C: Prepare native thread
    I->>A: Prompt for one assignment
    A->>C: Start native turn
    C->>P: Request model output
    P-->>C: Stream output or tool intent
    C-->>A: Native events and requests
    A-->>I: ACP updates and permission requests
    I-->>A: Bound response to pending request
    A-->>C: Native decision
    C-->>A: Turn outcome
    A-->>I: Prompt result
```

This is a logical ordering. Adapter startup details depend on the pinned version. A prompt may involve multiple model calls or no permissions.

| Capability | Runtime contribution | Ion responsibility |
| --- | --- | --- |
| Authentication and model catalog | Provider sign-in, available models and supported reasoning choices | Select a connection, expose supported choices and flag unavailable pins. |
| Conversation | Native thread, context management, generation and interruption | Store scoped session references, retain local transcript and reconcile replayed events. |
| Execution | Native commands, file edits and actual sandbox enforcement | Choose allowed scope, reject unsupported roles and mediate one-time user decisions. |
| Team work | Execute the assigned prompt and request authorized Ion tools | Resolve mentions, dispatch, dependencies, limits, private copies and review independence. |
| Structured selection and review | Produce a structured answer when supported | Validate fields and evidence. Missing or malformed output leaves the decision unresolved. |

## ACP connection contract

1. **Inspect.** Select an executable and argument vector outside project-controlled configuration. Start a child over standard input and output with a minimal environment. Limit message size, pending calls, queues and timeouts. Keep protocol traffic separate from sanitized diagnostics. Pin and test an adapter and runtime version pair.
2. **Negotiate.** Begin with [ACP v1](https://agentclientprotocol.com/protocol/v1/overview). Record the negotiated version and advertised capabilities. Treat [v2](https://agentclientprotocol.com/protocol/v2/overview) as a separate compatibility target. Test completion semantics for each. A v1 prompt result terminates the prompt. Receiving an acknowledgement alone cannot certify task success.
3. **Choose a role.** Resolve required features before launch. Examples include an enforceable read-only workspace, restricted network, precise approvals, a fresh context and a working Ion tool route. Verify that native delegation cannot bypass Ion's limits.
4. **Create or continue.** Supply the canonical working directory, assignment-scoped MCP registration and supported session options. Respect separate model and reasoning choices. Reapply restrictions and registrations on resume. Reconcile replayed history without appending duplicate turns. Treat imported identifiers as described in [migration](migration.md#preserve-session-boundaries).
5. **Run.** Submit a prompt with the minimum required context. Map streamed text, tool progress, questions, permission requests, cancellation and terminal reasons into typed Ion events. Keep partial text separate from the final answer. Validate structured responses, including any routing defaults and review evidence.
6. **Close.** On cancellation revoke grants, reject pending requests, interrupt the active turn and drain or terminate children within a bounded deadline. Await child exit before reusing a writer slot. Record whether side effects remain uncertain. On restart never automatically resend a prompt.

An unavailable model catalog permits only choices the runtime can honor. If routing fails, preserve manual choices and keep Chief read-only. Where an independent review is required, a missing reviewer or an unsupported review mode leaves the task incomplete. Where an agent can only chat, label that limitation before the user submits a task.

### Proposed connection decision

Ion checks the negotiated protocol first. A runtime can advertise a feature before Ion has verified that it enforces the requested role on this platform.

```mermaid
flowchart TD
  A[Start agent and send ACP initialize] --> B{Supported version?}
  B -->|No| C[Show compatibility error]
  B -->|Yes| D[Check sign-in and advertised capabilities]
  D --> E{Required controls verified for this role?}
  E -->|No| F[Block role and explain missing control]
  E -->|Yes| G[Prepare session and verify effective settings before prompting]
```

### Session continuity in SQLite v3

In the [13-table v3 target](data-model.md), Ion owns local history and the provider owns runtime context. The Rust writer keeps the internal `sessions.session_id` separate from the typed provider ID. Only Chief and permanent members can have durable sessions. Keep grants in memory. Store opaque account and endpoint references without credentials or email.

The v3 desktop sandbox reopens local transcripts with empty thread maps. Live bindings remain in process. When a chat has a known account, the desktop requires that same account for new routing sessions and other roles as well as resumes. A failed account check stops the request before the adapter receives a prompt. A [migrated desktop test](../../src-tauri/src/flows.rs) exercises the router with two simulated accounts. Durable resume is blocked until the runtime supplies enough information to verify every scope field.

A failed verification previously reopened with only a failed status. V3 now [stores](../../crates/ion-storage/src/v3/turns.rs#L77) `account_unverified` in `turns.reason_code` and [returns it](../../crates/ion-storage/src/v3/desktop_read.rs#L289) as the same `error` shown live. The [failed reply](ui-ux.md#connection-handoff-and-recovery-states) offers **Start empty** outside restricted recovery. It opens a separate blank chat with approval and sends nothing. It neither identifies the accounts nor transfers history.

Before every resume match the task, role key and digest, provider, live account, effective endpoint, tested adapter version, canonical workspace and access class. Allow one current verified ACP binding per scope and one writer per provider session. Retire a changed binding. A v2 hash cannot prove scope. Keep imported native IDs inactive and link a new ACP row only after proving continuity for the same task and role.

```mermaid
flowchart TD
  A[Read local history] --> B{Verified current ACP row matches full live scope?}
  B -->|No| C[Start empty or approve an editable handoff]
  B -->|Yes| D{Load or resume supported?}
  D -->|No| C
  D -->|Yes| E[Acquire exclusive writer and restore full tool list on resume]
  E --> F{Session restored and effective restrictions verified?}
  F -->|No| G[Stop and show recovery options]
  F -->|Yes| H[Reconcile history and wait for new input]
```

## Deliver built-in tools

Use [ACP session setup](https://agentclientprotocol.com/protocol/v1/session-setup) to supply built-in MCP. Qualify one route per supported runtime first.

- **Portable route.** Supply an MCP stdio command. A small helper started by the agent forwards requests to the existing Rust process through a private, authenticated local channel. Bind it to one live assignment. Keep secrets out of command arguments and logs. A local process that can copy another grant must fail the isolation test.
- **Negotiated route.** When supported, register an MCP server over the ACP connection before session setup. For the [Codex bridge](https://github.com/agentclientprotocol/codex-acp/blob/main/docs/mcp-over-acp.md), verify the capability, discovery version, private cache settings and complete server list on load or resume. Its MCP-over-ACP route requires the 2026-07-28 discovery contract. Keep older stdio handshakes separate. Pin fixtures for each [MCP protocol version](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning).
- **Authorization.** Create the binding before discovery. Filter [tool listings](https://modelcontextprotocol.io/specification/2026-07-28/server/tools) and authorize every call again. A transport request ID, a prompt or a supplied bot ID cannot establish identity. Discovery and some native subagent calls can omit caller details. Deny privileged calls unless the live binding identifies one authorized principal unambiguously.

Omitting client servers can leave Codex's own configured integrations available. Audit the effective runtime environment at creation and resume. A missing Ion grant cannot prevent a native tool from running. Refuse restricted roles when inherited integrations, nested agents, shell access or network settings break their guarantees. No external server registration, secrets or permission manager is in scope.

### Proposed assignment binding

For roles that need tools, choose a tested route before session setup. Discovery can return a filtered list without a session ID. Every invocation still needs a live assignment and an unambiguous caller.

```mermaid
flowchart TD
  A[Bind one assignment to its permitted tools] --> B{Qualified transport?}
  B -->|stdio| C[Configure authenticated helper]
  B -->|MCP over ACP| D[Register dedicated server on connection]
  B -->|None| E[Block tool-dependent role]
  C --> F[Set up session and serve filtered discovery]
  D --> F
  F --> G{Live caller and action authorized?}
  G -->|Yes| H{Operation for turn, principal and logical ID?}
  G -->|No| I[Deny without side effects]
  H -->|New dispatch| J[Commit operation, jobs and dependencies before launch]
  H -->|Changed tool or arguments| I
  H -->|Identical| K[Join live work or return a sanitized receipt]
  H -->|Uncertain outcome| L[Reconcile before any recovery]
```

In v3, authenticate every retry before looking up `operations`. Derive the principal from Chief or the actual caller job. Bind the tool name, version and validated canonical arguments to the request. A transport ID can change. A legacy success flag cannot reproduce a reply. After inspection and fresh authorization, allow one direct successor per attempt through `recovery_of` within the same task.

### Proposed tool names and access

| Caller | Available built-in operations | Limits |
| --- | --- | --- |
| Coordinating Chief | `ion_dispatch`, `ion_resolve_help`, eligible verification | Read-only native role. Validate participants, paths, remaining budget, dependency graph and review independence. |
| Solo Chief | Eligible verification | Selected local access, delegation disabled during solo edits |
| Assigned specialist, permanent or temporary | `ion_share_finding`, `ion_ask_peer`, `ion_request_help`, eligible verification | Within current turn and project. An isolated editor sees only its private workspace. |
| Fresh independent reviewer | Eligible verification | No writes, escalation, delegation or authorship in this turn |
| Router or peer consultation | None | Minimal context, read-only and no native tools for the selection or consultation |

Eligible verification means `ion_verify_cases` for explicitly registered cases and `ion_verify_html` for safe local reports where supported. An empty case list means all registered cases. Never accept arbitrary command strings through this interface. Use the same rules for all user-created departments and roles.

## Walk through a denied action

1. The user asks Chief to review a rollout. Rust resolves the project and mentions, commits the turn and starts the Chief through ACP.
2. Chief calls `ion_dispatch`. Ion validates the batch and commits the dispatch with its assignments and review capacity in one transaction.
3. The worker starts with a distinct binding. Its runtime asks to copy a badge outside the workspace. Ion displays the exact command, actor, path and additional permissions. Incoming tool reports remain evidence, never automatic approval.
4. Deny returns one negative reply. Bind the decision to the live request and revision, reject any changed patch, and discard late replies after cancellation. Verify that the destination is unchanged. The worker can report the gap. A required copy still outstanding leaves the turn incomplete.
5. Record the decision and subsequent execution outcome as linked `turn_events`. Keep the pending request, patch preview and grant out of storage. Chief sees the scoped report. Activity retains the declined action after restart.

## Capability gates for the first release

- Prove that a reviewer under Full access cannot edit or use a forbidden network route through either native tools or MCP. Repeat after reconnect, expiry, cancellation and a role change. Check actual files and received requests independently of the model's response.
- [ACP tool calls](https://agentclientprotocol.com/protocol/v1/tool-calls) and [terminal requests](https://agentclientprotocol.com/protocol/v1/terminals) alone do not reproduce the restricted command runner. Require trusted registered arguments, read-only execution and network denial even under Full access. Block required checks if unavailable.
- The platform webview alone cannot establish offline report verification. Prove an equivalent isolated verifier for layout, blocked scripts and resources, anchors, first Tab, accessibility roles and print. Mark unsupported results unverified and hold parity sign-off.
- Record adapter version, platform, mode, evidence and gaps per capability. Repeat discovery, allowed and denied calls, restart and expired temporary access with a second real ACP agent before advertising support. A simulated peer covers deterministic failures throughout development.
