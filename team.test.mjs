import test from 'node:test'
import assert from 'node:assert/strict'
import { runTurn } from './run.mjs'

const read = botId => ({botId,reviewOnly:true,prompt:'Inspect ' + botId})
async function trial(plan,execute,parallel = 3) {
  const turn = {jobs:[],prompt:'Assess evidence',resources:{mode:'custom',maxAgents:12,parallel}}
  const project = {cwd:process.cwd(),bots:Array.from({length:12},(_,i)=>({id:String(i),name:'Worker '+i,departmentId:String(i)}))}
  project.departments = ['Release','Insights','Experience'].map((name,i)=>({id:String(i),name}))
  const codex = {async run(options) {
    if (!options.onTool) return execute(options)
    await plan(async (ids,extra)=>JSON.parse(await options.onTool('dispatch',{assignments:ids.map(read),...extra})))
    return 'Finished'
  }}
  await runTurn({turn,project,task:{threads:{}},codex,save(){}})
  return turn
}

test('a later department receives the finding and help request without an automatic department handoff',async ()=>{
  let next
  const turn = await trial(async send=>{
    const [report] = await send(['0'])
    assert.equal(report.exchanges.length,2)
    await send(['1'],{helpFor:report.id})
  },async ({extensions,signal,prompt})=>{
    if (prompt.endsWith('Inspect 0')) {
      await extensions.call('share_finding',{finding:'Budget under 8 KiB',source:'Inventory token=private'},signal)
      await extensions.call('request_help',{question:'Check timing independently'},signal)
    } else next = prompt
    return 'ok'
  })
  assert.match(next,/Budget under 8 KiB/)
  assert.match(next,/Check timing independently/)
  assert.doesNotMatch(next,/token=private/)
  assert.equal(turn.exchanges[1].status,'answered')
  assert.equal(turn.dispatchError,undefined)
})

test('independent review receives earlier departments and the answered help assignment',async ()=>{
  let audit
  const turn = await trial(async send=>{
    const [owner] = await send(['0'])
    await send(['1'],{helpFor:owner.id})
    await send([],{assignments:[{botId:'2',prompt:'Write brief'}]})
  },async ({extensions,signal,prompt,outputSchema})=>{
    if (outputSchema?.properties.evidence) {
      audit = JSON.parse(prompt.split('\n').at(-1)).teamActivity
      return JSON.stringify({summary:'Checked',evidence:'Verified handoff',blockers:[],unverified:[],notes:[],resolved:[]})
    }
    if (prompt.endsWith('Inspect 0'))
      await extensions.call('request_help',{question:'Check timing independently'},signal)
    return 'Done'
  })
  assert.equal(turn.jobs.at(-1).reviewState,'pass')
  assert.ok(audit)
  assert.ok(audit.members.some(m=>m.name==='Worker 0' && m.department==='Release'))
  assert.ok(audit.members.some(m=>m.name==='Worker 1' && m.department==='Insights'))
  assert.deepEqual(audit.exchanges,[
    {kind:'help',from:'Worker 0',to:'Chief',status:'answered',assignedTo:'Worker 1'},
  ])
})

test('no unaddressed request is marked successful and failed sources stay out of shared findings',async ()=>{
  let next
  const turn=await trial(async send=>{ await send(['0']); await send(['1']) },async ({extensions,signal,prompt})=>{
    if (prompt.endsWith('Inspect 0')) {
      await extensions.call('share_finding',{source:'inventory',finding:'unreliable-number'},signal)
      throw Error('unavailable')
    }
    next=prompt
    await extensions.call('request_help',{question:'Need a verifier'},signal)
    return 'Incomplete'
  })
  assert.doesNotMatch(next,/unreliable-number/)
  assert.match(turn.dispatchError,/unresolved/)
})

test('direct replies are bounded, reused across departments and count toward the turn job ceiling',async ()=>{
  let calls=0
  const turn=await trial(async send=>{
    await send(['0'])
    const reports=[...await send(['1']),...await send(['2'])]
    assert.ok(reports.every(j=>j.text==='4 builds'))
    assert.equal(reports[1].remainingJobs,8)
    await assert.rejects(send(['3','4','5','6','7','8','9','10','11']),/12 jobs/)
  },async ({extensions,signal,prompt,selectionOnly})=>{
    if (selectionOnly) {
      calls++
      assert.equal(extensions,undefined)
      assert.doesNotMatch(prompt,/private-test/)
      return '4 builds'
    }
    if(prompt.endsWith('Inspect 0')) return 'count=4 token=private-test'
    return extensions.call('ask_peer',{botId:'0',question:'How many?'},signal)
  },2)
  assert.equal(calls,1)
  assert.equal(turn.exchanges.length,1)
})

test('a serial project never starts a second model for a peer consultation', async ()=>{
  const turn=await trial(async send=>{await send(['0']);await send(['1'])},async ({prompt,extensions,signal})=>{
    if (prompt.endsWith('Inspect 1'))
      await assert.rejects(extensions.call('ask_peer',{botId:'0',question:'Why?'},signal),/unavailable/)
    return 'done'
  },1)
  assert.deepEqual(turn.exchanges,[])
  assert.ok(turn.jobs.every(j=>j.status==='done'))
})

test('a read-only stage can be retried without starting a duplicate job',async ()=>{
  let calls=0
  const turn=await trial(async send=>{
    await assert.rejects(send(['0'],{stage:'Inventory'}),/Omit stage/)
    assert.equal(calls,0)
    await send(['0'])
  },async ()=>{calls++; return 'OK'})
  assert.equal(calls,1)
  assert.deepEqual(turn.jobs.map(j=>j.status),['done'])
})

test('a substantial cross-department handoff fits the advertised evidence limit',async ()=>{
  const evidence='Source-backed details. '.repeat(130)
  let received
  const turn=await trial(async send=>{
    await send(['0'],{evidence})
    await assert.rejects(send(['1'],{evidence:'x'.repeat(4001)}),/4000/)
  },async ({prompt})=>{received=prompt; return 'OK'})
  assert.ok(received.includes(evidence))
  assert.equal(turn.jobs.length,1)
})

test('a peer cannot take capacity reserved by a sibling in the same read group',async ()=>{
  const turn=await trial(async send=>{await send(['0']);await send(['1','2'])},async ({prompt,extensions,signal})=>{
    if (prompt.endsWith('Inspect 1'))
      await assert.rejects(extensions.call('ask_peer',{botId:'0',question:'How much?'},signal),/unavailable/)
    return 'done'
  },2)
  assert.deepEqual(turn.exchanges,[])
  assert.ok(turn.jobs.every(j=>j.status==='done'))
})
