import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, writeFile, rm, realpath } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { registeredChecks, runChecks, enforceChecks } from './regression.mjs'
import { snapshot } from './evidence.mjs'
import { runTurn } from './run.mjs'

const suite = {command:['/bin/echo'], cases:[
  {name:'Valid input',args:['ok'],expected:0},
  {name:'Missing rows',args:['empty'],expected:1},
]}
const screens = () => [320,390,660,1280].map(width => ({width,crampedRows:0,overflow:0,brokenImages:0,missingAnchors:0}))
const verdict = () => ({reviewState:'pass',reviewSummary:'Verified'})
test('registered cases reject mismatches and separate unavailable checks from expected rejection', async () => {
  const options = {signal:new AbortController().signal}
  for (const [code,state] of [[1,'pass'],[0,'changes'],[2,'changes'],[127,'incomplete'],[undefined,'incomplete']]) {
    const job=verdict()
    job.regression = await runChecks(suite,options,async ({command})=>{
      if (command[1] === 'ok') return 0
      if (code == null) throw Error('private')
      return code
    })
    enforceChecks(job)
    assert.equal(job.reviewState,state)
    assert.doesNotMatch(JSON.stringify(job),/private/)
  }
  await assert.rejects(runChecks(suite,{signal:AbortSignal.abort()},async ()=>0),{name:'AbortError'})
})

test('a selected registered failure cannot be overridden by a reviewer',async t=>{
  const home=await realpath(await mkdtemp(join(tmpdir(),'ion-checks-')))
  t.after(()=>rm(home,{recursive:true,force:true}))
  const cwd=join(home,'work')
  await mkdir(cwd)
  const file=join(home,'regressions.json')
  assert.equal(registeredChecks(home,cwd),undefined)
  await writeFile(file,JSON.stringify({[cwd]:{...suite, command:['relative']}}))
  assert.throws(()=>registeredChecks(home,cwd),/regressions/)
  await writeFile(file,JSON.stringify({[cwd]:suite}))
  assert.throws(()=>registeredChecks(home,home),/regressions/)
  assert.equal(registeredChecks(home,cwd+'/other'),undefined)
  const executable=join(home,'fake')
  await writeFile(executable,'#!'+process.execPath+'\n'+
    "require('node:readline').createInterface({input:process.stdin}).on('line',line=>{"+
    "const {id}=JSON.parse(line);if(id) console.log(JSON.stringify({id,result:{exitCode:0}}))})",{mode:0o700})
  const turn={prompt:'Review',jobs:[]}
  const job={botId:'eng',prompt:'Build'}
  const codex={run:async ({onTool,prompt,outputSchema,extensions})=>{
    if (onTool) {
      const edit={assignments:[job],evidence:'Prior finding'}
      await onTool('dispatch',edit)
      assert.equal(turn.reviewState,'changes')
      assert.throws(()=>onTool('dispatch',{assignments:[{botId:'qa',prompt:'Retry',reviewOnly:true}]}),/repair/i)
      await onTool('dispatch',edit)
      return 'Done'
    }
    if (outputSchema) {
      assert.match(await extensions.call('verify_cases',{names:[]}),/Missing rows/)
      return JSON.stringify({summary:'Verified',evidence:'Reviewed',blockers:[],unverified:[],resolved:[],notes:[]})
    }
    assert.match(prompt,/Prior finding/)
    if (turn.jobs.length>1) assert.match(prompt,/Missing rows/)
    return 'Edited'
  }}
  await runTurn({project:{cwd,bots:[{id:'eng'},{id:'qa',reviewer:true}]},checks:registeredChecks(home,cwd),
    task:{threads:{}},turn,save(){},codex,executable})
  assert.equal(turn.reviewState,'changes')
  assert.equal(turn.jobs.length,4)
  assert.ok(turn.jobs.every(j=>j.status==='done'))
  assert.deepEqual(turn.jobs.at(-1).regression.failed,['Missing rows'])
})

test('mobile measurements can veto a positive model review and clear after a repair', async t => {
  const home = await realpath(await mkdtemp(join(tmpdir(),'ion-reports-')))
  t.after(() => rm(home,{recursive:true,force:true}))
  const cwd = join(home,'work')
  await mkdir(cwd)
  await writeFile(join(cwd,'report.html'),'<table></table>')
  const config = join(home,'regressions.json')
  await writeFile(config, JSON.stringify({[cwd]:{reports:['../outside.html']}}))
  assert.throws(() => registeredChecks(home,cwd), /regressions/)
  await writeFile(config, JSON.stringify({[cwd]:{reports:['report.html']}}))
  const checks = registeredChecks(home,cwd)
  const turn = {prompt:'Make a report',jobs:[]}
  const codex = {run:async ({onTool,outputSchema,readOnly,prompt,extensions}) => {
    if (outputSchema) {
      assert.match(await extensions.call('verify_cases',{names:[]}),/crampedRows/)
      return JSON.stringify({summary:'Verified',evidence:'Reviewed',blockers:[],unverified:[],resolved:[],notes:[]})
    }
    if (!readOnly) {
      if (turn.jobs.length>1) assert.match(prompt,/cramped rows at 320px/)
      return 'Edited'
    }
    const edit = {assignments:[{botId:'eng',prompt:'Build'}], outputs:['report.html']}
    await onTool('dispatch',edit)
    assert.equal(turn.reviewState,'changes')
    assert.equal(turn.jobs.at(-1).regression.total,1)
    assert.match(turn.jobs.at(-1).reviewSummary,/320px/)
    await onTool('dispatch',edit)
    return 'Done'
  }}
  let calls = 0
  const verifyHtml = async () => {
    const rows = screens()
    rows[0].crampedRows = calls++ ? 0 : 8
    return {screens:rows}
  }
  await runTurn({project:{cwd,bots:[{id:'eng'},{id:'qa',reviewer:true}]},checks,
    task:{threads:{}},turn,save(){},codex,verifyHtml})
  assert.equal(turn.reviewState,'pass')
  assert.equal(calls,2)
  const missing = verdict()
  missing.regression = await runChecks(checks,{cwd,signal:new AbortController().signal})
  enforceChecks(missing)
  assert.equal(missing.reviewState,'incomplete')
  assert.equal(missing.regression.checks[0].status,'unverified')
})

test('declaring HTML alone does not force a browser measurement', async t => {
  const cwd = await realpath(await mkdtemp(join(tmpdir(),'ion-static-')))
  t.after(() => rm(cwd,{recursive:true,force:true}))
  const turn = {prompt:'Report',jobs:[]}
  const codex = {run:async ({onTool,outputSchema,readOnly}) => {
    if (outputSchema) return JSON.stringify({summary:'OK',evidence:'OK',blockers:[],unverified:[],resolved:[],notes:[]})
    if (!readOnly) {
      await writeFile(join(cwd,'result.html'),'<table></table>')
      return 'Done'
    }
    await onTool('dispatch',{assignments:[{botId:'eng',prompt:'Build'}],outputs:['result.html']})
    return 'Reviewed'
  }}
  let renders=0
  const verifyHtml = async (dir,path) => {
    renders++
    assert.equal(dir,cwd)
    assert.equal(path,'result.html')
    const rows = screens()
    rows[0].crampedRows = 2
    rows[1].crampedRows = 1
    return {screens:rows}
  }
  await runTurn({project:{cwd,bots:[{id:'eng'},{id:'qa',reviewer:true}]},
    task:{threads:{}},turn,save(){},codex,verifyHtml})
  assert.equal(turn.reviewState,'pass')
  assert.equal(renders,0)
  assert.equal(turn.jobs.at(-1).regression,undefined)
})

test('browser defects fail a report, absent measurements are unverified',async () => {
  const rows = screens()
  const check = () => runChecks({reports:['draft.html']},{
    signal:new AbortController().signal,verifyHtml:async () => ({screens:rows}),
  })
  rows[0].crampedRows = 1
  assert.equal((await check()).passed,1)
  delete rows[1].brokenImages
  assert.equal((await check()).unverified.length,1)
  rows[1].brokenImages = 1
  rows[2].missingAnchors = 2
  rows[3].overflow = 1
  const result = await check()
  assert.equal(result.passed,0)
  assert.match(result.failed[0],/page overflow at 1280px.*broken images at 390px.*missing anchors at 660px/)
  rows.pop()
  assert.equal((await check()).failed.length,1)
})

test('reuse is limited to passing CLI checks in one turn with complete unchanged evidence',async t => {
  const home = await realpath(await mkdtemp(join(tmpdir(),'ion-reuse-')))
  t.after(() => rm(home,{recursive:true,force:true}))
  const cwd = join(home,'work')
  await mkdir(join(cwd,'inputs'),{recursive:true})
  const config = dependencies => writeFile(join(home,'regressions.json'),JSON.stringify({
    [cwd]:{...suite,dependencies,reports:['result.html']},
  }))
  for (const invalid of [[],['../outside'],['/absolute'],['.env'],['a','a'],['foo/']]) {
    await config(invalid)
    assert.throws(()=>registeredChecks(home,cwd),/regressions/)
  }
  await config(['planner.py'])
  const checks = registeredChecks(home,cwd)
  const outputs = [...checks.dependencies,...checks.reports]
  const write = (path,text) => writeFile(join(cwd,path),text)
  await write('inputs/data','foo')
  await write('planner.py','abc')
  // The first stage can precede the report. Only CLI dependencies must exist.
  let calls = 0, renders = 0
  const signal = new AbortController().signal
  const run = async (previous,overrides={},code=1) => runChecks(checks,{
    signal,cwd,previous,snapshot:await snapshot(cwd,{outputs}),
    verifyHtml:async () => {
      const rows = screens()
      if (!renders++) rows[0].overflow = 5
      return {screens:rows}
    },...overrides,
  }, async ({command}) => { calls++; return command[1]==='ok' ? 0 : code })
  const first = await run()
  assert.equal(first.failed.length,1)
  assert.deepEqual(first.checks.map(c=>c.status),['passed','passed','failed'])
  await write('result.html','new')
  const second = await run(first)
  assert.equal(calls,2)
  assert.equal(renders,2)
  assert.equal(second.passed,3)
  assert.ok(second.checks.every(c=>c.status==='passed'))
  assert.ok(second.checks[0].reused)
  await run(second,{signal:new AbortController().signal})
  await run(second,{snapshot:undefined})
  await run(second,{snapshot:await snapshot(cwd,{outputs:['result.html']})})
  await run(second,{snapshot:await snapshot(cwd,{outputs,protectedPaths:['.env']})})
  assert.equal(calls,10)
  await write('inputs/data','bar')
  await run(second)
  await write('inputs/data','foo')
  await write('planner.py','xyz')
  const failed = await run(second,{},0)
  assert.equal(calls,14)
  const incomplete = await run(failed,{},125)
  await run(incomplete)
  assert.equal(calls,18)
  delete checks.dependencies
  await run(await run())
  assert.equal(calls,22)
})

test('profile JSON expectations require a bounded unambiguous object and successful exit',async t=>{
  const home = await realpath(await mkdtemp(join(tmpdir(),'ion-json-')))
  t.after(()=>rm(home,{recursive:true,force:true}))
  const cwd = join(home,'work')
  const register = async (json,expected=0)=>{
    const config = {...suite,cases:[{...suite.cases[0],expectedJson:'MARK',expected},suite.cases[0]]}
    config.cases[0].name='Structured'
    await writeFile(join(home,'regressions.json'),JSON.stringify({[cwd]:config}).replace('"MARK"',json))
    return registeredChecks(home,cwd)
  }
  for(const json of ['null','[]','"private"','{"a":1e400}','{"a":9007199254740993}',
    '{"x":0,"\\u0078":1}', '{"x":1e-500}', '{"x":'+ '['.repeat(32)+']'.repeat(32)+'}',
    JSON.stringify({private:'x'.repeat(65536)})]) await assert.rejects(register(json),/regressions/)
  await assert.rejects(register('{}',1),/regressions/)
  assert.deepEqual((await register('{"total":1.25}')).cases[0].expectedJson,{total:1.25})
})

test('JSON audit distinguishes mismatches and unavailable checks and invalidates stale passes',async ()=>{
  const cases=[{name:'Report',args:[],expected:0,expectedJson:{private:'secret'}}]
  const suite={command:['/bin/echo'],dependencies:['app.js'],cases}
  const signal=new AbortController().signal
  const snapshot={inputs:{status:'complete',missing:[],files:[]},
    outputs:{status:'complete',files:[{path:'app.js',sha256:'f'.repeat(64)}]}}
  let calls=0
  const run=(previous,response)=>runChecks(suite,{signal,snapshot,previous},async ({expectedJson})=>{
    calls++
    assert.deepEqual(expectedJson,cases[0].expectedJson)
    return response
  })
  const passed=await run(undefined,{exitCode:0,matched:true})
  const reused=await run(passed)
  assert.equal(calls,1)
  assert.equal(reused.checks[0].reused,true)
  cases[0].expectedJson.private='changed'
  const mismatch=await run(reused,{exitCode:0,matched:false})
  assert.equal(calls,2)
  assert.deepEqual(mismatch.checks,[{name:'Report',expected:0,actual:0,json:true,status:'failed'}])
  for (const invalid of [0,{exitCode:0,stdout:'private'},{exitCode:'private',matched:true},{exitCode:127,matched:true}]) {
    const result=await run(mismatch,invalid)
    assert.equal(result.checks[0].status,'unverified')
    assert.doesNotMatch(JSON.stringify([result,mismatch,reused]),/private|secret|changed/)
  }
  assert.equal((await run(mismatch,{exitCode:1,matched:true})).checks[0].status,'failed')
})
