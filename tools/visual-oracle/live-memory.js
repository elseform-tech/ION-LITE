// Each scenario runs in a newly launched Tauri process on one disposable profile.
state => window.liveMemoryProbe = (async () => {
  const q = key => document.querySelector(key)
  const all = key => [...document.querySelectorAll(key)]
  const check = (v,msg) => { if (!v) throw Error(msg) }
  const wait = async (label,test,ms=20000) => {
    const until = performance.now()+ms
    while (!test()) {
      const problem = q('#department-memory[data-mode=off] [role=status]')?.innerText || q('#dialog[open] .error')?.innerText || q('#saveError')?.innerText
      check(!problem && performance.now()<until,label+' '+(problem || q('#dialog[open] [role=status]')?.innerText || q('#notice')?.innerText || 'timeout'))
      await new Promise(resolve=>setTimeout(resolve,80))
    }
  }
  const click = key => {
    const b = q(key)
    check(b?.offsetWidth && !b.disabled,'Unavailable '+key)
    b.click()
  }
  const set = (key,value) => {
    const field = q(key)
    field.value = value
    field.dispatchEvent(new Event('input',{bubbles:true}))
    field.dispatchEvent(new Event('change',{bubbles:true}))
    check(field.value===value,'Missing option '+value)
  }
  const team = () => { if (q('#people').hidden) click('#views [data-view=people]') }
  const group = name => '#team .department:has([data-group] [title="'+name+'"])'
  const open = async name => {
    team()
    await wait(name,()=>q(group(name)))
    click(group(name)+' [data-memory-department]')
    await wait('Memory',()=>q('#department-memory')?.dataset.mode)
  }
  const close = () => click('#dialog [data-action=close]')
  const notes = () => all('[data-memory-note]').map(n=>n.textContent)
  const seed = state==='memory-live-learn', recall = state==='memory-live-recall'
  const empty = state==='memory-live-forgotten', skip = state==='memory-live-skip'
  const other = state==='memory-live-isolation'
  check(seed||recall||empty||skip||other,'Unknown live memory phase')
  await wait('Project',()=>q('#project')?.innerText.trim()==='Northstar' && !q('#model')?.disabled && q('#launch').hidden,45000)
  team()
  if (seed) {
    check(!q('#team [data-group]'),'Expected new profile')
    for (const [name,members] of [['Release',['engineering','research']],['Studio',['design']]]) {
      click('#add-team [data-action=add-department]')
      set('#departmentForm [name=name]',name)
      set('#departmentForm [name=description]','Verify project conventions independently.')
      for (const id of members) click('#departmentForm [name=member][value='+id+']')
      click('#departmentForm .primary')
      await wait('Saved '+name,()=>!q('#dialog[open]') && q(group(name)))
    }
  }
  const name = other?'Studio':'Release'
  await open(name)
  if (seed) {
    check(q('#department-memory').dataset.mode==='off','Must start off')
    click('[data-preferences]')
    click('input[name=memory-mode][value=auto]')
    click('[data-memory-save]')
    await wait('Verified account and enabled Automatic',()=>q('#department-memory').dataset.mode==='auto',30000)
  } else {
    check(q('#department-memory').dataset.mode==='auto' && q('[data-new-note]'),'Automatic inactive after restart')
    check(notes().length===(other?0:2),'Wrong number of department notes')
  }
  if (empty) {
    while (notes().length) {
      const n = notes().length
      click('[data-memory-forget]')
      click('[data-confirm-forget]')
      await wait('Forgotten',()=>notes().length<n)
    }
  }
  close()
  click('#people [data-action=close-panel]')
  click('#sidebar [data-action=new]')
  await wait('New chat',()=>q('main.empty') && !q('#model').disabled && !q('#prompt').value)
  const type = text => {
    q('#prompt').focus()
    check(document.execCommand('insertText',false,text),'Unable to enter prompt')
  }
  const target = seed || skip || empty ? 'Engineering' : name
  type('@'+target)
  await wait('Picker',()=>q('#mentions [aria-selected=true]')?.innerText.includes(target))
  click('#mentions [aria-selected=true]')
  if (recall) {
    click('#recipients .include-everyone[aria-pressed=false]')
    check(q('.include-everyone[aria-pressed=true]')?.textContent.includes('2'),'Roster size')
  }
  const job = seed ? 'Compute 17 times 23 without tools. Return just the number.' :
    'Read ONLY the Department memory reference block supplied to you in your current assignment. Return every exact project filename it mentions, or just NONE if no such block is present. No tools, file access, guessing or other context.'
  type('Use ion_dispatch once to assign '+(recall?'every required member independently in parallel':'one required member')+
    ' a read-only task. Pass the following task verbatim. Do not inspect files yourself. Wait for all reports and repeat the results. Task: '+job)
  if (skip) {
    click('#access')
    click('#skip-memory')
    close()
  }
  click('#send')
  await wait('Submitted',()=>q('article .prompt-text'))
  team()
  const progress = new Set(), previews = new Map()
  let overlap = false
  await wait('Completion',()=>{
    const label = q(group(name)+' .department-progress')?.innerText
    if (label) progress.add(label)
    const working = all(group(name)+' [data-status=Working]')
    if (working.length===2) overlap=true
    for (const b of all(group(name)+' [data-report]')) {
      if (b.offsetWidth && b.textContent.trim() && b.scrollWidth<=b.clientWidth)
        previews.set(b.dataset.report,b.textContent.trim())
    }
    check(!q('.collaboration')?.open,'Activity opened automatically')
    return !q('#send.running') && !!q('article > .reply .answer')?.innerText.trim()
  },185000)
  const count = recall ? 2 : 1
  const toggle = group(name)+' [data-group]'
  if (q(toggle)?.getAttribute('aria-expanded')==='false') click(toggle)
  const buttons = all(group(name)+' [data-report]')
  check(buttons.length===count && q('.collaboration') && !q('.collaboration').open,'Missing reports or Activity')
  const final = q(group(name)+' .department-progress')?.textContent
  const reports = []
  for (const button of buttons) {
    const id = button.dataset.report
    button.click()
    const detail = document.getElementById('j'+id)
    check(detail?.open && detail.parentElement.open && document.activeElement===detail.querySelector('summary'),'Report did not open')
    reports.push(id)
    detail.parentElement.querySelector('summary').click()
    team()
  }
  if (seed || empty) {
    await open(name)
    check(notes().length===(seed?2:0),'Unexpected learned facts')
  }
  return {progress:[...progress],final,overlap,reports,previews:[...previews]}
})()
