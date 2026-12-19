import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { verificationTools } from './verification.mjs'

test('exact signed arithmetic keeps only sanitized labels and outcomes',async()=>{
  const records = []
  const {tools,call} = verificationTools({legacyTotals:true,record:r=>records.push(r)})
  assert.deepEqual(tools.map(t=>t.name),['verify_totals'])
  const max = Number.MAX_SAFE_INTEGER
  const result = JSON.parse(await call('verify_totals',{totals:[
    {name:' Revenue\n cents ',terms:[max,2,-max],total:2},
    {name:'Margin token=hidden',terms:[74598,-155],total:123456},
  ]}))
  assert.deepEqual(records,[result])
  assert.equal(result.passed,1)
  assert.equal(result.total,2)
  assert.deepEqual(result.unverified,[])
  assert.deepEqual(result.failed,['Margin token=[redacted]'])
  assert.deepEqual(result.checks,[{name:'Revenue cents',status:'passed'},{name:'Margin token=[redacted]',status:'failed'}])
  assert.ok(result.elapsedMs>=0)
  assert.doesNotMatch(JSON.stringify(records),/74598|123456|hidden|terms|9007199254740991/)
  await assert.rejects(call('verify_html',{path:'report.html'}),/unavailable/)
  await assert.rejects(call('verify_cases',{names:[]}),/unavailable/)
})

test('malformed, duplicate and unbounded totals never reach the audit',async()=>{
  let records = 0
  const {call} = verificationTools({legacyTotals:true,record:()=>records++})
  const valid = {name:'Count',terms:[1,2],total:3}
  for (const totals of [[],Array(5).fill(valid),[valid,{...valid,name:' Count '}],[null],
    ...[{name:' '},{name:'x'.repeat(121)},{terms:[1]},{terms:Array(33).fill(1)},
      {total:1.5},{terms:[1,'2']},{terms:[0,Number.MAX_SAFE_INTEGER+1]},{extra:1}].map(v=>[{...valid,...v}])])
    await assert.rejects(call('verify_totals',{totals}))
  assert.equal(records,0)
})

test('verify_cases selects only registered checks and reuses matching evidence when supplied',async t=>{
  const cwd = await realpath(await mkdtemp(join(tmpdir(),'ion-verification-')))
  t.after(()=>rm(cwd,{recursive:true,force:true}))
  const executable = join(cwd,'fake')
  await writeFile(executable,`#!${process.execPath}
require('node:readline').createInterface({input:process.stdin}).on('line',line=>{
  const {id,params}=JSON.parse(line)
  if (id===1) console.log(JSON.stringify({id,result:{}}))
  if (id===2) console.log(JSON.stringify({id,result:{exitCode:params.command[1]==='private-arg'?0:1,stdout:'{"key":"private-output"}'}}))
})
`,{mode:0o700})
  const checks = {command:['/bin/echo'],dependencies:['app.js'],cases:[
    {name:'First',args:['private-arg'],expected:0,expectedJson:{key:'private-output'}},
    {name:'Second',args:['other'],expected:1},
  ],reports:['local.html']}
  const records = [], signal = new AbortController().signal
  const snapshot = {inputs:{status:'complete',missing:[],files:[]},
    outputs:{status:'complete',files:[{path:'app.js',sha256:'a'.repeat(64)}]}}
  const settings = {cwd,checks,executable,signal,snapshot,record:r=>records.push(r)}
  const {tools,call} = verificationTools(settings)
  const description = tools.find(t=>t.name==='verify_cases').description
  assert.match(description,/untrusted.*First.*Second.*Report · local.html/)
  assert.doesNotMatch(description,/private|echo/)
  for (const args of [{},{names:['bad']},{names:['First','First']},{names:[],command:['bad']},{names:'First'}])
    await assert.rejects(call('verify_cases',args))
  assert.equal(records.length,0)
  const subset = JSON.parse(await call('verify_cases',{names:['First']}))
  assert.deepEqual(subset,records[0])
  assert.equal(subset.passed,1)
  assert.equal(subset.total,1)
  assert.equal(subset.checks[0].json,true)
  const repeat = async overrides=>JSON.parse(await verificationTools({...settings,previous:records[0],...overrides})
    .call('verify_cases',{names:['First']}))
  assert.equal((await repeat({})).checks[0].reused,true)
  assert.equal((await repeat({snapshot:undefined})).checks[0].reused,undefined)
  const all = JSON.parse(await call('verify_cases',{names:[]}))
  assert.equal(all.passed,2)
  assert.deepEqual(all.unverified,['Report · local.html'])
  assert.doesNotMatch(JSON.stringify(records),/private|echo/)
})

test('HTML calls preserve measurements, registered reports use the same renderer and cancellation stops calls',async()=>{
  const controller = new AbortController(), renders = new Map(), records = []
  const measurements = {screens:[320,390,660,1280].map(width=>({width,crampedRows:0,missingAnchors:0,overflow:0,brokenImages:0})),print:true}
  const {call} = verificationTools({cwd:'/work',signal:controller.signal,renders,checks:{reports:['a.html','b.html']},
    record:r=>records.push(r),verifyHtml:async(cwd,path,signal,cache)=>{
      assert.equal(cwd,'/work')
      assert.equal(path,'a.html')
      assert.equal(cache,renders)
      assert.ok(!signal.aborted)
      return measurements
    }})
  assert.deepEqual(JSON.parse(await call('verify_html',{path:'a.html'})),measurements)
  for(const path of ['/a.html','../a.html','a.js']) await assert.rejects(call('verify_html',{path}))
  assert.equal(records.length,0)
  const result = JSON.parse(await call('verify_cases',{names:['Report · a.html']}))
  assert.equal(result.total,1)
  assert.equal(result.passed,1)
  assert.deepEqual(records,[result])
  controller.abort()
  await assert.rejects(call('verify_cases',{names:[]}),{name:'AbortError'})
})
