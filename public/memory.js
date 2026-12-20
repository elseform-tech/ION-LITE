import icons from './icons.js'

// Memory stays outside project snapshots. Fetch one department on demand.
export async function showMemory(project, department, post, modal, esc) {
  const groups = project.departments || []
  let group = groups.find(d=>d.id===department)?.id || groups[0]?.id || ''
  const send = (body,viewDepartment=group) => post('memory',{project:project.id,viewDepartment,...body})
  modal('Department memory','<section id="department-memory"><p role="status">Loading…</p></section>')
  const root = document.querySelector('#department-memory')
  const visible = () => root.isConnected && root.closest('dialog').open
  const q = key => root.querySelector(key)
  const modes = [['off','Off'],['saved','Saved notes only'],['auto','Automatic']]
  let state
  try { state = await send({read:true}) }
  catch (error) {
    if (visible()) q('[role=status]').textContent = error.message
    return
  }
  let search = '', pinned = false
  async function change(body,message,next=group) {
    if (!visible() || root.inert) return
    const previous = q('[data-entry]:focus-within')?.dataset.entry
    const scroll = q('section').scrollTop
    let focus
    root.inert = true
    try {
      const result = await send(body,next)
      if (!visible()) return
      if (result.confirmScope) {
        q('[data-scope]').hidden = false
        q('[data-memory-save]').hidden = true
        q('[data-confirm-scope]').onclick = () => change({mode:body.mode,confirmScope:result.confirmScope},message)
        return
      }
      state = result
      group = next
      if (body.read || body.mode || body.text) { search = ''; pinned = false }
      paint(!group || state.mode==='off' && !!body.mode,message)
      if (body.id && !body.text) {
        const rows = [...root.querySelectorAll('[data-entry]')]
        const nextRow = rows.find(row=>row.dataset.id===body.id) || rows[previous] || rows.at(-1)
        focus = nextRow?.querySelector(body.delete?'[data-memory-forget]':'[data-pin]') ||
          q('input[type=search]') || q('[data-new-note]')
        q('section').scrollTop = scroll
      }
    } catch (error) {
      if (visible()) q('[role=status]').textContent = error.message
    } finally {
      root.inert = false
      if (visible()) (focus || q('[data-scope]:not([hidden]) [data-confirm-scope]') || q('nav [aria-pressed=true]'))?.focus()
    }
  }

  function paint(preferences,message='') {
    root.dataset.mode = state.mode
    root.innerHTML = `
      <nav aria-label="Memory">
        <small>${esc(project.name)}</small>
        <button data-preferences aria-pressed="${preferences}">${icons.settings}Preferences</button>
        <small>Departments</small>
        ${groups.map(d=>`<button data-notes="${esc(d.id)}" aria-pressed="${!preferences && group===d.id}">${icons.users}<span>${esc(d.name)}</span></button>`).join('')}
      </nav>
      <section>
        <div role="status">${esc(message)}</div>
        ${state.busy?'<p>Changes are paused until work is saved.</p>':''}
        ${state.paused?'<p>Sharing paused for this account.</p>':''}
        <div id="memory-content"></div>
      </section>`
    q('[data-preferences]').onclick = () => paint(true)
    for (const button of root.querySelectorAll('[data-notes]'))
      button.onclick = () => change({read:true},'',button.dataset.notes)
    if (preferences) settings()
    else notes()
    q('nav [aria-pressed=true]')?.scrollIntoView({block:'nearest',inline:'nearest'})
  }

  function settings() {
    q('#memory-content').innerHTML = `
      <h3>Memory mode</h3>
      <small>${esc(project.name)} · All departments</small>
      <fieldset aria-label="Memory mode" ${state.busy?'disabled':''}>
        ${modes.map(([value,title])=>`<label>
          <input type="radio" name="memory-mode" value="${value}" ${value===state.mode?'checked':''}>
          ${value==='auto'?'Automatic learning from project files':title}
        </label>`).join('')}
      </fieldset>
      <div data-sharing hidden>
        <p>Department notes may be sent to this account’s model providers.</p>
        ${state.upgrade?'<p>Irreversible SQLite v4 upgrade. V3 recovery and reverse export will stop working for this profile.</p>':''}
      </div>
      <div data-scope hidden>
        <p>Account changed. Share existing notes from all departments in ${esc(project.name)} with the new account?</p>
        <footer><button data-cancel>Cancel</button><button class="primary" data-confirm-scope>Share and save</button></footer>
      </div>
      <footer><button class="primary" data-memory-save>Save</button></footer>`
    const save = q('[data-memory-save]')
    const selected = () => q('fieldset input[name=memory-mode]:checked')?.value
    function update() {
      const mode = selected()
      q('[data-scope]').hidden = true
      q('[data-sharing]').hidden = !mode || mode==='off'
      save.hidden = false
      save.disabled = state.busy || !mode || (state.mode==='off' && mode==='off')
    }
    q('fieldset').onchange = update
    update()
    q('[data-cancel]').onclick = () => paint(true)
    save.onclick = () => {
      const mode = selected()
      if (mode && !save.disabled) change({mode},'Preferences saved.')
    }
  }

  function notes() {
    const {entries,limit,mode,busy,paused} = state
    const writable = !busy && !paused && mode!=='off'
    q('#memory-content').innerHTML = `
      <div class="memory-row"><div><h3>${esc(groups.find(d=>d.id===group).name)}</h3>
        <small>${entries.length} of ${limit} notes · ${modes.find(m=>m[0]===mode)[1]}</small></div>
        ${writable?'<button class="primary" data-new-note '+(entries.length>=limit?'disabled':'')+'>'+icons.edit+'New note</button>':''}
      </div>
      ${mode==='off'?'<p>Memory is off. Enable it in Preferences to add or edit notes.</p>':''}
      ${writable && entries.length>=limit?'<p>This department is full. Forget a note to make room for a new one.</p>':''}
      <div id="memory-list">
        ${entries.length?`<div class="memory-row memory-filter">
          <div>${icons.search}<input type="search" aria-label="Search notes" placeholder="Search notes" value="${esc(search)}"></div>
          <button data-pinned aria-pressed="${pinned}">Pinned</button>
        </div>`:''}
        <div data-results></div>
      </div>`
    if (writable) q('[data-new-note]').onclick = () => editor()
    if (entries.length) {
      q('input').oninput = event => { search = event.target.value; list() }
      q('[data-pinned]').onclick = event => {
        pinned = !pinned
        event.currentTarget.setAttribute('aria-pressed',pinned)
        list()
      }
    }
    function list() {
      const matches = entries.filter(n=>(!pinned || n.pinned) && n.text.toLowerCase().includes(search.trim().toLowerCase()))
      q('[data-results]').innerHTML = matches.map((note,index)=>`<article data-entry="${index}" data-id="${esc(note.id)}">
        <div data-memory-note>${esc(note.text)}</div>
        <div class="memory-row">
          <small>${note.pinned?'Pinned · ':''}${note.sourceJob?'Automatic':'Manual'} · ${new Date(note.updatedAt).toLocaleDateString()}</small>
          <div>${writable?'<button data-edit>Edit</button><button data-pin>'+(note.pinned?'Unpin':'Pin')+'</button>':''}
          ${busy?'':'<button data-memory-forget>Forget</button>'}</div>
        </div></article>`).join('') || `<p class="memory-empty">${entries.length?'No matching notes.':'No notes yet.'}</p>`
      for (const row of root.querySelectorAll('[data-entry]')) {
        const note = matches[row.dataset.entry]
        const target = {department:group,id:note.id}
        row.onclick = event => {
          const data = event.target.dataset
          if ('memoryForget' in data) {
            row.querySelector('.memory-row').innerHTML = '<p>Forget this note? Existing chats and provider history will remain.</p><div><button data-cancel>Cancel</button><button data-confirm-forget>Forget note</button></div>'
            row.querySelector('[data-cancel]').focus()
          }
          if ('cancel' in data) {
            list()
            q('[data-entry="'+row.dataset.entry+'"] [data-memory-forget]').focus()
          }
          if ('confirmForget' in data) change({...target,delete:true},'Note forgotten.')
          if ('pin' in data) change({...target,pinned:!note.pinned},note.pinned?'Note unpinned.':'Note pinned.')
          if ('edit' in data) editor(note)
        }
      }
    }
    list()
  }

  function editor(note) {
    q('[role=status]').textContent = ''
    q('[data-new-note]').hidden = true
    q('#memory-list').innerHTML = `<form id="memory-form">
      <label>${note?'Edit note':'New note'}<textarea rows="4" required maxlength="512" placeholder="A convention or decision for this department"></textarea></label>
      <small id="memory-size"></small>
      <footer><label><input type="checkbox" name="pinned" ${note?.pinned?'checked':''}> Pin note</label>
      <button type="button" data-cancel>Cancel</button><button class="primary">Save note</button></footer></form>`
    const field = q('textarea')
    field.value = note?.text || ''
    const normalized = () => field.value.replace(/[\r\n\t]+/g,' ').trim()
    field.setAttribute('aria-describedby','memory-size')
    field.oninput = () => {
      const size = new TextEncoder().encode(normalized()).length
      q('#memory-size').textContent = size + ' of 512 bytes' + (/[\r\n\t]/.test(field.value)?' · Line breaks and tabs become spaces.':'')
      q('form .primary').disabled = !size || size>512
    }
    field.oninput()
    field.focus()
    q('[data-cancel]').onclick = () => paint(false)
    q('form').onsubmit = event => {
      event.preventDefault()
      event.stopPropagation()
      const text = normalized()
      if (!text || new TextEncoder().encode(text).length>512)
        return q('[role=status]').textContent = 'Enter a short note of up to 512 UTF-8 bytes.'
      change({department:group,id:note?.id,text,pinned:q('[name=pinned]').checked},'Note saved.')
    }
  }
  if (visible()) paint(!department || !group || state.mode==='off' || state.paused)
}
