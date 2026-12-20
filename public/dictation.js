// Recognition updates are cumulative. Only replace the range owned by this session.
export function dictation(input, notice) {
  const button = document.getElementById('dictate')
  const status = document.getElementById('dictation-status')
  const bridge = window.ionDesktop
  button.hidden = typeof bridge?.dictate !== 'function' || typeof bridge.endDictation !== 'function'
  if (button.hidden) return {cancel() {}}

  let active, inserting = false
  function show(state, message = '') {
    button.dataset.state = state
    button.setAttribute('aria-pressed',String(state !== 'idle'))
    button.title = state === 'idle' ? 'Start dictation' : state === 'listening' ? 'Stop dictation' : 'Cancel dictation'
    button.setAttribute('aria-label',button.title)
    status.textContent = message
    status.hidden = !message
  }
  function finish(session, message) {
    if (active !== session) return
    clearTimeout(session.timer)
    clearInterval(session.heartbeat)
    active = null
    show('idle')
    if (message) notice(message)
  }
  function cancel() {
    if (!active) return
    finish(active)
    bridge.endDictation(true).catch(() => {})
  }
  function discard() {
    const session = active
    cancel()
    if (input.value !== session.value) return
    input.value = session.original
    input.setSelectionRange(session.originalStart,session.originalEnd)
    input.dispatchEvent(new Event('input',{bubbles:true}))
  }
  function update(session, {state, text}) {
    if (session !== active) return
    if (state === 'error') return finish(session,text || 'Dictation unavailable. Check microphone and speech recognition permissions.')
    if (state === 'cancelled') return finish(session)
    if (input.value !== session.value || input.readOnly || input.disabled || document.hidden) return cancel()
    if (state === 'requesting' || state === 'listening') {
      if (!session.timer) show(state,state === 'listening' ? 'Listening…' : 'Requesting access…')
      return
    }
    if (state !== 'partial' && state !== 'segment' && state !== 'final') return
    if (!session.timer && state === 'partial') show('listening','Listening…')
    if (typeof text === 'string' && text.trim()) {
      // Separate successive dictated phrases when appending to a draft.
      if ((session.committed || session.start === session.original.length) &&
          /[\p{Script=Latin}\p{Script=Cyrillic}\d.!?,:;]$/u.test(session.value.slice(0,session.start)) &&
          /^[\p{Script=Latin}\p{Script=Cyrillic}\d]/u.test(text)) text = ' ' + text
      // The send limit applies to a message, not to the recording or its draft.
      if (text !== session.value.slice(session.start,session.end)) {
        input.setRangeText(text,session.start,session.end,'end')
        session.end = input.selectionEnd
        session.value = input.value
        inserting = true
        try { input.dispatchEvent(new Event('input',{bubbles:true})) }
        finally { inserting = false }
      }
      if (state === 'segment') {
        session.start = session.end
        session.committed = true
      }
    }
    if (state === 'final') finish(session)
  }

  button.addEventListener('click', async () => {
    if (active) {
      if (button.dataset.state !== 'listening') return discard()
      const session = active
      show('stopping','Finishing…')
      session.timer = setTimeout(() => {
        if (session !== active) return
        cancel()
        notice('Dictation timed out. Review your draft.')
      },5000)
      try { await bridge.endDictation(false) }
      catch { if (active === session) { cancel(); notice('Could not finish dictation.') } }
      return
    }
    if (button.disabled || input.disabled || input.readOnly || document.hidden) return
    const session = {value:input.value, original:input.value, start:input.selectionStart, originalStart:input.selectionStart, end:input.selectionEnd, originalEnd:input.selectionEnd}
    active = session
    input.focus()
    show('requesting','Requesting access…')
    session.heartbeat = setInterval(() => {
      bridge.keepDictating().catch(() => {
        if (active === session) { cancel(); notice('Dictation disconnected. Review your draft.') }
      })
    },5000)
    try { await bridge.dictate(event => update(session,event)) }
    catch { finish(session,'Could not start dictation. Check microphone and speech recognition permissions.') }
  })
  input.addEventListener('input', () => { if (!inserting) cancel() })
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && active) {
      event.preventDefault()
      discard()
    }
  },true)
  document.addEventListener('visibilitychange', () => { if (document.hidden) cancel() })
  show('idle')
  return {cancel}
}
