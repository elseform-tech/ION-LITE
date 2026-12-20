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
  const group = name => '#team .department:has([data-group] [title="'+name+'"])'
  const toggle = name => group(name)+' [data-group]'
  const expand = name => {
    if (q(toggle(name)).getAttribute('aria-expanded')==='false') click(toggle(name))
  }
  const description = 'Measure application performance and report bottlenecks.'
  const role = 'Read local measurements and report observed values without editing files.'
  const member = name => group(name)+' [data-bot]'
  const edit = name => group(name)+' [data-department]'
  const input = q('#prompt')
  const recipient = (container,kind,name) => [...document.querySelectorAll(container+' [data-recipient-kind="'+kind+'"]')]
    .find(el=>el.getClientRects().length && el.innerText.includes(name) && (container!=='#recipients' || el.querySelector('small')?.textContent===(kind==='department'?'Department':'Ion')))
  check(['department','department-restart','live-department','live-department-restart','live-temporary-department','temporary-department-restart'].includes(state),'Unknown department mode')
  await wait('Project ready',()=>q('#project')?.innerText.trim()==='Northstar' && !q('#model')?.disabled && q('#launch').hidden,45)
  click('#views [data-view=people]')
  if (state.includes('temporary-department')) {
    if (state==='live-temporary-department') {
      set('#prompt', 'Use ion_dispatch once to create a temporary department named Localization with two new specialists, French Editor and German Editor. Assign both read-only in this department. Each should read only their own file (fr.txt and de.txt respectively) and return its exact code. No edits. Wait for both reports, then answer only with the French and German codes separated by a space.')
      click('#send')
      await wait('Submitted team request',()=>q('article .prompt-text'))
      await wait('Completed team request',()=>!q('#send.running') && q('article > .reply')?.innerText.trim(),150)
      check(q('article > .reply .answer')?.innerText.trim()==='bleu-714 gruen-285','Unexpected team response')
      check(!q('.collaboration').open,'Activity opened before Save department')
      click('.collaboration > summary')
      check(document.querySelectorAll('.collaboration > details[id] .job-outcome').length===2,'Expected two completed temporary specialists')
      const save = '[data-action=save-department]'
      const details = q(save)?.closest('details')
      check(details,'Missing temporary department')
      if (!details.open) details.querySelector('summary').click()
      click(save)
      check(document.querySelectorAll('#departmentForm [name=member]:checked').length===2,'Expected two promoted members')
      click('#departmentForm .primary')
      await wait('Saved',()=>!q('#dialog[open]'))
      if (q('.collaboration')?.open) click('.collaboration > summary')
    }
    await wait('Saved temporary department',()=>q('#team [data-group] [title="Localization"]'))
    expand('Localization')
    const members = [...document.querySelectorAll(member('Localization'))].map(el=>[el.querySelector('[title]').title,el.dataset.bot]).sort()
    check(members.map(([name])=>name).join(',')==='French Editor,German Editor','Wrong promoted members')
    return {departmentId:q(edit('Localization')).dataset.department,members}
  }
  const restart = state.endsWith('-restart')
  const offline = !state.startsWith('live-')
  const delivery = 'Coordinate releases and verify delivery dates.'
  let createdId
  if (!restart) {
    check(!q('#team [data-group]'),'Expected a fresh roster')
    click('#add-team [data-action=add-department]')
    set('#departmentForm [name=name]','Profiling')
    set('#departmentForm [name=description]',description)
    click('#departmentForm [name=member][value=engineering]')
    click('#departmentForm .primary')
    await wait('Created department',()=>q('#team [data-group] [title="Profiling"]'))
    expand('Profiling')
    check(q(member('Profiling'))?.dataset.bot==='engineering','Initial membership missing')
    createdId = q(edit('Profiling')).dataset.department
    click('#add-team [data-action=add]')
    set('#botForm [name=name]','Latency Analyst')
    set('#botForm [name=role]',role)
    click('#botForm [name=kind][value=research]')
    set('#botForm [name=departmentId]',createdId)
    click('#botForm .primary')
    await wait('Custom Ion added',()=>document.querySelectorAll(member('Profiling')).length===2)
    input.focus()
    check(document.execCommand('insertText',false,'@Prof'),'Cannot type department mention')
    const pick = '#mentions [aria-selected=true]'
    await wait('Two-member department in picker',()=>q(pick)?.innerText.includes('Profiling') && q(pick+' small')?.textContent==='Department · 2 members')
    check(recipient('#mentions','department','Profiling')===q(pick),'Department option mislabeled')
    click(pick)
    check(recipient('#recipients','department','Profiling'),'Department chip missing')
    check(input.value==='@Profiling ','Wrong picker selection')
    click(edit('Profiling'))
    check(document.querySelectorAll('#departmentForm [name=member]:checked').length===2,'Incorrect saved membership')
    set('#departmentForm [name=name]','Performance')
    if (!offline) click('#departmentForm [name=member][value=engineering]')
    click('#departmentForm .primary')
    await wait('Renamed picker selection',()=>input.value==='@Performance ' && q(group('Performance')) && !q('#dialog[open]'))
    if (offline) {
      click('#add-team [data-action=add-department]')
      set('#departmentForm [name=name]','Delivery')
      set('#departmentForm [name=description]',delivery)
      click('#departmentForm [name=member][value=design]')
      click('#departmentForm [name=member][value=qa]')
      click('#departmentForm .primary')
      await wait('Created Delivery',()=>q(group('Delivery')) && !q('#dialog[open]'))
      expand('Performance')
      click(member('Performance')+'[data-bot=engineering]')
      check(q('#botForm [name=departmentId]').value===createdId,'Wrong source department')
      set('#botForm [name=departmentId]',q(edit('Delivery')).dataset.department)
      click('#botForm .primary')
      await wait('Moved Engineering',()=>!q('#dialog[open]') && !q(member('Performance')+'[data-bot=engineering]'))
    }
  }

  await wait('Saved department',()=>q(group('Performance')))
  const departmentId = q(edit('Performance')).dataset.department
  check(restart || departmentId===createdId,'Rename changed department identity')
  const inspectGroup = (name,purpose,...expected) => {
    if (q(toggle(name)).getAttribute('aria-expanded')==='true') click(toggle(name))
    check(q(toggle(name)).getAttribute('aria-expanded')==='false','Group not collapsed')
    const button = q(toggle(name))
    check(button.querySelectorAll('.cluster .ion-bot').length===Math.min(expected.length,3) &&
      button.querySelector('.member-count')?.textContent===String(expected.length),'Department cluster missing')
    click(edit(name))
    const form = q('#dialog[open] #departmentForm')
    check(form.elements.name.value===name && form.elements.description.value===purpose && !form.elements.description.matches(':disabled'),'Wrong department editor')
    const selected = form.querySelectorAll('[name=member]:checked')
    check(selected.length===expected.length && [...selected].every(e=>expected.includes(e.value)),'Wrong saved members of '+name)
    click('#dialog [data-action=close]')
  }
  if (offline) {
    await wait('Saved Delivery',()=>q(group('Delivery')))
    inspectGroup('Delivery',delivery,'engineering','design','qa')
    expand('Delivery')
    check(document.querySelectorAll(member('Delivery')).length===3,'Delivery member count')
    click(member('Delivery')+'[data-bot=engineering]')
    check(q('#botForm [name=departmentId]').value===q(edit('Delivery')).dataset.department,'Engineering move lost')
    click('#dialog [data-action=close]')
  } else check(q('#team > [data-bot=engineering]'),'Removed member must be ungrouped')
  expand('Performance')
  const analyst = member('Performance')
  check(document.querySelectorAll(analyst).length===1 && q(analyst+' [title="Latency Analyst"]'),'Wrong sole member')
  const botId = q(analyst).dataset.bot
  inspectGroup('Performance',description,botId)
  expand('Performance')
  click(analyst)
  const fields = q('#botForm').elements
  check(fields.role.value===role && fields.kind.value==='research' && fields.departmentId.value===departmentId,'Custom Ion settings lost')
  click('#dialog [data-action=close]')

  const result = {departmentId,botId,department:'Performance',member:'Latency Analyst'}
  if (!restart) check(recipient('#recipients','department','Performance'),'Renamed department chip missing')
  if (state!=='live-department') {
    // Leave the two offline snapshots on the mixed selection and the full picker.
    await new Promise(resolve=>requestAnimationFrame(resolve))
    input.focus()
    input.setSelectionRange(input.value.length,input.value.length)
    check(document.execCommand('insertText',false,restart ? '@' : '@Eng'),'Cannot open recipient picker')
    await wait('Engineering option',()=>recipient('#mentions','ion','Engineering'))
    if (restart) {
      const picker = q('#mentions').getBoundingClientRect()
      for (const [kind,name] of [['department','Performance'],['ion','Engineering']]) {
        const row = recipient('#mentions',kind,name)?.getBoundingClientRect()
        check(row && row.top>=picker.top && row.bottom<=picker.bottom,name+' outside picker')
      }
    } else {
      click('#mentions [aria-selected=true][data-recipient-kind="ion"]')
      check(recipient('#recipients','ion','Engineering') && recipient('#recipients','department','Performance'),'Mixed selection missing')
      if (offline) {
        const mixed = input.value
        recipient('#recipients','department','Performance').click()
        check(q('#dialog[open] #departmentForm [name=description]:enabled')?.value===description,'Department chip editor missing')
        click('#dialog [data-action=close]')
        recipient('#recipients','ion','Engineering').click()
        check(q('#dialog[open] #botForm [name=name]:enabled')?.value==='Engineering' &&
          q('#botForm [name=departmentId]').value===q(edit('Delivery')).dataset.department,'Ion chip editor missing')
        click('#dialog [data-action=close]')
        check(input.value===mixed && document.querySelectorAll('#recipients [data-recipient-kind]').length===2,'Editing changed selection')
      }
    }
    return result
  }
  const request = 'Delegate exactly one read-only assignment via ion_dispatch to the sole member of this department. Have that Ion read only sample.txt in this project and return its value. Do not edit files. Reply with only the reported value.'
  input.focus()
  input.setSelectionRange(input.value.length,input.value.length)
  check(document.execCommand('insertText',false,request),'Cannot type assignment')
  check(input.value==='@Performance '+request,'Department mention lost')
  click('#send')
  await wait('Submitted department mention',()=>q('article .prompt-text')?.innerText==='@Performance '+request)
  check(!q('#recipients [data-recipient-kind]'),'Department chip survived send')
  check(recipient('article .question','department','Performance'),'Sent department label missing')
  click('#views [data-view=people]')
  click(edit('Performance'))
  click('#routingForm [data-action=view-profile]')
  check(q('#departmentForm [name=description]:disabled')?.value===description &&
    q('#departmentForm [name=member]:checked:disabled')?.value===botId,'Active department details unavailable')
  click('#dialog [data-action=close]')
  await wait('Department response',()=>!q('#send.running') && q('article > .reply .answer')?.textContent.includes('olive-48391'),150)
  check(!q('.collaboration').open,'Activity opened before report inspection')
  click('.collaboration > summary')
  const job = '.collaboration > details[id]'
  check(document.querySelectorAll(job).length===1,'Expected one assignment')
  check(q(job+' > summary b')?.textContent===result.member && q(job+' .job-outcome')?.textContent==='Done','Wrong or incomplete worker')
  if (!q(job).open) click(job+' > summary')
  check(q(job+' .role-reason')?.textContent.startsWith('Performance'),'Missing department attribution')
  await wait('Custom Ion report',()=>q(job+' > :last-child > .answer')?.innerText.trim()==='olive-48391')
  click('.collaboration > summary')
  return {...result,jobId:q(job).id.slice(1)}
}
