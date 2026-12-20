import { connect, ready, selectModel, botSettings, effortLabel } from './controls.js'
import { renderActivity } from './activity.js'
import { renderRequest } from './requests.js'
import { mentions } from './mentions.js'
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
$('#logo').innerHTML = avatar('chief')
const launch = $('#launch')
launch.querySelector('.constellation').innerHTML =
  '<div class="launch-track">' + kinds.map(kind => '<div>' + avatar(kind) + '</div>').join('') +
  '</div>' + avatar('chief','working')
function reveal() {
  if (launch.hidden) return
  launch.hidden = true
  $('main').inert = $('#sidebar').inert = false
}
$('main').inert = $('#sidebar').inert = true
// Slow or disconnected providers must never block access to saved history.
setTimeout(reveal, 1600)
const drafts = new Map()
let projects = [], project, task, tag, pending, mode = 'approval'
const modes = { approval:['shield-check','With approval'], full:['lock-open','Full access'] }
const working = t => t?.turns.at(-1)?.status === 'working'
const running = () => project.tasks.find(working)
const key = () => project.id + (task?.id || '')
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
  } else projects = list
  tag = r.headers.get('etag')
  $('#saveError').textContent = r.headers.get('X-Ion-Save-Error') || ''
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
  ...(project?.bots || []),
  ...departments().map(d => ({ id:d.id, name:d.name, role:d.description, count:members(d.id).length })),
], notice)

function choose(id, taskId) {
  picker.close()
  if (task && task.id !== taskId && messages.taskId === task.id) {
    const open = [...messages.querySelectorAll('details[open]')]
    chatViews.set(task.id, {
      top:thread.scrollTop, start:messages.start,
      open:new Set(open.map(disclosureKey)),
      reports:new Set(open.map(el=>el.closest('details[id]')?.id).filter(Boolean)),
    })
  }
  if (project) {
    if (input.value.trim()) drafts.set(key(), { value: input.value, mentions:picker.snapshot(), mode, model:$('#model').value, effort:$('#effort').value })
    else drafts.delete(key())
  }
  dialog.close()
  closeDrawer()
  const previousProject = project
  project = projects.find(p => p.id === id) || projects[0]
  localStorage.ionProject = project.id
  task = project.tasks.find(t => t.id === taskId)
  if (previousProject?.id !== project.id || task?.archived || !task) {
    archived = !!task?.archived
    sidebar(project.tasks.length ? 'recent' : 'people')
  }
  sessionStorage.ionTask = task?.id || ''
  const draft = drafts.get(key())
  input.value = draft?.value || ''
  picker.restore(draft?.mentions)
  const last = task?.turns.at(-1)
  const pins = last?.modelPinned == null ? undefined : {
    model: last.modelPinned ? last.model : '',
    effort: last.effortPinned ? last.effort : '',
  }
  selectModel(project.id, draft || pins)
  mode = draft?.mode ?? last?.access ?? 'approval'
  notice(task?.legacySession ? 'Imported history · Your next message starts a new session. Include any context you want to share.' : '')
  render(true)
  if (!project.request && !matchMedia('(max-width:760px)').matches) input.focus()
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
  $('#model').disabled = $('#effort').disabled = !!active || !ready()
  send.disabled = !!pending || !!other || (!active && (!ready() || !input.value.trim()))
  send.classList.toggle('running', active)
  send.setAttribute('aria-label', active ? 'Stop' : 'Send')
  replace(send, active ? icon('player-stop') : icon('arrow-up'))
  input.placeholder = task ? 'Reply to Ion' : 'Message Ion'
  replace($('#access'), icon(modes[mode][0]) + modes[mode][1] + icon('chevron-down'))
  $('#access').disabled = !!active
  $('[data-action="add"]').disabled = $('[data-action="add-department"]').disabled = !!running()
  $('#composer [data-action="mention"]').disabled = !project.bots.length && !departments().length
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
    panel.open = view.open.has(disclosureKey(panel))
    if (panel.job && view.reports.has(panel.id)) {
      showReport(panel)
      for (const child of panel.querySelectorAll('details')) child.open = view.open.has(disclosureKey(child))
    }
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
  } else if (!long && fold) bubble.replaceChildren(text)
}
let promptWidth
new ResizeObserver(([entry]) => {
  if (entry.contentRect.width === promptWidth) return
  promptWidth = entry.contentRect.width
  messages.querySelectorAll('article > .question').forEach(fitPrompt)
}).observe(messages)

const historyBatch = 10
function previousTurns() {
  if (!task || !messages.start) return
  const anchor = messages.firstElementChild
  const top = anchor.getBoundingClientRect().top
  messages.start = Math.max(0, messages.start - historyBatch)
  render(false,true)
  thread.scrollTop += anchor.getBoundingClientRect().top - top
}
older.onclick = previousTurns
thread.addEventListener('scroll', () => {
  if (thread.scrollTop < 120 && thread.scrollHeight > thread.clientHeight && !older.hidden) previousTurns()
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
  panel.hidden = !working && !turn.jobs.length && !actions && !turn.exchanges?.length && !panel.querySelector(':scope > .progress').childElementCount && !panel.querySelector('.quality') && !verdict && !turn.dispatchError && !quality?.issue
  const outcome = verdict ? `<strong class="review-state ${incomplete ? 'incomplete' : state}">${verdict}</strong>` : ''
  const seconds = Math.round((turn.endedAt - turn.startedAt) / 1000)
  const duration = seconds >= 0 ? (seconds >= 60 ? Math.floor(seconds/60) + 'm ' : '') + seconds%60 + 's' : ''
  const summary = panel.firstElementChild
  summary.firstElementChild.hidden = !working
  summary.title = limit && count ? count + ' of ' + limit + ' teammates assigned' : ''
  const failed = quality?.checks?.find(c=>c.status !== 'passed')
  const issue = quality?.issue || (!finding && incomplete && failed && failed.name)
  const issues = [...new Set([finding,issue,turn.dispatchError].filter(text => text && text !== turn.error))]
  const waiting = working && !request && !count && !actions && !turn.text
  summary.classList.toggle('starting', waiting)
  const headline = ['Activity',label,total,working && request && 'Needs input',current,
    waiting && (turn.startedAt ? 'Waiting for first reply' : 'Choosing a model')].filter(Boolean).map(esc)
  replace(summary.children[1], [...headline,outcome,duration].filter(Boolean).join(' · ') +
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
  ['Working', 'M12 3a9 9 0 1 1-9 9'],
  ['Waiting', 'M12 3a9 9 0 1 1 0 18 9 9 0 1 1 0-18ZM12 7.5v5M12 16.4v.1'],
].map(([label,path]) => `<svg class="team-status" role="img" aria-label="${label}" data-status="${label}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${path}"/></svg>`)
let expanded, archived = false
function sidebar(view) {
  $('[data-action=search]').setAttribute('aria-label',view === 'recent' ? 'Search chats' : 'Search team')
  for (const button of document.querySelectorAll('#views button')) {
    const active = button.dataset.view === view
    button.setAttribute('aria-pressed',String(active))
    $('#' + button.dataset.view).hidden = !active
  }
}

function renderChats() {
  const list = $('#tasks')
  const rows = chats => chats.map(t => `<div class="chat">${taskRow(t)}<button data-manage="${t.id}" aria-label="Manage ${esc(t.title)}">${icon('dots')}</button></div>`).join('')
  const pinned = [], recent = []
  for (const t of project.tasks) if (!!t.archived === archived) (t.pinned ? pinned : recent).push(t)
  const focus = list.contains(document.activeElement) && document.activeElement.dataset
  replace(list, (pinned.length ? '<h2>Pinned</h2>' + rows(pinned) : '') +
    (archived ? '<h2>Archived</h2>' : pinned.length && recent.length ? '<h2>Recent</h2>' : '') + rows(recent))
  if (focus) {
    const [key,value] = Object.entries(focus)[0]
    list.querySelector(`[data-${key}="${CSS.escape(value)}"]`)?.focus({preventScroll:true})
  }
  $('#archive').hidden = !archived && !project.tasks.some(t => t.archived)
  replace($('#archive'), archived ? icon('chevron-down') + 'All chats' : icon('archive') + 'Archived')
}

function teamRoster(turn) {
  const temps = [...new Map((turn?.jobs || []).filter(j => j.temporary).map(j => [j.botId,j])).values()]
  const groups = [...departments(), ...new Map(temps.filter(j => j.department?.temporary)
    .map(j => [j.department.id,j.department])).values()]
  const groupKey = d => project.id + ':' + (d.temporary ? turn.id + ':' : '') + d.id
  return {groups, roster:[...project.bots,...temps], groupKey}
}

function renderTeam(turn) {
  const team = $('#team')
  const jobs = turn?.jobs || []
  const { groups, roster, groupKey } = teamRoster(turn)
  const states = new Map()
  for (const j of jobs) {
    const waiting = project.request?.bot === j.name + (j.temporary ? ' (temporary)' : '')
    const state = (j.status === 'working' || isConsulting(turn,j)) ? (waiting ? 3 : 2) : j.status === 'queued' ? 1 : 0
    states.set(j.botId, Math.max(state,states.get(j.botId) || 0))
  }
  states.set(chief.id, !turn ? 0 : project.request ? 3 : 2)
  const live = $('#live-team')
  live.hidden = !turn
  if (turn) {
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
  const name = (entry,temporary) => `<span title="${esc(entry.name)}">${esc(entry.name)}${temporary ? '<small class="temporary">Temporary</small>' : ''}</span>`
  const person = b => {
    const status = states.get(b.botId || b.id) || 0
    const attr = b.temporary ? `data-live-report="${esc(b.id)}"` : `data-bot="${esc(b.id)}"`
    return `<button class="bot" ${attr}>${face(b.kind,['sleeping','idle','working','waiting'][status])}${name(b,b.temporary && !b.department)}${teamStatus[status]}</button>`
  }
  const groupOf = b => b.temporary ? b.department?.id : b.departmentId
  const loose = roster.filter(b => !groups.some(d => d.id === groupOf(b)))
  const html = person(chief) + loose.map(person).join('') + groups.map(d => {
    const people = roster.filter(b => groupOf(b) === d.id)
    const status = Math.max(0,...people.map(b => states.get(b.botId || b.id) || 0))
    const key = groupKey(d), open = expanded === key
    const cluster = people.length ? people.slice(0,3).map(b => avatar(b.kind)).join('') : icon('folder')
    return `<div class="department"><div>
      <button data-group="${esc(key)}" aria-expanded="${open}" aria-description="${people.length} members"><i class="cluster" aria-hidden="true">${open ? icon('chevron-down') : cluster}</i>${name(d,d.temporary)}${teamStatus[status]}</button>
      ${!open ? '' : `<button data-department="${esc(d.id)}" aria-label="${turn ? 'Model settings for' : 'Edit'} ${esc(d.name)} department">${icon('edit')}</button>`}
    </div><div ${open ? '' : 'hidden'}>${people.map(person).join('')}</div></div>`
  }).join('')
  if (team.source === html) return
  const focus = team.contains(document.activeElement) && document.activeElement.dataset
  // Keep the arc in phase when roster changes replace the sidebar nodes.
  team.style.setProperty('--arc-delay', '-' + (performance.now() % 1000) + 'ms')
  replace(team,html)
  if (focus) {
    const [key,value] = Object.entries(focus)[0]
    const button = [...team.querySelectorAll('button')].find(el => el.dataset[key] === value)
    button?.focus({preventScroll:true})
  }
}

function render(reset = false, prepend = false) {
  picker.refresh()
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
    if (!handoffs.firstChild) handoffs.innerHTML = '<span class="face"></span>'
    replace(handoffs.firstChild, avatar('chief', current.status))
    botButtons(handoffs, current.id, participants, (button, job) => {
      button.dataset.report = job.id
      button.className = isConsulting(current,job) ? 'working' : job.status
      button.setAttribute('aria-label', `Open ${job.name} report`)
      replace(button, avatar(job.kind, button.className === 'working' ? 'working' : jobFace(job)))
    })
  }
  replace($('#project'), icon('folder') + `<span>${esc(project.name)}</span>` + icon('chevron-down'))
  renderTeam(turn)
  renderChats()
  if (!task) {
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
    const bottom = thread.scrollHeight - thread.scrollTop - thread.clientHeight < 70
    const view = reset && chatViews.get(task.id)
    if (messages.taskId !== task.id) {
      sticky.disconnect()
      messages.replaceChildren()
      messages.taskId = task.id
      messages.start = view?.start ?? Math.max(0,task.turns.length - historyBatch)
    }
    older.hidden = !messages.start
    for (let i = messages.start; i < task.turns.length; i++) {
      const t = task.turns[i]
      let article = messages.children[i - messages.start]
      if (!article || article.turnId !== t.id) {
        const node = document.createElement('article')
        node.turnId = t.id
        node.innerHTML = `<div class="question"><span class="prompt-text">${esc(t.prompt)}</span></div><div class="author"></div><section class="activity-group" aria-label="Activity"><details class="collaboration"><summary><i class="pulse"></i><div role="status"></div>${icon('chevron-down')}</summary><div class="progress"></div><div></div><details class="team-conversations" hidden><summary></summary></details></details></section><div class="reply"></div>`
        messages.insertBefore(node,article || null)
        fitPrompt(node.firstElementChild)
        article = node
      }
      if (article.complete) continue
      const author = article.children[1]
      article.turn = t
      const panel = article.children[2].firstElementChild
      historyFor(panel,t)
      replace(author, `${face('chief',t.status)}Ion ${modelDetails(t)}`)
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
        details.complete = !deferred && j.status !== 'working' && j.status !== 'queued'
      }
      answer(article.querySelector(':scope > .reply'), t)
      article.complete = !deferred && t.status !== 'working'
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
  controls()
}

let deferred = false
document.addEventListener('selectionchange', () => {
  if (deferred && getSelection().isCollapsed) {
    deferred = false
    if (task) render()
  }
})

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

function answer(el, item) {
  const error = item.status === 'stopped' ? 'Stopped' : item.error
  const streaming = item.status === 'working'
  if (el.text === item.text && el.error === error && el.streaming === streaming) return
  const selection = getSelection()
  if (!selection.isCollapsed && selection.containsNode(el, true)) {
    deferred = true
    return
  }
  el.streaming = streaming
  el.text = item.text
  el.error = error
  const focused = el.contains(document.activeElement) ? document.activeElement.href : null
  const pid = project.id
  el.innerHTML = `<div class="answer"></div>${error ? `<p class="error">${esc(error)}</p>` : ''}`
  if (item.text) renderResponse(el.firstElementChild,item.text,streaming,pid,path => post('reveal',{ project:pid,path }).catch(failure))
  if (focused) [...el.querySelectorAll('a')].find(a => a.href === focused)?.focus({preventScroll:true})
}

function modal(title, body) {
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
  modal(bot?.id ? 'Edit bot' : 'Add bot', `<form id="botForm">
    <fieldset ${locked ? 'disabled' : ''}>
      <input type="hidden" name="id" value="${bot?.id || ''}">
      <div class="avatars">${kinds.map(kind => `<label>${face(kind)}<input type="radio" name="kind" value="${kind}" aria-label="${kind}" ${kind === (bot?.kind || kinds[0]) ? 'checked' : ''}></label>`).join('')}</div>
      <label>Name<input name="name" required maxlength="32" value="${esc(bot?.name || '')}"></label>
      <label>Role<textarea rows="4" name="role" required maxlength="2000">${esc(bot?.role || '')}</textarea></label>
      ${departments().length ? `<label>Department<select name="departmentId"><option value="">Ungrouped</option>${departments().map(d =>
        `<option value="${esc(d.id)}" ${bot?.departmentId === d.id ? 'selected' : ''}>${esc(d.name)}</option>`).join('')}</select></label>` : ''}
      ${modelFields}
      <label><input type="checkbox" name="reviewer" ${bot?.reviewer ? 'checked' : ''}> Independent reviewer</label>
      <footer>${bot?.id ? button('remove','Remove bot','trash') : ''}<button class="primary">${bot?.id ? 'Save' : 'Add bot'}</button></footer>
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

async function action(el) {
  const data = el.dataset
  if (data.view) return sidebar(data.view)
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
    expanded = group && groupKey(group)
    renderTeam(turn)
    const found = member ? $('#team [' + (member.temporary ? 'data-live-report' : 'data-bot') + '="' + CSS.escape(member.id) + '"]') : $('#team [aria-expanded=true]')
    found?.focus()
    return
  }
  if (data.group) {
    expanded = expanded === data.group ? undefined : data.group
    return renderTeam(running()?.turns.at(-1))
  }
  if (data.department) return running() ? routingEditor(data.department, true) : departmentEditor(departments().find(d => d.id === data.department))
  if (data.liveReport) {
    const job = running()?.turns.at(-1).jobs.find(j => j.id === data.liveReport)
    if (job) return routingEditor(job.botId)
    return
  }
  if (data.report || data.action === 'open-report') {
    if (data.chat) {
      dialog.close()
      closeDrawer()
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
    archived = !!project.tasks.find(t => t.id === data.task)?.archived
    sidebar('recent')
    return choose(project.id, data.task)
  }
  if (data.project) return choose(data.project)
  if (data.mention) return mention(data.mention)
  if (data.bot) {
    if (data.bot === 'chief') {
      closeDrawer()
      const active = running()
      if (active) choose(project.id, active.id)
      input.focus()
      return
    }
    return running() ? routingEditor(data.bot) : botEditor(project.bots.find(b => b.id === data.bot))
  }
  if (data.access) {
    mode = data.access
    dialog.close()
    controls()
    input.focus()
    return
  }
  switch (data.action) {
    case 'archive':
      archived = !archived
      renderChats()
      $('#recent').scrollTop = 0
      return
    case 'restore':
      await post('chat',{task:task.id,archived:false})
      archived = false
      return sync()
    case 'live-team':
      expanded = el.group
      sidebar('people')
      renderTeam(running()?.turns.at(-1))
      return $('#team [aria-expanded=true], #team > .bot:has([data-status=Working],[data-status=Waiting]):not([data-bot=chief])')?.scrollIntoView({block:'nearest'})
    case 'toggle': {
      const narrow = matchMedia('(max-width:760px)').matches
      document.body.classList.toggle(narrow ? 'drawer' : 'collapsed')
      const open = document.body.classList.contains('drawer')
      $('main').inert = open
      if (open) $('#sidebar button').focus()
      break
    }
    case 'why': return explainModel(el)
    case 'routing': return routingEditor(data.groupId || data.target, !!data.groupId, data.turn)
    case 'settings': return settings()
    case 'close': return dialog.close()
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
    case 'search': {
      const team = !$('#people').hidden
      const label = team ? 'Search team' : 'Search chats'
      modal(label, `<input aria-label="${label}" type="search" id="query"><div id="results"></div>`)
      $('#query').oninput = () => {
        const q = $('#query').value.toLowerCase().trim()
        if (team) {
          const { groups, roster } = teamRoster(running()?.turns.at(-1))
          $('#results').innerHTML = [...groups,...roster]
            .filter(b => [b.name,b.role,b.description].some(s => s?.toLowerCase().includes(q)))
            .map(b => `<button data-find="${esc(b.botId || b.id)}" class="option">${b.kind ? face(b.kind) : icon('folder')}${esc(b.name)}</button>`).join('') || '<p>No matches</p>'
          return
        }
        $('#results').innerHTML = project.tasks.filter(t => t.title.toLowerCase().includes(q) || t.turns.some(turn =>
          [turn, ...turn.jobs].some(j => [j.prompt,j.text,...(j.messages || []).map(m => m.text)].some(s => s?.toLowerCase().includes(q))))).map(taskRow).join('') || '<p>No matching chats</p>'
      }
      return $('#query').oninput()
    }
    case 'mention': return picker.insert()
    case 'access': return modal('Task access', Object.entries(modes).map(([value,[i,label]]) =>
      `<button data-option class="option" data-access="${value}" aria-pressed="${mode === value}">${icon(i)}${label}${mode === value ? icon('check') : ''}</button>`).join(''))
  }
}

function failure(e) {
  if (dialog.open) $('#dialog .error').textContent = e.message
  else notice(e.message)
}
document.addEventListener('click', event => {
  const btn = event.target.closest('button')
  if (btn && (project || ['folder','settings','close'].includes(btn.dataset.action))) action(btn).catch(failure)
  if (event.target === $('#shade')) closeDrawer()
})
function closeDrawer() {
  $('main').inert = false
  document.body.classList.remove('drawer')
}
matchMedia('(max-width:760px)').addEventListener('change', closeDrawer)
document.addEventListener('keydown', e => {
  if (!dialog.open && (e.metaKey || e.ctrlKey) && e.key === ',') { e.preventDefault(); return settings() }
  if (dialog.open || !project) return
  if (e.key === 'Escape') closeDrawer()
  if ((e.metaKey || e.ctrlKey) && e.key === 'k') {
    e.preventDefault()
    $('[data-action="search"]').click()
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

input.oninput = () => { notice(); controls() }
input.onkeydown = e => {
  if (e.defaultPrevented) return
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && !working(task)) {
    e.preventDefault()
    $('#composer').requestSubmit()
  }
}
$('#composer').onsubmit = async event => {
  event.preventDefault()
  if ($('#send').disabled) return
  pending = true
  controls()
  notice()
  const previous = key(), pid = project.id, prompt = input.value
  try {
    if (working(task)) await post('stop', { turn: task.turns.at(-1).id })
    else {
      const id = await post('turn', { task: task?.id, prompt, mentions:picker.recipients(), access: mode, model:$('#model').value, effort:$('#effort').value })
      if (previous === key()) {
        if (input.value === prompt) input.value = ''
        await sync([pid, id])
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
const settings = connect(post,modal,controls,()=>project,sync,reveal)
window.ionDesktop.subscribe(poll)

const still = matchMedia('(prefers-reduced-motion: reduce)')
let rest
function look(x, y) {
  if (task || still.matches) return
  const planet = $('.planet')
  if (!planet) return
  const box = planet.getBoundingClientRect()
  const dx = x - box.x - box.width / 2, dy = y - box.y - box.height / 2
  const d = Math.max(75, Math.hypot(dx,dy))
  planet.style.setProperty('--look-x', 22 * dx / d + 'px')
  planet.style.setProperty('--look-y', 16 * dy / d + 'px')
  clearTimeout(rest)
  rest = setTimeout(() => {
    planet.style.removeProperty('--look-x')
    planet.style.removeProperty('--look-y')
  }, 1400)
}
document.addEventListener('pointermove', e => look(e.clientX, e.clientY))
input.addEventListener('input', () => {
  if (task || still.matches) return
  const box = input.getBoundingClientRect()
  look(box.x + Math.min(box.width, input.selectionStart * 8), box.y)
})
