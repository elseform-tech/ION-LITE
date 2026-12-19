const decisions = new Map([['accept', 'Allowed once'], ['decline', 'Denied'], ['answered', 'Answered'], ['declined', 'Skipped']])

function add(parent, tag) {
  const node = document.createElement(tag)
  parent.append(node)
  return node
}

function write(node, value) {
  if (node.textContent !== value) node.textContent = value
}

function disclosure(parent) {
  const panel = add(parent, 'details')
  const summary = add(panel, 'summary')
  add(summary, 'strong')
  add(summary, 'span')
  add(summary, 'small')
  return panel
}

function text(value) {
  return typeof value === 'string' ? value : JSON.stringify(value, null, 2) ?? ''
}

function heading(panel, title, preview, record) {
  const [name, line, status] = panel.firstElementChild.children
  write(name, title)
  write(line, preview)
  const state = record.status === 'inProgress' ? 'Running' : record.status || ''
  write(status, state.charAt(0).toUpperCase() + state.slice(1))
  status.classList.toggle('failed', /^(failed|error|declined)$/i.test(state))
}

function update(panel, record) {
  const { title, kind, decision } = record
  const detail = text(record.detail)
  heading(panel, title || kind || 'Tool', detail.split('\n', 1)[0], record)
  if (panel.children.length === 1) {
    add(panel, 'div')
    add(panel, 'pre')
  }
  const [, approval, args] = panel.children
  write(approval, decisions.get(decision) || decision || '')
  args.hidden = !detail
  args.setAttribute('aria-label', 'Action input')
  write(args, detail)
}

export function renderActivity(container, records, owner) {
  if (!records?.length) {
    if (container.firstChild) container.replaceChildren()
    return
  }
  const strip = container.firstElementChild || disclosure(container)
  strip.classList.add('ion-activity')
  const calls = [...records].sort((a, b) => (a.startedAt ?? 0) - (b.startedAt ?? 0))
  const active = calls.findLast(c => ['waiting','pending','inProgress'].includes(c.status))
  const current = active || calls.at(-1)
  const mixed = calls.some(c => c.status !== current.status)
  let status = current.status
  if (mixed) {
    const counts = new Map()
    for (const call of calls) {
      const state = call.status === 'inProgress' ? 'running' : call.status || 'unknown'
      counts.set(state, (counts.get(state) || 0) + 1)
    }
    status = [...counts].map(([state,count]) => count + ' ' + state).join(' · ')
  }
  heading(strip, (owner ? owner + ' · ' : '') + calls.length + (calls.length === 1 ? ' action' : ' actions'),
    mixed && !active ? '' : current.title || current.kind || '', {status})
  const rows = new Map(Array.from(strip.querySelectorAll(':scope > details'), row => [row.callId, row]))
  calls.forEach((record, i) => {
    const id = record.id ?? i
    const row = rows.get(id) || disclosure(strip)
    row.callId = id
    rows.delete(id)
    if (strip.children[i + 1] !== row) strip.moveBefore(row, strip.children[i + 1])
    update(row, record)
  })
  for (const obsolete of rows.values()) obsolete.remove()
}
