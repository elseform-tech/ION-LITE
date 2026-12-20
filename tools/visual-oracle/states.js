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
  await until(() => q('#project')?.textContent.includes('Northstar') &&
    (q('article') || (q('#orbit')?.children.length && !q('#model')?.disabled)))
  document.documentElement.style.colorScheme = theme
  if (q('#people').hidden) q('[data-view=people]').click()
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
  if (q('#people').hidden) q('[data-view=people]').click()
  if (state === 'activity' || state === 'compact') {
    q('.collaboration').open = state === 'activity'
    await until(() => q('.request-deny') === document.activeElement)
  }
  await document.fonts.ready
  document.getAnimations().forEach(a=>{a.pause();a.currentTime=0})
  return true
}
