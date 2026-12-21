import { customize } from './customize.js'
import { dictation } from './dictation.js'
import { showMemory } from './memory.js'
import { connect, checkForUpdates, loadMemory, ready, selectModel, botSettings, effortLabel } from './controls.js'
import { renderActivity } from './activity.js'
import { renderRequest } from './requests.js'
import { mentions, recipientChip } from './mentions.js'
import icons from './icons.js'
import { avatar } from './bots.js'
import { renderResponse } from './response.js'

const $ = selector => document.querySelector(selector)
const input = $('#prompt'), dialog = $('#dialog'), thread = $('#thread')
const esc = s => String(s).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;')
const face = (kind, state) => `<span class="face">${avatar(kind, state)}</span>`
const icon = name => icons[name]
const button = (action, label, name) => `<button type="button" aria-label="${label}" data-action="${action}">${icon(name)}</button>`
const chief = { id: 'chief', name: 'Ion', kind: 'chief' }
const kinds = ['engineering', 'design', 'research', 'qa']
for (const el of document.querySelectorAll('[data-icon]')) el.innerHTML = icon(el.dataset.icon)
const profile = customize(() => showPanel())
const voice = dictation(input,notice)
window.addEventListener('pagehide', voice.cancel)
const launch = $('#launch')
launch.querySelector('.constellation').innerHTML =
  '<div class="launch-track">' + kinds.map(kind => '<div>' + avatar(kind) + '</div>').join('') +
  '</div>' + avatar('chief','working')
function reveal() {
  if (launch.hidden) return
  launch.hidden = true
  $('main').inert = $('#sidebar').inert = false
  checkForUpdates()
}
$('main').inert = $('#sidebar').inert = true
// Slow or disconnected providers must never block access to saved history.
setTimeout(reveal, 1600)
const drafts = new Map()
const admissions = new Map()
const skipMemory = new Set()
let projects = [], project, task, tag, pending, mode = 'approval'
const modes = { approval:['shield-check','With approval'], full:['lock-open','Full access'] }
const working = t => t?.turns.at(-1)?.status === 'working'
const running = () => project.tasks.find(working)
let emptyStart = false
const key = () => JSON.stringify([project.id, task?.id, emptyStart])
const taskRow = t => `<button class="task ${t === task ? 'selected' : ''}" data-task="${t.id}" title="${esc(t.title)}">${t.archived ? icon('archive') : ''}<span>${esc(t.title)}</span>${working(t) ? '<i class="pulse" aria-label="Working"></i>' : ''}</button>`
function notice(text = '') { $('#notice').textContent = text }
function replace(el, html) {
  if (el.source !== html) {
    el.innerHTML = html
    el.source = html
  }
}

function post(action, data = {}) {
  return window.ionDesktop.post(action, { project: project?.id, ...data })
}

// Full snapshots carry summaries and, for the live chat, a fresh tail.
function retainHistory(next) {
  if (next.moreActive == null) return
  const previous = projects.find(p => p.id === next.id && p.admissionEpoch === next.admissionEpoch)
  if (!previous) return
  const saved = new Map(previous.tasks.map(t => [t.id,t]))
  next.tasks = next.tasks.map(t => {
    const old = saved.get(t.id)
    if (!old || !t.hasHistory) return t
    if (!t.searchOnly) delete old.searchOnly
    if (!t.turns.length) return Object.assign(old,t,{turns:old.turns,before:old.before})
    const start = old.turns.findIndex(turn => turn.id === t.turns[0].id)
    // Completed turns can already contain extra activity pages and open reports.
    if (start >= 0) t.turns = t.turns.map((turn,i) => {
      const prior = old.turns[start+i]
      return prior?.id === turn.id && !prior.unsaved && !turn.unsaved &&
        prior.status !== 'working' && 'activityAfter' in prior ? prior : turn
    })
    if (start > 0) {
      t.turns = old.turns.slice(0,start).concat(t.turns)
      t.before = old.before
    }
    return Object.assign(old,t)
  })
}

function replaceProjects(list) {
  // A refresh can remove the open project without going through choose().
  if (project?.departmentMemory?.v5 && !list.some(p=>p.id===project.id && p.departmentMemory?.v5 && !p.recovery)) {
    if (dialog.open && $('#prefs-memory')) dialog.close()
    if (panel?.id==='knowledge') showPanel()
  }
  list.forEach(retainHistory)
  projects = list
}

let serial = 0
async function sync(select) {
  const request = ++serial
  const r = await window.ionDesktop.state(select ? undefined : tag)
  if (r.status === 304) return
  if (!r.ok) throw new Error('Unable to load Ion.')
  const list = await r.json()
  const requested = r.headers.get('X-Ion-Project')
  if (request !== serial) return requested ? sync([requested]) : undefined
  if (list.updates) {
    for (const update of list.updates) {
      const match = projects.find(p => p.id === update.project)
      const turns = match?.tasks[0]?.turns
      if (turns?.at(-1)?.id !== update.turn.id) { tag = null; return sync() }
      turns[turns.length-1] = update.turn
      match.request = update.request
    }
  } else {
    replaceProjects(list)
  }
  tag = r.headers.get('etag')
  const saveError = r.headers.get('X-Ion-Save-Error') || ''
  if ($('#saveError').textContent !== saveError) $('#saveError').textContent = saveError
  // The rejected command and its snapshot can arrive in either order.
  if (saveError && $('#notice').textContent === saveError) notice()
  if (!projects.length) {
    document.body.classList.add('first-run')
    $('#welcome h1').textContent = 'Ion'
    $('#orbit').innerHTML = '<div class="planet">' + avatar('chief') + '</div>'
    return
  }
  document.body.classList.remove('first-run')
  $('#welcome h1').textContent = 'What’s next?'
  if (requested) return choose(requested)
  if (select) return choose(...select)
  if (!project) return choose(localStorage.ionProject, sessionStorage.ionTask)
  project = projects.find(p => p.id === project.id) || projects[0]
  task = project.tasks.find(t => t.id === task?.id)
  render()
}

const departments = () => project?.departments || []
const members = id => project.bots.filter(bot => bot.departmentId === id)
const picker = mentions(input, () => [
  ...departments().map(d => ({ id:d.id, name:d.name, role:d.description, count:members(d.id).length })),
  ...(project?.bots || []),
], notice)

function choose(id, taskId, startEmpty = false) {
  voice.cancel()
  picker.close()
  if (task && task.id !== taskId && messages.taskId === task.id) {
    const open = [...messages.querySelectorAll('details[open]')].filter(el => !el.closest('.activity-group'))
    chatViews.set(task.id, {
      top:thread.scrollTop, start:messages.start,
      open:new Set(open.map(disclosureKey)),
    })
  }
  if (project && !project.recovery) {
    if (input.value.trim()) drafts.set(key(), { value: input.value, mentions:picker.snapshot(), mode, model:$('#model').value, effort:$('#effort').value })
    else drafts.delete(key())
  }
  dialog.close()
  closeDrawer()
  const previousProject = project
  if (panel && task?.id !== taskId && panel.id === 'people') showPanel()
  project = projects.find(p => p.id === id) || projects[0]
  localStorage.ionProject = project.id
  task = project.tasks.find(t => t.id === taskId)
  if (!task && project.recovery === 'read-only') task = project.tasks[0]
  if (previousProject?.id !== project.id || task?.archived || !task) {
    archived = !!task?.archived
    showPanel()
  }
  historyRequest = null
  sessionStorage.ionTask = task?.id || ''
  // Keep a pending New chat draft and its admission separate from this blank composer.
  emptyStart = false
  if (startEmpty && (drafts.has(key()) || admissions.has(key()))) emptyStart = true
  const draft = project.recovery || startEmpty ? null : drafts.get(key())
  input.value = approvedDraft() || draft?.value || ''
  picker.restore(draft?.mentions)
  selectDefaults(draft)
  notice(!project.recovery && task?.legacySession ? 'Imported history · Your next message starts a new session. Include any context you want to share.' : '')
  render(true)
  if (needsHistory()) void previousTurns()
  if (!project.request && !panel && !matchMedia('(max-width:760px)').matches) {
    if (project.recovery && task) thread.focus({preventScroll:true})
    else input.focus()
  }
}

function needsHistory() {
  return task?.hasHistory && !task.turns.length
}

function selectDefaults(draft) {
  const last = task?.turns.at(-1)
  const pins = last?.modelPinned == null ? undefined : {
    model: last.modelPinned ? last.model : '',
    effort: last.effortPinned ? last.effort : '',
  }
  selectModel(project.id, approvedDraft() ? {model:'', effort:''} : draft || pins)
  mode = draft?.mode ?? (modes[last?.access] ? last.access : 'approval')
}

function approvedDraft() {
  return project.recovery === 'approved' && !task && project.approvedPrompt
}

let retrying
const saveOwner = () => project.pendingSave ? project : projects.find(p => p.pendingSave)
$('#retrySave').onclick = async () => {
  const owner = saveOwner()
  if (!owner || retrying || project.recovery) return
  const {task,turn} = owner.pendingSave
  retrying = turn
  controls()
  try {
    await post('retry-save', {project:owner.id,task,turn})
  } catch (e) {
    if (projects.some(p => p.id === owner.id && p.pendingSave?.turn === turn)) failure(e)
  } finally {
    try { await sync() } catch (e) { failure(e) }
    retrying = null
    controls()
  }
}

function controls() {
  if (!project) return
  const active = working(task)
  const waiting = !project.request && projects.find(p => p.request)
  const other = !active && running()
  const jump = $('#waiting')
  jump.hidden = !waiting
  if (waiting) {
    jump.textContent = 'Needs input · ' + waiting.name
    jump.onclick = () => choose(waiting.id, waiting.tasks.find(working)?.id)
  }
  $('#busy').hidden = !other
  if (other) {
    $('#busy').textContent = (project.request ? 'Needs input · ' : 'Running · ') + other.title
    $('#busy').dataset.task = other.id
  }
  const send = $('#send')
  $('#stop').disabled = !!pending
  send.formNoValidate = !!active
  const draft = approvedDraft()
  const restricted = !!project.recovery
  const owner = !restricted && saveOwner()
  const retry = $('#retrySave')
  retry.hidden = !owner
  retry.disabled = !!retrying
  const chat = owner && owner.tasks.find(t => t.id === owner.pendingSave.task)
  const label = owner ? (retrying === owner.pendingSave.turn ? 'Saving' : 'Unsaved reply') + ' · ' +
    (owner === project ? '' : owner.name + ' · ') + (chat?.title || 'Chat') : ''
  if ($('#saveTarget').textContent !== label) $('#saveTarget').textContent = label
  const allowed = draft && input.value === draft && mode === 'approval' && $('#model').value && $('#effort').value
  $('#model').disabled = $('#effort').disabled = !!active || needsHistory() || !ready() || (restricted && !draft)
  const overLimit = input.value.length > input.maxLength
  send.disabled = !!pending || needsHistory() || !!other || (!active && (overLimit || !!owner || !ready() || !input.value.trim() || (restricted && !allowed)))
  send.classList.toggle('running', active)
  send.setAttribute('aria-label', active ? 'Stop task' : 'Send')
  replace(send, active ? icon('player-stop') : icon('arrow-up'))
  input.readOnly = restricted
  $('#dictate').disabled = !!pending || restricted
  if (restricted || $('#composer').hidden) voice.cancel()
  input.placeholder = restricted ? 'Read-only' : (task ? 'Reply to ' : 'Message ') + chief.name
  input.setAttribute('aria-label','Message ' + chief.name)
  ionControls(restricted)
  const status = $('#recoveryStatus')
  status.hidden = !restricted && !overLimit
  if (overLimit) replace(status,'Draft kept in full. Split it into messages of up to 32,000 characters before sending.')
  if (restricted) {
    const message = draft && !ready() ? 'The approved prompt cannot be sent while the model connection is unavailable.'
      : draft ? 'Select a model and effort to send the approved prompt once.'
      : project.recovery === 'approved' ? 'Read-only chat. Choose New chat to send the approved prompt once.'
      : 'Read-only. Sending and editing are disabled.'
    replace(status,'Recovered history · ' + message)
    $('#setup').hidden = true
    $('#setup').disabled = true
  }
  replace($('#access'), icon(modes[mode][0]) + modes[mode][1] + icon('chevron-down'))
  $('#access').title = project && skipMemory.has(key()) ? memoryLabel(project) + ' skipped for this request' : 'Task access'
  $('#access').disabled = restricted || !!active || !!needsHistory()
  $('#add-team [data-action="add"]').disabled = $('#add-team [data-action="add-department"]').disabled = restricted || !!running()
  $('#composer [data-action="mention"]').disabled = restricted || (!project.bots.length && !departments().length)
}

function botButtons(container, scope, bots, update) {
  if (container.scope !== scope) {
    container.querySelectorAll('button').forEach(button => button.remove())
    container.scope = scope
  }
  const existing = new Map([...container.querySelectorAll('button')].map(button => [button.botId, button]))
  for (const bot of bots) {
    const id = bot.botId ?? bot.id
    const button = existing.get(id) ?? document.createElement('button')
    button.botId = id
    update(button, bot)
    if (!button.parentNode) container.append(button)
    existing.delete(id)
  }
  for (const button of existing.values()) button.remove()
}

const messages = $('#messages'), older = $('#older')
// Keep only viewing state, never a second copy of the message bodies.
const chatViews = new Map()
function disclosureKey(el) {
  const parent = el.closest('details[id]')
  return JSON.stringify([el.closest('article').turnId, parent?.id, el.dataset.fold || el.className, el.callId])
}
function restoreDisclosures(view) {
  for (const panel of messages.querySelectorAll('details')) {
    if (!panel.closest('.activity-group')) panel.open = view.open.has(disclosureKey(panel))
  }
  thread.scrollTop = view.top
}
const mainFold = '.activity-group > details'
const sticky = new ResizeObserver(entries => {
  for (const {target,borderBoxSize} of entries)
    target.closest('.activity-group')?.style.setProperty('--fold-top',borderBoxSize[0].blockSize + 'px')
})
messages.addEventListener('toggle',event => {
  const fold = event.target
  if (!fold.matches(mainFold)) return
  const summary = fold.firstElementChild
  if (fold.open) sticky.observe(summary)
  else sticky.unobserve(summary)
},true)
// Only explicit summary activation should reveal more of the thread. Restoring
// a chat or updating a streaming report must keep the reader's position.
messages.addEventListener('click',event => {
  const summary = event.target.closest('details > summary')
  if (!summary || event.target.closest('button')) return
  const fold = summary.parentElement
  const wasOpen = fold.open
  const top = summary.getBoundingClientRect().top
  const viewport = thread.getBoundingClientRect()
  if (top >= viewport.bottom || summary.getBoundingClientRect().bottom <= viewport.top) return
  requestAnimationFrame(() => {
    if (!summary.isConnected || wasOpen === fold.open || !summary.getClientRects().length) return
    const box = summary.getBoundingClientRect()
    if (wasOpen) {
      // A closed sticky header returns to its original position.
      if (box.top < top - 1) thread.scrollTop += box.top - top
      return
    }
    const bounds = thread.getBoundingClientRect()
    const inset = parseFloat(getComputedStyle(summary).top) || 0
    const room = Math.max(0,box.top - bounds.top - inset)
    const content = fold.matches(mainFold) ? fold.parentElement : fold
    const preview = Math.min(content.getBoundingClientRect().bottom, box.top + Math.min(210,bounds.height * .65))
    const shift = Math.min(room,preview - bounds.bottom + 8)
    if (shift > 1) thread.scrollTop += shift
  })
})
messages.addEventListener('keydown',event => {
  if (event.key !== 'Escape' || event.defaultPrevented) return
  const fold = event.target.closest('details[open]')
  if (!fold) return
  event.preventDefault()
  event.stopPropagation()
  fold.open = false
  fold.firstElementChild.focus({preventScroll:true})
  fold.firstElementChild.scrollIntoView({block:'nearest'})
})
function fitPrompt(bubble) {
  const text = bubble.querySelector('.prompt-text')
  const fold = bubble.querySelector('details')
  if (!text.clientWidth) return
  const long = text.scrollHeight > 4 * parseFloat(getComputedStyle(text).lineHeight) + 1
  if (long && !fold) {
    const details = document.createElement('details')
    details.className = 'prompt-fold'
    details.innerHTML = `<summary>${icon('chevron-down')}</summary>`
    details.firstElementChild.prepend(text)
    bubble.append(details)
  } else if (!long && fold) fold.replaceWith(text)
}
let promptWidth
new ResizeObserver(([entry]) => {
  if (entry.contentRect.width === promptWidth) return
  promptWidth = entry.contentRect.width
  messages.querySelectorAll('article > .question').forEach(fitPrompt)
}).observe(messages)

const historyBatch = 10
let historyRequest
async function previousTurns() {
  if (!task || historyRequest) return
  if (!messages.start) {
    const selected = task, initial = needsHistory(), before = task.before
    if (!initial && before == null) return
    const request = historyRequest = post('history',{task:selected.id,before})
    older.setAttribute('aria-disabled','true')
    older.textContent = 'Loading messages…'
    try {
      const page = await request
      if (historyRequest !== request || task !== selected || before !== task.before || initial !== needsHistory()) return
      task.before = page.before
      task.turns.unshift(...page.turns)
      if (initial) {
        task.hasHistory = !!task.turns.length
        selectDefaults(drafts.get(key()))
        return render(true)
      }
      messages.start = page.turns.length
    } catch (e) {
      if (historyRequest === request && task === selected) failure(e)
      return
    } finally {
      if (historyRequest === request) {
        historyRequest = null
        older.removeAttribute('aria-disabled')
        older.textContent = needsHistory() ? 'Retry loading messages' : 'Earlier messages'
      }
    }
  }
  const anchor = messages.firstElementChild
  const top = anchor.getBoundingClientRect().top
  messages.start = Math.max(0, messages.start - historyBatch)
  render(false,true)
  thread.scrollTop += anchor.getBoundingClientRect().top - top
}
older.onclick = previousTurns
let lastScrollTop = 0
thread.addEventListener('scroll', () => {
  const upward = thread.scrollTop < lastScrollTop
  lastScrollTop = thread.scrollTop
  if (upward && thread.scrollTop < 120 && thread.scrollHeight > thread.clientHeight && !older.hidden && !needsHistory()) previousTurns()
})

function modelName(model) {
  return model?.replace(/^gpt-/, 'GPT-').replace(/^(GPT-[\d.]+-)([a-z])/, (_, prefix, initial) => prefix + initial.toUpperCase())
}

function selectionDetails(item, turn) {
  const legacy = turn && item.model == null && item.modelPinned == null
  const record = legacy ? turn : item
  const pending = !turn && item.status === 'working' && !item.modelReason && item.modelPinned != null
  const name = modelName(record.model) || (pending ? 'Selecting…' : 'Not recorded')
  const level = record.effort ? effortLabel(record.effort) : ''
  return { legacy, record, pending, name, level }
}

function modelDetails(item, turn) {
  const { legacy, pending, name, level } = selectionDetails(item, turn)
  const grant = item.grant && 'Full access ' + item.grant.toLowerCase()
  const label = [legacy && 'Turn', name, level, grant].filter(Boolean).join(' · ')
  if (pending) return `<small class="meta">${esc(label)}</small>`
  const why = legacy ? 'Turn settings' : 'Why this model and effort?'
  return `<button class="meta" data-action="why" aria-haspopup="dialog" title="${why}" aria-label="${esc(label)} · ${why}">${esc(label)}</button>`
}

function replyTools(turn) {
  const model = modelDetails(turn)
  if (turn.status === 'working') return model
  const copy = turn.text ? '<button type="button" data-reply-action="copy" aria-label="Copy reply" title="Copy reply">' + icon('copy') + '</button>' : ''
  const retry = !project.recovery && !turn.unsaved && !turn.effectState && turn.error !== 'account_unverified'
    ? '<button type="button" data-reply-action="retry" aria-label="Retry" title="Review prompt before sending again">' + icon('rotate-clockwise') + '</button>' : ''
  return model + copy + retry
}

messages.addEventListener('click', async event => {
  const control = event.target.closest('button[data-reply-action]')
  if (!control) return
  const turn = control.closest('article').turn
  if (control.dataset.replyAction === 'copy') {
    try {
      await navigator.clipboard.writeText(turn.text)
    } catch {
      // Some desktop webviews expose only the synchronous copy command.
      const copy = e => {
        e.clipboardData.setData('text/plain',turn.text)
        e.preventDefault()
      }
      document.addEventListener('copy',copy)
      try {
        if (!document.execCommand('copy')) return notice('Could not copy the reply.')
      } finally { document.removeEventListener('copy',copy) }
    }
    control.innerHTML = icon('check')
    control.setAttribute('aria-label','Copied')
    setTimeout(() => {
      control.innerHTML = icon('copy')
      control.setAttribute('aria-label','Copy reply')
    },1500)
    return
  }
  if (project.recovery || task?.archived || pending || running() || saveOwner() || input.readOnly || input.closest('[hidden]'))
    return notice('Retry is unavailable in this chat right now.')
  if (input.value || picker.snapshot().length) {
    notice('Finish or clear your draft before retrying.')
    input.focus()
    return
  }
  if (turn.prompt.length > input.maxLength) return notice('This prompt is too long to retry.')
  input.value = turn.prompt
  input.dispatchEvent(new Event('input',{bubbles:true}))
  input.focus()
  notice('Review the prompt and recipients before sending.')
})

function explainModel(el) {
  const turn = el.closest('article').turn
  const job = el.closest('details')?.job
  const { legacy, record, name, level } = selectionDetails(job || turn, job && turn)
  function row(title, value, reason, pinned) {
    const source = pinned == null ? '' : pinned ? 'Manual' : 'Auto'
    return `<div><dt>${title}${source ? ' · ' + source : ''}</dt><dd>${esc(value)}</dd>${reason ? `<dd>${esc(reason)}</dd>` : ''}</div>`
  }
  const note = legacy ? 'Only the turn settings were recorded.' :
    !record.modelReason && !record.effortReason ? 'No selection reasons were recorded.' : ''
  const editable = job && (job.temporary ? running()?.turns.at(-1)?.id === turn.id : project.bots.some(b => b.id === job.botId))
  modal(legacy ? 'Turn settings' : (job ? esc(job.name) : 'Ion') + ' · Model and effort',
    `<dl class="model-details">${row('Model', name, record.modelReason, record.modelPinned)}
    ${row('Reasoning effort', level || (record.model && record.effort === '' ? 'Not applicable' : 'Not recorded'), record.effortReason, record.effortPinned)}</dl>
    ${note ? `<small>${note}</small>` : ''}
    ${editable ? `<button data-action="routing" data-target="${esc(job.botId)}" data-turn="${job.temporary ? esc(turn.id) : ''}">Model settings</button>` : ''}`)
}

const reviewLabels = new Map([['pass', 'Verified'], ['stage', 'Stage verified'], ['changes', 'Needs changes'], ['incomplete', 'Unverified']])

function jobFace(job) {
  if (job.review && job.reviewState === 'changes') return 'failed'
  if (job.review && job.reviewState === 'incomplete') return 'stopped'
  return job.status
}

function reviewPreview(job) {
  const findings = job.openFindings
  const issue = findings?.find(f => f.impact) ?? findings?.[0]
  return (issue?.finding || job.reviewSummary || '').replace(/\[([^\]]+)\]\([^)]+\)/g,'$1')
}

function isConsulting(turn, job) {
  return turn.status === 'working' && turn.exchanges?.some(e=>e.peerJob === job.id && e.status === 'working')
}

function currentWork(turn) {
  const active = turn.jobs.filter(j=>j.status === 'working')
  if (!active.length) return ''
  const job = active[0]
  const files = active.flatMap(j=>j.editFiles || [])
  if (active.length > 1) {
    const names = active.length === 2 ? active.map(j=>j.name).join(' and ') : active.length + ' teammates'
    return names + (files.length ? ' editing ' + files.length + ' files' : ' working')
  }
  if (job.review) {
    const outputs = job.changes?.outputs
    const changed = outputs ? [...outputs.added,...outputs.changed,...outputs.deleted] : []
    const subject = changed.length === 1 ? changed[0] : changed.length ? changed.length + ' files' : 'changes'
    return job.name + ' reviewing ' + subject
  }
  if (files.length) return job.name + ' editing ' + (files.length === 1 ? files[0] : files.length + ' files')
  const assignment = job.prompt.trim().split(/[.?!](?:\s|$)|\n/)[0]
  return job.name + ' · ' + (assignment.length > 54 ? assignment.slice(0,51).trimEnd() + '…' : assignment)
}

function collaborationStatus(panel, turn, review, request) {
  const working = turn.status === 'working'
  const limit = turn.resources?.maxAgents
  const count = new Set(turn.jobs.map(job=>job.botId).filter(Boolean)).size
  const actions = [turn,...turn.jobs].reduce((n,item) => n + (item.activity?.length || 0),0)
  const quality = working ? null : turn.quality
  const state = quality?.state || turn.reviewState || (review?.superseded ? undefined : review?.reviewState)
  const current = working && !request ? currentWork(turn) : ''
  const unresolved = state === 'changes' || state === 'incomplete'
  const finding = unresolved && review && ['changes','incomplete'].includes(review.reviewState) && reviewPreview(review)
  const incomplete = turn.status === 'partial' || state === 'incomplete' || !!quality?.issue
  const verdict = incomplete ? 'Incomplete' : unresolved || state === 'stage' || (state === 'pass' && turn.status === 'done')
    ? reviewLabels.get(state) : ''
  const label = count ? count + (count === 1 ? ' teammate' : ' teammates') : ''
  const total = actions ? actions + (actions === 1 ? ' action' : ' actions') : ''
  panel.hidden = !turn.activityAfter && !working && !turn.jobs.length && !actions && !turn.exchanges?.length && !panel.querySelector(':scope > .progress').childElementCount && !panel.querySelector('.quality') && !verdict && !turn.dispatchError && !quality?.issue
  const outcome = verdict ? `<strong class="review-state ${incomplete ? 'incomplete' : state}">${verdict}</strong>` : ''
  const seconds = Math.round((turn.endedAt - turn.startedAt) / 1000)
  const duration = seconds >= 0 ? (seconds >= 60 ? Math.floor(seconds/60) + 'm ' : '') + seconds%60 + 's' : ''
  const summary = panel.firstElementChild
  summary.firstElementChild.hidden = !working
  summary.children[2].title = limit && count ? count + ' of ' + limit + ' teammates assigned' : ''
  const failed = quality?.checks?.find(c=>c.status !== 'passed')
  const issue = quality?.issue || (!finding && incomplete && failed && failed.name)
  const issues = [...new Set([finding,issue,turn.dispatchError].filter(text => text && text !== turn.error))]
  const waiting = working && !request && !count && !actions && !turn.text
  summary.classList.toggle('starting', waiting)
  const headline = ['Activity',label,total,working && request && 'Needs input',current,
    waiting && (turn.startedAt ? 'Waiting for first reply' : 'Choosing a model')].filter(Boolean).map(esc)
  replace(summary.children[2], [...headline,outcome,duration].filter(Boolean).join(' · ') +
    issues.map(text => `<small class="error">${esc(text)}</small>`).join(''))
}

function showTeamRecord(panel, turn) {
  const history = panel.querySelector(':scope > .team-conversations')
  const exchanges = turn.exchanges || []
  panel.parentElement.hidden = panel.hidden && !exchanges.length
  history.hidden = !exchanges.length
  if (!exchanges.length) return
  replace(history.firstElementChild, `Team conversations · ${exchanges.length}${icon('chevron-down')}`)
  const kinds = new Map([['peer','Consultation'],['help','Help request'],['finding','Finding']])
  exchanges.forEach((entry,index) => {
    let item = history.children[index + 1]
    if (!item) {
      item = document.createElement('details')
      item.className = 'exchange'
      item.dataset.fold = 'exchange-' + index
      item.innerHTML = '<summary></summary><div></div>'
      history.append(item)
    }
    const time = entry.at ? new Date(entry.at).toLocaleTimeString([], {hour:'2-digit', minute:'2-digit'}) : ''
    const kind = kinds.get(entry.kind) || 'Message'
    const meta = [entry.status,entry.model,entry.effort,time].filter(Boolean).join(' · ')
    const [first,second] = entry.kind === 'finding' ? ['Source','Finding'] :
      entry.kind === 'help' ? ['Request',entry.status === 'resolved' ? 'Resolution' : 'Assigned to'] : ['Question','Answer']
    const line = (label, text) => text ? `<p><b>${label}</b> · ${esc(text)}</p>` : ''
    replace(item.firstElementChild, `<strong>${esc(entry.from)} → ${esc(entry.to)}</strong><small>${kind}</small>${icon('chevron-down')}`)
    const body = item.lastElementChild
    if (!getSelection().isCollapsed && getSelection().containsNode(body,true)) deferred = true
    else replace(body, `<small>${esc(meta)}</small>${line(first,entry.question)}${line(second,entry.answer)}`)
  })
}

function showQuality(panel, turn) {
  const quality = turn.quality
  if (!quality || turn.status === 'working') return
  const { mode, state, checks = [], criteria = [], reviews = 0, notes = [], stages = [] } = quality
  const counts = []
  if (checks.length) {
    const passed = checks.filter(c => c.status === 'passed').length
    counts.push(`${passed} of ${checks.length} ${checks.length === 1 ? 'check' : 'checks'} passed`)
  }
  const intermediate = stages.length && state === 'completed'
  if (!intermediate && mode === 'independent' && reviews) counts.push(reviews + ' independent ' + (reviews === 1 ? 'review' : 'reviews'))
  if (intermediate) counts.push(stages.length + (stages.length === 1 ? ' stage reviewed' : ' stages reviewed'))
  if (!counts.length && criteria.length) counts.push(criteria.length + (criteria.length === 1 ? ' criterion' : ' criteria'))
  if (!counts.length && !notes.length && !stages.length) return
  const details = document.createElement('details')
  details.className = 'quality'
  const section = (title, items) => items.length ? `<strong>${title}</strong><ul>${items.map(item => `<li>${esc(item)}</li>`).join('')}</ul>` : ''
  const evidence = checks.map(c => `${c.status === 'passed' ? 'Passed' : c.status === 'failed' ? 'Failed' : 'Unverified'}${c.reused ? ' (reused)' : ''} · ${c.name}`)
  const method = intermediate && mode === 'independent' ? 'Stage review only' : mode === 'independent' ? 'Independent review' : mode === 'routine' ? 'Routine check' : mode === 'team' ? 'Team checks' : mode === 'self' ? 'Ion checks' : 'Direct response'
  details.innerHTML = `<summary>${counts.join(' · ') || 'Quality notes'}${icon('chevron-down')}</summary>
    <div>${method} · ${state === 'completed' ? 'Completed' : reviewLabels.get(state) || 'Unverified'}
    ${section('Intermediate reviews', stages.map(s => [s.name,s.stage,s.summary].filter(Boolean).join(' · ')))}
    ${section('Criteria', criteria)}${section('Checks', evidence)}${section('Notes', notes)}</div>`
  panel.firstElementChild.after(details)
}

function showReport(details) {
  const job = details.job
  if (job.regression) {
    const { passed, total, failed = [], unverified = [], reused } = job.regression
    let checks = details.querySelector('.regression')
    if (!checks) {
      checks = document.createElement('section')
      checks.className = 'assignment regression'
      checks.setAttribute('aria-label', 'Regression checks')
      details.querySelector('.assignment').after(checks)
    }
    const names = (label, items) => items.map(name => `<div>${label} · ${esc(name)}</div>`).join('')
    replace(checks, `<strong>${passed} of ${total} regression checks passed</strong>${reused ? ' · Reused results' : ''}${names('Failed', failed)}${names('Unverified', unverified)}`)
  }
  historyFor(details,job)
  answer(details.lastElementChild,job)
}

const teamStatus = [
  ['Idle', 'M20.7 14.2A9 9 0 0 1 9.8 3.3a9 9 0 1 0 10.9 10.9Z'],
  ['Queued', 'M5 3h14M5 21h14M7 3v3c0 3 3 4 5 6s5 3 5 6v3M17 3v3c0 3-3 4-5 6s-5 3-5 6v3'],
  ['Working', 'M12 3a9 9 0 0 1 9 9'],
  ['Waiting', 'M12 3a9 9 0 1 1 0 18 9 9 0 1 1 0-18ZM12 7.5v5M12 16.4v.1'],
].map(([label,path]) => `<svg class="team-status" role="img" aria-label="${label}" data-status="${label}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${label === 'Working' ? '<circle cx="12" cy="12" r="9" opacity=".22"/>' : ''}<path d="${path}"/></svg>`)
const groupVisibility = new Map()
let archived = false
const narrowPanel = matchMedia('(max-width:1090px)')
let panel
function panelLayout() {
  const overlay = !!panel && (narrowPanel.matches || panel.classList.contains('expanded'))
  $('#panel-shade').hidden = !overlay
  $('main').inert = overlay || document.body.classList.contains('drawer')
  $('#sidebar').inert = overlay
  if (overlay && !panel.contains(document.activeElement)) panel.querySelector('button').focus()
}
narrowPanel.addEventListener('change', () => { if (panel) panelLayout() })
function updateExpand(button,expanded) {
  const title = button.closest('.inspector').querySelector('h2').textContent
  button.setAttribute('aria-pressed',String(expanded))
  button.title = (expanded ? 'Restore ' : 'Expand ') + title
  button.setAttribute('aria-label',button.title)
}

function openInspector(view,department) {
  if (view==='customize') return profile.open()
  updateExpand(panel.querySelector('[data-action^=expand-]'),false)
  if (view==='people') return renderTeam(running()?.turns.at(-1))
  mountKnowledge(department)
}

function mountKnowledge(department='') {
  const root = document.createElement('section')
  root.id = 'notes-memory'
  root.dataset.notes = ''
  root.setAttribute('aria-label','Project notes')
  root.busy = !!(running() || project.pendingSave)
  root.roster = departments()
  panel.append(root)
  loadMemory(root,project,post,esc,department)
}

function clearKnowledge() {
  const root = $('#notes-memory')
  root.dispatchEvent(new Event('memoryclose'))
  root.remove()
}

function closeInspector(prior) {
  if (prior.id==='customize') profile.cancel()
  if (prior.id==='knowledge') clearKnowledge()
  prior.hidden = true
  prior.classList.remove('expanded')
  $('[data-view=' + prior.id + ']').setAttribute('aria-expanded','false')
}

function showPanel(view,department='') {
  if (view) voice.cancel()
  const prior = panel
  if (!view && !prior) return
  const bottom = thread.scrollHeight - thread.scrollTop - thread.clientHeight < 4
  if (prior) closeInspector(prior)
  panel = view ? $('#' + view) : null
  if (panel) {
    closeDrawer()
    openInspector(view,department)
    panel.hidden = false
    $('[data-view=' + view + ']').setAttribute('aria-expanded','true')
  }
  panelLayout()
  if (bottom) thread.scrollTop = thread.scrollHeight
  if (panel) panel.querySelector('[data-action=close-panel]').focus({preventScroll:true})
  else {
    chief.name = profile.current().name
    updateMascot(running()?.turns.at(-1))
    controls()
    $('[data-view=' + prior.id + ']')?.focus({preventScroll:true})
  }
}

function renderInspectors(turn) {
  renderTeam(turn)
  if (panel?.id!=='knowledge') return
  const root = $('#notes-memory')
  const groups = departments()
  if (root.roster !== groups && (groups.length!==root.roster.length || groups.some((d,i)=>d.id!==root.roster[i].id || d.name!==root.roster[i].name))) {
    clearKnowledge()
    return mountKnowledge()
  }
  root.roster = groups
  const busy = !!(turn || project.pendingSave)
  if (busy === root.busy) return
  root.busy = busy
  root.dispatchEvent(new Event('memoryrefresh'))
}

function renderChats() {
  const list = $('#tasks')
  const rows = chats => chats.map(t => `<div class="chat">${taskRow(t)}<button ${project.recovery ? 'disabled ' : ''}data-manage="${t.id}" aria-label="Manage ${esc(t.title)}">${icon('dots')}</button></div>`).join('')
  const pinned = [], recent = []
  for (const t of project.tasks) if (!!t.archived === archived) (t.pinned ? pinned : recent).push(t)
  const more = (archived ? project.moreArchived : project.moreActive)
    ? '<button data-action="more-chats">Load more ' + (archived ? 'archived ' : '') + 'chats</button>' : ''
  const focus = list.contains(document.activeElement) && document.activeElement.dataset
  const today = new Date()
  today.setHours(0,0,0,0)
  const yesterday = new Date(today)
  yesterday.setDate(today.getDate()-1)
  const groups = {Today:[], Yesterday:[], Earlier:[]}
  for (const t of recent) {
    const at = t.turns.at(-1)?.at ?? t.lastActivityAt
    groups[at >= today ? 'Today' : at >= yesterday ? 'Yesterday' : 'Earlier'].push(t)
  }
  const dated = Object.entries(groups).map(([label,chats]) =>
    chats.length ? '<h2>' + label + '</h2>' + rows(chats) : '').join('')
  replace(list, (pinned.length ? '<h2>Pinned</h2>' + rows(pinned) : '') +
    (archived ? '<h2>Archived</h2>' + rows(recent) : dated) + more)
  if (focus) {
    const [key,value] = Object.entries(focus)[0]
    list.querySelector(`[data-${key}="${CSS.escape(value)}"]`)?.focus({preventScroll:true})
  }
  $('#archive').hidden = !archived && !project.moreArchived && !project.tasks.some(t => t.archived)
  replace($('#archive'), archived ? icon('chevron-down') + 'All chats' : icon('archive') + 'Archived')
}

function teamRoster(turn) {
  const temps = [...new Map((turn?.jobs || []).filter(j => j.temporary).map(j => [j.botId,j])).values()]
  const groups = [...departments(), ...new Map(temps.filter(j => j.department?.temporary)
    .map(j => [j.department.id,j.department])).values()]
  const groupKey = d => project.id + ':' + (d.temporary ? turn.id + ':' : '') + d.id
  return {groups, roster:[...project.bots,...temps], groupKey}
}

// Department attribution is a snapshot of the assignment, not today's roster.
function departmentProgress(turn) {
  const jobs = turn?.jobs || []
  const details = new Map()
  for (const job of jobs) {
    const dependencies = (Array.isArray(job.dependsOn) ? job.dependsOn : []).map(id =>
      jobs.find(j => j.operationId === job.operationId && j.botId === id))
    const waiting = dependencies.filter(j => j?.status !== 'done')
    const blocked = job.status === 'queued' && waiting.length > 0 ||
      job.status === 'working' && turn.exchanges?.some(e => e.job === job.id && e.kind === 'help' && e.status === 'pending')
    let state = job.status
    if (blocked || state === 'waiting' || state === 'blocked') state = 'blocked'
    else if (state === 'working' && job.review) state = 'reviewing'
    else if (state === 'done' && job.review) {
      if (job.superseded) state = 'superseded'
      else if (job.reviewState === 'pass') state = job.stage ? 'stage verified' : 'review passed'
      else state = job.reviewState === 'changes' ? 'needs changes' : 'unverified'
    } else if (!['working','queued','done','failed','skipped','stopped','staged'].includes(state)) state = 'unknown'
    const names = (job.status === 'queued' ? waiting : dependencies).map(j => j?.name || 'missing task')
    const dependency = names.length ? (job.status === 'queued' ? 'Waiting for ' : 'Depends on ') + names.join(', ') : ''
    details.set(job,{state,dependency})
  }
  return details
}

function renderTeam(turn) {
  const team = $('#team')
  const chat = turn ? running() : task
  const latest = turn || chat?.turns.at(-1)
  const progress = departmentProgress(latest)
  const jobs = turn?.jobs || []
  const { groups, roster, groupKey } = teamRoster(turn)
  const states = new Map()
  const assignments = new Map()
  for (const j of jobs) {
    const waiting = project.request?.bot === j.name + (j.temporary ? ' (temporary)' : '')
    if (waiting && j.status === 'working') progress.get(j).state = 'waiting for input'
    const state = (j.status === 'working' || isConsulting(turn,j)) ? (waiting ? 3 : 2) : j.status === 'queued' ? 1 : 0
    if (state && state >= (states.get(j.botId) || 0)) {
      assignments.set(j.botId,j)
      states.set(j.botId,state)
    }
  }
  states.set(chief.id, !turn ? 0 : project.request ? 3 : 2)
  const live = $('#live-team')
  if (live) live.hidden = !turn
  if (turn && live) {
    const busy = jobs.filter(j => j.status === 'working' || isConsulting(turn,j))
    const first = busy.find(j => states.get(j.botId) === 3) || busy[0]
    const shared = !project.request && busy.length > 1
    const teamCount = new Set(busy.map(j=>j.department?.id).filter(Boolean)).size
    const caption = !shared ? first?.name || 'Ion' : busy.length === 2 ? busy.map(j=>j.name).join(' & ') : busy.length + ' teammates'
    const location = shared && teamCount > 1 ? teamCount + ' departments' : first?.department?.name
    live.group = first?.department && groupKey(first.department)
    replace(live, face(first?.kind || 'chief', project.request ? 'waiting' : 'working') +
      `<span>${esc(caption)}${location ? '<small>' + esc(location) + '</small>' : ''}</span>` +
      teamStatus[states.get(chief.id)])
  }
  const statusOf = b => states.get(b.botId || b.id) || 0
  const people = assignments.size && !project.request ? roster : [chief,...roster]
  // Only show past work from this turn. Never replace a live job with a later queued or finished one.
  for (const job of latest?.jobs || []) {
    if (!states.has(job.botId)) assignments.set(job.botId,job)
  }
  const counts = [0,0,0,0]
  for (const b of people) counts[statusOf(b)]++
  const summary = ['idle','queued','working','waiting']
    .map((label,i) => counts[i] ? counts[i] + ' ' + label : '').filter(Boolean).reverse().join(' · ')
  const summaryLabel = $('#team-summary')
  if (summaryLabel && summaryLabel.textContent !== summary) summaryLabel.textContent = summary
  const name = (entry,temporary) => `<span title="${esc(entry.name)}">${esc(entry.name)}${temporary ? '<small class="temporary">Temporary</small>' : ''}</span>`
  const detail = (job,status) => {
    if (!status) return ''
    if (status === 3) return 'Waiting for input'
    if (status === 1) return 'Queued'
    if (!job) return chat?.title || 'Working'
    if (isConsulting(turn,job)) return 'Consulting'
    if (job.review) return 'Reviewing changes'
    if (job.editFiles?.length) return 'Editing files'
    return 'Working'
  }
  const taskLink = (job,label,owner) => {
    const preview = job.prompt?.trim().slice(0,240).replace(/\s+/g,' ') || 'Open report'
    return `<button class="team-task" data-report="${esc(job.id)}" data-chat="${esc(chat.id)}"
      aria-label="Open ${esc(job.name)} report · ${esc(label)} · ${esc(preview)}"><span>${owner ? esc(owner)+' · ' : ''}${esc(preview)}</span>${icon('chevron-down')}</button>`
  }
  const person = b => {
    const status = statusOf(b)
    const attr = b.temporary ? `data-live-report="${esc(b.id)}"` : `data-bot="${esc(b.id)}"`
    const assigned = assignments.get(b.botId || b.id)
    const priorGroup = assigned?.department?.id || assigned?.departmentId
    const job = priorGroup && priorGroup !== groupOf(b) && groups.some(d => d.id === priorGroup) ? null : assigned
    const info = progress.get(job)
    const subtitle = status === 3 ? 'Waiting for input' : info?.dependency || (info?.state === 'blocked' ? 'Blocked' : detail(job,status))
    const row = `<button class="bot" ${attr} data-kind="${esc(b.kind)}">${face(b.kind,['sleeping','idle','working','waiting'][status])}<span class="team-person">${name(b,b.temporary && !b.department)}${subtitle ? '<small>' + esc(subtitle) + '</small>' : ''}</span>${teamStatus[status]}</button>`
    if (!job) return row
    return row + taskLink(job,info.state,status ? '' : 'Last task · '+info.state)
  }
  const groupOf = b => b.temporary ? b.department?.id : b.departmentId
  const working = [], idle = []
  for (const b of people) {
    if (!groups.some(d => d.id === groupOf(b))) (statusOf(b) ? working : idle).push(person(b))
  }
  for (const d of groups) {
    const members = roster.filter(b => groupOf(b) === d.id)
    const tasks = (latest?.jobs || []).filter(j => (j.department?.id || j.departmentId) === d.id)
    const totals = new Map()
    const extra = []
    for (const job of tasks) {
      const {state,dependency} = progress.get(job)
      totals.set(state,(totals.get(state) || 0)+1)
      if (!members.some(b => assignments.get(b.botId || b.id) === job))
        extra.push(taskLink(job,state,[job.name,state,dependency].filter(Boolean).join(' · ')))
    }
    const counts = [...totals].map(([label,n]) => n+' '+label).join(' · ')
    const monitor = counts ? `<small class="department-progress">${esc(counts)}</small>` : ''
    const memory = !d.temporary && !project.recovery && project.departmentMemory != null ?
      `<button data-memory-department="${esc(d.id)}" aria-label="Memory for ${esc(d.name)}" title="Department memory">Memory</button>` : ''
    const active = members.some(statusOf)
    const key = groupKey(d), open = groupVisibility.get(key) ?? active
    const cluster = members.slice(0,3).map(b => avatar(b.kind,'done')).join('') || icon('folder')
    const rows = active ? working : idle
    rows.push(`<div class="department"><div>
      <button data-group="${esc(key)}" aria-expanded="${open}" aria-description="Department · ${members.length} members"><i class="cluster" aria-hidden="true">${cluster}</i><span class="department-name">${name(d,d.temporary)}${monitor}</span><small class="member-count" aria-hidden="true">${members.length}</small>${icon('chevron-down')}</button>
      ${memory}
      <button data-department="${esc(d.id)}" aria-label="${turn ? 'Settings for' : 'Edit'} ${esc(d.name)} department">${icon('edit')}</button>
    </div><div ${open ? '' : 'hidden'}>${extra.join('')}${members.map(person).join('')}</div></div>`)
  }
  const section = (label,rows) => rows.length ? '<h2>' + label + '</h2>' + rows.join('') : ''
  const unknown = latest?.effectState === 'pending' || latest?.effectState === 'retained'
  const html = (unknown ? '<p class="team-unknown">Last turn · Effect outcome unknown</p>' : '') +
    section('Working',working) + section('Idle',idle)
  if (team.source === html) return
  const focus = team.contains(document.activeElement) && document.activeElement.dataset
  // Keep the arc in phase when roster changes replace the sidebar nodes.
  team.style.setProperty('--arc-delay', '-' + (performance.now() % 1000) + 'ms')
  replace(team,html)
  if (project.recovery) for (const button of team.querySelectorAll('[data-bot],[data-department]')) button.disabled = true
  if (focus) {
    const [key,value] = Object.entries(focus)[0]
    const button = [...team.querySelectorAll('button')].find(el => el.dataset[key] === value)
    button?.focus({preventScroll:true})
  }
}

function updateMascot(turn) {
  const mood = project.request ? 'waiting' : turn ? 'working' : 'done'
  const mascot = $('#mascot')
  if (mascot.dataset.mood !== mood) {
    mascot.dataset.mood = mood
    mascot.innerHTML = avatar('chief',mood)
  }
  const name = $('#ion-name')
  const label = chief.name === 'Ion' ? 'ion' : chief.name
  if (name.textContent !== label) {
    name.textContent = label
    name.title = label
    name.classList.toggle('long',label.length > 6)
  }
  mascot.setAttribute('aria-label',chief.name + (turn ? project.request ? ' · Needs input' : ' · Working' : ''))
}

function liftIon(from, start) {
  if (still.matches || document.documentElement.hasAttribute('data-static')) return
  const mascot = $('#mascot')
  const composer = $('#composer')
  const to = mascot.querySelector('svg > .chief-body').getBoundingClientRect()
  const end = composer.getBoundingClientRect()
  if (!from.width || !to.width || !start.width || !end.width) return
  const x = from.left + from.width / 2 - to.left - to.width / 2
  const y = from.top + from.height / 2 - to.top - to.height / 2
  const shrink = start.height - end.height
  const height = shrink > 1 && input.getBoundingClientRect().height
  const timing = {duration:440, easing:'cubic-bezier(.35,.03,.18,1)'}
  const rise = mascot.animate([
    {transform:`translate(${x}px,${y}px) scale(${from.width / to.width})`},
    {transform:'none'}
  ], timing)
  // Anchor the tools to the original bottom edge while a multiline draft shrinks.
  const motion = [rise, composer.animate([
    {transform:`translateY(${start.bottom - end.bottom}px)`},
    {transform:'none'}
  ], timing)]
  if (height) motion.push(input.animate([{height:height + shrink + 'px'}, {height:height + 'px'}], timing))
  for (const el of document.querySelectorAll('#views button, #mascot .thought')) {
    motion.push(el.animate([{opacity:0},{opacity:1}], {delay:210, duration:180, fill:'backwards'}))
  }
  const listeners = new AbortController()
  const cancel = () => motion.forEach(animation => animation.cancel())
  for (const type of ['pointerdown','keydown','input']) {
    document.addEventListener(type, cancel, {capture:true, signal:listeners.signal})
  }
  still.addEventListener('change', cancel, {signal:listeners.signal})
  rise.onfinish = rise.oncancel = () => listeners.abort()
}

function render(reset = false, prepend = false) {
  picker.refresh()
  chief.name = profile.current().name
  document.title = (task?.title || project.name) + ' · Ion'
  $('main').classList.toggle('empty', !task)
  const turn = running()?.turns.at(-1)
  const current = task?.turns.at(-1)
  const req = working(task) && project.request
  const pid = project.id
  $('#composer').hidden = !!req || !!task?.archived
  $('#restore').hidden = !task?.archived
  $('#stop').hidden = !req
  if (req) picker.close()
  renderRequest($('#requests'),req,async response => {
    await post('decision', {project:pid,id:req.id,...response})
    await sync()
  })
  const participants = [...new Map(current?.jobs.map(j => [j.botId, j])).values()]
  const handoffs = $('#handoffs')
  if (!participants.length) handoffs.replaceChildren()
  else {
    botButtons(handoffs, current.id, participants, (button, job) => {
      button.dataset.report = job.id
      button.className = isConsulting(current,job) ? 'working' : job.status
      button.setAttribute('aria-label', `Open ${job.name} report`)
      replace(button, avatar(job.kind, button.className === 'working' ? 'working' : jobFace(job)))
    })
  }
  replace($('#project'), icon('folder') + `<span>${esc(project.name)}</span>` + icon('chevron-down'))
  updateMascot(turn)
  renderInspectors(turn)
  renderChats()
  if (!task) {
    if (messages.taskId) {
      sticky.disconnect()
      messages.replaceChildren()
      messages.taskId = null
    }
    replace($('#orbit'), `<div class="track"></div><div class="track inner"></div>
      <div class="planet">${avatar('chief')}</div>` + project.bots.slice(0,4).map(b =>
      `<button class="moon" data-mention="${b.id}" data-name="${esc(b.name)}" aria-label="Mention ${esc(b.name)}">${avatar(b.kind)}</button>`).join('') +
      (project.bots.length > 4 ? `<button class="more-bots" data-action="mention" aria-label="Choose from all ${project.bots.length} bots">+${project.bots.length - 4}</button>` : ''))
  } else {
    const bounds = thread.getBoundingClientRect()
    const reading = [...messages.querySelectorAll('article > details[open], .activity-group:has(> details[open]), .prompt-fold[open]')].some(el => {
      const box = el.getBoundingClientRect()
      return box.bottom > bounds.top && box.top < bounds.bottom
    })
    const bottom = thread.scrollHeight - thread.scrollTop - thread.clientHeight < 4
    const view = reset && chatViews.get(task.id)
    if (messages.taskId !== task.id) {
      sticky.disconnect()
      messages.replaceChildren()
      messages.taskId = task.id
      lastScrollTop = 0
      messages.start = view?.start ?? Math.max(0,task.turns.length - historyBatch)
    }
    older.hidden = !messages.start && task.before == null && !needsHistory()
    older.setAttribute('aria-disabled',String(!!historyRequest))
    older.textContent = historyRequest ? 'Loading messages…' : 'Earlier messages'
    for (let i = messages.start; i < task.turns.length; i++) {
      const t = task.turns[i]
      let article = messages.children[i - messages.start]
      if (!article || article.turnId !== t.id) {
        const node = document.createElement('article')
        node.turnId = t.id
        node.innerHTML = `<div class="question"><span class="prompt-text">${esc(t.prompt)}</span></div><section class="activity-group" aria-label="Activity"><details class="collaboration"><summary><i class="pulse"></i><div class="activity-label">Activity</div><div role="status"></div>${icon('chevron-down')}</summary><div class="progress"></div><div></div><details class="team-conversations" hidden><summary></summary></details></details></section><div class="reply"></div><div class="author"></div>`
        if (t.mentions?.length || t.departmentMentions?.length) {
          const chips = document.createElement('div')
          chips.className = 'recipients'
          for (const ion of t.mentions || []) chips.append(recipientChip(ion.name, 'ion'))
          for (const group of t.departmentMentions || []) chips.append(recipientChip(group.name, 'department'))
          node.firstElementChild.prepend(chips)
        }
        messages.insertBefore(node,article || null)
        fitPrompt(node.firstElementChild)
        article = node
      }
      if (article.effectState !== t.effectState) showEffectState(article,t.effectState)
      if (article.complete) continue
      const author = article.lastElementChild
      article.turn = t
      const panel = article.children[1].firstElementChild
      if (t.activityAfter && !panel.querySelector('[data-action="more-activity"]')) {
        const more = document.createElement('button')
        more.dataset.action = 'more-activity'
        more.textContent = 'Load more activity'
        panel.firstElementChild.after(more)
      }
      historyFor(panel,t)
      replace(author, replyTools(t))
      const latestReview = t.jobs.findLast(j => j.review && j.reviewState)
      if (!deferred && !panel.querySelector(':scope > .quality')) showQuality(panel,t)
      collaborationStatus(panel,t,latestReview,req)
      showTeamRecord(panel,t)
      for (const j of t.jobs) {
        let details = document.getElementById('j' + j.id)
        if (!details) {
          details = document.createElement('details')
          details.id = 'j' + j.id
          const group = j.department
          const route = [group?.name && group.name + (group.temporary ? ' · Temporary department' : ''), j.roleReason].filter(Boolean).join(' — ')
          const save = group?.temporary ? (t.jobs.find(job => job.department?.id === group.id) === j ?
            '<button data-action="save-department">Save department</button>' : '') :
            j.temporary ? '<button data-action="save-bot">Save to team</button>' : ''
          details.innerHTML = `<summary></summary><div class="assignment"><div class="integration" hidden></div>${route ? `<div class="role-reason">${esc(route)}</div>` : ''}${esc(j.prompt)}${save}</div><div class="progress"></div><div></div><div></div>`
          details.ontoggle = () => { if (details.open) showReport(details) }
          panel.append(details)
        }
        const superseded = j.superseded || (j.review && j.reviewState && latestReview !== j)
        if (details.complete && details.superseded === superseded && details.integration === j.integration) continue
        details.integration = j.integration
        if (j.editFiles?.length && j.integration) {
          const files = details.querySelector('.integration')
          const state = {isolated:j.status === 'staged' ? 'Ready to merge' : 'Parallel edit in progress',merged:'Parallel edit merged',discarded:'Parallel edit discarded',recovery:'Check files before continuing'}[j.integration]
          files.hidden = !state
          if (state) replace(files,`<b>${state}</b> · ${esc(j.editFiles.join(', '))}`)
        }
        details.superseded = superseded
        details.job = j
        const reviewState = j.stage && j.reviewState === 'pass' ? 'stage' : j.reviewState
        const outcome = j.review && reviewLabels.get(reviewState)
        const verdict = superseded && outcome ? `<small class="review-state">Earlier · ${outcome}</small>` : outcome ? `<small class="review-state ${reviewState}">${outcome}</small>` : ''
        const status = j.status === 'queued' ? '<small>Queued</small>' : j.status === 'skipped' ? '<small>Skipped</small>' :
          j.status === 'failed' ? '<small class="error">Failed</small>' : j.status === 'working' ? '<i class="pulse" aria-label="Working"></i>' :
          j.status === 'done' ? '<small class="job-outcome">Done</small>' : j.status === 'staged' ? '<small>Ready</small>' : '<small>Stopped</small>'
        const waitingFor = j.status === 'queued' && j.dependsOn?.map(id =>
          t.jobs.findLast(dep => dep.botId === id && ['queued','working'].includes(dep.status))?.name).filter(Boolean)
        const preview = waitingFor?.length ? 'Waiting for ' + waitingFor.join(', ') : reviewState === 'stage' && j.stage ? j.stage :
          superseded ? '' : outcome ? reviewPreview(j) : j.prompt.trim().split(/[.?!](?:\s|$)|\n/)[0]
        const focusedModel = details.firstElementChild.querySelector('.meta:focus')
        replace(details.firstElementChild, `${face(j.kind,jobFace(j))}<b>${esc(j.name)}${j.review && j.botId !== 'temp:review' ? " · Review" : ""}${j.temporary ? " · Temporary" : ""}</b>${verdict}<span>${esc(preview)}</span>${modelDetails(j,t)}${outcome ? '' : status}${icon('chevron-down')}`)
        if (focusedModel && !focusedModel.isConnected) details.firstElementChild.querySelector('.meta')?.focus({preventScroll:true})
        if (details.open) showReport(details)
        details.complete = !deferred && !t.unsaved && j.status !== 'working' && j.status !== 'queued'
      }
      answer(article.querySelector(':scope > .reply'), t)
      article.complete = !deferred && !t.unsaved && t.status !== 'working'
    }
    for (const save of messages.querySelectorAll('[data-action="save-department"]')) {
      const group = save.closest('details').job.department
      const turnId = save.closest('article').turn.id
      save.hidden = !!turn || departments().some(d => d.sourceTurnId === turnId && d.sourceTemporaryId === group.id)
    }
    for (const save of messages.querySelectorAll('[data-action="save-bot"]')) {
      const job = save.closest('details').job
      save.hidden = !!turn || project.bots.some(b => b.name.toLowerCase() === job.name.toLowerCase())
    }
    if (view) {
      chatViews.delete(task.id)
      restoreDisclosures(view)
    } else if (!prepend && (reset || (bottom && !deferred && !reading))) thread.scrollTop = thread.scrollHeight
  }
  if (project.recovery) {
    for (const button of document.querySelectorAll('[data-action=new]')) button.disabled = project.recovery !== 'approved'
    for (const button of document.querySelectorAll('#project,#restore,#orbit button')) button.disabled = true
  }
  controls()
}

let deferred = false
document.addEventListener('selectionchange', () => {
  if (deferred && getSelection().isCollapsed) {
    deferred = false
    if (task) render()
  }
})

async function moreActivity(button) {
  const panel = button.parentElement, turn = panel.closest('article').turn
  const selected = task, after = turn.activityAfter
  if (!panel.open || !after || button.getAttribute('aria-disabled') === 'true') return
  button.setAttribute('aria-disabled','true')
  button.textContent = 'Loading activity…'
  try {
    const page = await post('activity',{task:selected.id,turn:turn.id,after})
    if (!button.isConnected || task !== selected || turn.activityAfter !== after || !task.turns.includes(turn)) return
    // Each cursor covers a disjoint range, including job and team events.
    function append(target,source) {
      for (const key of ['activity','messages','exchanges']) {
        if (source[key]?.length) (target[key] ??= []).push(...source[key])
      }
    }
    append(turn,page)
    for (const row of page.jobs || []) {
      const job = turn.jobs.find(j => j.id === row.id)
      if (job) append(job,row)
    }
    turn.activityAfter = page.activityAfter
    historyFor(panel,turn)
    showTeamRecord(panel,turn)
    for (const report of panel.querySelectorAll(':scope > details[id][open]')) showReport(report)
    collaborationStatus(panel,turn,turn.jobs.findLast(j => j.review && j.reviewState))
    if (!turn.activityAfter) {
      const anchor = button.nextElementSibling
      const top = anchor.getBoundingClientRect().top
      if (button === document.activeElement) panel.firstElementChild.focus({preventScroll:true})
      button.remove()
      if (panel.open && top < thread.getBoundingClientRect().top) thread.scrollTop += anchor.getBoundingClientRect().top - top
    }
  } catch (e) {
    if (button.isConnected && task === selected) failure(e)
  } finally {
    button.removeAttribute('aria-disabled')
    button.textContent = 'Load more activity'
  }
}

function historyFor(container,item) {
  const progress = container.querySelector(':scope > .progress')
  const seen = new Set([item.text?.trim()])
  const messages = (item.messages || []).filter(m => {
    const text = m.text?.trim()
    if (!text || m.phase === 'final_answer' || /^::browser-complete\{.*\}$/.test(text) || seen.has(text)) return false
    seen.add(text)
    return true
  })
  while (progress.childElementCount > messages.length) progress.lastChild.remove()
  messages.forEach((m,i) => {
    let item = progress.children[i]
    if (!item) {
      item = document.createElement('details')
      item.className = 'update'
      item.dataset.fold = 'update-' + i
      item.innerHTML = '<summary></summary><div></div>'
      progress.append(item)
    }
    const preview = m.text.trim().split('\n',1)[0].slice(0,110)
    replace(item.firstElementChild,`Progress<span>${esc(preview)}</span>${icon('chevron-down')}`)
    answer(item.lastElementChild,m)
  })
  renderActivity(progress.nextElementSibling,item.activity,container.matches('.collaboration') ? 'Ion' : item.name)
}

function showEffectState(article,state) {
  article.effectState = state
  article.querySelector(':scope > [data-effect-state]')?.remove()
  if (state !== 'pending' && state !== 'retained') return
  const notice = document.createElement('div')
  notice.dataset.effectState = state
  notice.setAttribute('role','status')
  notice.textContent = state === 'retained' ? 'History retained. Outcome unknown. No retry was launched.'
    : 'Changes may have been made. Outcome unknown. No automatic retry.'
  if (state === 'pending') {
    const inspect = document.createElement('button')
    inspect.dataset.action = 'inspect-effects'
    inspect.setAttribute('aria-haspopup','dialog')
    inspect.textContent = 'Inspect changes'
    notice.append(inspect)
  }
  const label = document.createElement('span')
  label.textContent = 'Agent report · unverified'
  notice.append(label)
  article.querySelector(':scope > .reply').before(notice)
}

function answer(el, item) {
  const unverified = item.error === 'account_unverified' && item.status === 'failed'
  const error = unverified ? 'Cannot verify the original ACP account.' : item.status === 'stopped' && !item.unsaved ? 'Stopped' : item.error
  const streaming = item.status === 'working'
  if (el.text === item.text && el.error === error && el.streaming === streaming) return
  const selection = getSelection()
  if (!selection.isCollapsed && selection.containsNode(el, true)) {
    deferred = true
    return
  }
  if (el.classList.contains('reply')) el.hidden = !item.text && !error
  el.streaming = streaming
  el.text = item.text
  el.error = error
  const focused = el.contains(document.activeElement) ? document.activeElement.href : null
  const pid = project.id
  el.innerHTML = `<div class="answer"></div>${error ? `<p class="error">${esc(error)}</p>` : ''}`
  if (unverified && !project.recovery && el.matches('article > .reply')) {
    const start = document.createElement('button')
    start.type = 'button'
    start.dataset.action = 'start-empty'
    start.textContent = 'Start empty'
    el.lastElementChild.append(' Open a new chat without sharing this history. ', start)
  }
  if (item.text) renderResponse(el.firstElementChild,item.text,streaming,pid,path => post('reveal',{ project:pid,path }).catch(failure))
  if (focused) [...el.querySelectorAll('a')].find(a => a.href === focused)?.focus({preventScroll:true})
}

function modal(title, body) {
  if (title==='Settings' && panel?.id==='knowledge') showPanel()
  voice.cancel()
  dialog.innerHTML = `<header><h2 id="modalTitle">${title}</h2>${button('close','Close','x')}</header>${body}<div class="error" role="alert"></div>`
  if (!dialog.open) dialog.showModal()
  dialog.querySelector('input:not([type=radio],[type=checkbox],[type=hidden]),[data-option]')?.focus()
}

const modelFields = `<div class="bot-settings">
        <label>Model<select name="model"></select></label>
        <label>Reasoning effort<select name="effort"></select></label>
      </div>
      <small id="botWarning" role="status"></small>
      <small id="inherited" role="status"></small>`

function routingEditor(id, department = false, turnId) {
  const turn = running()?.turns.at(-1)
  const job = turn?.jobs.findLast(j => j.botId === id)
  const entry = department ? departments().find(d => d.id === id) || turn?.jobs.find(j => j.department?.id === id)?.department
    : project.bots.find(b => b.id === id) || job
  if (!entry || (turnId && turnId !== turn?.id)) throw Error('This assignment has ended.')
  const group = !department && (entry.temporary ? job.department : departments().find(d => d.id === entry.departmentId))
  const prefs = entry.temporary ? turn.overrides?.[id] || {} : entry
  const scope = entry.temporary ? 'Applies to remaining assignments this turn.' : 'Applies to queued and future assignments.'
  modal(esc(entry.name) + (department ? ' · Department defaults' : ' · Model settings'), `<form id="routingForm">
    <input type="hidden" name="${department ? 'departmentId' : 'botId'}" value="${esc(id)}">
    ${entry.temporary ? `<input type="hidden" name="turnId" value="${esc(turn.id)}">` : ''}
    ${modelFields}
    <p>${scope}${turn ? ' Active calls keep their settings.' : ''}${department ? ' Individual choices take priority.' : ''}</p>
    <footer>${!department && job ? `<button type="button" data-action="open-report" data-job="${esc(job.id)}" data-chat="${esc(running().id)}">Open report</button>` : ''}
      ${turn && !entry.temporary ? `<button type="button" data-action="view-profile" data-${department ? 'group-id' : 'target'}="${esc(id)}">${department ? 'Description and members' : 'Role and department'}</button>` : ''}
      <button class="primary">Save</button></footer>
  </form>`)
  const form = $('#routingForm')
  botSettings(form, prefs, () => group?.temporary ? { name:group.name, ...turn.overrides?.[group.id] } : group)
  form.oninput = () => { $('#dialog .error').textContent = '' }
  form.elements.model.focus()
}

function departmentEditor(group, turn) {
  const locked = !!running()
  const promotion = !!turn
  const editing = group && !promotion
  const people = promotion ? [...new Map(turn.jobs.filter(j => j.department?.id === group.id && j.temporary)
    .map(j => [j.botId,j])).values()] : project.bots
  modal(promotion ? 'Save department' : editing ? 'Edit department' : 'Add department', `<form id="departmentForm">
    <fieldset ${locked ? 'disabled' : ''}>
      ${editing ? `<input type="hidden" name="id" value="${esc(group.id)}">` : ''}
      ${promotion ? `<input type="hidden" name="turnId" value="${esc(turn.id)}"><input type="hidden" name="temporaryId" value="${esc(group.id)}">` : ''}
      <label>Name<input name="name" required maxlength="32" value="${esc(group?.name || '')}"></label>
      <label>Description<textarea name="description" rows="2" maxlength="2000">${esc(group?.description || '')}</textarea></label>
      ${editing ? `<button type="button" data-action="routing" data-group-id="${esc(group.id)}">${icon('cpu')}Model settings</button>` : ''}
      ${people.length ? `<fieldset class="members"><legend>Members</legend>${people.map(b => {
        const previous = departments().find(d => d.id === b.departmentId && d.id !== group?.id)
        return `<label><input type="checkbox" name="member" value="${esc(b.id)}" ${promotion ? 'checked disabled' : editing && b.departmentId === group.id ? 'checked' : ''}>${esc(b.name)}${previous ? `<small>Moves from ${esc(previous.name)}</small>` : ''}</label>`
      }).join('')}</fieldset>` : ''}
      <footer>${editing ? button('remove','Delete department','trash') : ''}<button class="primary">${editing || promotion ? 'Save' : 'Add department'}</button></footer>
    </fieldset></form>`)
  if (locked) $('#dialog .error').textContent = 'Team changes are paused during a task.'
}

function botEditor(bot) {
  const locked = !!running()
  modal(bot?.id ? 'Edit Ion' : 'Add Ion', `<form id="botForm">
    <fieldset ${locked ? 'disabled' : ''}>
      <input type="hidden" name="id" value="${esc(bot?.id || '')}">
      <div class="avatars">${kinds.map(kind => `<label>${face(kind)}<input type="radio" name="kind" value="${kind}" aria-label="${kind}" ${kind === (bot?.kind || kinds[0]) ? 'checked' : ''}></label>`).join('')}</div>
      <label>Name<input name="name" required maxlength="32" value="${esc(bot?.name || '')}"></label>
      <label>Role<textarea rows="4" name="role" required maxlength="2000">${esc(bot?.role || '')}</textarea></label>
      ${departments().length ? `<label>Department<select name="departmentId"><option value="">Ungrouped</option>${departments().map(d =>
        `<option value="${esc(d.id)}" ${bot?.departmentId === d.id ? 'selected' : ''}>${esc(d.name)}</option>`).join('')}</select></label>` : ''}
      ${modelFields}
      <label><input type="checkbox" name="reviewer" ${bot?.reviewer ? 'checked' : ''}> Independent reviewer</label>
      <footer>${bot?.id ? button('remove','Remove bot','trash') : ''}<button class="primary">${bot?.id ? 'Save' : 'Add Ion'}</button></footer>
    </fieldset></form>`)
  const form = $('#botForm')
  botSettings(form, bot, () => departments().find(d => d.id === form.elements.departmentId?.value))
  $('#botForm').oninput = () => { $('#dialog .error').textContent = '' }
  if (locked) $('#dialog .error').textContent = 'Team changes are paused during a task.'
}

function mention(id) {
  const bot = project.bots.find(b => b.id === id)
  dialog.close()
  const moon = document.querySelector(`.moon[data-mention="${id}"]`)
  if (moon && !task) {
    const box = moon.getBoundingClientRect()
    look(box.x + box.width/2, box.y + box.height/2)
  }
  picker.insert(bot)
}

function matchesChat(t,q) {
  return t.title.toLowerCase().includes(q) || t.turns.some(turn =>
    [turn,...turn.jobs].some(j => [j.prompt,j.text,...(j.messages || []).map(m => m.text)].some(s => s?.toLowerCase().includes(q))))
}

function searchChats(query,results) {
  const pid = project.id
  let timer, revision = 0
  query.oninput = () => {
    clearTimeout(timer)
    const q = query.value.toLowerCase().trim(), request = ++revision
    const current = () => request === revision && results.isConnected && dialog.open && project.id === pid
    results.replaceChildren()
    $('#dialog .error').textContent = ''
    if (!q || project.moreActive == null) {
      results.innerHTML = project.tasks.filter(t => matchesChat(t,q)).map(taskRow).join('') || '<p>No matching chats</p>'
      return
    }
    const seen = new Set()
    async function page(after,button) {
      if (!current() || button?.disabled) return
      const focused = button && button === document.activeElement
      if (button) button.disabled = true
      else results.textContent = 'Searching…'
      try {
        const {tasks,more} = await post('search',{query:q,after})
        if (!current()) return
        const cursor = tasks.at(-1)?.id
        const live = running()
        if (!after && live && matchesChat(live,q)) tasks.unshift(live)
        const rows = []
        for (const t of tasks) if (!seen.has(t.id)) {
          seen.add(t.id)
          rows.push(t.id === live?.id ? live : t)
        }
        if (!button) results.replaceChildren()
        button?.remove()
        const previous = results.lastElementChild
        results.insertAdjacentHTML('beforeend',rows.map(taskRow).join(''))
        if (!seen.size) results.textContent = 'No matching chats'
        if (more) {
          const next = document.createElement('button')
          next.dataset.action = 'more-results'
          next.textContent = 'Load more results'
          next.onclick = () => page(cursor,next)
          results.append(next)
        }
        if (focused && rows.length && !query.matches(':focus')) previous.nextElementSibling.focus()
      } catch (e) {
        if (current()) {
          if (!button) results.replaceChildren()
          failure(e)
        }
        if (button) button.disabled = false
      }
    }
    timer = setTimeout(page,160)
  }
  query.oninput()
}

function memoryLabel(owner) {
  return owner.departmentMemory?.v5 ? 'Memory' : 'Department memory'
}

function ionControls(restricted) {
  $('[data-view=customize]').disabled = restricted
  const memory = $('#open-memory')
  const available = !restricted && project.departmentMemory?.v5
  if (memory && !available) memory.remove()
  if (!memory && available) {
    $('[data-view=people]').insertAdjacentHTML('beforebegin',
      `<button id="open-memory" data-view="knowledge" aria-label="Memory" title="Memory" aria-controls="knowledge" aria-expanded="false">${icon('file-description')}</button>`)
  }
}

function openMemory(department) {
  if (!project.departmentMemory?.v5) return showMemory(project,department,post,modal,esc)
  showPanel('knowledge',department)
}

async function action(el) {
  const data = el.dataset
  if (data.memoryDepartment != null) return openMemory(data.memoryDepartment)
  if (data.view) return showPanel(panel?.id === data.view ? null : data.view)
  if (data.manage) {
    const chat = project.tasks.find(t => t.id === data.manage)
    modal('Manage chat', `<form id="chatForm">
      <input type="hidden" name="task" value="${chat.id}">
      <footer><input aria-label="Chat name" name="title" maxlength="120" required value="${esc(chat.title)}"><button class="primary">Save</button></footer>
      ${chat.archived ? '' : `<button name="pin" value="toggle" class="option">${icon(chat.pinned ? 'pin-off' : 'pin')}${chat.pinned ? 'Unpin' : 'Pin'}</button>`}
      <button name="archive" value="toggle" class="option" ${working(chat) ? 'disabled' : ''}>${icon(chat.archived ? 'archive-off' : 'archive')}${chat.archived ? 'Restore' : 'Archive'}</button>
    </form>`)
    return
  }
  if (data.find) {
    dialog.close()
    const turn = running()?.turns.at(-1)
    const { roster, groups, groupKey } = teamRoster(turn)
    const member = roster.find(b => (b.botId || b.id) === data.find)
    const group = member?.department || groups.find(d => d.id === (member?.departmentId || data.find))
    if (group) groupVisibility.set(groupKey(group),true)
    renderTeam(turn)
    const found = member ? $('#team [' + (member.temporary ? 'data-live-report' : 'data-bot') + '="' + CSS.escape(member.id) + '"]') : group && $('#team [data-group="' + CSS.escape(groupKey(group)) + '"]')
    found?.focus()
    return
  }
  if (data.group) {
    groupVisibility.set(data.group, el.getAttribute('aria-expanded') !== 'true')
    return renderTeam(running()?.turns.at(-1))
  }
  if (data.department) {
    if (running()) return routingEditor(data.department, true)
    const group = departments().find(d => d.id === data.department)
    if (!group) throw Error('This department is no longer available.')
    return departmentEditor(group)
  }
  if (data.liveReport) {
    const job = running()?.turns.at(-1).jobs.find(j => j.id === data.liveReport)
    if (job) return routingEditor(job.botId)
    return
  }
  if (data.report || data.action === 'open-report') {
    if (data.chat) {
      dialog.close()
      closeDrawer()
      showPanel()
      if (data.chat !== task?.id) choose(project.id,data.chat)
    }
    const report = document.getElementById('j' + (data.report || data.job))
    if (!report) return
    report.parentElement.open = true
    report.open = true
    showReport(report)
    report.querySelector('summary').focus({ preventScroll:true })
    report.firstElementChild.scrollIntoView({block:'center'})
    return
  }
  if (data.task) {
    const results = el.closest('#results')
    if (results && project.moreActive != null && !project.tasks.some(t => t.id === data.task)) {
      const pid = project.id
      const current = () => dialog.open && el.isConnected && project.id === pid && results.selection === el
      results.selection = el
      el.disabled = true
      try {
        const row = await post('history',{task:data.task})
        if (!current()) return
        if (!project.tasks.some(t => t.id === row.id)) project.tasks.push({...row,searchOnly:true})
      } catch (e) {
        if (current()) failure(e)
        return
      } finally { el.disabled = false }
    }
    archived = !!project.tasks.find(t => t.id === data.task)?.archived
    showPanel()
    return choose(project.id, data.task)
  }
  if (data.project) return choose(data.project)
  if (data.mention) return mention(data.mention)
  if (data.bot) {
    if (data.bot === 'chief') {
      showPanel()
      closeDrawer()
      const active = running()
      if (active) choose(project.id, active.id)
      input.focus()
      return
    }
    if (running()) return routingEditor(data.bot)
    const bot = project.bots.find(b => b.id === data.bot)
    if (!bot) throw Error('This Ion is no longer available.')
    return botEditor(bot)
  }
  if (data.access) {
    if (mode !== data.access) admissions.delete(key())
    mode = data.access
    dialog.close()
    controls()
    input.focus()
    return
  }
  switch (data.action) {
    case 'inspect-effects': return modal('Inspect changes', `
      <div class="effect-guide">
        <p>Stop all workers and close the desktop before inspecting changes.</p>
        <p>Before capture, run <code>--inspect-effects</code> in an interactive terminal using the separate offline Recovery package or debug desktop. Use the same four inputs as <code>--capture-recovery</code> for this prepared private lab. Select the interrupted dispatch and check the file or confirm its absence.</p>
        <p>This records only what you observe now. The original outcome stays unknown, even if you retain history. There is no automatic retry.</p>
      </div>`)
    case 'more-activity': return moreActivity(el)
    case 'more-chats': {
      const pid = project.id, archive = archived
      const last = () => project.tasks.findLast(t => !t.searchOnly && !!t.archived === archive)?.id
      const after = last()
      if (el.getAttribute('aria-disabled') === 'true') return
      el.setAttribute('aria-disabled','true')
      try {
        const page = await post('sidebar',{archived:archive,after})
        if (project.id !== pid || last() !== after) return
        // A search result may already have hydrated a row beyond this cursor.
        const loaded = new Map(project.tasks.filter(t => t.searchOnly).map(t => [t.id,t]))
        const ids = new Set(page.tasks.map(t => t.id))
        project.tasks = project.tasks.filter(t => !ids.has(t.id))
        for (const row of page.tasks) {
          const saved = loaded.get(row.id)
          project.tasks.push(saved ? Object.assign(saved,{searchOnly:false}) : row)
        }
        project[archive ? 'moreArchived' : 'moreActive'] = page.more
        if (archived === archive) {
          const focused = document.activeElement === el
          renderChats()
          if (focused && page.tasks.length) $('#tasks').querySelector(`[data-task="${CSS.escape(page.tasks[0].id)}"]`)?.focus()
        }
      } finally { el.removeAttribute('aria-disabled') }
      return
    }
    case 'archive':
      archived = !archived
      renderChats()
      $('#tasks').scrollTop = 0
      return
    case 'restore':
      await post('chat',{task:task.id,archived:false})
      archived = false
      return sync()
    case 'live-team':
      if (el.group) groupVisibility.set(el.group,true)
      showPanel('people')
      return $('#team [aria-expanded=true], #team > .bot:has([data-status=Working],[data-status=Waiting]):not([data-bot=chief])')?.scrollIntoView({block:'nearest'})
    case 'toggle': {
      if (!matchMedia('(max-width:760px)').matches) {
        document.body.classList.toggle('collapsed')
        break
      }
      if (document.body.classList.contains('drawer')) return closeDrawer()
      document.body.classList.add('drawer')
      $('main').inert = true
      $('#sidebar button').focus()
      break
    }
    case 'why': return explainModel(el)
    case 'view-profile': {
      const entry = data.groupId ? departments().find(d => d.id === data.groupId) : project.bots.find(b => b.id === data.target)
      if (!entry) throw Error('This team member is no longer available.')
      return data.groupId ? departmentEditor(entry) : botEditor(entry)
    }
    case 'routing': return routingEditor(data.groupId || data.target, !!data.groupId, data.turn)
    case 'settings': return settings(data.section)
    case 'close': return dialog.close()
    case 'start-empty':
      if (project.recovery) return
      choose(project.id, undefined, true)
      input.focus()
      return
    case 'new': return choose(project.id)
    case 'save-bot': {
      const { name, kind, role } = el.closest('details').job
      return botEditor({ name, kind, role })
    }
    case 'add-department': return departmentEditor()
    case 'save-department': return departmentEditor(el.closest('details').job.department, el.closest('article').turn)
    case 'add': return botEditor()
    case 'remove': {
      const form = el.form
      const department = form.matches('#departmentForm')
      if (!el.dataset.confirm) {
        el.textContent = department ? 'Delete and ungroup members?' : 'Remove bot?'
        el.setAttribute('aria-label',el.textContent)
        el.dataset.confirm = 'true'
        return
      }
      await post(department ? 'department' : 'bot', { id: form.elements.id.value, remove: true })
      dialog.close()
      return sync()
    }
    case 'projects': return modal('Projects', projects.map(p => `<button data-option class="option" data-project="${p.id}">${icon('folder')}<span>${esc(p.name)}<small>${esc(p.cwd)}</small></span>${p === project ? icon('check') : ''}</button>`).join('') +
      `<button class="option" data-action="folder">${icon('folder-plus')}Open project</button>`)
    case 'folder': {
      const id = await post('project')
      if (id) await sync([id])
      break
    }
    case 'close-panel': return showPanel()
    case 'expand-memory':
    case 'expand-team': {
      updateExpand(el,el.closest('.inspector').classList.toggle('expanded'))
      panelLayout()
      return
    }
    case 'search-team':
    case 'search': {
      const team = data.action === 'search-team'
      const label = team ? 'Search team' : 'Search chats'
      modal(label, `<input aria-label="${label}" type="search" id="query"><div id="results"></div>`)
      if (!team) return searchChats($('#query'),$('#results'))
      $('#query').oninput = () => {
        const q = $('#query').value.toLowerCase().trim()
        const { groups, roster } = teamRoster(running()?.turns.at(-1))
        $('#results').innerHTML = [...groups,...roster]
          .filter(b => [b.name,b.role,b.description].some(s => s?.toLowerCase().includes(q)))
          .map(b => `<button data-find="${esc(b.botId || b.id)}" class="option">${b.kind ? face(b.kind) : icon('folder')}${esc(b.name)}</button>`).join('') || '<p>No matches</p>'
      }
      return $('#query').oninput()
    }
    case 'mention': return picker.insert()
    case 'access': {
      const current = key()
      modal('Task access', Object.entries(modes).map(([value,[i,label]]) =>
      `<button data-option class="option" data-access="${value}" aria-pressed="${mode === value}">${icon(i)}${label}${mode === value ? icon('check') : ''}</button>`).join('') +
        (project.departmentMemory ? '<label><input id="skip-memory" type="checkbox"> Skip '+memoryLabel(project).toLowerCase()+' for this request</label>' : ''))
      const skip = $('#skip-memory')
      if (skip) {
        skip.checked = skipMemory.has(current)
        skip.onchange = () => {
          if (skip.checked) skipMemory.add(current)
          else skipMemory.delete(current)
          controls()
        }
      }
      return
    }
  }
}

async function restartAfterUpdate(button) {
  try {
    if (pending || $('#dictate').getAttribute('aria-pressed') === 'true')
      throw Error('Finish sending or dictating before restarting.')
    if (input.value.trim() || [...drafts.keys()].some(id=>!project || id!==key()))
      throw Error('Send or clear your drafts before restarting.')
    button.disabled = true
    await window.ionDesktop.restartAfterUpdate()
  } catch (error) {
    button.disabled = false
    if (!dialog.open) settings('updates')
    $('#dialog > .error').textContent = error.message
  }
}

function failure(e) {
  if (dialog.open) $('#dialog .error').textContent = e.message
  else if (e.message !== $('#saveError').textContent) notice(e.message)
}
document.addEventListener('click', event => {
  const btn = event.target.closest('button')
  if (btn?.dataset.action === 'restart') return restartAfterUpdate(btn)
  if (btn && (project || ['folder','settings','close'].includes(btn.dataset.action))) action(btn).catch(failure)
  if (event.target === $('#panel-shade')) showPanel()
  if (event.target === $('#shade')) closeDrawer()
})
function closeDrawer() {
  if (!document.body.classList.contains('drawer')) return
  $('main').inert = false
  document.body.classList.remove('drawer')
  $('#open').focus({preventScroll:true})
}
matchMedia('(max-width:760px)').addEventListener('change', closeDrawer)
document.addEventListener('keydown', e => {
  if (!dialog.open && (e.metaKey || e.ctrlKey) && e.key === ',') { e.preventDefault(); return settings() }
  if (dialog.open || !project) return
  if (e.key === 'Escape' && !e.defaultPrevented) {
    if (document.body.classList.contains('drawer')) closeDrawer()
    else showPanel()
  }
  if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
    e.preventDefault()
    $(panel?.id === 'people' ? '[data-action=search-team]' : '[data-action=search]').click()
  }
})
dialog.onsubmit = async event => {
  event.preventDefault()
  const fields = new FormData(event.target)
  const data = Object.fromEntries(fields)
  if (event.target.id === 'chatForm') {
    const chat = project.tasks.find(t => t.id === data.task)
    const change = event.submitter.name === 'pin' ? {pinned:!chat.pinned} :
      event.submitter.name === 'archive' ? {archived:!chat.archived} : {}
    try {
      await post('chat',{task:chat.id,title:data.title,...change})
      dialog.close()
      if (change.archived === false) archived = false
      await sync()
    } catch (e) { failure(e) }
    return
  }
  const routing = event.target.matches('#routingForm')
  const department = event.target.matches('#departmentForm')
  if (department) {
    if (!data.temporaryId) data.memberIds = fields.getAll('member')
    delete data.member
  } else if (!routing) data.reviewer = event.target.elements.reviewer.checked
  event.submitter.disabled = true
  try {
    await post(routing ? 'routing' : department ? 'department' : 'bot', data)
    dialog.close()
    await sync()
  } catch (e) { failure(e) }
  finally { event.submitter.disabled = false }
}

function editDraft() {
  if (project) admissions.delete(key())
  if (project?.recovery) controls()
}
$('#model').addEventListener('change', editDraft)
$('#effort').addEventListener('change', editDraft)
input.oninput = () => { editDraft(); notice(); controls() }
input.onkeydown = e => {
  if (e.defaultPrevented) return
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && !working(task)) {
    e.preventDefault()
    $('#composer').requestSubmit()
  }
}
$('#composer').onsubmit = async event => {
  event.preventDefault()
  if (project.recovery) controls()
  if ($('#send').disabled) return
  voice.cancel()
  pending = true
  controls()
  notice()
  const previous = key(), pid = project.id, prompt = input.value
  try {
    if (working(task)) await post('stop', { turn: task.turns.at(-1).id })
    else {
      const turn = { task: task?.id, prompt, mentions:picker.recipients(), access: mode, model:$('#model').value, effort:$('#effort').value }
      if (skipMemory.has(previous)) turn.skipMemory = true
      const preferences = profile.current()
      if (!project.recovery && (preferences.name !== 'Ion' || preferences.personality || preferences.instructions)) {
        turn.personalization = preferences
      }
      const epoch = project.admissionEpoch
      let admission = admissions.get(previous)
      if (epoch != null) {
        const payload = JSON.stringify(turn)
        if (admission?.epoch !== epoch || admission.payload !== payload) {
          admission = { epoch, payload, id: epoch + ':' + crypto.randomUUID() }
          admissions.set(previous, admission)
        }
        turn.clientOperationId = admission.id
      }
      const id = await post('turn', turn)
      // An edit can restore the same text while the acknowledgement is in flight.
      if (admission && admissions.get(previous) !== admission) return await sync()
      admissions.delete(previous)
      skipMemory.delete(previous)
      if (previous === key()) {
        const origin = !task && !still.matches && !document.documentElement.hasAttribute('data-static') &&
          $('#orbit .planet svg > .chief-body')?.getBoundingClientRect()
        const start = origin && $('#composer').getBoundingClientRect()
        // Keep the empty layout stable between clearing the draft and selecting its chat.
        if (origin) input.style.height = input.getBoundingClientRect().height + 'px'
        if (input.value === prompt) input.value = ''
        try { await sync([pid, id]) }
        finally { if (origin) input.style.removeProperty('height') }
        if (origin && task?.id === id) liftIon(origin, start)
        return
      }
      if (drafts.get(previous)?.value === prompt) drafts.delete(previous)
    }
    await sync()
  } catch (e) { failure(e) }
  finally {
    pending = false
    controls()
    if (missedUpdate) void poll()
  }
}

let missedUpdate = false
async function poll() {
  if (pending) { missedUpdate = true; return }
  missedUpdate = false
  try {
    await sync()
    if ($('#notice').textContent === 'Disconnected from Ion.') notice()
  } catch { notice('Disconnected from Ion.') }
}
const settings = connect(post,modal,controls,()=>project,sync,reveal,esc)
window.ionDesktop.subscribe(poll)

const still = matchMedia('(prefers-reduced-motion: reduce)')
let rest, looking, gazeFrame
function resetGaze() {
  looking?.style.removeProperty('--look-x')
  looking?.style.removeProperty('--look-y')
  looking = null
}
function look(x, y, target) {
  if (still.matches || document.documentElement.hasAttribute('data-static')) return
  const face = target?.closest('#people .bot')?.querySelector('.face') || $(task ? '#mascot' : '.planet')
  if (!face) return
  const box = face.getBoundingClientRect()
  const dx = x - box.x - box.width / 2, dy = y - box.y - box.height / 2
  const d = Math.max(75, Math.hypot(dx,dy))
  if (looking !== face) resetGaze()
  looking = face
  face.style.setProperty('--look-x', 22 * dx / d + 'px')
  face.style.setProperty('--look-y', 16 * dy / d + 'px')
  clearTimeout(rest)
  rest = setTimeout(resetGaze, 1400)
}
document.addEventListener('pointermove', e => {
  cancelAnimationFrame(gazeFrame)
  gazeFrame = requestAnimationFrame(() => look(e.clientX, e.clientY, e.target))
})
input.addEventListener('input', () => {
  if (still.matches || document.documentElement.hasAttribute('data-static')) return
  const box = input.getBoundingClientRect()
  look(box.x + Math.min(box.width, input.selectionStart * 8), box.y)
})
