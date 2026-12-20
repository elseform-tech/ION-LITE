// Exercise the native renderer using only visible controls and their saved values.
async state => {
  const q = selector => document.querySelector(selector)
  const check = (ok,label) => { if (!ok) throw Error(label) }
  const wait = async (label,condition,seconds=10) => {
    const until = performance.now()+seconds*1000
    while (!condition()) {
      const problem = q('#dialog[open] .error')?.innerText || q('#saveError')?.innerText
      if (problem || performance.now()>until) throw Error(label+' — '+(problem || q('#notice')?.innerText || 'timeout'))
      await new Promise(resolve=>setTimeout(resolve,50))
    }
  }
  const click = selector => {
    const control = q(selector)
    check(control?.getClientRects().length && !control.disabled,'Unavailable '+selector)
    control.click()
  }
  const set = (selector,value) => {
    const field = q(selector)
    field.value = value
    field.dispatchEvent(new Event('input',{bubbles:true}))
    field.dispatchEvent(new Event('change',{bubbles:true}))
    check(field.value===value,'Could not set '+selector)
  }
  const expand = () => {
    if (q('#team [data-group]').getAttribute('aria-expanded')==='false') click('#team [data-group]')
  }
  const description = 'Measure application performance and report bottlenecks.'
  const role = 'Read local measurements and report observed values without editing files.'
  const member = '#team .department [data-bot]'
  const edit = '#team [data-department]'
  const input = q('#prompt')
  check(['department','department-restart','live-department','live-temporary-department','temporary-department-restart'].includes(state),'Unknown department mode')
  await wait('Project ready',()=>q('#project')?.innerText.trim()==='Northstar' && !q('#model')?.disabled && q('#launch').hidden,45)
  click('#views [data-view=people]')
  if (state.includes('temporary-department')) {
    if (state==='live-temporary-department') {
      set('#prompt', 'Use ion_dispatch once to create a temporary department named Localization with two new specialists, French Editor and German Editor. Assign both read-only in this department. Each should read only their own file (fr.txt and de.txt respectively) and return its exact code. No edits. Wait for both reports, then answer only with the French and German codes separated by a space.')
      click('#send')
      await wait('Submitted team request',()=>q('article .prompt-text'))
      await wait('Completed team request',()=>!q('#send.running') && q('article > .reply')?.innerText.trim(),150)
      check(q('article > .reply .answer')?.innerText.trim()==='bleu-714 gruen-285','Unexpected team response')
      if (!q('.collaboration').open) click('.collaboration > summary')
      check(document.querySelectorAll('.collaboration > details[id] .job-outcome').length===2,'Expected two completed temporary specialists')
      const save = '[data-action=save-department]'
      const details = q(save)?.closest('details')
      check(details,'Missing temporary department')
      if (!details.open) details.querySelector('summary').click()
      click(save)
      check(document.querySelectorAll('#departmentForm [name=member]:checked').length===2,'Expected two promoted members')
      click('#departmentForm .primary')
    }
    await wait('Saved temporary department',()=>q('#team [data-group] [title="Localization"]'))
    expand()
    const members = [...document.querySelectorAll(member)].map(el=>[el.querySelector('[title]').title,el.dataset.bot]).sort()
    check(members.map(([name])=>name).join(',')==='French Editor,German Editor','Wrong promoted members')
    return {departmentId:q(edit).dataset.department,members}
  }
  const restart = state==='department-restart'
  let createdId
  if (!restart) {
    check(!q('#team [data-group]'),'Expected a fresh roster')
    click('#add-team [data-action=add-department]')
    set('#departmentForm [name=name]','Profiling')
    set('#departmentForm [name=description]',description)
    click('#departmentForm [name=member][value=engineering]')
    click('#departmentForm .primary')
    await wait('Created department',()=>q('#team [data-group] [title="Profiling"]'))
    expand()
    check(q(member)?.dataset.bot==='engineering','Initial membership missing')
    createdId = q(edit).dataset.department
    click('#add-team [data-action=add]')
    set('#botForm [name=name]','Latency Analyst')
    set('#botForm [name=role]',role)
    click('#botForm [name=kind][value=research]')
    set('#botForm [name=departmentId]',createdId)
    click('#botForm .primary')
    await wait('Custom Ion added',()=>document.querySelectorAll(member).length===2)
    input.focus()
    check(document.execCommand('insertText',false,'@Prof'),'Cannot type department mention')
    const pick = '#mentions [aria-selected=true]'
    await wait('Two-member department in picker',()=>q(pick)?.innerText.includes('Profiling') && q(pick+' small')?.textContent==='Department · 2 members')
    click(pick)
    check(input.value==='@Profiling ','Wrong picker selection')
    click(edit)
    check(document.querySelectorAll('#departmentForm [name=member]:checked').length===2,'Incorrect saved membership')
    set('#departmentForm [name=name]','Performance')
    click('#departmentForm [name=member][value=engineering]')
    click('#departmentForm .primary')
    await wait('Renamed picker selection',()=>input.value==='@Performance ' && document.querySelectorAll(member).length===1)
  }

  await wait('Saved department',()=>q('#team [data-group] [title="Performance"]'))
  expand()
  const departmentId = q(edit).dataset.department
  check(restart || departmentId===createdId,'Rename changed department identity')
  check(document.querySelectorAll(member).length===1 && q(member+' [title="Latency Analyst"]'),'Wrong sole member')
  check(q('#team > [data-bot=engineering]'),'Removed member must be ungrouped')
  const botId = q(member).dataset.bot
  click(edit)
  check(q('#departmentForm [name=description]').value===description,'Description lost')
  const selected = document.querySelectorAll('#departmentForm [name=member]:checked')
  check(selected.length===1 && selected[0].value===botId,'Membership checkbox mismatch')
  click('#dialog [data-action=close]')
  click(member)
  const fields = q('#botForm').elements
  check(fields.role.value===role && fields.kind.value==='research' && fields.departmentId.value===departmentId,'Custom Ion settings lost')
  click('#dialog [data-action=close]')

  const result = {departmentId,botId,department:'Performance',member:'Latency Analyst'}
  if (state!=='live-department') return result
  const request = 'Delegate exactly one read-only assignment via ion_dispatch to the sole member of this department. Have that Ion read only sample.txt in this project and return its value. Do not edit files. Reply with only the reported value.'
  input.focus()
  input.setSelectionRange(input.value.length,input.value.length)
  check(document.execCommand('insertText',false,request),'Cannot type assignment')
  check(input.value==='@Performance '+request,'Department mention lost')
  click('#send')
  await wait('Submitted department mention',()=>q('article .prompt-text')?.innerText==='@Performance '+request)
  await wait('Department response',()=>!q('#send.running') && q('article > .reply .answer')?.textContent.includes('olive-48391'),150)
  if (!q('.collaboration').open) click('.collaboration > summary')
  const job = '.collaboration > details[id]'
  check(document.querySelectorAll(job).length===1,'Expected one assignment')
  check(q(job+' > summary b')?.textContent===result.member && q(job+' .job-outcome')?.textContent==='Done','Wrong or incomplete worker')
  if (!q(job).open) click(job+' > summary')
  check(q(job+' .role-reason')?.textContent.startsWith('Performance'),'Missing department attribution')
  await wait('Custom Ion report',()=>q(job+' > :last-child > .answer')?.innerText.trim()==='olive-48391')
  return {...result,jobId:q(job).id.slice(1)}
}
