import icons from './icons.js'

const modes = [['off','Off'],['saved','Saved notes only'],['auto','Automatic']]
const sources = {manual:'Manual', user:'Decisions &amp; feedback', file:'Project files', check:'Verified check'}

// Keep the selected audience and all note bodies local to this Settings dialog.
export function memoryPanel(root, project, department, post, esc) {
  const groups = (project.departments || []).filter(d=>!d.temporary)
  const q = key => root.querySelector(key)
  const visible = () => root.isConnected && dialog.open
  let view = department ? 'notes' : 'preferences'
  let audience = department, state, sequence = 0, timer
  const dialog = root.closest('dialog')
  if (!dialog?.open) return
  dialog.addEventListener('close',()=>{ cancelSearch(); root.replaceChildren() },{once:true})
  header(root,esc(project.name))
  q('#memory-project').title = project.cwd || project.name
  const body = q('#memory-body')
  const status = text => { q('[role=status]').textContent = text }
  const scopeName = () => audience ? 'Department · ' + groups.find(d=>d.id===audience)?.name : 'Project'
  const send = data => post('memory',{project:project.id,viewDepartment:audience,...data})
  const ui = {q,esc,root,body,status,change,read,paint,scopeName,project,groups,send,visible,cancelSearch,
    update(result,message) {
      state = result || {...state,mode:'off',paused:true}
      paint(message)
    }
  }
  for (const button of root.querySelectorAll('[data-memory-tab]')) {
    button.onclick = () => {
      if (view === button.dataset.memoryTab) return
      view = button.dataset.memoryTab
      read()
    }
  }

  async function read(offset=0,filter=false) {
    clearTimeout(timer)
    const ticket = ++sequence
    const params = filter ? filters(q) : {}
    if (!filter) body.innerHTML = '<p>Loading…</p>'
    else q('[data-results]').inert = true
    try {
      const result = await send({read:true,offset,...params})
      if (!visible() || ticket!==sequence) return
      state = dashboard(ui,result)
      ui.filters = filter ? params : null
      if (!filter) return paint()
      showPage(ui,state,audience,params)
    } catch (error) {
      if (!visible() || ticket!==sequence) return
      status(error.message)
      body.innerHTML = '<button data-retry>Retry</button>'
      q('[data-retry]').onclick = () => read()
    }
  }

  function change(data,message) {
    if (!visible() || root.inert) return
    cancelSearch()
    return mutate(ui,data,message)
  }

  function cancelSearch() {
    clearTimeout(timer)
    sequence++
  }

  function paint(message='') {
    root.dataset.mode = state.mode
    root.scrollTop = 0
    for (const tab of root.querySelectorAll('[data-memory-tab]'))
      tab.setAttribute('aria-pressed',tab.dataset.memoryTab===view)
    status(message)
    feedback(ui,state)
    if (view==='preferences') return preferences(ui,state)
    notes(ui,state,audience)
    q('#memory-audience').onchange = event => {
      audience = event.target.value
      read()
    }
    const search = q('[type=search]')
    search.oninput = () => {
      clearTimeout(timer)
      sequence++
      q('[data-results]').inert = true
      timer = setTimeout(()=>read(0,true),150)
    }
    q('[data-pinned]').onclick = event => {
      const toggle = event.currentTarget
      toggle.setAttribute('aria-pressed',toggle.getAttribute('aria-pressed')!=='true')
      read(0,true)
    }
  }
  return read()
}

function dashboard(ui,result) {
  if (result.offFailed) ui.offFailed = true
  return ui.offFailed ? {...result,mode:'off',paused:true} : result
}

function showPage(ui,state,audience,params) {
  if (state.offset>0 || !params.search) ui.root.scrollTop = 0
  results(ui,state,audience)
  ui.q('[data-results]').inert = false
}

function header(root,name) {
  root.innerHTML = `
    <div class="memory-row"><div><h3>Memory</h3><small id="memory-project">${name}</small></div>
      <div class="schemes" role="group" aria-label="Memory view">
        <button data-memory-tab="preferences">Preferences</button>
        <button data-memory-tab="notes">Notes</button>
      </div>
    </div>
    <div role="status"></div>
    <div id="memory-feedback"></div>
    <div id="memory-body"></div>`
}

async function mutate(ui,data,message) {
  const {root,send,visible,q,status,update} = ui
  root.inert = true
  let focus
  try {
    const result = await send(data)
    if (!visible()) return
    if (result.confirmScope) {
      focus = confirmAccount(ui,data,result.confirmScope)
    } else if (result.preview) {
      focus = confirmShare(ui,data,result)
    } else {
      if (data.mode) ui.offFailed = false
      ui.filters = null
      update(dashboard(ui,result),message)
      focus = q('[data-memory-save]:enabled:not([hidden])') || q('[name=memory-mode]:checked') || q('[data-new-note]:enabled') || q('[data-memory-tab][aria-pressed=true]')
    }
  } catch (error) {
    if (!visible()) return
    root.scrollTop = 0
    if (data.mode==='off') {
      ui.offFailed = true
      update(null)
      focus = q('[data-retry-off]')
    } else {
      status(error.message)
      focus = q('[data-cancel]') || q('[data-memory-tab][aria-pressed=true]')
    }
  } finally {
    root.inert = false
    if (visible()) focus?.focus({preventScroll:true})
  }
}

function feedback({q,change,offFailed},state) {
  const box = q('#memory-feedback')
  box.innerHTML = ''
  if (offFailed || state.offFailed) {
    box.innerHTML = '<span role="alert">Memory paused</span><button data-retry-off>Retry</button>'
    q('[data-retry-off]').onclick = () => change({mode:'off'},'Memory off.')
  } else if (state.paused) {
    box.textContent = state.accountChanged ? 'Account changed · Memory paused' : 'Memory paused'
  } else if (state.undoRevision && !state.busy && state.mode!=='off') {
    box.innerHTML = 'Memory updated<button data-undo>Undo</button>'
    q('[data-undo]').onclick = () => change({undo:state.undoRevision},'Change undone.')
  }
}

function toggle(id,label,checked) {
  return `<label class="motion-switch">${label}<input type="checkbox" role="switch" id="${id}" ${checked?'checked':''}></label>`
}

function preferences({body,q,change,esc},state) {
  body.innerHTML = `
    <fieldset class="memory-modes"><legend>Memory mode</legend>
      <div>${modes.map(([value,label])=>`<label>
        <input type="radio" name="memory-mode" value="${value}" ${state.mode===value?'checked':''}
          ${state.busy && value!=='off'?'disabled':''}>${label}</label>`).join('')}</div>
    </fieldset>
    <fieldset id="memory-sources" ${state.busy?'disabled':''}><legend>Learn from</legend>
      ${toggle('learn-files','Project files',state.mode==='auto'?state.files:true)}
      ${toggle('learn-feedback','Decisions &amp; feedback',state.feedback)}
    </fieldset>
    <fieldset id="memory-sharing" ${state.busy?'disabled':''}>
      ${toggle('share-project','Share project memory',state.share)}
      <small>Shared notes are available to Chief and permanent members.</small>
      <p>Eligible notes may be sent to ${esc(state.destination || 'the connected model provider')}.</p>
    </fieldset>
    <footer><button class="primary" data-memory-save>Save</button></footer>`
  const save = q('[data-memory-save]')
  const mode = () => q('[name=memory-mode]:checked').value
  const files = q('#learn-files'), feedback = q('#learn-feedback')
  const show = () => {
    q('#memory-sources').hidden = mode()!=='auto'
    q('#memory-sharing').hidden = save.hidden = mode()==='off'
    save.disabled = !!state.busy
  }
  q('.memory-modes').onchange = () => {
    if (mode()==='auto' && !files.checked && !feedback.checked) files.checked = true
    show()
    if (mode()==='off') change({mode:'off'},'Memory off.')
  }
  q('#memory-sources').onchange = () => {
    if (!files.checked && !feedback.checked) {
      const saved = q('[value=saved]')
      saved.checked = true
      show()
      saved.focus()
    }
  }
  save.onclick = () => change({
    mode:mode(), files:mode()==='auto' && files.checked, feedback:mode()==='auto' && feedback.checked,
    share:q('#share-project').checked, policyRevision:state.policyRevision
  },'Preferences saved.')
  show()
}

function confirmation({body,q,paint,root},text,action,submit) {
  root.scrollTop = 0
  body.innerHTML = `${text}<footer><button data-cancel>Cancel</button>${action}</footer>`
  q('[data-cancel]').onclick = () => {
    paint()
    q('[data-memory-tab][aria-pressed=true]').focus()
  }
  q('.primary').onclick = submit
  return q('[data-cancel]')
}

function confirmAccount(ui,data,token) {
  return confirmation(ui,`<h4>Account changed</h4>
    <p>Share existing notes from ${ui.esc(ui.project.name)} and all its departments with this account?</p>`,
    '<button class="primary" data-confirm-scope>Share and save</button>',
    ()=>ui.change({...data,confirmScope:token},'Preferences saved.'))
}

function confirmShare(ui,{id,revision},result) {
  return confirmation(ui,`<h4>Share to project</h4>
    <blockquote>${ui.esc(result.text)}</blockquote>
    <p>Chief and all permanent members (current and future) of ${ui.esc(ui.project.name)} can use this copy. Edits and deletions stay separate.</p>`,
    '<button class="primary" data-confirm-share>Share to project</button>',
    ()=>ui.change({id,revision,confirmShare:result.preview},'Shared to project.'))
}

function filters(q) {
  return {search:q('[type=search]').value,pinned:q('[data-pinned]').getAttribute('aria-pressed')==='true'}
}

function writable(state,audience) {
  return !state.busy && !state.paused && state.mode!=='off' && (audience || state.share)
}

function noteStatus(state,audience) {
  if (state.paused) return ''
  if (state.mode==='off') return '<p>Memory is off.</p>'
  if (state.busy) return '<p>Editing is paused while work is running.</p>'
  if (!audience && !state.share) return '<p>Project sharing is off.</p>'
  return ''
}

function notes(ui,state,audience) {
  const {body,q,groups,esc} = ui
  const canWrite = writable(state,audience)
  body.innerHTML = `
    <div class="memory-row">
      <select id="memory-audience" aria-label="Note audience">
        <option value="">Project</option>
        ${groups.map(d=>`<option value="${esc(d.id)}">Department · ${esc(d.name)}</option>`).join('')}
      </select>
      <small>${state.total} of ${state.limit}</small>
      ${canWrite?`<button class="primary" data-new-note ${state.total>=state.limit?'disabled':''}>${icons.plus}New note</button>`:''}
    </div>
    ${canWrite && state.total>=state.limit?'<p>Note limit reached. Forget a note to make room.</p>':''}
    ${noteStatus(state,audience)}
    <div class="memory-row memory-filter">
      <div>${icons.search}<input type="search" aria-label="Search notes" placeholder="Search notes"></div>
      <button data-pinned aria-pressed="false">Pinned</button>
    </div>
    <div data-results></div>`
  q('#memory-audience').value = audience
  if (ui.filters) {
    q('[type=search]').value = ui.filters.search
    q('[data-pinned]').setAttribute('aria-pressed',ui.filters.pinned)
  }
  if (canWrite) q('[data-new-note]').onclick = () => editor(ui)
  results(ui,state,audience)
}

function actions(state,audience,note) {
  const buttons = []
  if (writable(state,audience)) {
    if (note.disputed || note.state==='disputed') buttons.push('<button data-resolve>Resolve</button>')
    else {
      buttons.push('<button data-edit>Edit</button>',`<button data-pin>${note.pinned?'Unpin':'Pin'}</button>`)
      if (audience && state.share) buttons.push('<button data-preview-share>Share to project</button>')
    }
  }
  if (!state.busy) buttons.push('<button data-memory-forget>Forget</button>')
  return buttons.join('')
}

function results(ui,state,audience) {
  const {q,esc,read} = ui
  const {entries,offset,nextOffset,matched} = state
  const previous = offset>0
  const more = nextOffset!=null
  q('[data-results]').innerHTML = entries.map((note,index)=>`<article data-entry="${index}">
      <div data-memory-note>${esc(note.text)}</div>
      <small>${note.state==='disputed'?'Needs review · ':''}${note.pinned?'Pinned · ':''}${esc(ui.scopeName())} · ${sources[note.origin] || 'Saved'} · ${new Date(note.updatedAt).toLocaleDateString()}</small>
      <div class="note-actions">${actions(state,audience,note)}</div>
    </article>`).join('') || `<p class="memory-empty">${state.total?'No matching notes.':'No notes yet.'}</p>`
  for (const row of ui.root.querySelectorAll('[data-entry]')) {
    const note = entries[row.dataset.entry]
    row.onclick = event => noteAction(ui,note,event.target.dataset)
  }
  if (!previous && !more) return
  const paging = document.createElement('footer')
  paging.innerHTML = `<button data-prev ${previous?'':'disabled'}>Previous</button>
    <small>${offset+1}–${offset+entries.length} of ${matched ?? state.total}</small>
    <button data-next ${more?'':'disabled'}>Next</button>`
  q('[data-results]').append(paging)
  const navigate = page => {
    ui.root.scrollTop = 0
    q('[type=search]').focus()
    read(page,true)
  }
  q('[data-prev]').onclick = () => navigate(Math.max(0,offset-20))
  q('[data-next]').onclick = () => navigate(nextOffset)
}

function noteAction(ui,note,data) {
  const {id,revision} = note
  if ('edit' in data || 'resolve' in data) editor(ui,note)
  if ('pin' in data) ui.change({id,revision,pinned:!note.pinned},note.pinned?'Note unpinned.':'Note pinned.')
  if ('previewShare' in data) ui.change({id,revision,preview:true})
  if ('memoryForget' in data) confirmation(ui,`<h4>Forget this note in ${ui.esc(ui.scopeName())}?</h4>
    <blockquote>${ui.esc(note.text)}</blockquote><p>Existing chats and provider history will remain.</p>`,
    '<button class="primary" data-confirm-forget>Forget note</button>',
    ()=>ui.change({id,revision,delete:true},'Note forgotten.')).focus()
}

function editor({body,q,paint,change,esc,scopeName,cancelSearch,root},note) {
  cancelSearch()
  root.scrollTop = 0
  const title = !note ? 'New note' : note.state==='disputed' ? 'Resolve note' : 'Edit note'
  body.innerHTML = `<form id="memory-form"><label>${title} · ${esc(scopeName())}
    <textarea rows="4" maxlength="512" required aria-describedby="memory-size"></textarea></label>
    <small id="memory-size"></small>
    <footer><button type="button" data-cancel>Cancel</button><button class="primary">Save note</button></footer></form>`
  const field = q('textarea')
  const text = () => field.value.replace(/[\r\n\t]+/g,' ').trim()
  field.value = note?.text || ''
  field.oninput = () => {
    const bytes = new TextEncoder().encode(text()).length
    q('#memory-size').textContent = bytes + ' of 512 bytes'
    q('form .primary').disabled = !bytes || bytes>512
  }
  field.oninput()
  field.focus()
  q('[data-cancel]').onclick = () => {
    paint()
    q('[data-memory-tab][aria-pressed=true]').focus()
  }
  q('form').onsubmit = event => {
    event.preventDefault()
    event.stopPropagation()
    if (!q('form .primary').disabled) change({id:note?.id,revision:note?.revision,text:text()},'Note saved.')
  }
}
