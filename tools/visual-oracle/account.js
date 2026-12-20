/* global document, performance, setTimeout */
// The first launch submits twice. Cold launches exercise draft isolation without sending.
async state => {
  const q = selector => document.querySelector(selector)
  const wait = async (label, check) => {
    const end = performance.now()+20000
    while (!check()) {
      if (performance.now()>end) throw Error('Account rehearsal timed out at '+label)
      await new Promise(resolve=>setTimeout(resolve,50))
    }
  }
  const input = q('#prompt')
  const draft = 'Unsent ordinary chat draft'
  const fresh = () => q('#sidebar [data-action=new]')
  const chat = '#tasks .task[data-task="archive"]'
  const last = 'article:last-child > .reply'
  const error = last+' .error'
  const button = error+' button[data-action="start-empty"]'
  const blank = () => q('main.empty') && !input.value && document.activeElement===input &&
    q('#access').innerText.trim()==='With approval' && !q('#send.running') && !q('#recipients [data-recipient-kind]')
  if (state==='empty') {
    await wait('empty composer after Return',blank)
    fresh().click()
    await wait('ordinary draft restored',()=>q('main.empty') && input.value===draft && !q('#send.running'))
    // Return to the focused blank composer for the native snapshot.
    q(chat).click()
    await wait('revisited refusal',()=>q(button)?.getClientRects().length)
    q(button).click()
    await wait('empty composer after revisit',blank)
    return true
  }
  await wait('project',()=>q('#project')?.innerText.trim()==='Northstar' && !q('#model').disabled)
  if (q('#recent').hidden) q('[data-view=recent]').click()
  if (state==='refused') {
    await wait('New chat',()=>fresh()?.getClientRects().length && !fresh().disabled)
    fresh().click()
    await wait('ordinary composer',()=>q('main.empty') && !input.value && !input.disabled && !input.readOnly)
    input.focus()
    if (!document.execCommand('insertText',false,draft) || input.value!==draft) throw Error('Draft input failed')
  }
  await wait('migrated chat',()=>q(chat)?.getClientRects().length)
  q(chat).click()
  await wait('original history',()=>q('article .answer')?.innerText.trim()==='Archived answer')
  if (state==='history') {
    const send = async text => {
      await wait('ready composer',()=>!input.value && !input.disabled && !input.readOnly && !q('#send.running'))
      input.focus()
      if (!document.execCommand('insertText',false,text)) throw Error('Prompt input failed')
      q('#send').click()
    }
    await send('Count the archives')
    await wait('first reply',()=>q(last+' .answer')?.innerText.trim()==='Counted archives' && !q('#send.running'))
    await send('Second archive question')
  }
  await wait('account refusal',()=>q(error)?.innerText.includes('Cannot verify the original ACP account.') &&
    q(button)?.innerText.trim()==='Start empty' && q(button).getClientRects().length && !q('#send.running'))
  if (document.querySelectorAll('article').length!==3 || q('article:last-child .prompt-text')?.innerText.trim()!=='Second archive question')
    throw Error('Unexpected migrated history')
  q(button).focus()
  if (document.activeElement!==q(button)) throw Error('Start empty cannot receive keyboard focus')
  return true
}
