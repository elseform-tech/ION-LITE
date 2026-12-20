// The native harness holds the reply until the draft is ready, then denies writes.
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
  const prompt = 'Count the archives', draft = 'Unsent follow-up'
  const error = 'Could not save Ion history. Check disk space and permissions.'
  await wait('Project unavailable',()=>q('#project')?.innerText.trim()==='Northstar' &&
    (state!=='pending' || q('#model:enabled')))
  if (q('#recent').hidden) q('[data-view=recent]').click()
  const input = q('#prompt')
  const type = text => {
    input.focus()
    check(!input.value && document.execCommand('insertText',false,text) && input.value===text,'Draft input failed')
  }
  const single = () => document.querySelectorAll('#tasks .task').length===1 &&
    document.querySelectorAll('article').length===1 && q('#tasks .task').title===prompt &&
    q('article .prompt-text')?.innerText===prompt
  if (state==='pending') {
    check(q('main.empty') && !q('#tasks .task,article'),'Expected empty history')
    const probe = window.replyProbe = {sends:0,retries:0}
    const original = window.ionDesktop.post
    window.ionDesktop.post = async (route,data) => {
      if (route==='turn') {
        check(++probe.sends===1 && data.prompt===prompt && data.clientOperationId,'Unexpected send')
        probe.project = data.project
        probe.clientOperationId = data.clientOperationId
        probe.task = await original(route,data)
        return probe.task
      }
      if (route!=='retry-save') return original(route,data)
      const attempt = ++probe.retries
      check(data.project===probe.project && data.task===probe.task && data.turn===probe.turn &&
        Object.keys(data).length===3,'Wrong save target')
      try {
        const result = await original(route,data)
        probe.saved = attempt
        return result
      } catch (e) {
        if (e.message===error) probe.denied = attempt
        throw e
      }
    }
    type(prompt)
    q('#send').click()
    await wait('Missing running turn',()=>probe.task && single() && q('#send.running:enabled'))
    probe.turn = q('article').turnId
    check(probe.project && probe.turn && probe.task===q('#tasks .task').dataset.task,'Missing submission identity')
    type(draft)
    return {task:probe.task,clientOperationId:probe.clientOperationId}
  }
  const probe = window.replyProbe
  const unchanged = () => single() && probe.sends===1 && probe.task===q('#tasks .task').dataset.task &&
    probe.turn===q('article').turnId && input.value===draft && !input.readOnly && !input.disabled
  const denied = () => q('#retrySave:enabled')?.getClientRects().length &&
    q('#saveError').innerText.trim()===error && q('#saveError').getClientRects().length &&
    q('#saveTarget').innerText.includes(prompt) && !q('#notice').textContent &&
    document.querySelectorAll('#retrySave').length===1 && document.body.innerText.split(error).length===2 &&
    q('#send:disabled:not(.running)') && !q('#tasks .pulse') && q('article')?.turn.unsaved
  if (state==='denied') {
    await wait('Missing save failure',denied)
    check(unchanged() && !probe.retries,'Draft or identity lost before retry')
    q('#retrySave').click()
    await wait('Expected rejected save and enabled retry',()=>probe.denied===1 && denied())
    check(unchanged() && probe.retries===1 && !probe.saved,'Unexpected work during denial')
    return {task:probe.task}
  }
  if (state==='completed') {
    check(unchanged() && denied() && probe.denied===1,'Missing failed reply before retry')
    q('#retrySave').click()
    await wait('Missing successful retry',()=>probe.saved===2 && q('#send:enabled:not(.running)'))
    check(unchanged() && probe.retries===2 && !q('article').turn.unsaved,'Retry changed draft or identity')
  } else {
    check(state==='history' && !probe && !input.value,'Expected cold restart')
    await wait('Missing saved chat',()=>q('#tasks .task'))
    q('#tasks .task').click()
  }
  await wait('Missing final reply',()=>single() && q('article > .reply')?.innerText.trim()==='Counted archives' && !q('#send.running'))
  check(input.value===(probe ? draft : '') && q('#retrySave').hidden &&
    !q('#saveTarget').textContent && !q('#saveError').textContent && !q('#notice').textContent,'Stale save state')
  check(q('article .collaboration')?.open===false,'Activity missing or expanded')
  return {task:q('#tasks .task').dataset.task}
}
