// Drive the live webview. All observations come from rendered controls and text.
async state => {
  const q = selector => document.querySelector(selector)
  const reply = () => q('article:last-child > .reply')?.innerText.trim()
  const wait = async (label, check) => {
    for (let i=0; i<200; i++) {
      if (check()) return
      await new Promise(resolve => setTimeout(resolve, 50))
    }
    throw Error(label + ' — ' + [q('#notice')?.innerText, q('#saveError')?.innerText, reply()].filter(Boolean).join(' '))
  }
  const click = selector => {
    const control = q(selector)
    if (!control?.getClientRects().length || control.disabled) throw Error('Unavailable: ' + selector)
    control.click()
  }
  const type = text => {
    const input = q('#prompt')
    input.focus()
    if (!document.execCommand('insertText', false, text)) throw Error('Prompt input failed')
  }
  async function send(text, mention = false) {
    if (q('article')) click('#sidebar [data-action=new]')
    await wait('New chat', () => q('main.empty') && !q('#prompt').value && !q('#model').disabled)
    if (mention) {
      type('@Eng')
      await wait('Mention picker', () => q('#mentions [aria-selected=true]')?.innerText.includes('Engineering'))
      click('#mentions [aria-selected=true]')
      if (q('#prompt').value !== '@Engineering ') throw Error('Incorrect mention')
    }
    type(text)
    click('#send')
    const expected = (mention ? '@Engineering ' : '') + text
    await wait('Submitted ' + expected, () => q('article .prompt-text')?.innerText === expected)
  }
  const finished = text => wait('Expected ' + text, () => !q('#send.running') && reply() === text)
  if (state === 'chat') {
    await wait('Connected project', () => q('#project')?.innerText.trim() === 'Northstar' && !q('#model')?.disabled)
    await send('Count the archives')
    await finished('Counted archives')
  } else if (state === 'stop') {
    await send('Test stop')
    await wait('Stop control', () => q('#send.running:enabled')?.getAttribute('aria-label') === 'Stop')
    click('#send')
    await finished('Stopped')
  } else if (state === 'permission') {
    await send('Test approval')
    await wait('Focused Deny with copy destination', () =>
      q('.request-deny') === document.activeElement && q('.request-target')?.innerText.includes('approved.txt'))
  } else if (state === 'denied') {
    click('.request-command')
    await wait('Exact command', () => q('.request-exact')?.innerText === '/bin/cp -n badge.txt ../Drop/approved.txt')
    click('.request-deny')
    await finished('Denied')
    if (q('.ion-request')) throw Error('Stale permission request')
  } else if (state === 'dispatch') {
    await send('Test dispatch', true)
    await finished('Dispatch complete')
    click('.collaboration > summary')
    await wait('Engineering assignment', () => q('.collaboration > details[id] > summary')?.innerText.includes('Engineering'))
    click('.collaboration > details[id] > summary')
    await wait('Engineering report', () => q('.collaboration > details[id] .answer')?.innerText.trim() === 'Counted archives')
    if (q('.collaboration > summary')?.innerText.includes('Incomplete')) throw Error('Incomplete dispatch')
  } else if (state === 'history') {
    if (q('#recent').hidden) click('[data-view=recent]')
    click('#tasks .task[title="Count the archives"]')
    await finished('Counted archives')
    if (q('article .prompt-text')?.innerText !== 'Count the archives') throw Error('Wrong chat')
  } else throw Error('Unknown smoke step ' + state)
  return true
}
