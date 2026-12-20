// Test only the disposable v3 export with the separately archived Electron reader.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {readFileSync,realpathSync,writeFileSync,mkdtempSync} from 'node:fs'
import {dirname,isAbsolute,join,sep} from 'node:path'
import {pathToFileURL} from 'node:url'

const root=process.env.ION_ELECTRON_ROOT
assert.ok(root && isAbsolute(root),'Set ION_ELECTRON_ROOT to the trusted Electron 0.1.0 archive')
const server=realpathSync(join(root,'server.mjs'))
assert.ok(!server.startsWith(realpathSync(join(import.meta.dirname,'..'))+sep))
const pkg=JSON.parse(readFileSync(join(root,'package.json')))
assert.equal(pkg.name,'ion-lite')
assert.equal(pkg.version,'0.1.0')
if (process.argv[2]==='--verify') {
  const home=process.env.ION_HOME
  const before=home?.endsWith('/fallback')
  assert.ok(home && (before || home.endsWith('/candidate')) && dirname(home)===process.env.HOME)
  const bytes=readFileSync(join(home,'projects.json'))
  const expected=JSON.parse(bytes)
  assert.equal(expected.length,1)
  assert.equal(expected[0].cwd,join(dirname(home),'Northstar'))
  assert.equal(expected[0].bots[0].role,before?'Check':'Verify releases')
  assert.equal(expected[0].tasks[0].id,'archive')
  assert.equal(expected[0].tasks[0].title,before?'Original history':'Release history')
  assert.equal(expected[0].tasks[0].pinned,before?undefined:true)
  assert.equal(expected[0].tasks[0].turns[0].prompt,'Original history')
  assert.equal(expected[0].tasks[0].turns[0].text,'Archived answer')
  assert.deepEqual(expected[0].tasks[0].turns[0].jobs,[{"id":"job-qa","botId":"qa","name":"QA","role":"Check","kind":"qa","roleReason":"Requested by you.",
            "prompt":"Check the release list","criteria":[],"model":"fixture","effort":"low","modelPinned":false,"effortPinned":false,"modelReason":"Selected for checks","effortReason":"Short task","reviewOnly":true,"status":"done","text":"Three checks passed"}])
  const first=expected[0].tasks[0].turns[0]
  assert.deepEqual(first.mentions,[])
  assert.deepEqual(first.departmentMentions,[])
  const {resolveResources}=await import(pathToFileURL(join(root,'resources.mjs')))
  assert.deepEqual(first.resources,resolveResources())
  assert.equal(expected[0].tasks.length,2)
  const retired=expected[0].tasks[1]
  assert.equal(retired.id,'retired')
  assert.equal(retired.title,'Prior release')
  assert.equal(retired.archived,before?undefined:true)
  assert.equal(retired.pinned,before)
  assert.equal(retired.turns[0].prompt,'@QA @Delivery Prior checklist')
  assert.deepEqual(retired.turns[0].mentions,[{id:'qa',name:'QA'}])
  assert.deepEqual(retired.turns[0].departmentMentions,[{id:'delivery',name:'Delivery'}])
  assert.deepEqual(retired.turns[0].resources,resolveResources({mode:'balanced'}))
  assert.equal(retired.turns[0].text,'Checks complete')
  assert.equal(retired.turns.length,2)
  assert.deepEqual(retired.turns[1],{id:'halted',at:3,prompt:'Stop this read',access:'approval',
    status:'stopped',text:'Partial response',jobs:[]})
  for (const task of expected[0].tasks) {
    assert.deepEqual(task.threads,{})
    delete task.threads
  }
  // The archived app writes userData below ION_HOME. Isolate each cold start.
  const reader=mkdtempSync(join(dirname(home),'reader-'))
  process.env.ION_HOME=reader
  writeFileSync(join(reader,'projects.json'),bytes,{mode:0o600,flag:'wx'})
  const {state,shutdown}=await import(pathToFileURL(server))
  try {
    assert.deepEqual(JSON.parse(state().body),expected)
  } finally { await shutdown() }
  if (process.env.ION_ROLLBACK_UI==='1') {
    // Use a deliberately unavailable runtime. This probe must never launch a provider.
    const settings=join(reader,'server.json')
    writeFileSync(settings,JSON.stringify({executable:'/usr/bin/false'}),{mode:0o600,flag:'wx'})
    const probe=execFileSync(join(root,'node_modules/.bin/electron'),[join(import.meta.dirname,'../tools/rollback-electron.cjs')],{env:{...process.env,ION_BEFORE_WRITE:before?'1':'0'},timeout:30000,encoding:'utf8',stdio:['ignore','pipe','inherit']})
    assert.match(probe,/ION_ARCHIVE_VERIFIED/)
  }
  assert.deepEqual(readFileSync(join(reader,'projects.json')),bytes)
} else {
  process.env.ION_ROLLBACK_UI=process.argv.includes('--desktop')?'1':'0'
  const output=execFileSync('cargo',['test','--locked','-p','ion-lite','v3_rehearsal::postwrite_oracle','--','--ignored','--exact','--nocapture'],{encoding:'utf8',stdio:['ignore','pipe','inherit']})
  assert.match(output,/1 passed; 0 failed/)
  console.log('Electron reopened the original and the edited export twice each. Incompatible rollback refused.')
}
