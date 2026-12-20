import icons from './icons.js'
import { avatar } from './bots.js'

const kind = item => item.count == null ? 'ion' : 'department'

export function recipientChip(name, type, id) {
  const chip = document.createElement(id ? 'button' : 'span')
  if (id) {
    chip.type = 'button'
    chip.dataset[type === 'department' ? 'department' : 'bot'] = id
    chip.title = 'View ' + name + ' settings'
  }
  chip.dataset.recipientKind = type
  const label = document.createElement('small')
  label.textContent = type === 'department' ? 'Department' : 'Ion'
  chip.append(label, name)
  return chip
}

export function mentions(input, team, notice) {
  const list = document.querySelector('#mentions')
  const chips = document.querySelector('#recipients')
  let matches = [], index = 0

  let selected = [], previous = input.value

  const members = id => team().filter(bot => bot.departmentId === id).map(bot => bot.id).sort()

  function showRecipients() {
    const unique = new Map(selected.map(item => [item.id, item]))
    chips.replaceChildren()
    for (const item of unique.values()) {
      const chip = recipientChip(item.name, item.type, item.id)
      if (item.type !== 'department') {
        chips.append(chip)
        continue
      }
      const group = document.createElement('span')
      group.className = 'department-pick'
      const toggle = document.createElement('button')
      toggle.type = 'button'
      toggle.className = 'include-everyone'
      toggle.setAttribute('aria-label', 'Include everyone in ' + item.name)
      const paint = () => {
        toggle.setAttribute('aria-pressed', String(!!item.memberIds))
        toggle.textContent = item.memberIds ? '✓ Include everyone · ' + item.memberIds.length : 'Include everyone'
      }
      toggle.onclick = () => {
        const ids = item.memberIds ? undefined : members(item.id)
        if (ids?.length === 0) return notice('@' + item.name + ' has no members. Replace or remove the mention.')
        for (const pick of selected) if (pick.id === item.id) pick.memberIds = ids
        paint()
        input.dispatchEvent(new Event('input',{bubbles:true}))
      }
      paint()
      group.append(chip,toggle)
      chips.append(group)
    }
  }

  // Keep the identity of picker selections through edits before and after each name.
  function track() {
    const value = input.value
    if (selected.length && previous !== value) {
      let start = 0, tail = 0
      while (previous[start] === value[start]) start++
      while (tail < Math.min(previous.length, value.length) - start && previous.at(-1-tail) === value.at(-1-tail)) tail++
      const count = selected.length
      selected = selected.filter(item => {
        if (item.start >= previous.length - tail) item.start += value.length - previous.length
        else if (item.start + item.name.length + 1 > start) return false
        return (!item.start || /\s/.test(value[item.start-1])) && !/[\p{L}\p{N}_-]/u.test(value[item.start+item.name.length+1] || '')
      })
      if (count !== selected.length) showRecipients()
    }
    previous = value
  }

  function refresh() {
    track()
    for (const item of selected) {
      const bot = team().find(bot => bot.id === item.id)
      if (!bot || bot.name === item.name) continue
      input.setRangeText(bot.name, item.start + 1, item.start + 1 + item.name.length, 'preserve')
      for (const other of selected) if (other.start > item.start) other.start += bot.name.length - item.name.length
      item.name = bot.name
      showRecipients()
      previous = input.value
    }
    if (!list.hidden) update()
  }

  function recipients() {
    track()
    const ids = new Map()
    for (const {id,name,memberIds} of selected) {
      if (!team().some(bot => bot.id === id)) throw Error(`@${name} is no longer on this team. Replace or remove the mention.`)
      if (memberIds) {
        const current = members(id)
        if (current.length !== memberIds.length || current.some((key,i) => key !== memberIds[i])) {
          throw Error(`@${name} membership changed. Turn Include everyone off and back on to select the current members.`)
        }
      }
      ids.set(id, memberIds ? {id,name,memberIds} : {id,name})
    }
    return [...ids.values()]
  }

  function matchesQuery(text) {
    const lower = text.toLowerCase()
    const rank = bot => bot.name.toLowerCase().startsWith(lower) ? 0 : bot.name.toLowerCase().includes(lower) ? 1 : 2
    return team().filter(bot => rank(bot) < 2 || bot.role?.toLowerCase().includes(lower)).sort((a,b) => rank(a)-rank(b))
  }

  function close() {
    list.hidden = true
    input.removeAttribute('aria-activedescendant')
    matches = []
  }

  function query() {
    if (input.selectionStart !== input.selectionEnd) return
    return input.value.slice(0, input.selectionStart).match(/(?:^|\s)@([^@\n]{0,32})$/)?.[1]
  }

  function select(next) {
    list.children[index]?.setAttribute('aria-selected', 'false')
    index = (next + matches.length) % matches.length
    const option = list.children[index]
    option.setAttribute('aria-selected', 'true')
    input.setAttribute('aria-activedescendant', option.id)
    option.scrollIntoView({ block: 'nearest', container: 'nearest' })
  }

  function update() {
    const text = query()?.toLowerCase()
    if (text == null || document.activeElement !== input) return close()
    const next = matchesQuery(text)
    if (next.length === matches.length && next.every((bot, i) => bot.id === matches[i].id &&
      bot.kind === matches[i].kind && bot.name === matches[i].name && bot.role === matches[i].role && bot.count === matches[i].count)) return
    matches = next
    if (!matches.length) return close()
    list.replaceChildren(...matches.map((bot, i) => {
      const row = document.createElement('div')
      row.id = 'mention-' + i
      row.role = 'option'
      row.dataset.recipientKind = kind(bot)
      row.innerHTML = bot.count == null ? avatar(bot.kind) : icons['users-group']
      if (bot.count === 0) row.setAttribute('aria-disabled','true')
      const copy = document.createElement('span')
      copy.append(bot.name)
      const role = document.createElement('small')
      role.textContent = bot.count == null ? (bot.role ? 'Ion · ' + bot.role : 'Ion') :
        'Department · ' + (bot.count ? bot.count + (bot.count === 1 ? ' member' : ' members') : 'No members')
      copy.append(role)
      row.append(copy)
      row.onclick = () => insert(bot)
      return row
    }))
    list.hidden = false
    select(0)
  }

  function insert(bot) {
    input.focus()
    if (bot?.count === 0) {
      notice('@' + bot.name + ' has no members. Add an Ion or choose another department.')
      close()
      return
    }
    const text = query()
    let start = input.selectionStart, end = input.selectionEnd
    if (text != null && matchesQuery(text).length) {
      start -= text.length + 1
      const token = input.value.slice(start + 1, start + 33).toLowerCase()
      for (const member of team()) {
        if (token.startsWith(member.name.toLowerCase())) end = Math.max(end, start + 1 + member.name.length)
      }
    }
    const gap = start && !/\s/.test(input.value[start - 1]) ? ' ' : ''
    if (bot && input.value[end] === ' ') end++
    close()
    input.setSelectionRange(start, end)
    // Electron's native editing command keeps the replacement in the textarea undo history.
    document.execCommand('insertText', false, gap + '@' + (bot ? bot.name + ' ' : ''))
    if (bot) {
      const at = start + gap.length
      track()
      if (input.value.startsWith('@' + bot.name + ' ', at)) {
        selected = selected.filter(item => item.start !== at)
        const memberIds = selected.find(item => item.id === bot.id)?.memberIds
        selected.push({start:at, id:bot.id, name:bot.name, type:kind(bot), memberIds})
        showRecipients()
      }
      close()
    } else update()
  }

  input.addEventListener('input', track)
  input.addEventListener('input', e => e.isComposing ? close() : update())
  input.addEventListener('compositionend', update)
  input.addEventListener('selectionchange', () => { if (!list.hidden) update() })
  input.addEventListener('blur', close)
  list.onmousedown = e => e.preventDefault()
  input.addEventListener('keydown', e => {
    if (list.hidden || e.isComposing || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return
    if (e.key === 'Escape') close()
    else if (e.key === 'ArrowDown') select(index + 1)
    else if (e.key === 'ArrowUp') select(index - 1)
    else if (e.key === 'Enter' || e.key === 'Tab') insert(matches[index])
    else return
    e.preventDefault()
    e.stopPropagation()
  })
  return {
    insert, close, refresh, recipients,
    snapshot() { return selected },
    restore(items = []) { selected = items; previous = input.value; showRecipients() },
  }
}
