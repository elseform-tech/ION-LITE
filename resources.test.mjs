import test from 'node:test'
import assert from 'node:assert/strict'
import { setImmediate } from 'node:timers/promises'
import { runTurn } from './run.mjs'

const custom = (maxAgents, parallel = 1) => ({mode:'custom',maxAgents,parallel})
const read = botId => ({botId,prompt:'Inspect '+botId,reviewOnly:true})
const write = botId => ({botId,prompt:'Update '+botId})
const readers = n => Array.from({length:n}, (_,i) => read('worker'+i))
const temp = {...read('temp:proof'),name:'Proofreader',role:'Check wording',roleReason:'Needs language expertise.'}

function setup(resources, plan) {
  const bots = [...readers(11).map(a => a.botId),'qa'].map(id =>
    ({id,name:id,role:id,kind:'custom',reviewer:id==='qa'}))
  const stats = {calls:0,active:0,peak:0,writes:0,overlap:false}
  const turn = {prompt:'Prepare release',jobs:[],text:'',resources}
  const context = {
    project:{cwd:process.cwd(),name:'Test',bots},task:{threads:{}},turn,save() {},
    codex:{async run({onTool,readOnly,outputSchema}) {
      if (onTool) {
        await plan((assignments,options={}) => onTool('dispatch',{assignments,...options}))
        return 'Complete'
      }
      stats.calls++
      if (!readOnly) stats.writes++
      stats.peak = Math.max(stats.peak,++stats.active)
      if (stats.writes && stats.active>1) stats.overlap = true
      await setImmediate()
      stats.active--
      if (!readOnly) stats.writes--
      return outputSchema ? JSON.stringify({summary:'Verified',evidence:'Checked',blockers:[],unverified:[],notes:[],resolved:[]}) : 'Done'
    }},
  }
  return {context,turn,stats}
}

test('one slot cannot launch an edit requiring a second independent agent', async () => {
  const {context,turn,stats} = setup(custom(1), send => {
    assert.throws(() => send([write('worker0')]))
  })
  await runTurn(context)
  assert.ok(turn.dispatchError)
  assert.equal(stats.calls,0)
  assert.deepEqual(turn.jobs,[])
})

test('pending automatic QA consumes a distinct slot before any additional dispatch', async () => {
  const {context,turn} = setup(custom(2), async send => {
    const first = send([write('worker0')])
    assert.throws(() => send([temp]))
    await first
    await send([read('worker0')])
  })
  await runTurn(context)
  assert.deepEqual(turn.jobs.map(j=>j.botId),['worker0','qa','worker0'])
  assert.equal(turn.jobs[1].reviewState,'pass')
})

test('reusing a temporary specialist costs jobs but no additional agent slots', async () => {
  const {context,turn} = setup(custom(1), async send => {
    await send([temp])
    await send([read(temp.botId)])
    assert.throws(() => send([read('worker0')]))
  })
  await runTurn(context)
  assert.deepEqual(turn.jobs.map(j=>j.botId),[temp.botId,temp.botId])
})

test('previously used explicit reviewer fits exactly once under a two-agent cap', async () => {
  const {context,turn} = setup(custom(2), async send => {
    await send([read('qa')])
    await send([write('worker0'),read('qa')])
  })
  await runTurn(context)
  assert.equal(turn.jobs.length,3)
  assert.equal(turn.jobs.filter(j=>j.review && j.reviewState==='pass').length,1)
})

for (const [label,resources,options,peak] of [
  ['default Auto',undefined,{},3],
  ['Auto with explicit fan-out',undefined,{parallel:6},6],
  ['custom serial',custom(9,1),{},1],
  ['custom pair',custom(9,2),{},2],
]) {
  test(label+' limits independent reads and keeps writes serial', async () => {
    const {context,stats,turn} = setup(resources, send =>
      send([...readers(6),write('worker6'),write('worker7')], options))
    await runTurn(context)
    assert.equal(stats.calls,9)
    assert.equal(stats.peak,peak)
    assert.equal(stats.overlap,false)
    assert.equal(turn.jobs.at(-1).review,true)
    assert.ok(turn.jobs.every(j=>j.status==='done'))
  })
}

test('six dispatches remain the default even when one agent is reused', async () => {
  const {context,turn} = setup(undefined, async send => {
    for (let i=0;i<6;i++) await send(readers(1))
    assert.throws(() => send(readers(1)))
  })
  await runTurn(context)
  assert.equal(turn.jobs.length,6)
})

test('a concurrent read cannot take job 12 while the final QA snapshot is pending', async () => {
  let rejected = false, onSave
  const {context,turn,stats} = setup(undefined, async send => {
    await send(readers(10))
    // nextTick runs after the completed writer's promise continuations, before snapshot I/O.
    onSave = () => {
      if (turn.jobs[10]?.status !== 'done') return
      onSave = () => {}
      process.nextTick(() => {
        try { send(readers(1)) } catch { rejected = true }
      })
    }
    await send([write('worker10')],{outputs:['resources.test.mjs']})
  })
  context.save = () => onSave?.()
  await runTurn(context)
  assert.equal(turn.jobs.length,12)
  assert.equal(stats.calls,12)
  assert.equal(turn.jobs.at(-1).review,true)
  assert.ok(rejected)
})
