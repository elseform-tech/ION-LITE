import test from 'node:test'
import assert from 'node:assert/strict'
import { setImmediate } from 'node:timers/promises'
import { runTurn } from './run.mjs'

const assessment = (values={}) => JSON.stringify({
  summary:'Verified', evidence:'Checked the export', blockers:[], unverified:[], notes:[], resolved:[], ...values,
})
const bots = ['engineering', 'design', 'qa', 'research'].map(id => ({ id, name: id, kind: id, role: id, reviewer: id === 'qa' }))
const assignments = bots.map(({ id }) => ({ botId: id, prompt: id }))
function setup(run) {
  return {
    project: { cwd: process.cwd(), name: 'Test', bots }, task: { threads: {} },
    turn: { prompt: 'Review', text: '', jobs: [] }, save() {}, codex: { run },
  }
}

test('chief validates batches, streams, resumes workers and receives failures', async () => {
  const assignments = bots.map(({ id }) => ({ botId: id, prompt: id, reviewOnly: true }))
  let active = 0, peak = 0
  const context = setup(async ({ tools, onTool, onThread, onText, threadId, prompt, readOnly }) => {
    assert.ok(readOnly)
    if (tools) {
      assert.equal(threadId, 'previous')
      assert.equal(tools[0].name, 'dispatch')
      onThread('previous')
      assert.throws(() => onTool('dispatch', { assignments: [assignments[0], assignments[0]] }))
      assert.throws(() => onTool('dispatch', { assignments: [{ botId: 'missing', prompt: 'go' }] }))
      assert.equal(context.turn.jobs.length, 0)
      const reports = JSON.parse(await onTool('dispatch', { assignments }))
      assert.equal(reports[2].error, 'problem')
      await onTool('dispatch', { assignments: assignments.slice(0, 1) })
      onText('review')
      assert.equal(context.turn.text, 'review')
      return 'reviewed'
    }
    assert.equal(onTool, undefined)
    peak = Math.max(peak, ++active)
    const assignment = prompt.split('\n').at(-1)
    onThread(assignment)
    onText('partial')
    await setImmediate()
    active--
    if (assignment === 'qa') throw new Error('problem')
    return threadId || 'done'
  })
  context.task.threads.chief = 'previous'
  await runTurn(context)
  assert.equal(peak, 3)
  assert.equal(context.turn.text, 'reviewed')
  assert.equal(context.turn.jobs.at(-1).text, 'engineering')
  assert.deepEqual(context.turn.jobs.map(j => j.status), ['done', 'done', 'failed', 'done', 'done'])
})

test('serializes writable jobs across turns sharing a cwd', async () => {
  let active = 0, peak = 0
  async function run({ onTool, readOnly }) {
    if (onTool) return onTool('dispatch', { assignments })
    if (readOnly) return assessment()
    peak = Math.max(peak, ++active)
    await setImmediate()
    active--
    return 'done'
  }
  await Promise.all([runTurn(setup(run)), runTurn(setup(run))])
  assert.equal(peak, 1)
})

test('aborting stops active and queued jobs before returning', async () => {
  const controller = new AbortController()
  const context = setup(async ({ onTool, signal }) => {
    if (onTool) return onTool('dispatch', { assignments })
    controller.abort()
    signal.throwIfAborted()
  })
  await assert.rejects(runTurn({ ...context, signal: controller.signal }), { name: 'AbortError' })
  assert.ok(context.turn.jobs.every(job => job.status === 'stopped'))
})

test('chief failure propagates and cancels outstanding work', async () => {
  const context = setup(async ({ onTool }) => {
    if (onTool) {
      onTool('dispatch', { assignments })
      throw new Error('chief failed')
    }
    await setImmediate()
    return 'done'
  })
  await assert.rejects(runTurn(context), /chief failed/)
  assert.ok(context.turn.jobs.every(job => job.status === 'stopped'))
})

test('resumed turns refresh roles, sandbox scope and review-only assignments', async () => {
  const calls = []
  let persisted = 0
  const context = setup(async options => {
    const { onTool, onThread } = options
    calls.push(options)
    onThread(onTool ? 'chief-thread' : 'worker-thread')
    if (onTool) await onTool('dispatch', { verification:calls.length===3?'independent':'team', assignments: [{ ...assignments[0], reviewOnly: calls.length !== 3 }] })
    return 'ok'
  })
  context.save = force => { if (force) persisted++ }
  await runTurn(context)
  context.project.bots = [{ ...bots[0], role: 'Maintainer' }]
  context.turn = { prompt: 'Implement', access: 'full', jobs: [] }
  await runTurn(context)
  context.turn = { prompt: 'Review only', access: 'full', jobs: [] }
  await runTurn(context)
  assert.equal(persisted, 2)
  assert.deepEqual(calls.map(c => c.readOnly), [true, true, true, false, true, true, true])
  assert.ok(calls[4].outputSchema)
  assert.equal(calls[4].threadId, undefined)
  assert.equal(calls[3].threadId, 'worker-thread')
  for (const call of calls.slice(2, 4)) {
    assert.match(call.prompt, /Maintainer/)
    assert.match(call.prompt, /full access/)
    assert.doesNotMatch(call.prompt, /"id":"research"/)
  }
  assert.match(calls[6].prompt, /This assignment is read-only/)
})

test('Chief can choose a fresh QA worker before synthesis', async () => {
  const calls = []
  const context = setup(async options => {
    calls.push(options)
    if (options.onTool) {
      options.onThread('chief-thread')
      assert.match(options.prompt, /dispatch explicit @mentions/)
      const reports = JSON.parse(await options.onTool('dispatch', { verification:'independent', assignments: [assignments[0]] }))
      assert.equal(reports[1].text, 'independent evidence')
      return 'final'
    }
    if (!options.readOnly) return 'worker report'
    options.onThread('fresh')
    return assessment({evidence:'independent evidence'})
  })
  context.project.bots = bots.map(b => ({ ...b, kind: b.id === 'qa' ? 'design' : 'qa' }))
  context.task.threads.qa = 'prior'
  let request
  context.approve = data => { request = data; return true }
  await runTurn(context)
  assert.deepEqual(calls.map(c => c.readOnly), [true, false, true])
  assert.equal(calls[1].access, 'approval')
  assert.equal(calls[1].approve({ id: 12 }), true)
  assert.deepEqual(request, { id: 12, bot: 'engineering', cwd: context.project.cwd, signal: calls[1].signal })
  for (const i of [0, 2]) {
    assert.equal(calls[i].approve({ kind:'command' }), false)
    assert.equal(calls[i].access, undefined)
  }
  assert.equal(calls[2].threadId, undefined)
  assert.equal(context.task.threads.qa, 'prior')
  assert.equal(calls[2].onTool, undefined)
  assert.match(calls[2].prompt, /worker report/)
  assert.equal(context.turn.jobs[1].review, true)
  assert.equal(context.turn.text, 'final')
})

test('questions, direct QA and failed edits skip automatic review', async () => {
  for (const batch of [[], [{ ...assignments[2], reviewOnly: true }], [assignments[0]]]) {
    const calls = []
    const context = setup(async options => {
      calls.push(options)
      if (options.onTool) {
        assert.match(options.prompt, /questions.*reviewOnly: true/)
        if (batch.length) await options.onTool('dispatch', { assignments: batch })
        return 'answer'
      }
      if (!options.readOnly) throw Error('failed')
      return 'review'
    })
    context.turn.access = 'full'
    await runTurn(context)
    assert.equal(calls.length, 1 + batch.length)
    if (batch.length) assert.equal(calls[1].access, 'full')
    assert.equal(context.turn.text, 'answer')
  }
})

test('failed QA reaches synthesis but cancellation stops it', async () => {
  for (const abort of [false, true]) {
    const controller = new AbortController()
    let synthesized = false
    const context = setup(async ({ onTool, readOnly, signal }) => {
      if (onTool) {
        const reports = await onTool('dispatch', { assignments: [assignments[0]] })
        signal.throwIfAborted()
        assert.match(reports, /QA unavailable/)
        synthesized = true
        return 'unverified'
      }
      if (!readOnly) return 'edited'
      if (abort) controller.abort()
      throw Error('QA unavailable')
    })
    const result = runTurn({ ...context, signal: controller.signal })
    if (abort) await assert.rejects(result, { name: 'AbortError' })
    else await result
    assert.equal(synthesized, !abort)
    assert.equal(context.turn.jobs.at(-1).status, abort ? 'stopped' : 'failed')
  }
})

test('one independent review returns scoped decisions before the only final answer', async () => {
  for (const decision of ['accept','decline']) {
    let checks = 0
    const ctx = setup(async ({onTool,onActivity,onMessage,prompt,readOnly,threadId,model,effort,approve}) => {
      assert.equal(model,'example')
      assert.equal(effort,'low')
      if (onTool) {
        await approve({kind:'question', questions:[
          {id:'audience', question:'Audience?', options:[{label:'Engineers'}]},
          {id:'key',isSecret:true,options:[{label:'private key'}]},
          {id:'notes'},
        ]})
        onActivity({id:'q',kind:'question',decision:'answered',detail:'private question'})
        const reports = JSON.parse(await onTool('dispatch', {assignments:[
          assignments[0], {...assignments[2],prompt:'Check the units',reviewOnly:true},
        ]}))
        assert.equal(reports.length,2)
        assert.equal(reports[1].review,true)
        assert.equal(reports[0].decisions[0].decision,decision)
        assert.equal(reports[1].text,'Definitions checked')
        onMessage({phase:'final_answer',text:'superseded'})
        return 'one answer'
      }
      if (!readOnly) {
        onActivity({id:'cmd',kind:'commandExecution',decision,detail:'cp -n brief.md ../Delivery/',exitCode:decision==='accept'?0:undefined,output:'private output'})
        return 'worker report'
      }
      checks++
      assert.equal(threadId,undefined)
      assert.match(prompt,/Check the units/)
      assert.match(prompt,/answered/)
      assert.match(prompt,new RegExp(decision))
      assert.match(prompt,/Engineers/)
      assert.doesNotMatch(prompt,/private question|private output|private key|free text/)
      return assessment({evidence:'Definitions checked'})
    })
    Object.assign(ctx.turn,{model:'example',effort:'low'})
    ctx.approve=async()=>({answers:{audience:{answers:['Engineers']},key:{answers:['private key']},notes:{answers:['free text']}}})
    ctx.task.threads.qa='older'
    await runTurn(ctx)
    assert.equal(checks,1)
    assert.equal(ctx.turn.messages,undefined)
    assert.doesNotMatch(JSON.stringify(ctx.turn),/Engineers|private key|free text/)
    assert.equal(ctx.turn.text,'one answer')
    assert.deepEqual(ctx.turn.jobs.map(j=>[j.model,j.effort]),[['example','low'],['example','low']])
  }
})

test('edit batches wait for verification and count reviews toward the job limit', async () => {
  const ctx=setup(async ({onTool,outputSchema})=>{
    if (outputSchema) return assessment()
    if (onTool) {
      const batch={assignments:assignments.slice(0,2)}
      const first=onTool('dispatch',batch)
      assert.throws(()=>onTool('dispatch',batch),/Wait for/)
      await first
      batch.reopen={evidence:'Missing row',impact:'Total incorrect'}
      for (let i=0;i<3;i++) await onTool('dispatch',batch)
      assert.throws(()=>onTool('dispatch',batch),/12 jobs/)
    }
    return 'complete'
  })
  await runTurn(ctx)
  assert.equal(ctx.turn.jobs.length,12)
  assert.equal(ctx.turn.jobs.filter(j=>j.review).length,4)
})

const why = {modelReason:'Fast coding suits a local parser.',effortReason:'The two known inputs bound the check.'}
const planned = {...assignments[0],model:'fast',effort:'low',...why}
const models = [
  {id:'fast', efforts:['low','medium'], defaultEffort:'low', description:'Short requests'},
  {id:'deep', efforts:['medium','high'], defaultEffort:'medium', isDefault:true},
  {id:'fixed', efforts:[]},
]

test('chief routes workers and fresh review independently, even on resumed turns', async () => {
  const seen = []
  const ctx=setup(async ({model,effort,prompt,tools,onTool,threadId,outputSchema})=>{
    seen.push([model,effort,threadId])
    if (onTool) {
      assert.match(prompt,/Short requests/)
      const schema=tools[0].inputSchema.properties
      assert.equal(schema.assignments.items.properties.model.type,'string')
      assert.equal(schema.review.properties.effort.type,'string')
      const reports=JSON.parse(await onTool('dispatch',{
        assignments:[{...assignments[0],model:'fast',effort:'low'}],
        review:{model:'deep',effort:'high'},
      }))
      assert.deepEqual(reports.map(j=>[j.model,j.effort]),[['fast','low'],['deep','high']])
    }
    return outputSchema ? assessment() : 'checked'
  })
  ctx.models=models
  Object.assign(ctx.turn,{model:'deep',effort:'medium'})
  ctx.task.threads={chief:'old chief',engineering:'old worker',qa:'old reviewer'}
  await runTurn(ctx)
  assert.deepEqual(seen,[['deep','medium','old chief'],['fast','low','old worker'],['deep','high',undefined]])
  assert.deepEqual(ctx.turn.jobs.map(j=>[j.model,j.effort]),[['fast','low'],['deep','high']])
})

test('user overrides apply per field, including review, and do not rewrite previous jobs', async () => {
  const ctx=setup(async ({onTool,outputSchema})=>{
    if (outputSchema) return assessment()
    if (onTool) {
      await onTool('dispatch',{
        assignments:[
          {...planned,effort:'medium'},
          {...assignments[1],...why,model:'fast',effort:'low',reviewOnly:true},
        ],
        review:{model:'fast',effort:'low',...why},
      })
    }
    return 'done'
  })
  ctx.models=models
  ctx.project.bots=bots.map((bot,i)=>({...bot,...[{model:'deep'},{effort:'medium'},{model:'deep',effort:'high'}][i]}))
  await runTurn(ctx)
  const previous=ctx.turn.jobs
  ctx.project.bots=bots
  ctx.turn={jobs:[],prompt:'next'}
  await runTurn(ctx)
  assert.deepEqual(previous.map(j=>[j.model,j.effort]),[['deep','medium'],['fast','medium'],['deep','high']])
  assert.deepEqual(ctx.turn.jobs.map(j=>[j.model,j.effort]),[['fast','medium'],['fast','low'],['fast','low']])
})

test('live settings leave running jobs alone, restore Auto and reach pending workers and reserved review', async () => {
  const calls = []
  let refresh
  const ctx=setup(async ({onTool,model,effort,outputSchema})=>{
    if (outputSchema?.properties.model) return JSON.stringify({...why,model:'deep',effort:'high'})
    if (onTool) {
      await onTool('dispatch',{assignments:[planned,{...planned,botId:'design'}],review:{...why,model:'fast',effort:'low'}})
      return 'done'
    }
    calls.push([model,effort])
    if (calls.length===1) {
      const [active,pending]=ctx.turn.jobs
      const group=ctx.project.departments[0]
      group.effort='high'
      refresh()
      assert.equal(active.effort,'low')
      assert.deepEqual([pending.model,pending.effort,pending.modelPinned,pending.effortPinned],['deep','high',false,true])
      delete group.effort
      refresh()
      assert.deepEqual([pending.model,pending.effort,pending.modelPinned,pending.effortPinned],['fast','low',false,false])
      assert.equal(pending.modelReason,why.modelReason)
      group.model='deep'
      ctx.project.bots[1].effort='high'
      refresh()
      assert.match(pending.modelReason,/department/)
      assert.match(pending.effortReason,/override/)
    }
    return outputSchema ? assessment() : 'done'
  })
  ctx.project.bots=bots.map(bot=>({...bot,departmentId:'studio'}))
  ctx.project.departments=[{id:'studio',name:'Studio'}]
  ctx.models=models
  ctx.onRoutingReady=callback=>{refresh=callback}
  await runTurn(ctx)
  assert.deepEqual(calls,[['fast','low'],['deep','high'],['deep','medium']])
  assert.equal(ctx.turn.reviewState,'pass')
  assert.deepEqual(ctx.turn.jobs.map(j=>[j.modelPinned,j.effortPinned]),[[false,false],[true,true],[true,false]])
})

test('reject unsupported routing before writes and handle omitted or fixed effort', async () => {
  const ctx=setup(async ({onTool})=>{
    if (onTool) {
      for (const bad of [{model:'retired'},{model:'fast',effort:'high'},{model:'fixed',effort:'low'}]) {
        assert.throws(()=>onTool('dispatch',{assignments:[planned],review:bad}),/compatible/)
      }
      assert.equal(ctx.turn.jobs.length,0)
      await onTool('dispatch',{assignments:[
        {...assignments[0],reviewOnly:true}, {...assignments[1],model:'fixed',reviewOnly:true},
      ]})
    }
    return 'ok'
  })
  ctx.models=models
  ctx.task.threads.chief='legacy'
  await runTurn(ctx)
  assert.match(ctx.turn.jobs[0].modelReason,/older thread/)
  assert.deepEqual(ctx.turn.jobs.map(j=>[j.model,j.effort]),[['deep','medium'],['fixed','']])
})

test('unavailable reviewer preference blocks the write before launch', async () => {
  const ctx=setup(async ({onTool})=>{
    assert.throws(()=>onTool('dispatch',{assignments:[planned]}),/saved model.*qa.*unavailable/)
    return 'check settings'
  })
  ctx.models=models
  ctx.project.bots=bots.map(b=>b.reviewer?{...b,model:'retired'}:b)
  await runTurn(ctx)
  assert.equal(ctx.turn.jobs.length,0)
})

test('malformed routing cannot silently start default workers', async () => {
  const ctx=setup(async ({onTool})=>{
    for (const value of [false,null,0,'','  ']) {
      assert.throws(()=>onTool('dispatch',{assignments:[{...assignments[0],model:value}]}),/nonempty catalog/)
    }
    assert.throws(()=>onTool('dispatch',{assignments:[planned],review:null}),/nonempty catalog/)
    return 'invalid'
  })
  ctx.models=models
  await runTurn(ctx)
  assert.equal(ctx.turn.jobs.length,0)
})

test('chief selects before work, validates reasons before edits, and preserves each choice', async () => {
  const calls = []
  const ctx=setup(async ({model,effort,prompt,outputSchema,onThread,onTool,readOnly})=>{
    calls.push([model,effort])
    if (outputSchema?.properties.evidence) return assessment()
    if (outputSchema) {
      assert.equal(readOnly,true)
      assert.ok(!onTool && !onThread)
      assert.deepEqual(outputSchema.required,['model','effort','modelReason','effortReason','direct','reviewRequirement'])
      return JSON.stringify({model:'fast',effort:'low',...why})
    }
    if (onTool) {
      onThread('new')
      assert.equal(ctx.turn.modelReason,why.modelReason)
      assert.throws(()=>onTool('dispatch',{verification:'independent',assignments:[planned]}),/modelReason/)
      assert.throws(()=>onTool('dispatch',{assignments:[{...planned,modelReason:' '}]}),/modelReason/)
      assert.equal(ctx.turn.jobs.length,0)
      const reports=JSON.parse(await onTool('dispatch',{assignments:[planned],review:{...why,model:'deep',effort:'high'}}))
      assert.equal(reports[1].effortReason,why.effortReason)
    } else assert.match(prompt,new RegExp('recorded model is '+model+' and effort is '+effort))
    return 'done'
  })
  ctx.models=models
  await runTurn(ctx)
  assert.deepEqual(calls,[['deep','medium'],['fast','low'],['fast','low'],['deep','high']])
  assert.equal(ctx.task.selectionReasons,true)
  assert.equal(ctx.turn.jobs[0].modelReason,why.modelReason)
})

test('chief pins restrict selection, invalid choices fall back, cancellation never launches work', async () => {
  for (const [pins,expected,count] of [[{model:'fast'},['fast','low'],2],[{effort:'high'},['deep','high'],1],
    [{model:'fixed'},['fixed',''],1],[{model:'deep',effort:'high'},['deep','high'],1],[{},['deep','medium'],2]]) {
    let calls=0
    const ctx=setup(async ({outputSchema,model,effort})=>{
      calls++
      if (outputSchema) return JSON.stringify({model:'missing',effort:'ultra',...why})
      assert.deepEqual([model,effort],expected)
      return 'done'
    })
    ctx.models=models
    Object.assign(ctx.turn,pins)
    await runTurn(ctx)
    assert.equal(calls,count)
    for (const key of ['model','effort']) {
      assert.equal(ctx.turn[key+'Pinned'],!!pins[key])
      if (pins[key]) assert.match(ctx.turn[key+'Reason'],/composer/)
      else if(count===2) assert.match(ctx.turn[key+'Reason'],/default/)
    }
  }
  const stop = new AbortController()
  let calls=0
  const ctx=setup(async () => { calls++; stop.abort(); return 'bad' })
  await assert.rejects(runTurn({...ctx,signal:stop.signal,models}),{name:'AbortError'})
  assert.equal(calls,1)
})


test('fresh chief selections on old threads need reasons, and redact sensitive fields', async () => {
  for (const reasons of [{},{...why,modelReason:'Use API_KEY=simulated-private-value for this task.'}]) {
    const ctx=setup(async ({outputSchema,prompt})=>{
      if (!outputSchema) return 'done'
      assert.doesNotMatch(prompt,/simulated-private-value|older context/)
      return JSON.stringify({model:'fast',effort:'low',...reasons})
    })
    ctx.turn.prompt='Review API_KEY=simulated-private-value'
    ctx.task.turns=[{prompt:'older context'},ctx.turn]
    ctx.task.threads.chief='legacy'
    await runTurn({...ctx,models})
    assert.match(ctx.turn.modelReason,reasons.modelReason ? /redacted/ : /default/)
    assert.doesNotMatch(ctx.turn.modelReason,/simulated-private-value/)
  }
})

test('only fresh evidence closes blockers and missing checks, notes never force edits', async () => {
  const prompts=[]
  const reports=[
    assessment({blockers:[{finding:'Row missing',impact:'Incorrect total'}],unverified:['Linux'],notes:['Use blue']}),
    assessment(),
    assessment({resolved:[{id:1,evidence:'All rows present'}]}),
    assessment({resolved:[{id:2,evidence:'Linux output checked'}],notes:['Use green']}),
  ]
  const ctx=setup(async ({onTool,outputSchema,prompt,readOnly,onText})=>{
    if (onTool) {
      const edit={assignments:[assignments[0]]}
      const check={assignments:[{...assignments[2],reviewOnly:true}]}
      for (const batch of [edit,edit,{...check,evidence:"Recount rows"},{...check,evidence:"Compare Linux artifact"}]) await onTool('dispatch',batch)
      assert.throws(()=>onTool('dispatch',edit),/Review passed/)
      assert.throws(()=>onTool('dispatch',{...edit,reopen:{impact:'bad'}}),/Review passed/)
      return 'Done'
    }
    if (!outputSchema) return 'Applied change'
    assert.ok(readOnly)
    prompts.push(prompt)
    onText('{"summary":')
    assert.equal(ctx.turn.jobs.at(-1).text,'')
    return reports.shift()
  })
  await runTurn(ctx)
  const reviews=ctx.turn.jobs.filter(j=>j.review)
  assert.deepEqual(reviews.map(j=>j.reviewState),['changes','changes','incomplete','pass'])
  assert.deepEqual(reviews[1].openFindings.map(f=>f.id),[1,2])
  assert.match(prompts[1],/Incorrect total/)
  assert.doesNotMatch(prompts[1],/Use blue/)
  assert.match(reviews.at(-1).text,/Use green/)
  assert.equal(ctx.turn.reviewState,'pass')
})

test('old threads must also justify reopening a verified result', async () => {
  const ctx=setup(async ({onTool,outputSchema})=>{
    if (outputSchema) return assessment()
    if (onTool) {
      const batch={assignments:[assignments[0]]}
      await onTool('dispatch',batch)
      assert.throws(()=>onTool('dispatch',batch),/Review passed/)
      await onTool('dispatch',{assignments:[{...assignments[0],prompt:'Evidence: Missing Mac\nImpact: Incomplete handoff\nFix it.'}]})
    }
    return 'Done'
  })
  ctx.task.threads.chief='older'
  await runTurn(ctx)
  assert.deepEqual(ctx.turn.jobs.at(-1).reopen,{evidence:'Missing Mac',impact:'Incomplete handoff'})
})

test('legacy routine edits only record actual output presence regardless of command text', async () => {
  for (const result of ['ok','fallback','omitted','unrelated','failed']) {
    const ctx = setup(async ({onTool,onActivity}) => {
      if (!onTool) return 'Edited the title'
      const command = 'README.md'
      const log = id => onActivity({id, kind:'commandExecution', status:'completed',
        detail:"/bin/zsh -lc '" + (id === 'unrelated' ? 'cat unrelated-' : 'cat ') + command + "'\n/project", exitCode:id === 'failed' ? 1 : 0})
      log('before')
      const batch = {assignments:[assignments[0]], routineCheck:command}
      assert.throws(() => onTool('dispatch',{...batch,stage:'partial'}), /routineCheck/)
      await onTool('dispatch',batch)
      if (result === 'fallback') log('failed')
      if (result !== 'omitted') log(result)
      return 'Checked'
    })
    await runTurn(ctx)
    assert.equal(ctx.turn.jobs.length,1)
    assert.equal(ctx.turn.quality.state,'completed')
    assert.deepEqual(ctx.turn.quality.checks,[{name:'Declared outputs present',status:'passed'}])
  }
})

test('intermediate QA carries proof to final QA without reopening or granting a final pass', async () => {
  const ctx=setup(async ({onTool,outputSchema,prompt})=>{
    if (onTool) {
      const edit={assignments:[assignments[0]]}
      await onTool('dispatch',{...edit,stage:'Check totals',evidence:'Initial count 12'})
      assert.equal(ctx.turn.reviewState,'stage')
      assert.throws(()=>onTool('dispatch',{...edit,routineCheck:'cat README.md'}),/routineCheck/)
      await onTool('dispatch',edit)
      return 'Done'
    }
    if (!outputSchema) return 'Ready'
    if (ctx.turn.reviewState === 'stage') {
      assert.match(prompt,/Checked 12 totals/)
      return assessment()
    }
    assert.match(prompt,/Initial count 12/)
    assert.match(prompt,/Check totals/)
    return assessment({evidence:'Checked 12 totals'})
  })
  await runTurn(ctx)
  assert.deepEqual(ctx.turn.jobs.filter(j=>j.review).map(j=>j.reviewState),['stage','pass'])
  assert.equal(ctx.turn.reviewState,'pass')
})

test('returning owner receives the reproducer, QA gets original inputs and only changed outputs', async t => {
  const {mkdtemp, mkdir, writeFile, realpath, rm} = await import('node:fs/promises')
  const {tmpdir} = await import('node:os')
  const cwd = await realpath(await mkdtemp(tmpdir()+'/ion-handoff-'))
  t.after(() => rm(cwd,{recursive:true,force:true}))
  await mkdir(cwd+'/inputs')
  await writeFile(cwd+'/inputs/source','unchanged')
  let writes = 0
  const ctx=setup(async ({onTool,onThread,threadId,prompt,outputSchema})=>{
    if (onTool) {
      const edit = {assignments:[assignments[0]]}
      await onTool('dispatch',{...edit,outputs:['check.py','report.html']})
      const check = {assignments:[{...assignments[2],reviewOnly:true}]}
      assert.throws(()=>onTool('dispatch',check),/different feasible method/)
      await onTool('dispatch',{...check,evidence:'Run a fixture'})
      assert.throws(()=>onTool('dispatch',{...check,evidence:' run A   fixture '}),/different feasible method/)
      const results=JSON.parse(await onTool('dispatch',edit))
      assert.deepEqual(results[1].changes.outputs.changed,['check.py'])
      return 'Done'
    }
    if (outputSchema) {
      assert.match(prompt,/inputsBeforeFirstEdit.*inputs\/source.*sha256/)
      if (!ctx.turn.reviewState) return assessment({blockers:[{finding:'Zero dropped',reproduce:'Try [0]',expected:'Keep zero',impact:'Incorrect count'}]})
      return assessment(writes===2 ? {resolved:[{id:1,evidence:'Count is one'}]} : {})
    }
    if (!writes++) {
      onThread('owner')
      await writeFile(cwd+'/report.html','Report')
    } else {
      assert.equal(threadId,'owner')
      assert.match(prompt,/Try \[0\].*Keep zero/)
    }
    await writeFile(cwd+'/check.py',String(writes))
    return 'Edited'
  })
  ctx.project.cwd=cwd
  await runTurn(ctx)
  assert.equal(ctx.turn.reviewState,'pass')
  assert.ok(ctx.turn.jobs.every(j=>j.status==='done' && j.startedAt>=ctx.turn.startedAt && j.endedAt>=j.startedAt && j.endedAt<=ctx.turn.endedAt))
})

test('performance output groups repeated workloads and separates elapsed time from review time', async t => {
  const {mkdtemp, writeFile, rm} = await import('node:fs/promises')
  const {tmpdir} = await import('node:os')
  const {execFileSync} = await import('node:child_process')
  const cwd = await mkdtemp(tmpdir()+'/ion-metrics-')
  t.after(() => rm(cwd,{recursive:true,force:true}))
  const job = {botId:'qa', department:{id:'quality'}, review:true, startedAt:10, endedAt:14}
  const turn = {prompt:'private', status:'done', startedAt:1, endedAt:26,
    jobs:[{botId:'dev'},job,{...job,startedAt:16,endedAt:19}],reviewState:'pass'}
  const file = cwd+'/projects.json'
  await writeFile(file,JSON.stringify([{tasks:[{turns:[turn,{prompt:'private',status:'partial',jobs:[]}]}]}]))
  const out = execFileSync(process.execPath,['performance.mjs',file],{encoding:'utf8'})
  assert.doesNotMatch(out,/private/)
  const [a,b]=out.trim().split('\n').map(line=>JSON.parse(line))
  assert.deepEqual(a,{profile:1,workload:1,status:'done',totalMs:25,agents:2,departments:1,assignments:3,reviews:2,reviewMs:7,fromFirstReviewMs:16,verdict:'pass'})
  assert.equal(b.workload,1)
  assert.equal(b.totalMs,null)
})

test('empty optional notes do not discard a review, missing evidence still fails', async () => {
  const {assess} = await import('./review.mjs')
  const review = assess(assessment({notes:['', '   ', 'One limitation']}))
  assert.equal(review.reviewState,'pass')
  assert.match(review.text,/One limitation/)
  for (const fields of [{evidence:''},{summary:' '},{unverified:['']},{notes:[null]}])
    assert.throws(()=>assess(assessment(fields)),/Invalid review evidence/)
})
