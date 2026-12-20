// Injected only by the debug snapshot helper. Use the actual desktop bridge
// for startup, then feed synthetic snapshots to the renderer for workflow states.
async (state, theme) => {
  const q = selector => document.querySelector(selector)
  async function until(check) {
    for (let i=0; i<150; i++) {
      if (check()) return
      await new Promise(resolve => setTimeout(resolve,100))
    }
    throw Error('Timed out waiting for '+check)
  }
  const showcase = state.endsWith('-view')
  await until(() => (showcase || q('#project')?.textContent.includes('Northstar')) &&
    (q('article') || (q('#orbit')?.children.length && !q('#model')?.disabled)))
  document.documentElement.style.colorScheme = theme
  if (state !== 'team' && state !== 'team-view' && !q('#people').hidden)
    q('#people [data-action=close-panel]').click()
  if (state === 'start') q('#prompt').focus()
  if (state === 'limits' && !q('#dialog[open]')) {
    q('.settings').click()
    q('[data-settings=team]').click()
    await until(() => q('#maxAgents')?.offsetWidth)
  }
  if (state === 'team' && !window.oracleProject) {
    q('#dialog').close()
    const [project] = await (await window.ionDesktop.state()).json()
    window.oracleProject = project
    const department = {id:'publishing',name:'Publishing',description:'Typesetting'}
    project.departments = [department]
    project.bots.find(b=>b.id==='engineering').departmentId = department.id
    window.ionDesktop.state = async () => Response.json([project])
    window.dispatchEvent(new Event('focus'))
    await until(() => q('[data-group]'))
    q('#views [data-view=people]').click()
    await until(() => q('#people [data-group]')?.offsetWidth)
    const input = q('#prompt')
    input.focus()
    input.value = '@typesetting'
    input.dispatchEvent(new Event('input',{bubbles:true}))
    input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}))
    input.setSelectionRange(0,0)
    await until(() => input.value.trim() === '@Publishing' && !q('#send').disabled)
  }
  const project = window.oracleProject
  if (state === 'question' && !project.request) {
    const turn = {id:'rollout',prompt:'Review the rollout',status:'working',text:'',jobs:[],
      model:'gpt-6.3-astra',effort:'low',access:'approval',activity:[
        {id:'lead',title:'dispatch',status:'inProgress'},{id:'probe',title:'Command',status:'failed'}
      ]}
    project.tasks = [{id:'rollout',title:turn.prompt,turns:[turn]}]
    project.request = {id:'question',bot:'Ion',kind:'question',questions:[{
      id:'audience',question:'Who receives the update?',isOther:true,
      options:['Team','Pilot','Everyone'].map(label=>({label,description:'Choose this audience.'}))
    }]}
    window.dispatchEvent(new Event('focus'))
    await until(() => q('[data-task=rollout]'))
    q('[data-task=rollout]').click()
    await until(() => q('.request-question'))
  }
  if (state === 'approval' && project.request.kind === 'question') {
    project.tasks[0].turns[0].jobs = [{id:'check',botId:'engineering',name:'Engineering',
      kind:'engineering',prompt:'Check',status:'working',model:'gpt-6.3-sol',effort:'low'}]
    project.request = {id:'approval',kind:'command',bot:'Engineering',
      command:"/bin/zsh -lc '/bin/cp -n badge.txt ../Drop/approved.txt'",
      detail:'Reason: Share the rollout badge with the review team.',
      cwd:'/private/tmp/ion-docs.znNO5BMk/fixture/Northstar'}
    window.dispatchEvent(new Event('focus'))
    await until(() => q('.request-deny') === document.activeElement)
  }
  if (state === 'team' && q('#people').hidden) throw Error('Team panel closed during capture')
  if (state === 'approval') {
    if (!q('#notice[role=status]')) throw Error('Expected a polite notification status')
    // Resolve the theme token and nonempty styles synchronously before capture.
    const reference = document.createElement('span')
    reference.style.color = 'var(--secondary)'
    document.body.append(reference)
    try {
      const expected = getComputedStyle(reference).color
      const error = document.createElement('span')
      error.className = 'error'
      error.textContent = 'Check'
      document.body.append(error)
      try {
        if (getComputedStyle(error).color !== expected) throw Error(theme+' error color mismatch')
      } finally { error.remove() }
      for (const selector of ['#notice','#saveError','.request-error']) {
        const sample = document.createTextNode('Check')
        q(selector).append(sample)
        try {
          if (getComputedStyle(sample.parentElement).color !== expected)
            throw Error(theme+' notification color mismatch on '+selector)
        } finally { sample.remove() }
      }
    } finally { reference.remove() }
  }
  if (state === 'activity' || state === 'compact') {
    q('.collaboration').open = state === 'activity'
    await until(() => q('.request-deny') === document.activeElement)
  }
  if (state === 'compact') {
    const opener = q('#open')
    const sidebar = q('#sidebar')
    const deny = q('.request-deny')
    const collapsed = () => {
      if (q('.collaboration').open) throw Error('Compact drawer expanded Activity')
    }
    if (!opener.getClientRects().length || getComputedStyle(sidebar).visibility !== 'hidden')
      throw Error('Expected compact layout with drawer closed')
    opener.focus({preventScroll:true})
    opener.click()
    await until(() => getComputedStyle(sidebar).visibility === 'visible' &&
      q('main').inert && document.activeElement === q('#sidebar button'))
    collapsed()
    document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}))
    await until(() => getComputedStyle(sidebar).visibility === 'hidden' &&
      !q('main').inert && document.activeElement === opener)
    collapsed()
    // Both reference images show the approval action focused.
    deny.focus({preventScroll:true})
    await until(() => document.activeElement === deny)
    collapsed()
  }
  if (showcase) {
    const teamView = state === 'team-view'
    // Exercise additional outcomes after both Team screenshots, before replacing the fixture.
    if (state === 'customize-view' && project.tasks[0].id === 'team-view') {
      const current = project.tasks[0].turns[0]
      const [atlas,pip] = current.jobs
      const previousMemory = project.departmentMemory
      project.departmentMemory ??= {}
      const build = '#team .department:has([data-department=build])'
      const summary = () => q(build+' .department-progress')?.textContent
      current.jobs.push(
        {...atlas,id:'blocked',botId:'nova',name:'Nova',status:'queued',review:false,dependsOn:[pip.botId]},
        {...atlas,id:'queued',botId:'echo',name:'Echo',status:'queued',review:false},
        {...atlas,id:'earlier',operationId:'prior',status:'failed',review:false},
        {...pip,id:'temp',temporary:true,botId:'temp:reader',name:'Reader',
          department:{id:'temp:read',name:'Reading',temporary:true}}
      )
      window.dispatchEvent(new Event('focus'))
      await until(() => summary()?.includes('1 blocked'))
      if (!['1 reviewing','1 queued','1 failed'].every(part => summary().includes(part)) ||
          !q(build+' [data-bot=nova]').textContent.includes('Waiting for Pip') ||
          !q(build+' [data-memory-department=build]') || q('[data-memory-department="temp:read"]') ||
          !q('#team [data-live-report=temp]') || q('.collaboration').open)
        throw Error('Incorrect department dependencies, outcomes or temporary access')
      current.jobs = [{...atlas,status:'done',reviewState:'changes'}, {...pip,status:'stopped'}]
      current.status = 'partial'
      current.effectState = 'pending'
      window.dispatchEvent(new Event('focus'))
      await until(() => summary()?.includes('needs changes') && q('#team .team-unknown'))
      if (!q('#team .department:has([data-department=checks]) .department-progress')?.textContent.includes('stopped') ||
          q('.collaboration').open) throw Error('Missing stopped job or Activity opened automatically')
      q('#views [data-view=people]').click()
      const toggle = q(build+' [data-group]')
      if (toggle.getAttribute('aria-expanded') === 'false') toggle.click()
      const link = q(build+' [data-report="job-engineering"]')
      if (!link?.offsetWidth) throw Error('Department report link is not visible')
      link.click()
      await until(() => q('#jjob-engineering')?.open && q('.collaboration').open)
      q('.collaboration').open = false
      project.departmentMemory = previousMemory
    }
    const answer = 'I’ve asked Engineering to review the build and QA to run the smoke tests.'
    if (project.tasks[0].id !== state) {
      const today = new Date()
      today.setHours(12,0,0,0)
      const yesterday = new Date(today)
      yesterday.setDate(today.getDate()-1)
      project.name = 'Playground'
      delete project.request
      project.departments = [{id:'build',name:'Engineering'}, {id:'checks',name:'QA'}, {id:'design',name:'Design'}]
      project.bots = [
        {id:'engineering',name:'Atlas',kind:'engineering',departmentId:'build'},
        {id:'qa',name:'Pip',kind:'qa',departmentId:'checks'},
        {id:'nova',name:'Nova',kind:'design',departmentId:'build'},
        {id:'echo',name:'Echo',kind:'research',departmentId:'build'},
        {id:'art',name:'Art',kind:'design',departmentId:'design'},
        {id:'sketch',name:'Sketch',kind:'engineering',departmentId:'design'},
        {id:'research',name:'Research',kind:'research'}
      ]
      const jobs = teamView ? project.bots.slice(0,2).map((b,i) => ({
        id:'job-'+b.id,botId:b.id,name:b.name,kind:b.kind,department:project.departments[i],
        prompt:i ? 'Run the smoke tests on a clean install' : 'Check the release build for missing assets',
        review:!i,status:'working',text:''
      })) : []
      const turn = {id:state,at:+today,prompt:'Can you check the build before we ship?',text:answer,
        status:teamView ? 'working' : 'done',jobs,model:'gpt-5.6-luna',effort:'low',access:'approval'}
      project.tasks = [{id:state,title:'Launch review',turns:[turn]},
        ...['Database migration','Design notes','Project roadmap','Streaming performance'].map((title,i) =>
          ({id:'example-'+i,title,lastActivityAt:i<2 ? +today : +yesterday,turns:[]}))]
      window.dispatchEvent(new Event('focus'))
      const row = '[data-task="'+state+'"]'
      await until(() => q(row))
      q(row).click()
      await until(() => q('article .reply')?.innerText.trim() === answer && q('#composer').offsetWidth)
      if (teamView) q('#views [data-view=people]').click()
      if (state === 'customize-view') {
        q('#views [data-view=customize]').click()
        const form = q('#personalize')
        form.querySelector('[aria-label="Nebula Purple"]').click()
        form.elements.personality.value = 'Friendly'
        form.elements.instructions.value = 'Keep replies short and clear.'
      }
      document.activeElement.blur()
    }
    if (q('#people').hidden === teamView || q('#customize').hidden === (state === 'customize-view') ||
        q('#prompt').value || !q('#mascot').offsetWidth || q('.collaboration').open ||
        [...document.querySelectorAll('#tasks h2')].map(h => h.textContent).join() !== 'Today,Yesterday')
      throw Error('Unexpected panel, composer or history in '+state)
    if (teamView && document.querySelectorAll('#team .department [data-status=Working]').length !== 2)
      throw Error('Expected two working department members')
    if (teamView) for (const job of project.tasks[0].turns[0].jobs) {
      const preview = q('#team [data-bot="'+job.botId+'"] + [data-report="'+job.id+'"]')
      const count = preview?.closest('.department').querySelector('.department-progress')?.textContent
      if (count !== (job.review ? '1 reviewing' : '1 working')) throw Error('Missing department progress')
      if (!preview?.offsetWidth || preview.textContent.trim() !== job.prompt || preview.scrollWidth > preview.clientWidth)
        throw Error('Missing or overflowing task preview for '+job.name)
    }
    if (state === 'customize-view' && q('#personalize output').value !== 'Nebula Purple')
      throw Error('Expected purple accent preview')
  }
  await document.fonts.ready
  for (const animation of document.getAnimations()) {
    // Let theme transitions settle before freezing the looping mascot.
    if (animation instanceof CSSTransition || animation.animationName==='reveal-panel') animation.finish()
    else { animation.pause(); animation.currentTime=0 }
  }
  return true
}
