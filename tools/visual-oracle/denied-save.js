// The native harness changes directory permissions between these UI steps.
async state => {
  const q = selector => document.querySelector(selector)
  const check = (ok,label) => { if (!ok) throw Error(label) }
  const wait = async (label,ready) => {
    for (let i=0;i<200;i++) {
      if (ready()) return
      await new Promise(resolve=>setTimeout(resolve,50))
    }
    throw Error(label)
  }
  const prompt = 'Count the archives'
  const empty = () => q('main.empty') && !q('#tasks .task,article,#send.running')
  const send = () => q('#send:enabled[aria-label="Send"]')
  const failure = () => q('#saveError').getClientRects().length &&
    q('#saveError').innerText.trim()==='Could not save Ion history. Check disk space and permissions.'
  await wait('Project unavailable',()=>q('#project')?.innerText.trim()==='Northstar' &&
    (state!=='pending' || q('#model:enabled')))
  if (q('#recent').hidden) q('[data-view=recent]').click()
  const input = q('#prompt')
  const draft = () => empty() && !input.readOnly && !input.disabled && input.value===prompt && send()
  if (state==='pending') {
    check(empty() && !input.value && !q('#saveError').textContent,'Expected clean composer')
    const original = window.ionDesktop.post
    window.ionDesktop.post = (route,data) => {
      if (route==='turn') {
        check(data.clientOperationId && data.prompt===prompt,'Unexpected admission')
        window.deniedAttempts.push(data.clientOperationId)
      }
      return original(route,data)
    }
    window.deniedAttempts = []
    input.focus()
    check(document.execCommand('insertText',false,prompt) && draft(),'Draft unavailable')
    return {state}
  }
  if (state==='denied') {
    check(draft() && !q('#saveError').textContent,'Draft changed before denial')
    send().click()
    await wait('Missing visible save failure or enabled retry',()=>failure() && send())
    check(!q('#notice').textContent,'Duplicate or raw storage error')
    check(draft(),'Denied send lost draft, blocked retry or created history')
    check(window.deniedAttempts.length===1,'Expected one denied attempt')
    return {state}
  }
  if (state==='completed') {
    check(draft() && failure() && !q('#notice').textContent,'Expected draft and one save hint before retry')
    send().click()
  } else {
    check(state==='history' && !input.value,'Unexpected phase or draft on reopen')
    await wait('Missing saved chat',()=>q('#tasks .task'))
    q('#tasks .task').click()
  }
  await wait('Missing saved reply',()=>q('article .prompt-text')?.innerText===prompt &&
    q('article > .reply')?.innerText.trim()==='Counted archives' && !q('#send.running'))
  const row = q('#tasks .task')
  check(row?.title===prompt && row.dataset.task && document.querySelectorAll('#tasks .task').length===1 &&
    document.querySelectorAll('article').length===1,'Wrong or duplicate saved history')
  check(!input.value && !q('#saveError').textContent && !q('#notice').textContent,'Stale draft or error')
  check(q('article .collaboration')?.open===false,'Activity missing or expanded')
  if (state==='completed') {
    const ids = window.deniedAttempts
    check(ids.length===2 && ids[0]===ids[1],'Retry changed admission')
    return {task:row.dataset.task,clientOperationId:ids[1]}
  }
  return {task:row.dataset.task}
}
