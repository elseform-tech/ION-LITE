// Distinguish a lost reply after commit from an unknown effect.
async () => {
  const q = selector => document.querySelector(selector)
  const wait = async selector => {
    const deadline = performance.now() + 15000
    while (!q(selector)?.getClientRects().length) {
      if (performance.now()>deadline) throw Error('Missing '+selector)
      await new Promise(resolve=>setTimeout(resolve,50))
    }
    return q(selector)
  }
  ;(await wait('#tasks .task')).click()
  const panel = await wait('article .collaboration')
  if (panel.open || q('#send.running')) throw Error('Expected collapsed Activity and no running turn')
  const notice = q('article > [data-effect-state]')
  if (!notice) {
    if (q('[data-action=inspect-effects]') || (await wait('article > .reply .error')).innerText.trim()!=='Stopped')
      throw Error('Expected stopped parent after lost reply')
    panel.querySelector('summary').click()
    const jobs = panel.querySelectorAll(':scope > details[id]')
    if (!panel.open || jobs.length!==2) throw Error('Missing committed dispatch')
    for (const [i,text] of ['Wrote release.txt','Read release.txt: ready'].entries()) {
      const job = jobs[i]
      if (!job.open) job.querySelector('summary').click()
      const report = await wait('#'+CSS.escape(job.id)+' > :last-child > .answer')
      if (report.innerText.trim()!==text) throw Error('Wrong saved report')
    }
    return {state:'reply'}
  }
  const state = notice.dataset.effectState
  if (!notice.nextElementSibling?.matches('.reply') || !notice.textContent.includes('Agent report · unverified')) {
    throw Error('The host warning must precede the unverified report')
  }
  const button = q('[data-action=inspect-effects]')
  if (!/outcome unknown/i.test(notice.textContent) || !!button !== (state==='pending'))
    throw Error('Unexpected effect status')
  if (button) {
    button.click()
    const guide = await wait('#dialog[open] .effect-guide')
    if (!guide.textContent.includes('--inspect-effects') || guide.querySelector('input,button,a')) {
      throw Error('Invalid offline inspection guidance')
    }
    q('#dialog [data-action=close]').click()
    if (q('#dialog[open]') || q('.collaboration').open) throw Error('Disclosure changed during review')
  }
  return {state}
}
