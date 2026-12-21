import icons from './icons.js'
import { avatar } from './bots.js'

const modes = [['off','Off'],['saved','Saved notes only'],['auto','Automatic']]
const sources = {manual:'Manual', user:'Decisions &amp; feedback', file:'Project files', check:'Verified check'}

// Keep the selected audience and all note bodies local to the active project panel.
export function memoryPanel(root, project, department, post, esc) {
  const groups = (project.departments || []).filter(d=>!d.temporary)
  const q = key => root.querySelector(key)
  const visible = () => root.isConnected && (dialog ? dialog.open : !root.closest('[hidden]'))
  const view = root.hasAttribute('data-notes') ? 'notes' : 'preferences'
  let audience = department, state, sequence = 0, timer
  const dialog = root.closest('dialog')
  if (!visible()) return
  dialog?.addEventListener('close',function closed(){
    // A queued close from the project picker can arrive after Settings reopens.
    if (visible()) return
    dialog.removeEventListener('close',closed)
    cancelSearch()
    root.replaceChildren()
  })
  root.addEventListener('memoryclose',()=>{
    cancelSearch()
    ui.resize?.disconnect()
  },{once:true})
  root.addEventListener('memoryrefresh',()=>{
    if (visible() && !root.inert && q('[data-results]')) read(0,false,true)
  })
  header(root)
  const body = q('#memory-body')
  const status = text => { q('[role=status]').textContent = text }
  const scopeName = () => audience ? 'Department · ' + groups.find(d=>d.id===audience)?.name : 'Project'
  const scope = view==='preferences' ? {preferences:true} : {}
  const send = data => post('memory',{project:project.id,viewDepartment:audience,...scope,...data})
  const ui = {q,esc,root,body,status,change,read,paint,scopeName,project,groups,send,visible,cancelSearch,
    update(result,message) {
      state = result || {...state,mode:'off',paused:true}
      paint(message)
    }
  }

  async function read(offset=0,filter=false,refresh=false) {
    clearTimeout(timer)
    const ticket = ++sequence
    const params = startRead(ui,filter,refresh)
    try {
      const result = await send({read:true,offset,...params})
      if (!visible() || ticket!==sequence) return
      state = dashboard(ui,result)
      ui.filters = params
      if (!filter) return paint()
      showPage(ui,state,audience,params)
    } catch (error) {
      if (!visible() || ticket!==sequence) return
      status(error.message)
      body.innerHTML = '<button data-retry>Retry</button>'
      q('[data-retry]').onclick = () => read()
    } finally {
      if (ticket===sequence) body.inert = false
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
    if (view==='preferences') q('#memory-project').textContent = 'All projects · ' + (state.destination || 'Connected provider')
    root.dataset.mode = state.mode
    root.scrollTop = 0
    status(message)
    feedback(ui,state)
    if (view==='preferences') return preferences(ui,state)
    notes(ui,state,audience)
    bindMap(ui,audience,value=>{
      audience = value
      read().then(()=>q('[data-audience][aria-pressed=true]')?.focus({preventScroll:true}))
    })
    const search = q('.memory-filter input')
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

function startRead({q,body},filter,refresh) {
  const params = filter || refresh ? filters(q) : null
  if (filter) q('[data-results]').inert = true
  else if (q('.memory-map')) body.inert = true
  else body.innerHTML = '<p>Loading…</p>'
  return params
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

function header(root) {
  root.innerHTML = `
    ${root.hasAttribute('data-notes')?'':'<h3>Memory</h3><small id="memory-project"></small>'}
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
      focus = afterChange(q,data)
    }
  } catch (error) {
    if (!visible()) return
    root.scrollTop = 0
    if (data.mode==='off') {
      ui.offFailed = true
      update(null)
      focus = q('[data-retry-off]')
    } else {
      status(commandError(data,error))
      focus = afterError(q,data)
    }
  } finally {
    root.inert = false
    if (visible()) focus?.focus({preventScroll:true})
  }
}

function afterChange(q,data) {
  if ('exclude' in data && q('#exclude-project:enabled')) return q('#exclude-project')
  return q('[data-memory-save]:enabled:not([hidden])') || q('[data-new-note]:enabled') || q('[data-audience][aria-pressed=true], [name=memory-mode]:checked')
}

function commandError(data,error) {
  if (!('exclude' in data)) return error.message
  return (data.exclude?'Could not exclude this project. ':'Could not include this project. ') + error.message
}

function afterError(q,data) {
  const toggle = q('#exclude-project')
  if ('exclude' in data && toggle) {
    toggle.checked = !data.exclude
    return toggle
  }
  return q('[data-cancel]') || q('[data-audience][aria-pressed=true], [name=memory-mode]:checked')
}

function feedback({q,change,offFailed,root},state) {
  const box = q('#memory-feedback')
  box.innerHTML = ''
  if ((offFailed || state.offFailed) && !root.hasAttribute('data-notes')) {
    box.innerHTML = '<span role="alert">Memory paused</span><button data-retry-off>Retry</button>'
    q('[data-retry-off]').onclick = () => change({mode:'off'},'Memory off.')
  } else if (state.paused && (!state.excluded || state.accountChanged)) {
    box.textContent = state.accountChanged ? 'Account changed · Memory paused' : 'Memory paused'
  } else if (root.hasAttribute('data-notes') && state.undoRevision && !state.busy && enabled(state)) {
    box.innerHTML = 'Memory updated<button data-undo>Undo</button>'
    q('[data-undo]').onclick = () => change({undo:state.undoRevision},'Change undone.')
  }
}

function toggle(id,label,checked) {
  return `<label class="motion-switch">${label}<input type="checkbox" role="switch" id="${id}" ${checked?'checked':''}></label>`
}

function preferences(ui,state) {
  const {body,q,change,esc,project} = ui
  body.innerHTML = `
    <fieldset class="memory-modes"><legend>Current and future projects in this Lab</legend>
      <div>${modes.map(([value,label])=>`<label>
        <input type="radio" name="memory-mode" value="${value}" ${state.mode===value?'checked':''}
          ${state.busy && value!=='off'?'disabled':''}>${label}</label>`).join('')}</div>
    </fieldset>
    <fieldset id="memory-sources" ${state.busy?'disabled':''}><legend>Learn from</legend>
      <div>${toggle('learn-files','Project files',state.mode==='auto'?state.files:true)}
      ${toggle('learn-feedback','Decisions &amp; feedback',state.feedback)}</div>
    </fieldset>
    <fieldset id="memory-sharing" ${state.busy?'disabled':''}>
      ${toggle('share-project','Share project memory',state.share)}
      <small>Chief and permanent members only. Notes never cross projects.</small>
    </fieldset>
    <footer><small>Eligible notes may be sent to ${esc(state.destination || 'the connected model provider')}.</small>
      <button class="primary" data-memory-save>Save</button></footer>
    <div id="memory-exclusion">
      ${toggle('exclude-project','<span>Exclude this project <small>'+esc(project.name)+'</small></span>',state.excluded)}
    </div>`
  const save = q('[data-memory-save]')
  const mode = () => q('[name=memory-mode]:checked').value
  const files = q('#learn-files'), feedback = q('#learn-feedback')
  const show = () => {
    q('#memory-sources').hidden = mode()!=='auto'
    q('#memory-sharing').hidden = save.parentElement.hidden = save.hidden = mode()==='off'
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
  const draft = () => ({
    mode:mode(), files:mode()==='auto' && files.checked, feedback:mode()==='auto' && feedback.checked,
    share:q('#share-project').checked, policyRevision:state.policyRevision
  })
  save.onclick = () => change(draft(),'Preferences saved.')
  projectExclusion(ui,state,draft)
  show()
}

function projectExclusion({q,change,project},state,draft) {
  const control = q('#exclude-project')
  control.setAttribute('aria-label','Exclude this project '+project.name)
  control.closest('label').title = project.cwd || project.name
  control.disabled = !!state.excluded && !!state.busy
  control.onchange = async () => {
    const exclude = control.checked
    const pending = draft()
    await change({exclude,policyRevision:state.policyRevision},exclude?'Project excluded.':'Project included.')
    if (!control.isConnected && pending.mode!=='off' && q('#exclude-project')) restoreDraft(q,pending)
  }
}

function restoreDraft(q,pending) {
  const selected = q('[name=memory-mode][value="'+pending.mode+'"]')
  if (selected.disabled) return
  selected.checked = true
  if (pending.mode==='auto') {
    q('#learn-files').checked = pending.files
    q('#learn-feedback').checked = pending.feedback
  }
  q('#share-project').checked = pending.share
  selected.dispatchEvent(new Event('change',{bubbles:true}))
}

function confirmation({body,q,paint,root,status},text,action,submit) {
  status('')
  root.scrollTop = 0
  body.innerHTML = `${text}<footer><button data-cancel>Cancel</button>${action}</footer>`
  q('[data-cancel]').onclick = () => {
    paint()
    q('[data-audience][aria-pressed=true], [name=memory-mode]:checked').focus()
  }
  q('.primary').onclick = submit
  return q('[data-cancel]')
}

function confirmAccount(ui,data,token) {
  return confirmation(ui,`<h4>Account changed</h4>
    <p>Link existing notes from every project and department in this desktop Lab to the new account?</p>
    <p>Excluded projects stay excluded until you include them. Notes stay within each project.</p>`,
    '<button class="primary" data-confirm-scope>Link and save</button>',
    ()=>ui.change({...data,confirmScope:token},'Preferences saved.'))
}

function confirmShare(ui,{id,revision},result) {
  const source = ui.q('[data-audience][aria-pressed=true]')
  return confirmation(ui,`<h4>Share to project</h4>
    <div class="memory-transfer">
      <div>${source.innerHTML}</div>
      <span aria-hidden="true">→</span>
      <div>${avatar('chief','done')}<span>${ui.esc(ui.project.name)}</span></div>
    </div>
    <blockquote>${ui.esc(result.text)}</blockquote>
    <p>Chief and all permanent members of ${ui.esc(ui.project.name)}, including future members, can use this copy. Edits and deletions stay separate.</p>`,
    '<button class="primary" data-confirm-share>Share to project</button>',
    ()=>ui.change({id,revision,confirmShare:result.preview},'Shared to project.'))
}

function filters(q) {
  return {search:q('.memory-filter input').value,pinned:q('[data-pinned]').getAttribute('aria-pressed')==='true'}
}

function enabled(state) {
  return !state.excluded && state.mode!=='off' && state.localMode!=='off'
}

function writable(state,audience) {
  return !state.busy && !state.paused && enabled(state) && (audience || state.share)
}

function noteStatus(state,audience) {
  if (state.excluded) return '<p>This project is excluded.</p>'
  if (state.paused) return ''
  if (!enabled(state)) return '<p>Memory is off.</p>'
  if (state.busy) return '<p>Editing is paused while work is running.</p>'
  if (!audience && !state.share) return '<p>Project sharing is off.</p>'
  return ''
}

function audienceMap({groups,project,esc},audience) {
  const members = new Map(groups.map(d=>[d.id,[]]))
  for (const bot of project.bots || []) {
    if (!bot.temporary) members.get(bot.departmentId)?.push(bot)
  }
  const shortcuts = groups.map(d=>{
    const people = members.get(d.id)
    const faces = people.slice(0,3).map(b=>avatar(b.kind,'done')).join('')
    const description = people.map(b=>b.name).join(', ') || 'No members'
    return `<button data-audience="${esc(d.id)}" aria-pressed="${d.id===audience}" aria-label="Department · ${esc(d.name)}" title="${esc(d.name)} · ${esc(description)}">
      <i class="cluster" aria-hidden="true">${faces || icons.folder}</i><span>${esc(d.name)}</span></button>`
  })
  return `<div class="memory-map" role="group" aria-label="Note audience">
    <svg class="memory-sky" viewBox="0 0 340 112" aria-hidden="true" preserveAspectRatio="none">
      <g fill="none" stroke="currentColor" stroke-width=".75">
        <path opacity=".36" d="M-10 87 Q82 18 174 51 T350 26"/>
        <ellipse cx="170" cy="50" rx="157" ry="33" transform="rotate(-9 170 50)" stroke-dasharray="2 5"/>
        <path opacity=".55" d="M-15 17 Q58 12 95 43 T350 80"/>
      </g>
      <g fill="currentColor">
        <circle cx="36" cy="57" r="2.6"/><circle cx="279" cy="58" r="2.3"/><circle cx="257" cy="19" r="1.7"/>
        <path d="M82 15q0 7 6 7-6 0-6 7 0-7-6-7 6 0 6-7m221 50q0 6 5 6-5 0-5 6 0-6-5-6 5 0 5-6M54 74q0 4 4 4-4 0-4 4 0-4-4-4 4 0 4-4"/>
      </g>
    </svg>
    <button class="memory-home" data-audience="" aria-label="Project" aria-pressed="${!audience}" title="Project notes">
      ${avatar('chief','done')}<span id="memory-project" title="${esc(project.cwd || project.name)}">${esc(project.name)}</span>
    </button>
    ${departmentList(shortcuts)}
  </div>`
}

function departmentList(shortcuts) {
  if (!shortcuts.length) return '<button data-manage-team>Set up departments</button>'
  const finder = shortcuts.length>4 ? `<div class="department-finder">
    ${icons.search}<input type="search" aria-label="Search departments" placeholder="Search departments" autocomplete="off" spellcheck="false">
    <small aria-live="polite">${shortcuts.length} / ${shortcuts.length}</small>
  </div>` : ''
  return `${finder}<div class="department-window">
    <div class="memory-departments">${shortcuts.join('')}</div>
    <p class="department-empty" hidden>No departments found</p>
  </div>`
}

function bindDepartments(ui,list,current) {
  ui.resize?.disconnect()
  const viewport = list.parentElement
  const edges = () => {
    const {scrollTop,scrollHeight,clientHeight} = list
    viewport.toggleAttribute('data-above',scrollTop>1)
    viewport.toggleAttribute('data-below',scrollHeight-clientHeight-scrollTop>1)
  }
  if (current) list.scrollTop = current.offsetTop - 8
  list.addEventListener('scroll',edges,{passive:true})
  ui.resize = new ResizeObserver(edges)
  ui.resize.observe(list)
  edges()
  const input = ui.q('.department-finder input')
  if (!input) return
  const buttons = Array.from(list.children)
  const names = ui.groups.map(d=>d.name.toLowerCase())
  input.oninput = () => {
    const query = input.value.trim().toLowerCase()
    let count = 0
    buttons.forEach((button,i)=>{
      const match = names[i].includes(query)
      if (match) count++
      if (button.hidden===match) button.hidden = !match
    })
    ui.q('.department-finder small').textContent = count+' / '+buttons.length
    ui.q('.department-empty').hidden = count!==0
    list.hidden = !count
    list.scrollTop = !query && current ? current.offsetTop - 8 : 0
    edges()
  }
  input.onkeydown = event => {
    if (event.isComposing) return
    if (event.key==='Escape' && input.value) {
      event.preventDefault()
      input.value = ''
      input.oninput()
    }
    if (event.key==='Enter' && input.value.trim()) {
      event.preventDefault()
      list.querySelector('button:not([hidden])')?.click()
    }
  }
}

function bindMap(ui,audience,select) {
  const map = ui.q('.memory-map')
  map.onclick = event => {
    const target = event.target.closest('button')
    if (!target) return
    if (target.hasAttribute('data-manage-team')) return document.querySelector('[data-view=people]').click()
    if (target.dataset.audience!==audience) select(target.dataset.audience)
  }
  const current = map.querySelector('[aria-pressed=true]')
  const list = ui.q('.memory-departments')
  if (list) bindDepartments(ui,list,audience ? current : null)
}

function notes(ui,state,audience) {
  const {body,q,groups,esc} = ui
  const canWrite = writable(state,audience)
  const name = audience ? groups.find(d=>d.id===audience)?.name : 'Project'
  const reach = audience ? 'Department only' : 'Chief & permanent members'
  body.innerHTML = `
    ${audienceMap(ui,audience)}
    <div class="memory-row memory-heading">
      <div><h3>${esc(name)} <small title="${state.total} of ${state.limit} notes">· ${state.total} ${state.total===1?'note':'notes'}</small></h3>
      <small>${reach}</small></div>
      ${canWrite?`<button class="primary" data-new-note ${state.total>=state.limit?'disabled':''}>${icons.plus}New note</button>`:''}
    </div>
    ${canWrite && state.total>=state.limit?'<p>Note limit reached. Forget a note to make room.</p>':''}
    ${noteStatus(state,audience)}
    <div class="memory-row memory-filter">
      <div>${icons.search}<input type="search" aria-label="Search notes" placeholder="Search notes"></div>
      <button data-pinned aria-pressed="false">Pinned</button>
    </div>
    <div data-results></div>`
  if (ui.filters) {
    q('.memory-filter input').value = ui.filters.search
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
      <small>${note.state==='disputed'?'Needs review · ':''}${note.pinned?'Pinned · ':''}${sources[note.origin] || 'Saved'} · ${new Date(note.updatedAt).toLocaleDateString()}</small>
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
    q('.memory-filter input').focus()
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

function editor({body,q,paint,change,esc,scopeName,cancelSearch,root,status},note) {
  status('')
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
    q('[data-audience][aria-pressed=true], [name=memory-mode]:checked').focus()
  }
  q('form').onsubmit = event => {
    event.preventDefault()
    event.stopPropagation()
    if (!q('form .primary').disabled) change({id:note?.id,revision:note?.revision,text:text()},'Note saved.')
  }
}
