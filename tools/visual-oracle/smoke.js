// Drive the live webview. All observations come from rendered controls and text.
async state => {
  const task = null
  const lostAck = false
  const q = selector => document.querySelector(selector)
  const reply = () => q('article:last-child > .reply')?.innerText.trim()
  let expanded = false
  const activity = () => {
    const panel = q('article:last-child .collaboration')
    if (!panel || panel.open!==expanded) throw Error('Unexpected Activity state during '+state)
    // Hidden chats stay mounted during navigation. WebKit returns textContent
    // for innerText on a hidden element, including all its invisible children.
    if (!expanded && panel.getClientRects().length && panel.querySelector('summary').innerText.trim()!=='Activity')
      throw Error('Collapsed Activity exposed details during '+state)
  }
  const toggleActivity = () => {
    activity()
    click('article:last-child .collaboration > summary')
    expanded = !expanded
    activity()
  }
  const wait = async (label, check) => {
    for (let i=0; i<(state.startsWith('live-') ? (task ? 7500 : 2100) : 200); i++) {
      if (q('article:last-child .collaboration')) activity()
      if (check()) return
      await new Promise(resolve => setTimeout(resolve, 50))
    }
    if (label==='New chat') throw Error('New chat timeout '+JSON.stringify({
      emptyLayout:!!q('main.empty'),articles:document.querySelectorAll('article').length,
      promptPresent:!!q('#prompt'),draftPresent:!!q('#prompt')?.value,
      modelDisabled:q('#model')?.disabled,modelCount:q('#model')?.options.length,
      launchVisible:!q('#launch')?.hidden,running:!!q('#send.running'),
      dialogOpen:!!q('dialog[open]'),saveError:!!q('#saveError')?.innerText
    }))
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
  async function retryAfterLostAck() {
    if (q('article')) click('#sidebar [data-action=new]')
    await wait('New chat', () => q('main.empty') && !q('#prompt').value && !q('#model').disabled)
    const prompt = 'Count the archives'
    const input = q('#prompt')
    const bridge = window.ionDesktop
    const post = bridge.post
    let original, taskId, attempts = 0, acknowledged = false
    bridge.post = async (route,data) => {
      if (route!=='turn') return post(route,data)
      attempts++
      if (attempts===1) {
        original = JSON.stringify(data)
        taskId = await post(route,data)
        // The native writer committed. Discard only the renderer acknowledgement.
        throw Error('Synthetic lost acknowledgement')
      }
      if (attempts!==2 || !data.clientOperationId || original!==JSON.stringify(data))
        throw Error('Retry changed the submission')
      const replay = await post(route,data)
      if (!taskId || replay!==taskId) throw Error('Retry returned a different chat')
      // Re-create identical text through actual input events while pending.
      type('!')
      if (input.value!==prompt+'!') throw Error('Pending draft was not editable')
      input.setSelectionRange(prompt.length,input.value.length)
      if (!document.execCommand('delete') || input.value!==prompt) throw Error('Draft restoration failed')
      acknowledged = true
      return replay
    }
    try {
      type(prompt)
      click('#send')
      await wait('Lost acknowledgement',()=>q('#notice').textContent==='Synthetic lost acknowledgement')
      if (q('#recent').hidden) click('[data-view=recent]')
      const row = '#tasks .task[title="Count the archives"]'
      await wait('Completed original submission',()=>q(row) && !q(row+' .pulse') && !q('#send').disabled)
      if (input.value!==prompt) throw Error('Unacknowledged draft lost')
      click('#send')
      await wait('Retry acknowledged',()=>acknowledged && !q('#send').disabled)
      if (attempts!==2 || input.value!==prompt || !q('main.empty') || q(row)?.dataset.task!==taskId)
        throw Error('Retry replaced the newer draft or changed chat identity')
      input.select()
      if (!document.execCommand('delete') || input.value) throw Error('Cannot clear test draft')
      click(row)
    } finally {
      bridge.post = post
    }
  }
  let started
  async function send(text, mention = false) {
    if (q('article')) click('#sidebar [data-action=new]')
    await wait('New chat', () => q('main.empty') && !q('#prompt').value && !q('#model').disabled)
    if (mention) {
      type('@Eng')
      await wait('Mention picker', () => q('#mentions [aria-selected=true]')?.innerText.includes('Engineering'))
      if (!q('#mentions [aria-selected=true][data-recipient-kind="ion"] small')?.textContent.startsWith('Ion · ')) throw Error('Ion option mislabeled')
      click('#mentions [aria-selected=true]')
      if (q('#prompt').value !== '@Engineering ') throw Error('Incorrect mention')
    }
    type(text)
    if (mention) {
      const chip = q('#recipients [data-recipient-kind="ion"]')
      if (!chip?.getClientRects().length || !chip.innerText.includes('Engineering') || chip.querySelector('small')?.textContent!=='Ion') throw Error('Selected Ion missing')
    }
    started = performance.now()
    click('#send')
    const expected = (mention ? '@Engineering ' : '') + text
    await wait('Submitted ' + expected, () => q('article .prompt-text')?.innerText === expected)
    if (mention && q('#recipients [data-recipient-kind]')) throw Error('Ion chip survived send')
  }
  const finished = text => wait('Expected ' + text, () => !q('#send.running') && reply() === text)
  async function checkMotion(firstSend, action) {
    if (!window.ionDesktop) return action()
    const moving = firstSend && !matchMedia('(prefers-reduced-motion: reduce)').matches &&
      !document.documentElement.hasAttribute('data-static')
    const animate = Element.prototype.animate
    const shifts = {composer:[],mascot:[]}
    Element.prototype.animate = function(...args) {
      const animation = animate.apply(this,args)
      if (this.id==='composer' || this.id==='mascot') {
        const frames = animation.effect.getKeyframes()
        const y = frame => frame.transform==='none' ? 0 : new DOMMatrix(frame.transform).m42
        shifts[this.id].push(y(frames.at(-1))-y(frames[0]))
      }
      return animation
    }
    try { await action() } finally { Element.prototype.animate = animate }
    for (const [id,values] of Object.entries(shifts)) {
      const correct = values.length===1 && (id==='composer' ? values[0]>0 : values[0]<0)
      if (moving ? !correct : values.length)
        throw Error('Unexpected '+id+' motion during '+state)
    }
  }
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
    let updates = 0, opened = false
    const observer = new MutationObserver(() => {
      opened ||= !!q('.collaboration[open]')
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
    if (opened) throw Error('Activity expanded during streaming')
    activity()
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
      toggleActivity()
      await wait('Engineering assignment', () => q('.collaboration > details[id] > summary')?.innerText.includes('Engineering'))
      click('.collaboration > details[id] > summary')
      await wait('Engineering result', () => q('.collaboration > details[id] > :last-child > .answer')?.innerText.includes('olive-48391'))
      toggleActivity()
    }
    return timings
  } else if (state === 'chat') {
    await wait('Connected project', () => q('#project')?.innerText.trim() === 'Northstar' && !q('#model')?.disabled)
    if (lostAck) await retryAfterLostAck()
    else await send('Count the archives')
    await finished('Counted archives')
    if (window.ionDesktop) {
      const visible = selector => !!q(selector)?.getClientRects().length
      const accent = () => getComputedStyle(document.documentElement).getPropertyValue('--ion-accent').trim()
      const saved = () => JSON.parse(localStorage.getItem('ionPersonalization'))?.color
      const original = accent()
      const sky = () => getComputedStyle(q('#sidebar > header')).backgroundImage
      const originalSky = sky()
      const initial = saved()
      const draft = 'Keep this draft'
      const input = q('#prompt')
      if (!visible('#mascot') || !visible('article:last-child [data-reply-action=copy]') ||
          !visible('article:last-child [data-reply-action=retry]')) throw Error('Missing mascot or reply actions')
      if (visible('#dictate')) {
        const bridge = window.ionDesktop
        const {dictate,endDictation} = bridge
        let hear
        bridge.dictate = async receive => { hear = receive; hear({state:'listening'}) }
        bridge.endDictation = async () => {}
        // Simulate foreground input only for the synchronous mock in a hidden test window.
        const hidden = document.hidden
        if (hidden) Object.defineProperty(document,'hidden',{value:false,configurable:true})
        try {
          const prefix = 'x'.repeat(input.maxLength-5)
          input.value = prefix
          input.setSelectionRange(prefix.length,prefix.length)
          click('#dictate')
          hear({state:'partial',text:'team'})
          hear({state:'segment',text:'team'})
          hear({state:'partial',text:'team'})
          hear({state:'segment',text:'team'})
          hear({state:'partial',text:'again'})
          if (input.value!==prefix+' team team again' || q('#dictate').dataset.state!=='listening' ||
              !q('#send').disabled || !visible('#recoveryStatus')) throw Error('Dictation lost a phrase at the send limit')
          click('#dictate')
          hear({state:'final',text:'again tomorrow'})
          if (input.value!==prefix+' team team again tomorrow') throw Error('Stop replaced earlier speech')
        } finally {
          if (hidden) delete document.hidden
          Object.assign(bridge,{dictate,endDictation})
          input.value = ''
          input.dispatchEvent(new Event('input',{bubbles:true}))
        }
      }
      type(draft)
      click('#views [data-view=people]')
      await wait('Team', () => visible('#people') && q('#team-title').textContent==='Team' &&
        q('#views [data-view=people]').getAttribute('aria-label')==='Team' && visible('#team [data-bot=chief] .thought') &&
        q('#team-summary')?.innerText.includes('idle') && !visible('#customize'))
      activity()
      click('#people [data-action=close-panel]')
      await wait('Team closed', () => !visible('#people'))
      const open = async () => {
        click('#views [data-view=customize]')
        await wait('Customize Ion', () => visible('#customize') && visible('#personalize') && !visible('#people'))
      }
      const save = async color => {
        click('#personalize [type=submit]')
        await wait('Saved accent', () => !visible('#customize') && accent()===color && saved()===color)
      }
      await open()
      const mint = '#personalize [name=accent][aria-label=Mint]'
      const wear = (slot,id) => click(`#personalize [name="${slot}"][value="${id}"]`)
      const outfit = {shape:'Cushion',head:'santa',eyes:'round',face:'moustache',scene:'snow'}
      const styled = () => q('#mascot .chief-body rect') && q('#mascot .chief-gear > g')
      const dress = () => {
        for (const [slot,id] of Object.entries(outfit)) wear(slot,id)
        if (!styled() || !q('.chief-preview .chief-body rect')) throw Error('Missing live Chief preview')
      }
      const color = q(mint).value
      click(mint)
      dress()
      wear('head','')
      if (!styled() || !q('#personalize [value=round]').checked) throw Error('Cleared other accessories')
      if (sky()===originalSky) throw Error('Sidebar did not preview the accent')
      if (color===original || accent()!==color || saved()!==initial) throw Error('Accent preview changed saved settings')
      click('#customize [data-action=close-panel]')
      await wait('Cancelled preview', () => !visible('#customize') && accent()===original && sky()===originalSky && saved()===initial)
      if (q('#mascot .chief-gear > g') || !q('#mascot .chief-body circle')) throw Error('Chief preview survived cancel')
      await open()
      click(mint)
      dress()
      await save(color)
      await open()
      const look = JSON.parse(localStorage.getItem('ionPersonalization')).look
      if (!styled() || Object.keys(outfit).some(slot=>look[slot]!==outfit[slot])) throw Error('Missing saved outfit')
      click('#personalize [data-page=profile]')
      if (!visible('#personalize [name=displayName]')) throw Error('Missing Chief profile')
      click('#personalize [data-page=style]')
      if (!q(mint).checked) throw Error('Saved accent not selected')
      click('#personalize [data-reset]')
      if (q('#mascot .chief-gear > g') || !q('#mascot .chief-body circle')) throw Error('Chief reset failed')
      if (accent()!==original || saved()!==color) throw Error('Reset did not preview defaults')
      await save(original)
      activity()
      if (input.value!==draft || reply()!=='Counted archives' || q('#send.running')) throw Error('Panel changed chat or draft')
      input.focus()
      input.select()
      if (!document.execCommand('delete') || input.value) throw Error('Could not clear panel test draft')
    }
  } else if (state === 'stop') {
    // Both ordinary and lost-ack runs start this chat with a fresh, acknowledged send.
    await checkMotion(true,async () => {
      await send('Test stop')
      await wait('Stop control', () => q('#send.running:enabled')?.getAttribute('aria-label') === 'Stop task')
    })
    click('#views [data-view=people]')
    click('#team [data-bot=engineering]')
    click('#routingForm [data-action=view-profile]')
    if (!q('#botForm [name=role]')?.value || !q('#botForm [name=role]').matches(':disabled')) throw Error('Expected read-only role while working')
    click('#dialog [data-action=close]')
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
    if (q('#people').hidden) click('#views [data-view=people]')
    const preview = '#team [data-bot=engineering] + .team-task'
    await wait('Last Engineering task', () => q(preview)?.innerText.includes('Check release'))
    activity()
    click(preview)
    expanded = true
    await wait('Open task from Team', () => q('#people').hidden && q('.collaboration[open] > details[id][open]'))
    await wait('Engineering assignment', () => q('.collaboration > details[id] > summary')?.innerText.includes('Engineering'))
    await wait('Engineering report', () => q('.collaboration > details[id] > :last-child > .answer')?.innerText.trim() === 'Counted archives')
    if (q('.collaboration > summary')?.innerText.includes('Incomplete')) throw Error('Incomplete dispatch')
    toggleActivity()
  } else if (state === 'history') {
    if (q('#recent').hidden) click('[data-view=recent]')
    await checkMotion(false,async () => {
      click('#tasks .task[title="Count the archives"]')
      await finished('Counted archives')
    })
    if (q('article .prompt-text')?.innerText !== 'Count the archives') throw Error('Wrong chat')
  } else throw Error('Unknown smoke step ' + state)
  activity()
  return true
}
