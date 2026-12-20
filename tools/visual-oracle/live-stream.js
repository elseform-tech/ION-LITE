// The same probe runs in both webviews. Keep only frame timings and character counts.
async () => {
  const q = selector => document.querySelector(selector)
  // An occluded WebView can suspend frames. Never report a timer as a frame.
  let timerSamples = 0
  const frame = () => new Promise(resolve => {
    const id = requestAnimationFrame(() => { clearTimeout(timer); resolve() })
    const timer = setTimeout(() => { cancelAnimationFrame(id); timerSamples++; resolve() },1000)
  })
  const readyBy = performance.now() + 45000
  while (q('#project')?.innerText.trim() !== 'Northstar' || q('#model')?.disabled !== false || q('#launch')?.hidden === false) {
    if (performance.now() > readyBy) throw Error('Project or signed-in catalog unavailable')
    await new Promise(resolve=>setTimeout(resolve,50))
  }
  const model = 'gpt-6.3-astra', effort = 'low'
  for (const [selector,value] of [['#model',model],['#effort',effort]]) {
    const field = q(selector)
    field.value = value
    field.dispatchEvent(new Event('change',{bubbles:true}))
    if (field.value !== value) throw Error('Unavailable '+value+' among '+[...field.options].map(o=>o.value))
  }
  const expected = Array.from({length:32},(_,i)=>'Station '+String(i+1).padStart(2,'0')+' reported clear skies and a steady wind at dawn.').join(' ')
  const input = q('#prompt')
  input.value = 'Answer directly without tools, files or delegation. Produce one plain paragraph of exactly 32 sentences, with one space between sentences. Repeat the sentence "Station 01 reported clear skies and a steady wind at dawn." incrementing the two-digit station number from 01 through 32. No other text or formatting.'
  input.dispatchEvent(new Event('input',{bubbles:true}))
  await new Promise(resolve => setTimeout(resolve,1000))
  if (q('article') || q('#send').disabled || q('#model').value!==model || q('#effort').value!==effort) throw Error('Expected a fresh pinned chat')
  const rust = !!window.ionDesktop
  const samples = []
  let active = false, previous = '', hidden = document.hidden
  const start = performance.now()
  q('#send').click()
  for (;;) {
    await frame()
    const ms = Math.round(performance.now()-start)
    hidden ||= document.hidden
    if (ms > 120000) throw Error('No completed turn within two minutes')
    if (rust && q('.activity-group details[open]')) throw Error('Activity opened during streaming')
    if (q('#send.running')) active = true
    const node = q('article:last-child > .reply .answer')
    const text = node?.getClientRects().length ? node.innerText.trim().replace(/\s+/g,' ') : ''
    if (text && text!==previous) {
      samples.push([ms,text.length,expected.startsWith(text)])
      previous = text
    }
    if (!active || q('#send.running')) continue
    if (text!==expected || q('article:last-child > .reply .error')) throw Error('Incomplete or incorrect response, length '+text.length)
    const trace = samples.filter(s=>s[2]).map(([t,n])=>[t,n])
    const gaps = trace.slice(1).map(([t],i)=>t-trace[i][0]).sort((a,b)=>a-b)
    const percentile = p => gaps[Math.ceil(gaps.length*p)-1] ?? null
    return {model,effort,hidden,timerSamples,firstTextMs:samples[0][0],firstAnswerMs:trace[0][0],lastTextMs:trace.at(-1)[0],
      totalMs:ms,updates:trace.length,medianGapMs:percentile(.5),p95GapMs:percentile(.95),maxGapMs:percentile(1),trace}
  }
}
