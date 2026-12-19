import test from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setImmediate } from 'node:timers/promises'
import { runTurn } from './run.mjs'

async function trial(t, scenario) {
  const cwd = realpathSync(mkdtempSync(join(tmpdir(),'ion-parallel-')))
  t.after(() => rmSync(cwd,{recursive:true,force:true}))
  const files = ['left.txt','right.txt']
  const read = dir => files.map(file => readFileSync(join(dir,file),'utf8'))
  for (const file of files) writeFileSync(join(cwd,file),'base')
  const bots = ['left','right','qa'].map(id => ({id,name:id,role:id,kind:id,reviewer:id==='qa'}))
  const assignments = files.map((file,i) => ({botId:bots[i].id,prompt:'Edit '+file,editFiles:[file]}))
  if (scenario==='conflict') assignments[1].editFiles = [files[0]]
  if (scenario==='dependency') assignments[1].dependsOn = ['left']
  if (scenario==='config') assignments[1].editFiles = ['package.json']
  const turn = {jobs:[],prompt:'Update files',access:scenario==='full'?'full':'approval',
    resources:{mode:'custom',maxAgents:scenario==='team'?2:3,parallel:scenario==='serial'?1:2}}
  const threads = {left:'old-left',right:'old-right'}
  const controller = new AbortController()
  const workers = [], reviews = []
  let active = 0, peak = 0, release
  const started = new Promise(resolve => { release = resolve })
  const codex = {async run({cwd:dir,onTool,outputSchema,readOnly,isolated,threadId,onThread,prompt,signal}) {
    if (onTool) {
      await onTool('dispatch',{verification:scenario==='team'?'team':'independent',assignments,outputs:[...new Set(assignments.flatMap(a=>a.editFiles))]})
      return 'Finished'
    }
    if (outputSchema) {
      reviews.push({dir,readOnly,files:read(dir),active})
      return JSON.stringify({summary:'Verified',evidence:'Both files checked',blockers:[],unverified:[],notes:[],resolved:[]})
    }
    const i = prompt.lastIndexOf('Edit left.txt') > prompt.lastIndexOf('Edit right.txt') ? 0 : 1
    workers.push({dir,isolated,threadId,before:read(dir),integration:turn.jobs[i].integration})
    onThread?.('copy-'+i)
    peak = Math.max(peak,++active)
    try {
      writeFileSync(join(dir,assignments[i].editFiles[0]),bots[i].id)
      if (active===2) release()
      if (isolated) {
        const timeout = setTimeout(release,2000)
        try { await started } finally { clearTimeout(timeout) }
      }
      await setImmediate()
      if (i===1) {
        if (scenario==='stale') writeFileSync(join(cwd,files[1]),'external')
        if (scenario==='extra') writeFileSync(join(dir,'unexpected.txt'),'extra')
        if (scenario==='failure') throw Error('Worker failed after writing')
        if (scenario==='cancel') controller.abort()
      }
      signal.throwIfAborted()
      return 'Edited'
    } finally { active-- }
  }}
  const running = runTurn({project:{cwd,bots,name:'Parallel'},task:{threads},turn,save(){},codex,signal:controller.signal})
  if (scenario==='cancel') await assert.rejects(running,{name:'AbortError'})
  else await running
  for (const w of workers) if (w.isolated) assert.equal(existsSync(w.dir),false,'scratch copy leaked')
  return {cwd,workers,reviews,peak,threads,turn,files:read(cwd)}
}

test('disjoint writers overlap in fresh copies, then one reviewer sees both changes in the original',async t=>{
  const {cwd,workers,reviews,peak,threads,turn,files} = await trial(t,'merge')
  assert.equal(peak,2)
  assert.equal(new Set(workers.map(w=>w.dir)).size,2)
  for (const w of workers) {
    assert.notEqual(w.dir,cwd)
    assert.equal(w.isolated,true)
    assert.equal(w.threadId,undefined)
    assert.equal(w.integration,'isolated')
    assert.deepEqual(w.before,['base','base'])
  }
  assert.deepEqual(threads,{left:'old-left',right:'old-right'})
  assert.deepEqual(files,['left','right'])
  assert.deepEqual(reviews,[{dir:cwd,readOnly:true,files,active:0}])
  assert.deepEqual(turn.jobs.slice(0,2).map(j=>[j.editFiles,j.integration]),[[['left.txt'],'merged'],[['right.txt'],'merged']])
  assert.equal(turn.reviewState,'pass')
})

for (const scenario of ['stale','extra','failure','cancel']) {
  test(scenario+' prevents integration of both isolated edits',async t=>{
    const {cwd,workers,reviews,peak,turn,files} = await trial(t,scenario)
    assert.equal(peak,2)
    assert.ok(workers.every(w=>w.isolated && w.dir!==cwd))
    assert.deepEqual(files,['base',scenario==='stale'?'external':'base'])
    assert.equal(existsSync(join(cwd,'unexpected.txt')),false)
    assert.deepEqual(reviews,[])
    assert.deepEqual(turn.jobs.slice(0,2).map(j=>j.integration),['discarded','discarded'])
    assert.notEqual(turn.reviewState,'pass')
  })
}

for (const scenario of ['full','conflict','serial','dependency','config']) {
  test(scenario+' falls back to serial writes in the original workspace',async t=>{
    const {cwd,workers,reviews,peak} = await trial(t,scenario)
    assert.equal(workers.length,2)
    assert.equal(peak,1)
    assert.ok(workers.every(w=>!w.isolated && w.dir===cwd))
    assert.equal(workers[1].before[0],'left')
    assert.equal(reviews.length,1)
  })
}

test('two available seats can both edit independently without reserving a reviewer', async t=>{
  const {peak,files,reviews,turn} = await trial(t,'team')
  assert.equal(peak,2)
  assert.deepEqual(files,['left','right'])
  assert.deepEqual(reviews,[])
  assert.equal(turn.jobs.length,2)
  assert.equal(turn.reviewState,undefined)
  assert.equal(turn.quality.state,'completed')
  assert.equal(turn.quality.mode,'team')
})
