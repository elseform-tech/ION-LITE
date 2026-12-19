import test from 'node:test'
import assert from 'node:assert/strict'
import { runTurn } from './run.mjs'

const selection = {model:'local', effort:'low', modelReason:'Small fixture', effortReason:'Bounded check'}
const owner = {...selection, botId:'writer', prompt:'Prepare export', roleReason:'Owns exports'}
const analyst = {...selection, botId:'reader', prompt:'Check totals', roleReason:'Checks counts', reviewOnly:true}
const review = {...selection, roleReason:'Independent export check'}
const specialist = {...analyst, botId:'temp:color', name:'Colorist', role:'Inspect color profiles', roleReason:'No color expert on team'}
const fresh = () => ({prompt:'Prepare and check export', jobs:[], text:''})

function setup(plan, worker = () => 'Completed') {
  const calls = []
  const bots = ['writer','reader'].map(id => ({id, name:id, kind:'custom', role:id}))
  const context = {
    project:{cwd:process.cwd(), name:'Test', bots}, task:{threads:{}}, turn:fresh(), save() {},
    models:[{id:'local', efforts:['low'], defaultEffort:'low'}],
    codex:{async run(options) {
      if (options.onTool) {
        await plan(args => options.onTool('dispatch', args))
        return 'Finished'
      }
      calls.push(options)
      if (options.outputSchema?.properties?.evidence)
        return JSON.stringify({summary:'Verified', evidence:'Checked totals', blockers:[], unverified:[], notes:[], resolved:[]})
      return worker(options)
    }},
  }
  return {context,calls}
}

for (const botId of [undefined, 'reader']) {
  test('unconfigured review uses ' + (botId || 'a temporary independent reviewer'), async () => {
    const {context,calls} = setup(send => send({assignments:[owner], review:botId ? {...review,botId} : review}))
    await runTurn(context)
    const jobs = context.turn.jobs
    assert.equal(jobs.length, 2)
    assert.equal(jobs[1].review, true)
    assert.equal(jobs[1].reviewState, 'pass')
    assert.notEqual(jobs[1].botId, owner.botId)
    if (botId) assert.equal(jobs[1].botId, botId)
    else assert.equal(jobs[1].temporary, true)
    assert.equal(calls[1].readOnly, true)
    assert.equal(calls[1].threadId, undefined)
  })
}

test('author cannot independently verify their own changes', async () => {
  const {context,calls} = setup(async send => {
    try { await send({assignments:[owner], review:{...review,botId:owner.botId}}) }
    catch (error) { assert.ok(context.turn.dispatchError, error.message) }
  })
  await runTurn(context)
  if (calls.length === 0) return assert.ok(context.turn.dispatchError)
  const check = context.turn.jobs.find(j => j.review)
  assert.ok(check && check.botId !== owner.botId)
})

test('temporary role resumes within the turn only and never joins the team', async () => {
  const follow = {...analyst, botId:specialist.botId, prompt:'Check second profile'}
  let next = false
  const {context,calls} = setup(async send => {
    if (next) return assert.rejects(async () => send({assignments:[follow]}))
    await send({assignments:[specialist]})
    await send({assignments:[follow]})
  }, ({onThread}) => { onThread('color-thread'); return 'Profile confirmed' })
  await runTurn(context)
  assert.equal(calls[1].threadId, 'color-thread')
  for (const job of context.turn.jobs) {
    assert.equal(job.temporary, true)
    assert.equal(job.role, specialist.role)
  }
  assert.equal(context.turn.jobs[0].roleReason, specialist.roleReason)
  assert.deepEqual(context.project.bots.map(b => b.id), ['writer','reader'])
  next = true
  context.turn = fresh()
  await runTurn(context)
  assert.ok(context.turn.dispatchError)
  assert.equal(calls.length, 2)
})

const source = {...owner, reviewOnly:true}
const dependent = {...analyst, dependsOn:[owner.botId]}
test('dependent receives the earlier report from the same read-only batch', async () => {
  const {context,calls} = setup(send => send({assignments:[source,dependent]}), () => 'count-742')
  await runTurn(context)
  assert.equal(calls.length, 2)
  assert.match(calls[1].prompt, /count-742/)
})

test('failed prerequisite prevents dependent execution', async () => {
  const {context,calls} = setup(send => send({assignments:[source,dependent]}), () => { throw Error('missing source') })
  await runTurn(context)
  assert.equal(calls.length, 1)
  assert.equal(context.turn.jobs[0].status, 'failed')
  assert.ok(!['working','done'].includes(context.turn.jobs[1].status))
})

test('forward dependency rejects the entire batch and records the dispatch error', async () => {
  const {context,calls} = setup(send => assert.rejects(async () => send({assignments:[dependent,source]})))
  await runTurn(context)
  assert.ok(context.turn.dispatchError)
  assert.equal(calls.length, 0)
  assert.deepEqual(context.turn.jobs, [])
})

test('reassign only unfinished work once after inspecting state, and verify independently', async () => {
  const fix = {...owner, botId:'temp:repair', name:'Repair', role:'Repair exports', roleReason:'Previous owner failed'}
  const {context,calls} = setup(async send => {
    const [failure] = JSON.parse(await send({assignments:[owner],review}))
    assert.equal(failure.status,'failed')
    assert.throws(() => send({assignments:[fix],review}), /recoveryOf/)
    fix.recoveryOf = failure.id
    assert.throws(() => send({assignments:[fix],review}), /inspected state/)
    await send({assignments:[fix],review,evidence:'Inspected export. No file was written.'})
  }, ({prompt}) => {
    if (!prompt.includes('Inspected export')) throw Error('Export interrupted')
    return 'Repaired'
  })
  await runTurn(context)
  const [failed,repair,check] = context.turn.jobs
  assert.equal(failed.resolvedBy,repair.id)
  assert.equal(check.reviewState,'pass')
  assert.equal(context.turn.dispatchError,undefined)
  assert.deepEqual(calls.map(c=>c.readOnly),[false,false,true])
})

test('temporary replacement cannot bypass an explicit owner or denied action', async () => {
  for (const named of [false,true]) {
    const {context,calls} = setup(async send => {
      const [failure] = JSON.parse(await send({assignments:[owner],review}))
      assert.throws(() => send({assignments:[{...specialist, reviewOnly:false, recoveryOf:failure.id}],
        review,evidence:'Checked files'}), /mentions and denials/)
    }, ({onActivity}) => {
      if (!named) onActivity({id:'c',kind:'commandExecution',decision:'decline'})
      throw Error('Stopped')
    })
    if (named) context.turn.mentions = [{id:'writer', name:'writer'}]
    await runTurn(context)
    assert.equal(calls.length,1)
    assert.ok(context.turn.dispatchError)
  }
})

test('an unrelated read cannot hide a rejected edit or start dependent writes', async () => {
  const {context,calls} = setup(async send => {
    assert.throws(() => send({assignments:[{...owner,botId:'missing'}]}))
    await send({assignments:[analyst]})
  })
  await runTurn(context)
  assert.ok(context.turn.dispatchError)
  assert.deepEqual(calls.map(c=>c.readOnly),[true])
  const next = setup(send => send({assignments:[source,{...analyst,reviewOnly:false,dependsOn:['writer']}],review}),
    () => { throw Error('Missing input') })
  await runTurn(next.context)
  assert.deepEqual(next.calls.map(c=>c.readOnly),[true])
  assert.equal(next.context.turn.jobs[1].status,'skipped')
  assert.equal(next.context.turn.reviewState,'incomplete')
})

test('a configured reviewer who edited is never its own independent check', async () => {
  const {context} = setup(send=>send({assignments:[owner],review}))
  context.project.bots[0].reviewer = true
  await runTurn(context)
  const check = context.turn.jobs[1]
  assert.equal(check.temporary,true)
  assert.equal(check.reviewState,'pass')
})

test('temporary writer uses approval mode, and a denied prerequisite cannot trigger dependent work', async () => {
  const {context,calls} = setup(send => send({assignments:[
    {...specialist,reviewOnly:false}, {...owner,dependsOn:[specialist.botId]},
  ],review}), async ({approve,onActivity}) => {
    const allowed = await approve({kind:'command',command:'export report'})
    onActivity({id:'c',kind:'commandExecution',decision:allowed?'accept':'decline'})
    return 'Export declined'
  })
  let request
  context.approve = input => { request = input; return false }
  await runTurn(context)
  assert.equal(request.bot,'Colorist (temporary)')
  assert.equal(calls.length,1)
  assert.equal(calls[0].access,'approval')
  assert.equal(context.turn.jobs[1].status,'skipped')
  assert.equal(context.turn.reviewState,'incomplete')
})

async function routeChief(choice, fields = {}) {
  const turn = {...fresh(),prompt:'Fix the spelling in README.md',modelPinned:false,effortPinned:false,...fields}
  let selector
  await runTurn({
    project:{cwd:process.cwd(),name:'Test',bots:[]},task:{threads:{}},turn,save(){},
    models:[{id:'local',efforts:['low','high'],defaultEffort:'low'},{id:'other',efforts:['low']}],
    codex:{async run(options) {
      if (!options.selectionOnly) return 'Finished'
      selector = options
      return JSON.stringify({...selection,...choice})
    }},
  })
  return {turn,selector}
}

test('Chief classifies small solo edits in the existing read-only selection even with both settings pinned',async()=>{
  const {turn,selector} = await routeChief({direct:true,reviewRequirement:'none',effort:'high'},
    {model:'local',effort:'high',modelPinned:true,effortPinned:true})
  assert.equal(selector.readOnly,true)
  assert.equal(selector.onTool,undefined)
  const schema = selector.outputSchema
  assert.deepEqual(schema.required,Object.keys(schema.properties))
  assert.equal(schema.additionalProperties,false)
  assert.deepEqual(schema.properties.model.enum,['local'])
  assert.deepEqual(schema.properties.effort.enum,['high'])
  assert.equal(schema.properties.direct.type,'boolean')
  assert.deepEqual(schema.properties.reviewRequirement.enum,['none','stage','final','both'])
  assert.deepEqual([turn.model,turn.effort,turn.modelPinned,turn.effortPinned],['local','high',true,true])
  assert.equal(turn.direct,true)
  assert.equal(turn.reviewRequirement,'none')
})

test('explicit reviewers or requested teammates override a contradictory solo choice',async()=>{
  for (const [reviewRequirement,fields] of [
    ['stage',{prompt:'Have a separate reviewer check the script before using it.'}],
    ['final',{prompt:'Fix the typo and have someone independently review the result.'}],
    ['none',{mentions:[{id:'writer',name:'Writer'}]}],
    ['none',{departmentMentions:[{id:'print',name:'Print'}]}],
    ['none',{verify:true}],
  ]) {
    const {turn} = await routeChief({direct:true,reviewRequirement},fields)
    assert.equal(turn.direct,false)
    assert.equal(turn.reviewRequirement,reviewRequirement)
  }
})

test('legacy, malformed and incompatible choices never enable editing',async()=>{
  for (const choice of [{},{direct:true},{direct:'true',reviewRequirement:'none'},
    {direct:true,reviewRequirement:'unknown'},{direct:true,reviewRequirement:'none',model:'other'}]) {
    const {turn} = await routeChief(choice,{model:'local',modelPinned:true})
    assert.equal(turn.direct,false)
    assert.equal(turn.reviewRequirement,'none')
    assert.equal(turn.model,'local')
  }
})
