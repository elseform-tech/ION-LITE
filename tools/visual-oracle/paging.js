/* global document, window, Event, KeyboardEvent, Response, setTimeout */
// One offline WebView pass over a migrated profile. All history comes from the host.
async state => {
  const q = selector => document.querySelector(selector)
  const check = (ok,label) => { if (!ok) throw Error('Paging: '+label) }
  const pause = () => new Promise(resolve=>setTimeout(resolve,35))
  const wait = async (label,test) => {
    for (let n=0;n<300;n++) {
      if (test()) return
      await pause()
    }
    throw Error('Paging timeout: '+label)
  }
  const click = node => {
    check(node?.getClientRects().length && !node.disabled && node.getAttribute('aria-disabled')!=='true','unavailable control')
    node.click()
  }
  const articles = () => [...document.querySelectorAll('#messages > article')]
  const chats = () => [...document.querySelectorAll('#tasks .task')]
  const select = id => click(q('#tasks [data-task="'+id+'"]'))
  const more = () => q('#tasks [data-action=more-chats]')
  const older = () => q('#older')
  const thread = q('#thread')
  const verify = (article,prompt,answer) => {
    check(article.querySelector('.prompt-text')?.innerText===prompt,'wrong prompt for '+prompt)
    check(article.querySelector(':scope > .reply .answer')?.innerText.trim()===answer,'wrong answer for '+prompt)
    const panel = article.querySelector('.collaboration')
    check(panel && !panel.open,'Activity opened automatically')
    // Empty turns hide the whole disclosure. WebKit includes hidden descendants in innerText there.
    if (panel.getClientRects().length)
      check(panel.querySelector('summary').innerText.trim()==='Activity','Collapsed Activity leaked details')
  }
  const single = async title => {
    await wait(title,()=>articles().length===1 && q('#messages .prompt-text')?.innerText===title &&
      q('#messages .reply .answer')?.innerText.trim()==='Saved '+title)
    verify(articles()[0],title,'Saved '+title)
  }
  const history = async count => {
    await wait(count+' turns',()=>articles().length===count && q('#messages article:last-child .reply .answer')?.innerText.trim()==='Answer 23')
    articles().forEach((article,i)=>{
      const n = 24-count+i
      verify(article,'Question '+n,'Answer '+n)
    })
    check(older().hidden===(count===23),'incorrect earlier-page boundary')
  }
  const activeId = i => i===54 ? 'skew' : i ? 'active'+i : 'long'
  const sidebar = async archived => {
    const prefix = archived ? 'archived' : 'active'
    await wait(prefix+' first page',()=>chats().length===50 && more())
    const button = more()
    button.focus()
    click(button)
    await wait(prefix+' last page',()=>chats().length>=54 && !more())
    check(chats().length===(archived || chats().at(-1).dataset.task!=='skew' ? 54 : 55),'wrong sidebar size')
    check(document.activeElement===chats()[50],prefix+' focus lost')
    chats().forEach((row,i)=>{
      const id = archived ? 'archived'+(i+1) : activeId(i)
      check(row.dataset.task===id,'unexpected sidebar order at '+id)
    })
  }
  check(state==='paging','wrong scenario')
  await wait('ready',()=>q('#project')?.innerText.trim()==='Northstar' && q('#launch')?.hidden)
  if (q('#recent').hidden) click(q('[data-view=recent]'))
  await wait('initial sidebar',()=>chats().length===50 && more())
  const initial = chats().map(row=>row.dataset.task)
  check(!initial.includes('active53') && !articles().length,'search needs unloaded history')
  click(q('[data-action=search]'))
  await wait('chat search',()=>q('#query'))
  const search = text => {
    const field = q('#query')
    field.value = text
    field.dispatchEvent(new Event('input',{bubbles:true}))
  }
  const results = () => [...document.querySelectorAll('#results .task[data-task]')]
  const nextResults = () => q('#results [data-action=more-results]')
  for (const [term,id,title] of [['Question 1','long','Long history'],['Saved Active 53','active53','Active 53']]) {
    search(term)
    await wait(term,()=>results().length===1 && results()[0].dataset.task===id)
    check(results()[0].title===title && !nextResults(),'wrong transcript search match')
  }
  search('Saved Active ')
  await wait('first search page',()=>results().length===50 && nextResults())
  click(nextResults())
  await wait('last search page',()=>results().length===53 && !nextResults())
  check(results().every((row,i)=>row.dataset.task==='active'+(i+1)),'missing or repeated search result')
  search('')
  await wait('cleared search',()=>q('#results [data-task=long]') && !q('#results [data-task=active53]') && !nextResults())
  click(q('#dialog [data-action=close]'))
  await wait('closed search',()=>!q('#dialog[open]'))
  check(!articles().length && chats().length===initial.length &&
    chats().every((row,i)=>row.dataset.task===initial[i]),'search altered sidebar or selected a chat')
  await sidebar(false)
  const active = chats().length
  select('long')
  await history(10)
  let maxDriftPx = 0
  for (const count of [20,23]) {
    // Stay outside the automatic near-top load zone while exercising the button.
    thread.scrollTop = 160
    await pause()
    const bounds = thread.getBoundingClientRect()
    const anchor = articles().find(a=>a.getBoundingClientRect().bottom>bounds.top)
    const top = anchor.getBoundingClientRect().top
    click(older())
    await history(count)
    await pause()
    check(anchor.isConnected,'replaced reading anchor')
    maxDriftPx = Math.max(maxDriftPx,Math.abs(anchor.getBoundingClientRect().top-top))
    check(maxDriftPx<=2,'reading anchor drift '+maxDriftPx)
  }

  // A long transcript can pass underneath the fixed, transparent Ion controls.
  const mascot = q('#mascot')
  const iconTop = mascot.getBoundingClientRect().top
  const name = q('#sidebar header #ion-name')
  check(name?.offsetWidth && !q('#views #ion-name, #brand') && iconTop >= 15 &&
    q('#views [data-view=customize]').getBoundingClientRect().right <= mascot.getBoundingClientRect().left &&
    q('#views [data-view=people]').getBoundingClientRect().left >= mascot.getBoundingClientRect().right, 'Ion name or controls misplaced')
  const first = articles()[0].querySelector('.prompt-text')
  thread.scrollTop = 0
  await pause()
  check(first.getBoundingClientRect().top > q('#views').getBoundingClientRect().bottom,'initial message behind Ion')
  thread.scrollTop = first.getBoundingClientRect().top - iconTop + 1
  await pause()
  check(thread.getBoundingClientRect().top === 0 && first.getBoundingClientRect().top <= iconTop &&
    mascot.getBoundingClientRect().top === iconTop,'hard stop below the floating avatar')

  // Delay delivery of a genuine response until another task is fully rendered.
  const bridge = window.ionDesktop, post = bridge.post
  let release, delivered = false
  bridge.post = async (route,data) => {
    const result = await post(route,data)
    if (route==='history' && data.task==='active1') {
      await new Promise(resolve=>{ release=resolve })
      delivered = true
    }
    return result
  }
  try {
    select('active1')
    await wait('held history',()=>release)
    check(!articles().length && q('#send').disabled,'previous chat leaked while loading')
    select('active2')
    await single('Active 2')
    release()
    await wait('delayed response',()=>delivered)
    await pause()
    check(q('#tasks .selected')?.dataset.task==='active2','stale selection')
    verify(articles()[0],'Active 2','Saved Active 2')
    check(articles().length===1,'stale history appended')
  } finally {
    release?.()
    bridge.post = post
  }
  select('active1')
  await single('Active 1')
  select('active53')
  await single('Active 53')
  click(q('#archive'))
  await sidebar(true)
  select('archived54')
  await single('Archived 54')
  check(q('#composer').hidden && !q('#restore').hidden,'archived chat is editable')
  click(q('#archive'))
  select('long')
  await history(23)
  // Only expand after measuring both history prepends and returning to the chat.
  const last = articles().at(-1)
  const panel = last.querySelector('.collaboration')
  const summary = panel.querySelector(':scope > summary')
  const continuation = () => panel.querySelector(':scope > [data-action=more-activity]')
  const steps = () => [...panel.querySelectorAll(':scope > .progress > details.update > summary > span')]
  const checkSteps = count => {
    const rows = steps()
    check(rows.length===count && rows.every((row,i)=>row.textContent==='Step '+(i+1)),'missing, duplicated or reordered progress')
    check(last.querySelector(':scope > .reply .answer').innerText.trim()==='Answer 23','final answer replaced')
  }
  summary.scrollIntoView({block:'center'})
  check(!panel.open && !continuation()?.getClientRects().length,'visible continuation before expansion')
  click(summary)
  await wait('first Activity page',()=>panel.open && continuation()?.getClientRects().length)
  checkSteps(100)
  const button = continuation()
  check(button.matches('button:enabled') && button.tabIndex>=0 && button.innerText.trim(),'inaccessible continuation')
  button.focus()
  check(document.activeElement===button,'continuation did not receive focus')
  click(button)
  await wait('last Activity page',()=>steps().length===103 && !continuation()?.getClientRects().length)
  checkSteps(103)
  check(panel.open && document.activeElement===summary,'Activity focus lost on exhaustion')
  // Drop one full response, then catch up via the desktop's focus refresh.
  // Mark only the delivered response copy. The host retains all expanded pages.
  summary.scrollIntoView({block:'center'})
  await pause()
  const top = summary.getBoundingClientRect().top
  const snapshot = bridge.state
  const row = () => q('#tasks [data-task="active1"] span')?.innerText
  const original = row(), marker = original+' (refreshed)'
  const checkSidebar = () => check(chats().length===active && !more() &&
    chats().every((chat,i)=>chat.dataset.task===activeId(i)),'expanded sidebar changed')
  let dropped = false, mark = true
  checkSidebar()
  bridge.state = async () => {
    const response = await snapshot()
    if (!dropped) {
      dropped = true
      return new Response(null,{status:304})
    }
    if (!mark) return response
    const projects = await response.json()
    projects.find(p=>p.id==='northstar').tasks.find(t=>t.id==='active1').title = marker
    return Response.json(projects,{headers:response.headers})
  }
  try {
    window.dispatchEvent(new Event('focus'))
    await wait('dropped snapshot',()=>dropped)
    check(row()===original,'dropped snapshot changed the sidebar')
    checkSidebar()
    window.dispatchEvent(new Event('focus'))
    await wait('full refresh after missed update',()=>row()===marker)
    checkSidebar()
    mark = false
    window.dispatchEvent(new Event('focus'))
    await wait('original sidebar title',()=>row()===original)
    checkSidebar()
    await pause()
    check(document.activeElement===summary && panel.open,'refresh lost Activity focus or disclosure')
    check(Math.abs(summary.getBoundingClientRect().top-top)<=2,'refresh moved reading anchor')
    checkSteps(103)
  } finally {
    bridge.state = snapshot
  }
  click(summary)
  await pause()
  await history(23)
  verify(last,'Question 23','Answer 23')
  check(!steps()[0].getClientRects().length,'progress visible after collapse')
  click(summary)
  check(panel.open,'failed to reopen Activity')
  click(q('[data-action=new]'))
  await wait('disconnected old Activity',()=>!panel.isConnected)
  select('long')
  await history(23)
  // Check modal focus return without changing preferences or accounts.
  const input = q('#prompt')
  input.focus()
  check(document.activeElement===input,'composer did not receive focus')
  const shortcut = new KeyboardEvent('keydown',{key:',',metaKey:true,bubbles:true,cancelable:true})
  input.dispatchEvent(shortcut)
  const dialog = q('#dialog')
  await wait('Settings shortcut',()=>dialog.open && q('#prefs-look')?.getClientRects().length)
  check(shortcut.defaultPrevented && dialog.contains(document.activeElement),'Settings did not take focus')
  check(q('#modalTitle').innerText==='Settings' && q('[data-settings=look]').getAttribute('aria-pressed')==='true',
    'unexpected Settings section')
  const close = q('#dialog [data-action=close]')
  close.focus()
  check(document.activeElement===close && close.tabIndex>=0,'Settings close button not keyboard accessible')
  click(close)
  await wait('Settings focus return',()=>!dialog.open && document.activeElement===input)
  check(q('#tasks .selected')?.dataset.task==='long' && !input.value,'Settings changed the selected chat or draft')
  await history(23)
  select('active3')
  const preview = '#messages .reply ion-preview'
  await wait('local image preview',()=>q(preview+' button[aria-label="Enlarge Pixel"]')?.getClientRects().length)
  const image = q(preview+' img')
  await image.decode()
  check(image.naturalWidth===1 && image.naturalHeight===1 && image.getClientRects().length,'local PNG not decoded')
  const enlarge = q(preview+' .expand')
  enlarge.focus()
  check(document.activeElement===enlarge,'Enlarge did not receive focus')
  click(enlarge)
  await wait('enlarged local image',()=>q('dialog.viewer[open] img')===image)
  const dismiss = q('dialog.viewer [aria-label="Close preview"]')
  dismiss.focus()
  check(document.activeElement===dismiss,'Close preview did not receive focus')
  click(dismiss)
  await wait('preview focus return',()=>!q('dialog.viewer') && document.activeElement===enlarge && q(preview+' img')===image)
  check(q('#tasks .selected')?.dataset.task==='active3' && articles().length===1 &&
    q('article .prompt-text')?.innerText==='Active 3','preview changed the selected chat')
  select('long')
  await history(23)
  const report = {previewFocusReturned:true,settingsFocusReturned:true,newChatCollapsed:true,turns:23,active,archived:54,maxDriftPx,staleIgnored:true,missedUpdateRecovered:true,activity:103,searchMatches:53}
  if (active===55) {
    // Measure input to the first animation frame with the expected DOM, including search debounce.
    const timed = async (action,ready) => {
      const start = window.performance.now()
      action()
      while (window.performance.now()-start<10000) {
        await new Promise(resolve=>window.requestAnimationFrame(resolve))
        const elapsed = window.performance.now()-start
        if (ready()) return elapsed
      }
      throw Error('Paging timeout: skewed history')
    }
    const pages = [], counts = [], nodes = []
    bridge.post = async (route,data) => {
      const result = await post(route,data)
      if (route==='history' && data.task==='skew') pages.push(result.turns.length)
      return result
    }
    try {
      const page = async (action,count) => {
        const ms = await timed(action,()=>articles().length===count &&
          articles().at(-1).querySelector('.prompt-text').innerText==='Deep entry 10000')
        counts.push(articles().length)
        nodes.push(document.querySelectorAll('#messages *').length)
        articles().forEach((article,i)=>{
          const n = 10001-count+i
          verify(article,'Deep entry '+n,('Reply '+n).padEnd(1024,'x'))
        })
        check(!older().hidden,'missing earlier deep history')
        return ms
      }
      const firstPageMs = await page(()=>select('skew'),10)
      const nextPageMs = await page(()=>click(older()),20)
      click(q('[data-action=search]'))
      await wait('rare search field',()=>q('#query'))
      const rareSearchMs = await timed(()=>search('rare-cobalt-needle'),()=>
        results().length===1 && results()[0].dataset.task==='skew' && !nextResults())
      check(articles().length===20,'search materialized extra history')
      click(q('#dialog [data-action=close]'))
      report.skew = {pages,articles:counts,nodes,firstPageMs,nextPageMs,rareSearchMs}
    } finally {
      bridge.post = post
    }
  }
  return report
}
