// Only the pending document sends. The native harness replaces its WebKit process.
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
  check(!window.ionPendingDocument,'Original renderer still alive')
  await wait('Project unavailable',()=>q('#project')?.innerText.trim()==='Northstar' && (state!=='pending' || q('#model:enabled')))
  const input = q('#prompt')
  check(input.value==='','Unexpected draft on startup')
  if (state==='pending') {
    window.ionPendingDocument = true
    check(q('main.empty') && !q('#tasks .task'),'Expected empty history')
    const bridge = window.ionDesktop
    const post = bridge.post
    let task, clientOperationId, attempts = 0
    bridge.post = async (route,data) => {
      if (route!=='turn') return post(route,data)
      check(++attempts===1 && data.prompt===prompt && data.clientOperationId,'Unexpected submission')
      clientOperationId = data.clientOperationId
      task = await post(route,data)
      return new Promise(()=>{})
    }
    input.focus()
    check(document.execCommand('insertText',false,prompt),'Prompt input failed')
    q('#send').click()
    await wait('Missing native acceptance',()=>task)
    input.focus()
    input.select()
    check(document.execCommand('insertText',false,'Unsent edit') && input.value==='Unsent edit' &&
      attempts===1 && q('#send').disabled,'Pending edit failed')
    return {task,clientOperationId}
  }
  check(['reloaded','completed','history'].includes(state),'Unknown renderer phase')
  if (q('#recent').hidden) q('[data-view=recent]').click()
  await wait('Missing accepted chat',()=>q('#tasks .task'))
  const row = q('#tasks .task')
  check(row.title===prompt && row.dataset.task,'Wrong accepted chat')
  if (state!=='completed') row.click()
  await wait('Missing committed turn',()=>q('article .prompt-text')?.innerText===prompt)
  if (state==='reloaded') {
    await wait('Missing running turn',()=>q('#send.running:enabled'))
  } else {
    await wait('Missing final reply',()=>q('article > .reply')?.innerText.trim()==='Counted archives' && !q('#send.running'))
  }
  check(document.querySelectorAll('#tasks .task').length===1 && document.querySelectorAll('article').length===1,
    'Duplicate chat or turn')
  check(q('#prompt').value==='' && q('article .collaboration')?.open===false,'Unexpected draft or expanded Activity')
  return {task:row.dataset.task}
}
