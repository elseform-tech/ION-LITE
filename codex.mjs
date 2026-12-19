import { resolve as absolute } from 'node:path'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { realpath } from 'node:fs/promises'

export const serverArgs = ['app-server', '--enable', 'default_mode_request_user_input', '--disable', 'multi_agent', '--disable', 'multi_agent_v2']

export class Codex {
  constructor(launch = spawn) {
    this.launch = launch
  }

  async run({ cwd, threadId, instructions, prompt, onThread, onText, onTool, tools = [], extensions, signal, readOnly, access = 'approval', approve,
    executable = 'codex', model, effort, onActivity, onMessage, outputSchema, selectionOnly = false, isolated = false }) {
    if (await realpath(cwd) !== cwd) throw new Error('Project path changed. Reopen the project using its canonical path.')
    signal?.throwIfAborted()
    if (extensions) tools = [...tools,...extensions.tools]
    const full = !readOnly && access === 'full'
    const gated = !readOnly && access === 'approval'
    if (isolated && (!gated || threadId)) throw Error('Isolated edits require a fresh workspace session.')
    const policy = { approvalPolicy: gated && !isolated ? 'on-request' : 'never', approvalsReviewer: 'user' }
    const patches = new Map()
    const pending = new Map()
    function cancelRequests(itemId) {
      for (const request of pending.values()) {
        if (!itemId || request.itemId === itemId) request.controller.abort()
      }
    }
    const completed = new Set()
    const child = this.launch(executable, serverArgs, { cwd })
    const lines = createInterface({ input: child.stdout })
    const phases = new Map()
    let stderr = '', text = '', itemId, turnId, done = false, final = false
    child.stderr.on('data', chunk => { stderr = (stderr + chunk).slice(-2000) })

    return new Promise((resolve, reject) => {
      function send(message) {
        if (!done) child.stdin.write(JSON.stringify(message) + '\n')
      }
      let failure, kill, idle, handling = 0
      function finish(error) {
        if (done) return
        done = true
        cancelRequests()
        signal?.removeEventListener('abort', abort)
        clearTimeout(timeout)
        clearTimeout(idle)
        lines.close()
        failure = error
        kill = setTimeout(() => child.kill('SIGKILL'), 2000).unref()
        child.stdin.end()
      }
      function abort() {
        if (turnId) send({ id: 4, method: 'turn/interrupt', params: { threadId, turnId } })
        finish(signal.reason)
      }
      const timeout = setTimeout(() => finish(new Error('Codex startup timed out')), 90000)
      signal?.addEventListener('abort', abort, { once: true })
      child.on('error', finish)
      child.stdin.on('error', finish)
      lines.on('error', finish)
      // A completed turn still owns its thread writer until app-server exits.
      child.once('close', code => {
        clearTimeout(idle)
        clearTimeout(kill)
        clearTimeout(timeout)
        signal?.removeEventListener('abort', abort)
        if (!done) failure = new Error(`Codex exited (${code}) ${stderr.trim()}`)
        done = true
        cancelRequests()
        if (failure && secrets.size && failure instanceof Error) failure = new Error(clean(failure.message))
        if (failure || signal?.aborted) reject(failure ?? signal.reason)
        else resolve(clean(text))
      })

      const records = new Map()
      const secrets = new Set()
      function clean(value) {
        let str = typeof value === 'string' ? value : JSON.stringify(value ?? '')
        for (const secret of secrets) str = str.replaceAll(secret, '[redacted]')
        return str
      }
      function activity(id, fields) {
        if (!onActivity || done || !id) return
        const record = { id, startedAt: Date.now(), ...records.get(id), ...fields }
        if (record.kind === 'dynamicToolCall' && record.title === 'verify_totals')
          record.detail = 'Signed amounts omitted'
        for (const key of ['title', 'detail']) {
          if (record[key] == null) continue
          const safe = redact(clean(record[key]))
          const limit = key === 'title' ? 200 : 8192
          record[key] = safe.length > limit ? safe.slice(0, limit - 12) + '… [abridged]' : safe
        }
        records.set(id, record)
        onActivity({ ...record })
      }

      function completeMessage(item) {
        const phase = item.phase ?? phases.get(item.id)
        const value = clean(item.text)
        if (phase === 'commentary' || phase === 'partial_answer') {
          onMessage?.({ id: item.id, phase, text: value })
          // Older providers can label the phase only after streaming the item.
          if (itemId !== item.id) return
          itemId = undefined
          text = ''
          return onText?.('')
        }
        if (phase != null && phase !== 'final_answer') return
        if (final && phase == null) return
        final = phase === 'final_answer'
        itemId = item.id
        if (text === item.text && !secrets.size) return
        text = item.text
        return onText?.(value)
      }

      async function receive({ method, params: p, id, result, error }) {
        if (done) return
        if (method === 'serverRequest/resolved' && p.threadId === threadId) {
          pending.get(p.requestId)?.controller.abort()
          pending.delete(p.requestId)
          return
        }
        if (method && id != null) {
          const current = turnId && p?.threadId === threadId && p.turnId === turnId
          if (method === 'item/tool/requestUserInput') {
            if (pending.has(id)) return
            const controller = new AbortController()
            pending.set(id, { controller, itemId: p?.itemId })
            const answers = Object.create(null)
            const key = 'question:' + p?.itemId
            if (current && p.itemId && Array.isArray(p.questions) && !completed.has(p.itemId)) {
              const { questions, isBlocking, itemId } = p
              activity(key, { kind: 'question', title: 'User input', detail: questions.map(q => q.question).join('\n'), status: 'waiting' })
              let reply
              try { reply = await approve?.({ kind: 'question', questions, isBlocking, itemId, signal: controller.signal }) }
              catch { /* Missing UI leaves the question unanswered. */ }
              if (!controller.signal.aborted && !completed.has(itemId) && !signal?.aborted) {
                for (const q of questions) {
                  const values = reply?.answers?.[q.id]?.answers
                  if (!Array.isArray(values) || !values.every(v => typeof v === 'string')) continue
                  answers[q.id] = { answers: values }
                  if (q.isSecret) for (const v of values) if (v) secrets.add(v)
                }
              }
              activity(key, controller.signal.aborted ? { status: 'stopped', endedAt: Date.now() }
                : { status: 'completed', decision: Object.keys(answers).length ? 'answered' : 'declined', endedAt: Date.now() })
            }
            if (pending.get(id)?.controller === controller && pending.delete(id)) send({ id, result: { answers } })
            return
          }
          if (method === 'item/commandExecution/requestApproval' || method === 'item/fileChange/requestApproval') {
            const files = method === 'item/fileChange/requestApproval'
            const patch = patches.get(p?.itemId)
            let accepted = false
            if (pending.has(id)) return
            const controller = new AbortController()
            pending.set(id, { controller, itemId: p?.itemId })
            try {
              if (current && gated && !isolated && approve && p.itemId && !completed.has(p.itemId)) {
                const request = approvalRequest(cwd, p, files, patch)
                if (request) accepted = await approve({ ...request, signal: controller.signal }) === true
              }
            } catch { /* An unavailable approval UI cannot authorize an action. */ }
            if (pending.get(id)?.controller !== controller) return
            pending.delete(id)
            if (controller.signal.aborted || completed.has(p?.itemId) || (files && patches.get(p?.itemId) !== patch)) accepted = false
            const decision = accepted && !signal?.aborted ? 'accept' : 'decline'
            if (current && p.itemId) activity(p.itemId, {
              ...(!records.has(p.itemId) && { kind: files ? 'fileChange' : 'commandExecution', title: files ? 'File change' : 'Command', detail: p.command, status: 'pending' }),
              decision,
            })
            return send({ id, result: { decision } })
          }
          if (method !== 'item/tool/call' || !current) {
            return send({ id, error: { code: -32601, message: 'Unsupported request' } })
          }
          const call = p.callId || p.itemId || 'tool:' + id
          activity(call, { kind: 'dynamicToolCall', title: p.tool, detail: p.arguments, status: 'inProgress' })
          let output, success = true
          try {
            if (!tools.some(t => t.name === p.tool && (t.namespace ?? null) === (p.namespace ?? null))) {
              throw new Error('Tool unavailable')
            }
            if (extensions?.tools.some(t=>t.name === p.tool)) {
              const args = Object.fromEntries(Object.entries(p.arguments ?? {}).map(([k,v])=>[k,typeof v === 'string' ? clean(v) : v]))
              output = await extensions.call(p.tool,args,signal)
            } else output = await onTool(p.tool, p.arguments)
          } catch (e) {
            output = e?.message ?? String(e)
            success = false
          }
          activity(call, { status: success ? 'completed' : 'failed', endedAt: Date.now() })
          send({ id, result: { success, contentItems: [{ type: 'inputText', text: String(output) }] } })
          return
        }
        if (error) throw new Error(error.message)
        if (id === 1) {
          send({ method: 'initialized', params: {} })
          send({ id: 2, method: threadId ? 'thread/resume' : 'thread/start', params: {
            cwd, model: model || undefined, developerInstructions: instructions, ...policy,
            sandbox: full ? 'danger-full-access' : gated ? 'workspace-write' : 'read-only',
            ...((selectionOnly || isolated) && { ephemeral:true }),
            ...(selectionOnly && { environments:[] }),
            config: { ...((selectionOnly || isolated) && { web_search:'disabled', mcp_servers:{}, 'features.apps':false }),
              ...(selectionOnly && { 'features.shell_tool':false }), sandbox_workspace_write: {
              writable_roots: [], exclude_slash_tmp: true, exclude_tmpdir_env_var: true, network_access: false,
            } },
            ...(threadId ? { threadId, excludeTurns:true } : { dynamicTools: tools }),
          } })
        } else if (id === 2) {
          threadId = result.thread.id
          await onThread?.(threadId)
          send({ id: 3, method: 'turn/start', params: {
            threadId, cwd, model: model || undefined, effort: effort || undefined, ...policy,
            sandboxPolicy: full ? { type: 'dangerFullAccess' } : gated ? {
              type: 'workspaceWrite', writableRoots: [cwd], excludeSlashTmp: true, excludeTmpdirEnvVar: true, networkAccess: false,
            } : { type: 'readOnly', networkAccess: false },
            outputSchema, input: [{ type: 'text', text: prompt }],
          } })
        } else if (id === 3) {
          turnId = result.turn.id
          clearTimeout(timeout)
        } else if (p?.threadId === threadId && turnId) {
          if (method === 'turn/completed' && p.turn.id === turnId) {
            if (p.turn.status !== 'completed') throw new Error(p.turn.error?.message || `Turn ${p.turn.status}`)
            for (const item of p.turn.items ?? []) {
              if (item.type !== 'agentMessage' || completed.has(item.id)) continue
              completed.add(item.id)
              completeMessage(item)
            }
            finish()
          } else if (p.turnId === turnId) {
            if (method === 'item/started' || method === 'item/completed') {
              const item = p.item
              const ended = method === 'item/completed'
              if (completed.has(item.id)) return
              if (ended) {
                completed.add(item.id)
                cancelRequests(item.id)
              }
              const fields = onActivity && toolFields(item)
              if (fields) activity(item.id, {
                kind: item.type, ...fields, status: item.status || (ended ? 'completed' : 'inProgress'),
                ...(item.startedAtMs != null && { startedAt: item.startedAtMs }),
                ...(ended && { endedAt: item.completedAtMs ?? Date.now() }),
              })
              if (item.type === 'agentMessage') {
                if (ended) return completeMessage(item)
                if (item.phase) phases.set(item.id, item.phase)
              }
            }
            if (method === 'item/started' && p.item.type === 'fileChange') {
              patches.set(p.item.id, p.item.changes)
            } else if (method === 'item/fileChange/patchUpdated') {
              cancelRequests(p.itemId)
              patches.set(p.itemId, p.changes)
            } else if (method === 'item/completed' && p.item.type === 'fileChange') {
              patches.delete(p.item.id)
            } else if (method === 'item/agentMessage/delta') {
              const phase = phases.get(p.itemId)
              if (final || completed.has(p.itemId) || (phase && phase !== 'final_answer')) return
              text = (itemId === p.itemId ? text : '') + p.delta
              itemId = p.itemId
              // A partial delta can contain only the first half of a secret.
              if (!secrets.size) await onText?.(text)
            }
          }
        }
      }
      // A quiet server can leave a turn locked. Never time out a user decision or a nested dispatch.
      lines.on('line', line => {
        let message
        try { message = JSON.parse(line) } catch { return finish(Error('Invalid Codex server response.')) }
        // Account updates and unrelated notifications do not mean this turn has progressed.
        const {method,params} = message ?? {}
        if (turnId && message?.id == null && !(params?.threadId === threadId &&
            (method === 'serverRequest/resolved' || method === 'turn/completed' ||
             (params.turnId === turnId && typeof method === 'string' && method.startsWith('item/'))))) return
        clearTimeout(idle)
        handling++
        receive(message).catch(finish).finally(() => {
          if (--handling === 0 && turnId && !done) {
            idle = setTimeout(() => finish(Error('Codex stopped responding for 10 minutes. Check the project before retrying.')), 600000)
          }
        })
      })
      send({ id: 1, method: 'initialize', params: {
        clientInfo: { name: 'ion_lite', version: '1.0.0' }, capabilities: { experimentalApi: true },
      } })
    })
  }
}

function approvalRequest(cwd, p, files, patch) {
  const explanation = p.reason || p.justification
  const reason = explanation ? '\nReason: ' + explanation : ''
  if (files) {
    if (p.grantRoot || !patch?.length) return
    const changes = patch.map(({ path, kind, diff }) => {
      if (!path || !['add', 'delete', 'update'].includes(kind.type) || typeof diff !== 'string') throw Error('Incomplete patch')
      const move = kind.move_path ? ' → ' + absolute(cwd, kind.move_path) : ''
      return `${kind.type} ${absolute(cwd, path)}${move}\n${diff}`
    })
    return { kind: 'fileChange', detail: 'Apply this patch once.' + reason + '\n\n' + changes.join('\n\n') }
  }
  if ((p.kind && p.kind !== 'command') || !p.command?.trim() || !p.cwd ||
      (p.availableDecisions && !p.availableDecisions.includes('accept'))) return
  const network = p.networkApprovalContext
  const extra = p.additionalPermissions ? '\nAdditional permissions: ' + JSON.stringify(p.additionalPermissions) : ''
  return { kind: 'command', command: p.command, cwd: p.cwd, detail: `Run this command once with elevated access.${network ? '\nNetwork: ' + network.protocol + ' ' + network.host : ''}${extra}${reason}` }
}

function toolFields(item) {
  switch (item.type) {
    case 'commandExecution':
      return { title: 'Command', detail: [item.command, item.cwd].filter(Boolean).join('\n'),
        ...(Number.isInteger(item.exitCode) && { exitCode: item.exitCode }) }
    case 'fileChange':
      return { title: 'File change', detail: item.changes?.map(c => [c.kind?.type, c.path, c.kind?.move_path].filter(Boolean).join(' ')).join('\n\n') }
    case 'mcpToolCall':
      return { title: item.server + '.' + item.tool, detail: item.arguments }
    case 'dynamicToolCall':
      return { title: item.tool, detail: item.arguments }
    case 'webSearch':
      return { title: 'Web search', detail: item.query }
  }
}

export function redact(value) {
  return value
    .replace(/-----BEGIN [^-]*PRIVATE KEY-----[\s\S]*?(?:-----END [^-]*PRIVATE KEY-----|$)/gi, '[redacted]')
    .replace(/\b(?:Bearer|Basic)\s+\S+/gi, '[redacted]')
    .replace(/((?:api[_-]?key|token|password|passwd|secret|authorization|cookie)["']?\s*[:=]\s*|--(?:token|password|api-key)\s+)(?:"(?:\\.|[^"\\])*"|'[^']*'|[^\s&,]+)/gi, '$1[redacted]')
    .replace(/\b(?:sk-|gh[pousr]_|github_pat_|xox[baprs]-)[\w-]+/g, '[redacted]')
}
