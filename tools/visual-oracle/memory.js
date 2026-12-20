// Each WebKit process shares only the disposable sandbox.
state => window.memoryProbe = (async () => {
  const q = selector => document.querySelector(selector)
  const check = (ok,label) => { if (!ok) throw Error(label) }
  const wait = async (label,condition) => {
    for (let i=0;i<300;i++) {
      if (await condition()) return
      await new Promise(resolve=>setTimeout(resolve,50))
    }
    throw Error('Timed out waiting for '+label)
  }
  const click = selector => {
    const button = q(selector)
    check(button?.getClientRects().length && !button.disabled,'Unavailable '+selector)
    button.click()
  }
  const set = (selector,value) => {
    const field = q(selector)
    field.value = value
    field.dispatchEvent(new Event('input',{bubbles:true}))
    field.dispatchEvent(new Event('change',{bubbles:true}))
    check(field.value===value,'Missing option '+value)
  }
  const memory = '#team .department:has([data-group] [title="Release"]) [data-memory-department]'
  const modeValue = () => q('#department-memory')?.dataset.mode
  const note = '#dialog [data-memory-note]'
  const hasNpm = () => (q(note)?.value || q(note)?.textContent || '').includes('Project root contains package-lock.json (npm lockfile).')
  const open = async () => {
    if (q('#people').hidden) click('#views [data-view=people]')
    await wait('department memory button',()=>q(memory)?.offsetWidth)
    click(memory)
    await wait('department memory editor',()=>q('#dialog[open] #department-memory [data-preferences]')?.offsetWidth)
  }
  let project
  const save = async mode => {
    click('[data-preferences]')
    click('input[name=memory-mode][value='+mode+']')
    const bridge = window.ionDesktop
    const post = bridge.post
    let committed = false
    bridge.post = async (...args) => {
      if (args[0]==='memory') project = args[1].project
      const result = await post(...args)
      if (result?.mode===mode) committed = true
      return result
    }
    try {
      click('#dialog [data-memory-save]')
      await wait('committed '+mode+' mode',()=>committed && modeValue()===mode)
    } finally { bridge.post = post }
  }
  const checkNotes = async () => {
    click('[data-new-note]')
    set('#memory-form textarea','Release\ncheck')
    click('#memory-form [name=pinned]')
    click('#memory-form .primary')
    await wait('saved note',()=>q(note)?.textContent==='Release check')
    click('[data-edit]')
    set('#memory-form textarea','Verify changelog')
    click('#memory-form .primary')
    await wait('edited note',()=>q(note)?.textContent==='Verify changelog')
    const department = q('[data-notes]').dataset.notes
    const update = body => window.ionDesktop.post('memory',{project,department,viewDepartment:'',...body})
    for (let i=1;i<200;i++) await update({text:'Release checklist item '+i,pinned:false})
    click('[data-notes]')
    await wait('200 notes',()=>document.querySelectorAll(note).length===200)
    check(q('[data-new-note]').disabled,'Full department should disable Add')
    const pane = q('#department-memory > section')
    pane.scrollTop = pane.scrollHeight
    const filter = q('.memory-filter')
    check(filter.getBoundingClientRect().top>=pane.getBoundingClientRect().top-1,'Search scrolled away')
    click('[data-pinned]')
    check(document.querySelectorAll(note).length===1 && q(note).textContent==='Verify changelog','Pinned filter')
    click('[data-pinned]')
    set('.memory-filter input','item 142')
    check(document.querySelectorAll(note).length===1,'Filtered row count')
    click('[data-pin]')
    await wait('pinning filtered result',()=>q('[data-pin]')?.textContent==='Unpin')
    click('[data-memory-forget]')
    click('[data-entry] [data-cancel]')
    check(document.activeElement===q('[data-memory-forget]'),'Cancel lost focus')
    click('[data-memory-forget]')
    click('[data-confirm-forget]')
    await wait('forgetting filtered result',()=>!q(note))
    set('.memory-filter input','')
    check(document.querySelectorAll(note).length===199,'Wrong note count after forget')
    await update({clear:true})
    click('[data-notes]')
    await wait('cleared department',()=>!q(note))
  }
  const dispatch = async (everyone,skip=false) => {
    click('#dialog [data-action=close]')
    if (!q('#people').hidden) click('#people [data-action=close-panel]')
    click('#sidebar [data-action=new]')
    await wait('new chat',()=>q('main.empty') && !q('#prompt').value && !q('#model').disabled)
    const type = text => {
      q('#prompt').focus()
      check(document.execCommand('insertText',false,text),'Unable to enter test message')
    }
    type(everyone?'@Rel':'@Eng')
    const pick = '#mentions [aria-selected=true]'
    await wait('mention picker',()=>q(pick)?.innerText.includes(everyone?'Release':'Engineering'))
    click(pick)
    if (everyone) {
      click('#recipients .include-everyone[aria-pressed=false]')
      check(q('#recipients .include-everyone[aria-pressed=true]'),'Include everyone was not selected')
    }
    type('Test dispatch')
    check(q('#prompt').value===(everyone?'@Release':'@Engineering')+' Test dispatch','Incorrect mention')
    if (skip) {
      click('#access')
      click('#skip-memory')
      click('#dialog [data-action=close]')
    }
    click('#send')
    await wait('completed synthetic dispatch',()=>!q('#send.running') &&
      q('article > .reply .answer')?.innerText.trim()==='Dispatch complete')
    check(!q('.collaboration').open,'Dispatch expanded Activity')
    await open()
    if (state!=='memory-forgotten') await wait('automatic npm note',hasNpm)
  }
  await wait('sandbox project',()=>q('#project')?.innerText.trim()==='Northstar' && !q('#model')?.disabled)
  if (state==='memory') {
    click('#views [data-view=people]')
    click('#add-team [data-action=add-department]')
    set('#departmentForm [name=name]','Release')
    set('#departmentForm [name=description]','Check release inputs')
    click('#departmentForm [name=member][value=engineering]')
    click('#departmentForm .primary')
    await wait('department creation',()=>!q('#dialog[open]') && q(memory))
    await open()
    check(modeValue()==='off' && !q(note),'Memory must start disabled and empty')
    await save('auto')
    await checkNotes()
    await dispatch(false)
  } else {
    await open()
    if (state==='memory-account') {
      check(modeValue()==='auto' && q('[data-memory-save]') && !q(note),'Changed account should pause memory')
      click('input[name=memory-mode][value=saved]')
      click('[data-memory-save]')
      await wait('explicit account rebind confirmation',()=>q('[data-confirm-scope]')?.offsetWidth)
      check(modeValue()==='auto','Account switch changed mode without consent')
      click('[data-scope] [data-cancel]')
      check(q('input[name=memory-mode]:checked').value==='auto','Cancel did not retain previous mode')
      return true
    }
    if (state==='memory-reopen') {
      check(modeValue()==='auto' && hasNpm(),'Automatic note missing after restart')
      await dispatch(false,true)
      await dispatch(true)
      await save('saved')
      click('#dialog [data-memory-forget]')
      click('[data-confirm-forget]')
      await wait('forgetting note',()=>!q(note))
    }
    check(modeValue()==='saved' && !q(note) && !/\bnpm\b/i.test(q('#dialog').innerText),
      'Saved-only mode or forgetting did not persist')
    if (state==='memory-forgotten') {
      await save('auto')
      await dispatch(false)
      check(!q(note) && !/\bnpm\b/i.test(q('#dialog').innerText),'Forgotten fact returned after identical work')
    }
  }
  return true
})()
