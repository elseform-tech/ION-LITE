// The native capture driver repeats its six smoke steps on a cold launch.
// Revisit saved chats without submitting any new requests.
async state => {
  const imported = false
  const recovered = null
  const compareRecovery = false
  const q = selector => document.querySelector(selector)
  const wait = async (label,check) => {
    for (let i=0;i<200;i++) {
      if (check()) return
      await new Promise(resolve=>setTimeout(resolve,50))
    }
    throw Error('Missing after restart: '+label)
  }
  await wait('Northstar',()=>q('#project')?.innerText.trim()==='Northstar')
  if (q('#recent').hidden) q('[data-view=recent]').click()
  const [prompt,answer] = {
    chat:['Count the archives','Counted archives'],
    stop:['Test stop','Stopped'],
    permission:['Test approval','Denied'],
    denied:['Test approval','Denied'],
    dispatch:['@Engineering Test dispatch','Dispatch complete'],
    history:imported ? ['Original history','Archived answer'] : ['Count the archives','Counted archives']
  }[state]
  const task = recovered ? '#tasks .task[data-task="'+recovered[prompt]+'"]' : '#tasks .task[title="'+prompt+'"]'
  await wait(prompt,()=>q(task))
  q(task).click()
  await wait(answer,()=>q('article .prompt-text')?.innerText===prompt &&
    q('article:last-child > .reply')?.innerText.trim()===answer && !q('#send.running'))
  if (q('.ion-request')) throw Error('Reopened a resolved approval')
  const panel = q('article:last-child .collaboration')
  if (!panel || panel.open) throw Error('Activity must start collapsed after restart')
  if (recovered) {
    const status = q('#recoveryStatus')
    if (!status?.getClientRects().length || !status.innerText.includes('Read-only') ||
      !q('#prompt').readOnly || !q('#send').disabled || !q('#setup').hidden ||
      !q('#fresh').disabled || q('[data-manage]:enabled') || !q('#access').disabled ||
      q('#access').innerText.trim()!=='With approval') throw Error('Recovered desktop must stay offline')
    if (document.activeElement!==q('#thread')) throw Error('Expected focus on the recovered transcript')
    q('#prompt').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}))
    if (q('#send.running') || !q(task).classList.contains('selected')) throw Error('Offline Enter changed chat')
  }
  if (state==='dispatch') {
    const summary = panel.querySelector(':scope > summary')
    summary.click()
    if (!panel.open) throw Error('Activity did not expand after restart')
    const worker = panel.querySelector('details[id]')
    if (!worker.open) worker.querySelector('summary').click()
    await wait('Engineering report',()=>worker.querySelector(':scope > :last-child > .answer')?.innerText.trim()==='Counted archives')
    summary.click()
    if (panel.open || worker.getClientRects().length) throw Error('Activity did not collapse after restart')
  }
  if (compareRecovery && recovered && state==='history') {
    const selected = q('#tasks .task.selected')
    const title = selected?.querySelector('span'), question = q('article .prompt-text')
    const reply = q('article > .reply .answer'), draft = q('#prompt')
    if (document.querySelectorAll('article').length!==1 ||
      ![title,question,reply,draft].every(el=>el?.getClientRects().length)) throw Error('Incomplete recovered history view')
    return {id:selected.dataset.task,title:title.innerText,prompt:question.innerText,
      answer:reply.innerText.trim(),activityOpen:panel.open,draft:draft.value}
  }
  return true
}
