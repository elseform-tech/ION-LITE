// Inject seed(project) from team-workload.mjs before evaluating in either renderer.
async state => {
  const task = null
  const q = selector => document.querySelector(selector)
  // Keep the timeout and correctness checks live when WebKit suspends frames.
  let timerSamples = 0
  const frame = () => new Promise(resolve => {
    const id = requestAnimationFrame(() => { clearTimeout(timer); resolve() })
    const timer = setTimeout(() => { cancelAnimationFrame(id); timerSamples++; resolve() },1000)
  })
  const check = (ok,label) => { if (!ok) throw Error(label) }
  const wait = async (label,condition,timeout=10000) => {
    const until = performance.now()+timeout
    while (!condition()) {
      check(performance.now()<until,label+' timed out')
      await frame()
    }
  }
  const set = (selector,value) => {
    const field = q(selector)
    field.value = value
    field.dispatchEvent(new Event('input',{bubbles:true}))
    field.dispatchEvent(new Event('change',{bubbles:true}))
    check(field.value===value,'Unavailable '+value)
  }
  check(state==='live-team' && task,'Missing live-team workload')
  await wait('Project',()=>q('#model')?.disabled===false && q('#launch')?.hidden!==false,45000)
  q('#views [data-view=people]').click()
  check(!q('article, #team [data-group]'),'Expected fresh project')
  const model = 'gpt-6.3-astra', effort = 'low'
  const input = q('#prompt')
  const rust = !!window.ionDesktop
  for (const {department,botId} of task.teams) {
    q('#team [data-bot="'+botId+'"]').click()
    set('#botForm [name=model]',model)
    set('#botForm [name=effort]',effort)
    q('#botForm .primary').click()
    await wait('Saved routing',()=>!q('#botForm') || !q('#dialog[open]'))
    q('#add-team [data-action=add-department]').click()
    set('#departmentForm [name=name]',department)
    q('#departmentForm [name=member][value='+botId+']').click()
    q('#departmentForm .primary').click()
    await wait(department,()=>!q('#dialog[open]') && q('#team [data-group] [title="'+department+'"]'))
  }
  // Wait for modal focus restoration before typing a mention in WebKit.
  await frame()
  set('#model',model)
  set('#effort',effort)
  const type = text => {
    input.focus()
    input.setSelectionRange(input.value.length,input.value.length)
    check(document.execCommand('insertText',false,text),'Unable to type')
  }
  for (const {department} of task.teams) {
    type('@'+department)
    const pick = '#mentions [aria-selected=true]'
    await wait(department+' picker',()=>q(pick)?.innerText.includes(department))
    if (rust) check(q(pick).matches('[data-recipient-kind="department"]'),'Department option mislabeled')
    q(pick).click()
    check(input.value.endsWith('@'+department+' '),'Missing selected department')
  }
  type(task.prompt.slice(input.value.length))
  if (rust) {
    const chips = [...document.querySelectorAll('#recipients [data-recipient-kind="department"]')]
    check(chips.length===task.teams.length && task.teams.every(({department}) =>
      chips.some(chip=>chip.getClientRects().length && chip.innerText.includes(department) && chip.querySelector('small')?.textContent==='Department')),'Selected departments missing')
  }
  await new Promise(resolve=>setTimeout(resolve,1000))
  check(input.value===task.prompt && !q('#send').disabled,'Prompt unavailable')
  check(q('#model').value===model && q('#effort').value===effort,'Selection changed')
  let active = false, overlapObserved = false, firstMs = null, firstChiefMs = null, firstFinalMs = null, firstWorkerDataMs = null, firstDispatchMs = null
  let hidden = document.hidden, endMs = null
  let activityClicked = false
  document.addEventListener('click', event => {
    if (event.target.closest('.collaboration > summary')) activityClicked = true
  }, {capture:true})
  const start = performance.now()
  q('#send').click()
  for (;;) {
    await frame()
    const ms = Math.round(performance.now()-start)
    check(ms<300000,'Team turn exceeded five minutes')
    hidden ||= document.hidden
    active ||= !!q('#send.running')
    const panel = q('.collaboration')
    if (rust && panel) check(!q('#recipients [data-recipient-kind]'),'Department chips survived send')
    check(!panel?.open,activityClicked ? 'Activity clicked during benchmark' : 'Activity opened without a summary click')
    const rows = [...document.querySelectorAll('.collaboration > details[id]')]
    overlapObserved ||= rows.filter(row=>row.querySelector(':scope > summary [aria-label="Working"]')).length===2
    const visible = el => el?.getClientRects().length ? el.innerText.trim().replace(/\s+/g,' ') : ''
    const jobs = rows.map(row=>{
      // Observe the renderer model without opening Activity or the report.
      check(!row.open,'Worker report opened without user input')
      const name = row.querySelector('summary b')?.textContent
      const team = task.teams.find(t=>t.name===name)
      const report = (row.job?.text || '').trim().replace(/^`(.*)`$/,'$1').replace(/\s+/g,' ')
      const department = row.querySelector('.role-reason')?.textContent.split(' — ')[0]
      const done = !!row.querySelector('.job-outcome')
      return {id:row.id.slice(1),name,department,report,done,correct:!!team && done && department===team.department && report===team.report}
    })
    const answer = visible(q('article > .reply .answer'))
    if (rows.length) firstDispatchMs ??= ms
    if (answer && task.expected.startsWith(answer)) firstFinalMs ??= ms
    if (jobs.some(j=>j.report)) firstWorkerDataMs ??= ms
    if (answer) firstChiefMs ??= ms
    if (answer) firstMs ??= ms
    if (!active || q('#send.running')) continue
    endMs ??= ms
    if (ms-endMs<1000 && jobs.some(j=>j.done && !j.report)) continue
    const correct = answer===task.expected && !q('article > .reply .error') && jobs.length===2 &&
      task.teams.every(team=>jobs.some(j=>j.name===team.name && j.correct))
    return {model,effort,hidden,timerSamples,firstMs,firstChiefMs,firstFinalMs,firstWorkerDataMs,firstDispatchMs,endMs,expected:task.expected,answer,correct,jobs,overlapObserved}
  }
}
