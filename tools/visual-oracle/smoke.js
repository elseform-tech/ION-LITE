// Drive the live webview. All observations come from rendered controls and text.
async state => {
  const task = null
  const q = selector => document.querySelector(selector)
  const reply = () => q('article:last-child > .reply')?.innerText.trim()
  const wait = async (label, check) => {
    for (let i=0; i<(state.startsWith('live-') ? (task ? 7500 : 2100) : 200); i++) {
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
  let started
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
    started = performance.now()
    click('#send')
    const expected = (mention ? '@Engineering ' : '') + text
    await wait('Submitted ' + expected, () => q('article .prompt-text')?.innerText === expected)
  }
  const finished = text => wait('Expected ' + text, () => !q('#send.running') && reply() === text)
  if (state === 'smooth') {
    await wait('Project ready', () => q('#project')?.innerText.trim() === 'Northstar' && !q('#model')?.disabled && q('#launch').hidden)
    const thread = q('#thread'), gaps = []
    const size = () => q('article:last-child > .reply .answer')?.textContent.length || 0
    let frame, previous, anchor, maxDriftPx = 0
    function sample(now) {
      if (previous !== undefined) gaps.push(now - previous)
      previous = now
      if (anchor !== undefined) maxDriftPx = Math.max(maxDriftPx, Math.abs(thread.scrollTop - anchor))
      frame = requestAnimationFrame(sample)
    }
    frame = requestAnimationFrame(sample)
    try {
      await send('Measure smoothness')
      await wait('Visible streaming answer', () => size() && q('#send.running'))
      const firstTextMs = performance.now() - started
      const draft = 'Keep this draft while reading'
      type(draft)
      if (q('#prompt').value !== draft) throw Error('Draft entry blocked')
      await wait('Scrollable answer', () => thread.scrollTop > 300)
      thread.scrollTop -= 250
      anchor = thread.scrollTop
      const before = size()
      await wait('More streamed paragraphs', () => size() >= before + 3000 && size() >= 12000)
      if (maxDriftPx > 2 || Math.abs(thread.scrollTop - anchor) > 2) throw Error('Reading position moved while streaming')
      anchor = undefined
      const streamedChars = size(), stopAt = performance.now()
      click('#send.running')
      await wait('Stopped stream', () => !q('#send.running') && q('article:last-child > .reply .error')?.innerText === 'Stopped')
      if (q('#prompt').value !== draft) throw Error('Draft lost after stop')
      if (!gaps.length) throw Error('No animation frame samples')
      gaps.sort((a,b) => a-b)
      const n = gaps.length
      return {firstTextMs, streamedChars, maxDriftPx, stopMs:performance.now()-stopAt,
        frameGaps:n, medianMs:(gaps[Math.floor((n-1)/2)]+gaps[Math.floor(n/2)])/2,
        p95Ms:gaps[Math.ceil(n*0.95)-1], maxMs:gaps[n-1]}
    } finally {
      cancelAnimationFrame(frame)
    }
  }
  if (state === 'stream') {
    await wait('Project ready', () => q('#project')?.innerText.trim() === 'Northstar' && !q('#model')?.disabled && q('#launch').hidden)
    const seen = new Map()
    let updates = 0
    const observer = new MutationObserver(() => {
      const now = Date.now(), count = seen.size
      const answer = q('article:last-child > .reply .answer')?.textContent || ''
      for (const [,stamp] of answer.matchAll(/t(\d{13})/g)) {
        if (!seen.has(stamp)) seen.set(stamp, now - Number(stamp))
      }
      if (seen.size>count) updates++
    })
    observer.observe(q('#messages'),{subtree:true,childList:true,characterData:true})
    await send('Measure stream')
    await wait('All 100 chunks',()=>seen.size===100 && !q('#send.running'))
    observer.disconnect()
    const lags = [...seen.values()], sorted = [...lags].sort((a,b)=>a-b)
    const stamps = [...seen.keys()]
    return {chunks:lags.length, updates, medianMs:(sorted[49]+sorted[50])/2, p95Ms:sorted[94], elapsedEmitMs:stamps.at(-1)-stamps[0], lags}
  }
  if (state.startsWith('live-')) {
    await wait('Signed-in project', () => q('#project')?.innerText.trim() === 'Northstar' && !q('#model')?.disabled)
    const team = task?.schedule || state === 'live-dispatch'
    let previous = '', first, updates = 0
    const observer = new MutationObserver(() => {
      const current = q('article:last-child > .reply .answer')?.textContent
      if (started && current && current !== previous) {
        first ??= performance.now()
        previous = current
        updates++
      }
    })
    observer.observe(q('#messages'),{subtree:true,childList:true,characterData:true})
    await send(task ? task.prompt : team
      ? 'Delegate exactly one read-only assignment to Engineering via ion_dispatch. Have the worker read only sample.txt in this project and report its value. Do not edit files. Reply with the reported value only.'
      : 'What is 217 plus 614? Reply with only the decimal digits. Do not use any tools.', team)
    await wait('Live response', () => !q('#send.running') && (reply() || q('.error')?.innerText))
    observer.disconnect()
    const timings = {firstTextMs: first ? Math.round(first-started) : null, updates, totalMs: Math.round(performance.now()-started)}
    if (task) {
      if (reply() !== task.expected) throw Error('Wrong challenge answer')
      return timings
    }
    if (reply() !== (team ? 'olive-48391' : '831')) throw Error('Unexpected live response')
    if (team) {
      click('.collaboration > summary')
      await wait('Engineering assignment', () => q('.collaboration > details[id] > summary')?.innerText.includes('Engineering'))
      click('.collaboration > details[id] > summary')
      await wait('Engineering result', () => q('.collaboration > details[id] > :last-child > .answer')?.innerText.includes('olive-48391'))
    }
    return timings
  } else if (state === 'chat') {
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
    await wait('Engineering report', () => q('.collaboration > details[id] > :last-child > .answer')?.innerText.trim() === 'Counted archives')
    if (q('.collaboration > summary')?.innerText.includes('Incomplete')) throw Error('Incomplete dispatch')
  } else if (state === 'history') {
    if (q('#recent').hidden) click('[data-view=recent]')
    click('#tasks .task[title="Count the archives"]')
    await finished('Counted archives')
    if (q('article .prompt-text')?.innerText !== 'Count the archives') throw Error('Wrong chat')
  } else throw Error('Unknown smoke step ' + state)
  return true
}
