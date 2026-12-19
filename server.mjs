import { mkdirSync, readFileSync, realpathSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { join, basename, isAbsolute, dirname, sep } from 'node:path'
import { homedir } from 'node:os'
import { randomUUID as id } from 'node:crypto'
import { resolveResources } from './resources.mjs'
import { registeredChecks } from './regression.mjs'
import { routingPins, runTurn, stopActivity } from './run.mjs'

const home = process.env.ION_HOME || join(homedir(), '.ion-lite')
const file = join(home, 'projects.json')
const active = new Map()
const kinds = ['engineering', 'design', 'research', 'qa']
function check(ok, message) {
  if (!ok) throw new Error(message)
}
function field(value, max) {
  check(typeof value === 'string' && value.trim() && value.length <= max, 'Check the length of your input.')
  return value.trim()
}
function project(path) {
  check(typeof path === 'string' && isAbsolute(path), 'Choose a project folder.')
  const cwd = realpathSync(path)
  check(statSync(cwd).isDirectory() && dirname(cwd) !== cwd && cwd !== homedir(), 'Choose a project folder.')
  const bots = [
    ['Engineering', 'Implement changes in the project and verify the result.'],
    ['Design', 'Design clear interfaces and review usability and accessibility.'],
    ['Research', 'Investigate questions and separate evidence from assumptions.'],
    ['QA', 'Test behavior, reproduce defects and identify regressions.']
  ].map(([name, role], i) => ({ id: kinds[i], name, role, kind: kinds[i], reviewer: kinds[i] === 'qa' }))
  return { id: id(), name: basename(cwd), cwd, bots, departments: [], tasks: [] }
}

mkdirSync(home, { recursive: true, mode: 0o700 })
let projects
try { projects = JSON.parse(readFileSync(file, 'utf8')) }
catch (e) {
  if (e.code !== 'ENOENT') throw e
  projects = []
}
for (const p of projects) p.departments ??= []
for (const p of projects) for (const task of p.tasks) for (const turn of task.turns) {
  for (const e of turn.exchanges || []) if (['working','assigned'].includes(e.status)) e.status = 'stopped'
  for (const item of [turn, ...turn.jobs]) {
    stopActivity(item)
    if (!['working','queued','staged'].includes(item.status)) continue
    if (item.integration === 'isolated') item.integration = 'recovery'
    item.status = 'stopped'
    item.error = 'Ion restarted during this task.'
  }
}

let timer, saveError, version = Date.now(), snapshot = version
function persist(streaming = false) {
  clearTimeout(timer)
  timer = undefined
  if (!streaming) snapshot = ++version
  try {
    writeFileSync(file + '.tmp', JSON.stringify(projects), { mode: 0o600, flush: true })
    renameSync(file + '.tmp', file)
    saveError = undefined
  } catch (e) {
    snapshot = ++version
    saveError = new Error('Could not save Ion history. Check disk space and permissions. ' + e.code)
    for (const { controller } of active.values()) controller.abort(saveError)
    timer = setTimeout(backgroundSave, 5000).unref()
    throw saveError
  }
}
function backgroundSave(streaming) {
  try { persist(streaming) }
  catch (e) { console.error(e.message) }
}
function changed(immediate) {
  if (immediate) return persist()
  version++
  timer ??= setTimeout(backgroundSave, 1500, true)
}

const fullTasks = new Set()

// Pending prompts and replies stay in memory. Persist only the audit outcome.
function ask(run, { signal, ...request }) {
  if (signal.aborted) return false
  return new Promise(resolve => {
    const key = id()
    function finish(answer) {
      if (!run.requests.delete(key)) return
      signal.removeEventListener('abort', abort)
      version++
      resolve(answer)
    }
    const abort = () => finish(false)
    run.requests.set(key, { request: { ...request, id: key }, finish })
    signal.addEventListener('abort', abort, { once: true })
    version++
  })
}

async function start(p, task, turn, run, { executable, models, verifyHtml }) {
  const { controller } = run
  const { signal } = controller
  try {
    if (turn.access === 'full' && !fullTasks.has(task.id)) {
      const allowed = await ask(run, { kind:'full', bot:'Ion', cwd:p.cwd, signal })
      turn.grant = allowed ? 'Allowed' : 'Declined'
      if (!allowed || signal.aborted) {
        turn.status = 'stopped'
        return
      }
      fullTasks.add(task.id)
      changed(true)
    }
    if (turn.access !== 'full') fullTasks.delete(task.id)
    let checks
    try { checks = registeredChecks(home,p.cwd) }
    catch { turn.checksUnavailable = true }
    await runTurn({ onRoutingReady:refresh => { run.refreshRouting = refresh }, checks, project: p, task, turn, executable, models, verifyHtml, approve: req => ask(run, req), signal, save: changed })
    controller.signal.throwIfAborted()
    const unresolved = turn.reviewState && turn.reviewState !== 'pass'
    const failed = turn.jobs.some(job => job.status !== 'done' && !job.resolvedBy && !(job.review && turn.reviewState === 'pass'))
    turn.status = unresolved || turn.dispatchError || failed ? 'partial' : 'done'
  } catch (e) {
    turn.status = controller.signal.reason?.name === 'AbortError' ? 'stopped' : 'failed'
    if (turn.status === 'failed') turn.error = controller.signal.reason?.message ?? e.message
  } finally {
    active.delete(p.id)
    backgroundSave()
    if (saveError) turn.error = saveError.message
  }
}

function teamName(p, value, except) {
  const name = field(value, 32)
  check(!['chief','ion','ion chief'].includes(name.toLowerCase()) &&
    ![...p.bots,...p.departments].some(b => b !== except && b.name.toLowerCase() === name.toLowerCase()),
    'Choose a unique agent or department name.')
  return name
}

function department(p, data) {
  const existing = p.departments.find(d => d.id === data.id)
  check(!data.id || existing, 'Department not found.')
  const promote = data.turnId !== undefined || data.temporaryId !== undefined
  if (data.remove === true) {
    check(existing && !promote, 'Department not found.')
    p.departments.splice(p.departments.indexOf(existing), 1)
    for (const bot of p.bots) if (bot.departmentId === existing.id) delete bot.departmentId
    return existing.id
  }
  const name = teamName(p, data.name, existing)
  const description = data.description === undefined || data.description === '' ? '' : field(data.description, 2000)
  const group = existing ?? {id:id()}
  Object.assign(group, {name,description})
  if (!existing) p.departments.push(group)
  if (promote) {
    check(!existing && data.turnId && data.temporaryId && data.memberIds === undefined, 'Choose a temporary department to save.')
    check(!p.departments.some(d => d.sourceTurnId === data.turnId && d.sourceTemporaryId === data.temporaryId),
      'This department was already saved.')
    const turn = p.tasks.flatMap(task => task.turns).find(t => t.id === data.turnId)
    const members = new Map()
    for (const job of turn?.jobs ?? []) {
      if (job.temporary === true && job.department?.temporary === true && job.department.id === data.temporaryId)
        members.set(job.botId, job)
    }
    check(members.size, 'Temporary department not found.')
    group.sourceTurnId = data.turnId
    group.sourceTemporaryId = data.temporaryId
    for (const job of members.values()) {
      check(job.botId && kinds.includes(job.kind), 'Invalid temporary agent.')
      p.bots.push({ id:id(), name:teamName(p,job.name), kind:job.kind, role:field(job.role,2000),
        departmentId:group.id, reviewer:false })
    }
  } else if (data.memberIds !== undefined) {
    const ids = data.memberIds
    check(Array.isArray(ids) && new Set(ids).size === ids.length && ids.every(id => p.bots.some(b => b.id === id)),
      'Select current team members.')
    for (const bot of p.bots) {
      if (ids.includes(bot.id)) bot.departmentId = group.id
      else if (bot.departmentId === group.id) delete bot.departmentId
    }
  }
  return group.id
}

function compatible({model,effort}, models) {
  return (!model && !effort) || models?.some(m => (!model || model === m.id) && (!effort || m.efforts.includes(effort)))
}

function validatePins(pins, models) {
  if (pins.model || pins.effort) check(models?.length, 'Connect to Codex before changing model or effort.')
  check(compatible(pins,models), 'Select an available model and compatible reasoning effort.')
}

function pinsFor(p, bot) {
  return routingPins(bot, p.departments.find(d => d.id === bot.departmentId))
}

function setRouting(p, current, data, models) {
  const group = data.departmentId !== undefined
  check(group !== (data.botId !== undefined), 'Choose one agent or department.')
  const key = group ? data.departmentId : data.botId
  check(typeof key === 'string' && key, 'Choose an agent or department.')
  const target = (group ? p.departments : p.bots).find(item => item.id === key)
  const turn = current && p.tasks[0].turns.at(-1)
  let members
  if (target) {
    members = group ? p.bots.filter(b => b.departmentId === key) : [target]
  } else {
    check(turn && current.turn === data.turnId && turn.status === 'working', 'Temporary routing requires the active turn.')
    members = turn.jobs.filter(j => j.temporary && (group ? j.department?.temporary && j.department.id === key : j.botId === key))
    check(members.length, 'Temporary agent or department not found.')
  }
  const pins = {}
  for (const fieldName of ['model','effort']) {
    if (data[fieldName] !== '') pins[fieldName] = field(data[fieldName], 256)
  }
  validatePins(pins, models)
  const previous = target ? {...target} : turn.overrides
  function apply(values) {
    if (target) {
      delete target.model
      delete target.effort
      Object.assign(target, values)
    } else if (values) turn.overrides = values
    else delete turn.overrides
  }
  try {
    apply(target ? pins : {...previous, [key]:pins})
    for (const member of members) validatePins(target ? pinsFor(p, member)
      : routingPins({id:member.botId, temporary:true}, member.department, turn), models)
    current?.refreshRouting?.()
    persist()
  } catch (error) {
    apply(previous)
    current?.refreshRouting?.()
    throw error
  }
  return key
}

function resolveMentions(prompt, selected = [], project, models) {
  const bots = [...project.bots, ...project.departments]
  check(Array.isArray(selected), 'Invalid agent mentions.')
  const names = new Map()
  for (const mention of selected) {
    const bot = bots.find(b => b.id === mention?.id)
    check(bot && bot.name === mention.name, 'A selected agent was removed or renamed. Select it again.')
    names.set(bot.id, bot.name)
  }
  // Match roster names literally, including spaces and punctuation. Ignore quoted examples.
  const text = prompt.replace(/^[ \t]*>.*$|^[ \t]*(```|~~~)[\s\S]*?(?:\1|(?![\s\S]))|`+[^`\n]*`+|"[^"\n]*"|“[^”\n]*”|‘[^’\n]*’|(?<!\w)'[^'\n]*'/gm, ' ')
  const roster = [...bots].sort((a,b) => b.name.length - a.name.length)
  const found = new Map()
  for (const match of text.matchAll(/(?:^|[\s(,])@/g)) {
    const tail = text.slice(match.index + match[0].length, match.index + match[0].length + 35)
    const bot = roster.find(b => tail.slice(0,b.name.length).toLowerCase() === b.name.toLowerCase() &&
      /^(?:$|[\s,;:!?)]|\.(?![\p{L}\p{N}]))/u.test(tail.slice(b.name.length)))
    if (bot) found.set(bot.id, bot.name)
    else {
      const unknown = /^[\p{L}\p{N}_-]+(?=$|[\s,;:!?)]|\.(?![\p{L}\p{N}]))/u.exec(tail)
      if (unknown) throw Error('@' + unknown[0] + ' is not on this team. Choose another agent or remove the mention.')
    }
  }
  for (const [id,name] of names) check(found.has(id), 'Check the selected mention for @' + name + '.')
  const mentions = [], departmentMentions = []
  const available = bot => compatible(pinsFor(project,bot), models)
  for (const [id,name] of found) {
    const bot = project.bots.find(b => b.id === id)
    if (bot) {
      check(available(bot), 'The model or effort for @' + name + ' is unavailable. Edit its settings in Team.')
      mentions.push({id,name})
    } else {
      const members = project.bots.filter(b => b.departmentId === id)
      check(members.length, '@' + name + ' has no members. Add an agent or choose another department.')
      check(members.some(available), 'No member of @' + name + ' has an available model and effort.')
      departmentMentions.push({id,name})
    }
  }
  return {mentions, departmentMentions}
}

export function update(url, data, runtime = {}) {
  if (url === '/api/project') {
    const p = project(data.cwd)
    const existing = projects.find(other => other.cwd === p.cwd)
    if (existing) return existing.id
    projects.push(p)
    try { persist() } catch (e) { projects.pop(); throw e }
    return p.id
  }
  const p = projects.find(item => item.id === data.project)
  check(p, 'Project not found.')
  const current = active.get(p.id)
  if (url === '/api/resources') {
    check(data.resources !== undefined, 'Choose a resource mode.')
    const previous = p.resources
    p.resources = resolveResources(data.resources)
    try { persist() } catch (e) { p.resources = previous; throw e }
    return p.id
  }
  if (url === '/api/routing') return setRouting(p, current, data, runtime.models)
  if (url === '/api/decision') {
    const entry = current?.requests.get(data.id)
    check(entry && !current.controller.signal.aborted, 'This request has expired.')
    if (data.decision === 'decline') return entry.finish(false)
    if (entry.request.kind === 'question') {
      check(data.decision === 'answer', 'Answer the question or skip it.')
      const answers = Object.create(null)
      for (const q of entry.request.questions) {
        const values = data.answers?.[q.id]?.answers
        check(Array.isArray(values) && values.length && values.every(v => typeof v === 'string' && v.trim()), 'Answer each question.')
        answers[q.id] = { answers:values }
      }
      return entry.finish({ answers })
    }
    check(data.decision === 'accept', 'Choose Allow or Deny.')
    return entry.finish(true)
  }
  if (url === '/api/stop') {
    check(current && current.turn === data.turn, 'This turn has already ended.')
    current.controller.abort()
    return
  }
  if (url === '/api/chat') {
    const task = p.tasks.find(t => t.id === data.task)
    check(task, 'Chat not found.')
    const changes = {}
    if (data.title !== undefined) changes.title = field(data.title, 120)
    for (const key of ['pinned','archived']) {
      if (data[key] === undefined) continue
      check(typeof data[key] === 'boolean', 'Invalid chat setting.')
      changes[key] = data[key]
    }
    check(Object.keys(changes).length, 'Choose a chat setting to change.')
    if (changes.archived) {
      check(!current || current.turn !== task.turns.at(-1)?.id, 'Stop the running task before archiving this chat.')
      changes.pinned = false
    }
    check(!changes.pinned || !(changes.archived ?? task.archived), 'Restore this chat before pinning it.')
    const previous = {...task}
    Object.assign(task, changes)
    try { persist() } catch (e) {
      for (const key of Object.keys(changes)) if (!(key in previous)) delete task[key]
      Object.assign(task, previous)
      throw e
    }
    return task.id
  }
  check(!current, 'A task is running in this project.')
  if (url === '/api/department') {
    const previous = structuredClone({bots:p.bots, departments:p.departments})
    try {
      const result = department(p, data)
      for (const bot of p.bots) {
        const old = previous.bots.find(b => b.id === bot.id)
        if (old?.departmentId !== bot.departmentId && bot.departmentId) {
          const group = p.departments.find(d => d.id === bot.departmentId)
          if (runtime.models?.length || group.model || group.effort) validatePins(pinsFor(p, bot), runtime.models)
        }
      }
      persist()
      return result
    } catch (e) { Object.assign(p, previous); throw e }
  }
  if (url === '/api/bot') {
    const previous = structuredClone(p.bots)
    const bot = p.bots.find(b => b.id === data.id)
    check(!data.id || bot, 'Bot not found.')
    if (data.remove === true) {
      check(bot, 'Bot not found.')
      p.bots.splice(p.bots.indexOf(bot), 1)
    } else {
      const name = teamName(p, data.name, bot)
      check(kinds.includes(data.kind), 'Choose an avatar.')
      const values = { ...bot, name, kind: data.kind, role: field(data.role, 2000) }
      if (data.departmentId === '') delete values.departmentId
      else if (data.departmentId !== undefined) {
        check(p.departments.some(d => d.id === data.departmentId), 'Department not found.')
        values.departmentId = data.departmentId
      }
      for (const key of ['model', 'effort']) {
        if (data[key] === '') delete values[key]
        else if (data[key] !== undefined) values[key] = field(data[key], 256)
      }
      // Clearing or preserving stale preferences must work while disconnected.
      const next = pinsFor(p, values)
      const prior = bot ? pinsFor(p, bot) : {}
      if ((runtime.models?.length && values.departmentId !== bot?.departmentId) ||
          (next.model && next.model !== prior.model) || (next.effort && next.effort !== prior.effort))
        validatePins(next, runtime.models)
      if (typeof data.reviewer === 'boolean') {
        values.reviewer = data.reviewer
        if (data.reviewer) for (const other of p.bots) other.reviewer = false
      }
      if (bot) p.bots[p.bots.indexOf(bot)] = values
      else p.bots.push({ id: id(), ...values })
    }
    try { persist() } catch (e) { p.bots = previous; throw e }
    return
  }
  check(url === '/api/turn', 'Unknown action.')
  const access = data.access ?? 'approval'
  check(access === 'approval' || access === 'full', 'Unknown access mode.')
  check(realpathSync(p.cwd) === p.cwd && statSync(p.cwd).isDirectory(), 'Project folder changed.')
  for (const run of active.values()) {
    check(!p.cwd.startsWith(run.cwd + sep) && !run.cwd.startsWith(p.cwd + sep),
      'A task is running in a parent or child project folder.')
  }
  const prompt = field(data.prompt, 32000)
  const {mentions, departmentMentions} = resolveMentions(prompt, data.mentions, p, runtime.models)
  const resources = Object.freeze(resolveResources(p.resources))
  const named = new Set(mentions.map(m => m.id))
  const represented = new Set(p.bots.filter(b => named.has(b.id)).map(b => b.departmentId))
  const minimum = named.size + departmentMentions.filter(d => !represented.has(d.id)).length
  check(minimum <= resources.maxAgents,
    'These mentions require at least ' + minimum + ' agents. Increase the agent limit or remove a mention.')
  const task = data.task ? p.tasks.find(t => t.id === data.task)
    : { id: id(), title: prompt.split('\n')[0].slice(0, 90), threads: {}, turns: [] }
  check(task, 'Task not found.')
  check(!task.archived, 'Restore this chat before sending a message.')
  const previous = p.tasks.slice()
  if (data.task) p.tasks.splice(p.tasks.indexOf(task), 1)
  p.tasks.unshift(task)
  const turn = { id: id(), at: Date.now(), prompt, mentions, departmentMentions, resources, access, model:runtime.model, effort:runtime.effort,
    modelPinned: !!runtime.model, effortPinned: !!runtime.effort, status: 'working', text: '', jobs: [] }
  task.turns.push(turn)
  try { persist() } catch (e) {
    task.turns.pop()
    p.tasks = previous
    throw e
  }
  const controller = new AbortController()
  const run = { controller, turn: turn.id, cwd: p.cwd, requests:new Map() }
  active.set(p.id, run)
  run.finished = start(p, task, turn, run, runtime)
  return task.id
}

export function projectCwd(id) {
  return projects.find(project => project.id === id)?.cwd
}

export function state(etag) {
  const current = '"' + version + '"'
  // During a stream only the active turn and pending prompt can change.
  // Every structural edit, thread checkpoint or task completion resets snapshot.
  if (etag !== current && active.size && Number(etag?.slice(1,-1)) >= snapshot) {
    const updates = projects.filter(p => active.has(p.id)).map(p => ({
      project:p.id, turn:p.tasks[0].turns.at(-1), request:active.get(p.id).requests.values().next().value?.request,
    }))
    return { etag:current, body:JSON.stringify({updates}) }
  }
  return {
    etag: current,
    saveError: saveError?.message,
    body: etag === current ? undefined : JSON.stringify(projects.map(p => ({ ...p, request:active.get(p.id)?.requests.values().next().value?.request })), (key, value) => key === 'threads' ? undefined : value),
  }
}

export function busy() {
  return active.size > 0
}

export async function shutdown() {
  const runs = [...active.values()]
  for (const run of runs) run.controller.abort()
  await Promise.all(runs.map(run => run.finished))
  backgroundSave()
}

backgroundSave()
