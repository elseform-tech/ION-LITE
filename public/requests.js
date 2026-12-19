import { summarizeCommand } from './approval.js'

function add(parent, tag, text = '', className = '') {
  const node = document.createElement(tag)
  node.className = className
  node.textContent = text
  parent.append(node)
  return node
}

function question(body, item, index) {
  const field = add(body, 'div', '', 'request-question')
  field.setAttribute('role', 'group')
  field.setAttribute('aria-label', item.question)
  const legend = add(field, 'div')
  add(legend, 'strong', item.question)
  const options = item.options || []
  const choices = options.map(option => {
    const row = add(field, 'label')
    const radio = add(row, 'input')
    radio.type = 'radio'
    radio.name = 'question-' + index
    const copy = add(row, 'span', option.label)
    if (option.description && option.description !== option.label) add(copy, 'small', option.description)
    return radio
  })
  let custom
  if (!choices.length || item.isOther) {
    custom = add(field, 'input')
    custom.type = item.isSecret ? 'password' : 'text'
    custom.autocomplete = 'off'
    custom.placeholder = choices.length ? 'Or write another answer' : 'Your answer'
    custom.setAttribute('aria-label', custom.placeholder)
    custom.oninput = () => choices.forEach(radio => { radio.checked = false })
    for (const radio of choices) radio.onchange = () => { custom.value = '' }
  }
  return () => options[choices.findIndex(radio => radio.checked)]?.label ?? custom?.value ?? ''
}

export function renderRequest(container, request, respond) {
  if (!request) {
    container.pages?.disconnect()
    container.replaceChildren()
    return
  }
  const { id, kind, bot, cwd, command, detail, questions = [] } = request
  if (container.firstElementChild?.dataset.request === String(id)) return
  const titles = {
    command: 'Run with elevated access?',
    fileChange: 'Apply these changes?',
    full: 'Allow full access?',
    question: questions.length === 1 ? 'Question' : questions.length + ' questions',
  }
  container.pages?.disconnect()
  container.replaceChildren()
  const card = add(container, 'section', '', 'ion-request')
  card.dataset.request = id
  card.setAttribute('aria-label', titles[kind])
  const heading = add(card, 'div', '', 'request-title')
  heading.setAttribute('role', 'status')
  const title = add(heading, 'strong', titles[kind])
  const topic = add(heading, 'span')
  add(heading, 'span', bot)
  const body = add(card, 'div', '', 'request-body')
  let exact, showCommand, reviewRequired = false
  if (kind === 'full') {
    add(body, 'p', 'Agents can access your computer and network without approval for this task and its follow-ups. Access ends when you quit Ion or switch back to With approval.', 'request-warning')
  } else if (kind === 'command') {
    const {action, target, caution} = summarizeCommand(command, cwd)
    const context = command && detail?.endsWith('\n\n' + command) ? detail.slice(0, -command.length - 2) : detail
    const info = (context === command ? '' : context || '').replace(/^Run this command once with elevated access\.\n?/, '')
    const permissions = info.match(/^(?:Network: [^\n]*\n?)?(?:Additional permissions: [^\n]*\n?)?/)[0]
    const reason = info.slice(permissions.length).replace(/^Reason: /, '')
    reviewRequired = !!(caution || permissions)
    body.classList.add('command-body')
    const summary = add(body, 'div', '', 'command-summary')
    add(summary, 'strong', action)
    if (target) add(summary, 'p', target, 'request-target')
    if (caution) add(summary, 'p', caution, 'request-warning')
    exact = add(body, 'pre', command, 'request-exact')
    exact.id = 'exact-command'
    exact.hidden = true
    if (permissions) add(body, 'p', permissions.trim(), 'request-permissions')
    const note = reason && add(add(body, 'p', 'Agent’s reason · ', 'request-reason'), 'bdi')
    const compact = reason.replace(/\s+/g,' ').trim()
    const preview = compact.length > 100 ? compact.slice(0, 99) + '…' : compact
    if (note) note.textContent = preview
    showCommand = opening => {
      summary.hidden = opening
      exact.hidden = !opening
      if (note) note.textContent = opening ? reason : preview
    }
  } else if (kind === 'fileChange' && detail) {
    const diff = add(body, 'pre')
    for (const line of detail.replace(/^Apply this patch once\.\n{0,2}/, '').split('\n')) {
      add(diff, 'span', line + '\n', line.startsWith('+') ? 'addition' : line.startsWith('-') ? 'deletion' : '')
    }
  } else if (detail && !questions.some(item => item.question === detail)) add(body, 'p', detail)
  if (cwd && kind !== 'question' && (exact || !detail?.includes('Working directory: ' + cwd))) {
    add(body, 'small', cwd, 'request-cwd').setAttribute('aria-label', 'Working directory ' + cwd)
  }
  const answers = questions.map((item, index) => question(body, item, index))
  const error = add(card, 'div', '', 'request-error')
  error.setAttribute('role', 'alert')
  const actions = add(card, 'div', '', 'request-actions')
  const asking = kind === 'question'
  function button(label) {
    const node = add(actions, 'button', label)
    node.type = 'button'
    return node
  }
  if (exact) {
    const label = reviewRequired ? 'Review command' : 'Show command'
    const toggle = button(label)
    toggle.className = 'request-command'
    toggle.setAttribute('aria-controls', exact.id)
    toggle.setAttribute('aria-expanded', 'false')
    toggle.onclick = () => {
      const opening = exact.hidden
      showCommand(opening)
      toggle.textContent = opening ? 'Summary' : label
      toggle.setAttribute('aria-expanded', String(opening))
      page = 0
      measure()
    }
  }
  const prev = button('‹')
  prev.setAttribute('aria-label', 'Previous page')
  const count = add(actions, 'small')
  count.setAttribute('role', 'status')
  const next = button('›')
  next.setAttribute('aria-label', 'Next page')
  const deny = button(asking ? 'Skip' : 'Deny')
  deny.className = 'request-deny'
  const back = button('Back')
  const allow = button('')
  allow.className = 'primary'
  let index = 0, page = 0, pages = 1
  const fields = [...body.querySelectorAll('.request-question')]
  // CSS columns flow complete lines into pages. Move by exactly one column at a time.

  function validate() {
    allow.disabled = deny.disabled || (asking && !answers[index]?.().trim())
  }
  function display(at) {
    page = Math.max(0, Math.min(at, pages - 1))
    body.scrollLeft = page * body.clientWidth
    prev.hidden = next.hidden = count.hidden = pages === 1
    prev.disabled = page === 0
    next.disabled = page === pages - 1
    count.textContent = (page + 1) + ' / ' + pages
    allow.hidden = exact ? exact.hidden && (reviewRequired || page < pages - 1) : !asking && page < pages - 1
    validate()
  }
  function focusedPage() {
    const active = document.activeElement
    if (!body.contains(active)) return page
    const offset = active.getBoundingClientRect().left - body.getBoundingClientRect().left + body.scrollLeft
    return Math.floor((offset + 1) / body.clientWidth)
  }
  function measure() {
    if (!body.clientWidth) return
    pages = Math.max(1, Math.round(body.scrollWidth / body.clientWidth))
    display(focusedPage())
  }
  function showQuestion(at) {
    page = 0
    index = at
    fields.forEach((field, i) => { field.hidden = i !== index })
    const item = questions[index]
    topic.textContent = item?.header && item.header !== item.question && item.header !== bot ? item.header : ''
    if (asking && fields.length > 1) title.textContent = 'Question ' + (index + 1) + ' of ' + fields.length
    back.hidden = !index
    allow.textContent = asking ? (index + 1 < answers.length ? 'Next' : 'Send') : kind === 'full' ? 'Allow full access' : 'Allow once'
    measure()
    const first = fields[index]?.querySelector('input:checked') || fields[index]?.querySelector('input')
    const visible = first && first.getBoundingClientRect().right <= body.getBoundingClientRect().right + 1
    const focus = visible ? first : deny
    focus.focus({ preventScroll:true })
  }
  body.oninput = measure
  body.onfocusin = measure
  prev.onclick = () => {
    display(page - 1)
    if (prev.disabled) next.focus({preventScroll:true})
  }
  next.onclick = () => {
    display(page + 1)
    if (next.disabled) deny.focus({preventScroll:true})
  }
  back.onclick = () => showQuestion(index - 1)
  showQuestion(0)
  let width = body.clientWidth
  container.pages = new ResizeObserver(() => {
    if (width === body.clientWidth) return
    width = body.clientWidth
    measure()
  })
  container.pages.observe(body)
  async function submit(payload) {
    if (deny.disabled) return
    error.textContent = ''
    deny.disabled = allow.disabled = true
    body.inert = back.disabled = true
    try {
      await respond(payload)
    } catch (e) {
      body.inert = back.disabled = deny.disabled = false
      validate()
      error.textContent = 'Could not send. Please try again.'
    }
  }
  deny.onclick = () => submit({ decision: 'decline' })
  allow.onclick = () => {
    if (allow.hidden || allow.disabled) return
    if (index + 1 < answers.length) return showQuestion(index + 1)
    submit(asking ? {
      decision: 'answer',
      answers: Object.fromEntries(questions.map((item, index) => [item.id, { answers: [answers[index]()] }])),
    } : { decision: 'accept' })
  }
}
