// The native driver injects the expected title and sends once before two read-only cold reopens.
async () => {
  const probe = null
  const q = selector => document.querySelector(selector)
  const check = (ok,label) => { if (!ok) throw Error(label) }
  // Recovery checks state, even in a hidden WebView with suspended frames.
  const tick = () => new Promise(resolve=>setTimeout(resolve,50))
  const wait = async (label,ready) => {
    const deadline = performance.now()+120000
    for (;;) {
      check(!q('.activity-group details[open]'),'Activity opened without user input')
      check(!q('#saveError')?.innerText && !q('article > .reply .error'), 'Recovery chat failed')
      if (ready()) return
      check(performance.now()<deadline,label+' timed out')
      await tick()
    }
  }
  const input = q('#prompt')
  const fresh = q('#sidebar [data-action=new]')
  const recovery = approved => {
    const status = q('#recoveryStatus[role=status]')
    check(status?.getClientRects().length && /Recovered history/i.test(status.innerText) &&
      (approved ? /approved/i.test(status.innerText) : status.innerText.trim()==='Recovered history · Read-only. Sending and editing are disabled.'),'Wrong recovery status')
    check(input.readOnly && q('#access').disabled && q('#access').innerText.trim()==='With approval' &&
      q('[data-action=mention]').disabled,'Wrong recovery access or unlocked controls')
    check(approved ? !fresh.disabled : fresh.disabled && q('#fresh').disabled,'Wrong New chat availability')
  }
  const locked = async (id,text,approved=false) => {
    recovery(approved)
    check(q('#send').disabled && !input.value,'History allowed a new submission')
    input.focus()
    input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}))
    await tick()
    check(selected()===id && answer()===text && q('#send').disabled && !q('#send.running') &&
      document.querySelectorAll('article').length===1 && q('article .collaboration')?.open===false,
    'Enter changed recovered history')
  }
  const chat = title => [...document.querySelectorAll('#tasks .task')].find(row=>row.title===title)
  const answer = () => q('article:last-child > .reply .answer')?.innerText.trim().replace(/\s+/g,' ')
  await wait('Recovered project',()=>q('#launch')?.hidden && q('#project')?.innerText.trim()==='Northstar')
  await wait('Pinned chat',()=>chat(probe.title)?.getClientRects().length)
  check(chat(probe.title).closest('.chat').previousElementSibling?.innerText==='Pinned','Recovered pin missing')
  const previous = chat(probe.title).dataset.task
  const selected = () => q('#tasks .task.selected')?.dataset.task
  chat(probe.title).click()
  const original = Array.from({length:32},(_,i)=>'Station '+String(i+1).padStart(2,'0')+' reported clear skies and a steady wind at dawn.').join(' ')
  await wait('Recovered original answer',()=>answer()===original)
  check(previous && selected()===previous && document.querySelectorAll('article').length===1,'Original chat identity mismatch')
  check(q('article .collaboration')?.open===false,'Original Activity unavailable or expanded')
  const approved = probe.phase==='activate' || probe.phase==='renew'
  await locked(previous,original,approved)
  const earlier = probe.earlier
  if (earlier) {
    const row = chat(earlier.prompt)
    check(row && row.dataset.task!==previous,'Missing first approved chat')
    row.click()
    await wait('First arithmetic',()=>selected()===row.dataset.task &&
      q('article .prompt-text')?.innerText===earlier.prompt && answer()===earlier.answer)
    await locked(row.dataset.task,earlier.answer,approved)
  }
  if (approved) {
    check(!chat(probe.prompt),'Unexpected previous recovery send')
    const prepareDraft = async () => {
      fresh.click()
      await wait('Fresh chat',()=>q('main.empty') && input.value===probe.prompt && q('#model')?.disabled===false)
      recovery(true)
      check(!q('#model').value && !q('#effort').value && q('#send').disabled,'Recovery inherited saved choices')
      for (const [selector,value] of [['#model','gpt-6.3-astra'],['#effort','low']]) {
        check(q('#send').disabled,'Recovery send enabled before both choices')
        const field = q(selector)
        field.value = value
        field.dispatchEvent(new Event('change',{bubbles:true}))
        check(field.value===value,'Missing recovery model or effort')
      }
      check(input.readOnly && input.value===probe.prompt && q('#model').value==='gpt-6.3-astra' &&
        q('#effort').value==='low','Approved draft or settings changed')
      check(!q('#send').disabled && !q('#send.running'),'Recovery send unavailable')
    }
    await prepareDraft()
    chat(probe.title).click()
    await wait('Revisit original',()=>selected()===previous && answer()===original)
    await locked(previous,original,true)
    await prepareDraft()
    q('#send').click()
  } else {
    check(probe.phase==='reopen' && chat(probe.prompt),'Missing new chat after cold reopen')
    chat(probe.prompt).click()
  }
  await wait('Recovered arithmetic',()=>q('article .prompt-text')?.innerText===probe.prompt &&
    !q('#send.running') && answer()===probe.answer)
  check(q('article .collaboration')?.open===false,'New Activity unavailable or expanded')
  const current = chat(probe.prompt)?.dataset.task
  check(current && current!==previous && selected()===current && chat(probe.title)?.dataset.task===previous,
    'Expected independent chats')
  check(document.querySelectorAll('article').length===1 && !q('.collaboration > details[id]'),'Unexpected extra turn or worker')
  await locked(current,probe.answer)
  chat(probe.title).click()
  await wait('Browse original',()=>selected()===previous && answer()===original)
  await locked(previous,original)
  chat(probe.prompt).click()
  await wait('Browse arithmetic',()=>selected()===current && answer()===probe.answer)
  await locked(current,probe.answer)
  return true
}
