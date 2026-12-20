// macOS, after npm run prepare:desktop. No screen recording privileges required.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { accessSync, constants, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
if (process.platform !== 'darwin') throw Error('Requires macOS WebKit')
const args = process.argv.slice(2)
const modes = args.filter(flag=>flag!=='--slim')
const mode = modes[0]?.slice(2)
const supported = ['smoke','stream','smooth','department','live','live-stream','live-team','challenge','schedule','live-department','live-temporary-department']
if (modes.length>1 || (modes.length && (!modes[0].startsWith('--') || !supported.includes(mode)))) {
  throw Error('Choose a single visual scenario, optionally with --slim')
}
const schedule = mode==='schedule'
const challenge = schedule || mode==='challenge'
const team = mode==='live-team'
const liveStream = mode==='live-stream'
const department = mode?.endsWith('department') ? mode : null
const live = challenge || mode?.startsWith('live')
const streaming = mode==='stream' || mode==='smooth'
const smoke = !!mode
const out = mkdtempSync(join(tmpdir(), 'ion-oracle-'))
console.log('Visual artifacts:', out)
const run = (cmd, args, options) => execFileSync(cmd, args, { stdio:'inherit', ...options })
const fixture = resolve('tests/fixtures/agent.mjs')
const baseline = 'docs/refactoring/baselines/electron-0.1.0'
const object = join(out,'capture.o')
const diff = join(out,'diff')
const project = join(out,'Northstar')
mkdirSync(project)
let script = resolve(smoke ? 'tools/visual-oracle/smoke.js' : 'tools/visual-oracle/states.js')
if (team) {
  const {seed}=await import('./visual-oracle/team-workload.mjs')
  const data=seed(project)
  const source=readFileSync('tools/visual-oracle/live-team.js','utf8')
  script=join(out,'team.js')
  writeFileSync(script,source.replace('const task = null',()=> 'const task = '+JSON.stringify(data)))
} else if (department) script = resolve('tools/visual-oracle/department.js')
else if (liveStream) script = resolve('tools/visual-oracle/live-stream.js')
else if (challenge) {
  const {seed} = await import(schedule ? './visual-oracle/schedule.mjs' : './visual-oracle/challenge.mjs')
  const task = {...seed(project), schedule}
  const source = readFileSync(script,'utf8')
  script = join(out,'challenge.js')
  writeFileSync(script, source.replace('task = null', () => 'task = '+JSON.stringify(task)))
}
if (live) {
  console.log('Live Codex test uses the signed-in account and consumes model quota.')
  if (department==='live-temporary-department') {
    writeFileSync(join(project,'fr.txt'),'bleu-714\n')
    writeFileSync(join(project,'de.txt'),'gruen-285\n')
  } else if (!team && !challenge && !liveStream) writeFileSync(join(project,'sample.txt'), 'olive-48391\n')
}
if (!smoke) run('clang', ['-fobjc-arc','tools/visual-oracle/diff.m','-framework','AppKit','-o',diff])
run('clang', ['-fobjc-arc','-c','tools/visual-oracle/capture.m','-o',object])
accessSync(fixture, constants.X_OK)
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json'))
const windows = [{...config.app.windows[0], height:787, incognito:true}]
run('cargo', ['rustc','--offline','-p','ion-lite','--bin','ion-lite',...(args.includes('--slim') ? ['--features','slim'] : []),'--','--cfg','ion_visual_oracle',
  '-C','link-arg='+object], {env:{...process.env, TAURI_CONFIG:JSON.stringify({app:{windows}})}})
const launch = (state,reopen=false) => run(resolve(process.env.CARGO_TARGET_DIR || 'target','debug/ion-lite'), reopen ? [] : ['--project='+project], {
  timeout:challenge || team ? 420000 : live ? 240000 : smoke ? 90000 : 45000, killSignal:'SIGKILL',
  env:{ION_TRACE_LATENCY:live ? "1" : undefined,PATH:process.env.PATH, HOME:live ? process.env.HOME : out, TMPDIR:out, ION_HOME:join(out,'profile'),
    ...(live ? {ION_LIVE:challenge || liveStream ? 'challenge' : 'basic',CODEX_HOME:process.env.CODEX_HOME} : {ION_ACP_EXECUTABLE:fixture}), ION_CAPTURE_DIR:out, ION_CAPTURE_SCRIPT:script,
    ...(smoke ? {ION_SMOKE:state} : {})}
})
launch(department || (streaming || team ? mode : '1'))
if (department || team) {
  const report = name => JSON.parse(readFileSync(join(out,name+'.json'),'utf8'))
  const rows = table => JSON.parse(execFileSync('/usr/bin/sqlite3',['-readonly','-json',join(out,'profile/v2/ion.sqlite3'),'SELECT body FROM '+table],{encoding:'utf8'})).map(row=>JSON.parse(row.body))
  if (team) {
    const {verify}=await import('./visual-oracle/team-workload.mjs')
    const result=report('live-team')
    verify(result,rows('turns')[0],rows('jobs'))
    console.log('ION_METRICS '+JSON.stringify(result))
    process.exit(0)
  }
  const {jobId,...created} = report(department)
  if (department==='live-department') {
    const jobs = rows('jobs')
    assert.equal(jobs.length,1)
    const [job] = jobs
    assert.deepEqual([job.id,job.status,job.readOnly,job.botId,job.department.id],[jobId,'done',true,created.botId,created.departmentId])
    assert.equal(rows('turns')[0].departmentMentions[0].id,created.departmentId)
    assert.ok(job.text.includes('olive-48391'))
  }
  const temporary = department==='live-temporary-department'
  if (temporary) {
    const jobs = rows('jobs')
    assert.equal(jobs.length,2)
    assert.equal(new Set(jobs.map(job=>job.botId)).size,2)
    for (const job of jobs) {
      assert.equal(job.status,'done')
      assert.ok(job.temporary && job.readOnly && job.department.temporary)
      assert.equal(job.department.id,jobs[0].department.id)
      assert.notEqual(job.department.id,created.departmentId)
      assert.ok(created.members.every(([,id])=>id!==job.botId))
      assert.ok(job.text.includes(job.name==='French Editor'?'bleu-714':'gruen-285'))
    }
  }
  const restart = temporary ? 'temporary-department-restart' : 'department-restart'
  launch(restart,true)
  assert.deepEqual(report(restart),created)
  console.log('Passed',department,'and cold restart',created)
  process.exit(0)
}
if (liveStream) {
  console.log('ION_METRICS '+readFileSync(join(out,'live-challenge.json'),'utf8'))
  process.exit(0)
}
if (streaming) {
  console.log(readFileSync(join(out,mode+'.json'),'utf8'))
  process.exit(0)
}
if (challenge) {
  accessSync(join(out,'live-challenge.png'))
  if (schedule) {
    const job=execFileSync('/usr/bin/sqlite3',['-readonly', join(out,'profile/v2/ion.sqlite3'),
      "SELECT count(*) FROM jobs WHERE json_extract(body,'$.status')='done' AND json_extract(body,'$.botId')='engineering' AND json_extract(body,'$.readOnly')=1"],{encoding:'utf8'})
    if (job.trim()!=='1') throw Error('Expected one completed read-only Engineering assignment')
    console.log('Passed live schedule and Engineering dispatch')
  } else {
    const {verify} = await import('./visual-oracle/challenge.mjs')
    console.log('Passed live stock ledger:',verify(project),'sandboxed checks')
  }
  process.exit(0)
}
if (live) {
  for (const step of ['live-chat','live-dispatch']) accessSync(join(out,step+'.png'))
  console.log('Passed live Codex chat and Engineering file read.')
  process.exit(0)
}
if (smoke) {
  for (const step of ['chat','stop','permission','denied','dispatch','history']) accessSync(join(out,step+'.png'))
  console.log('Passed native chat, stop, permission, denial, Engineering dispatch and chat history.')
  process.exit(0)
}
const results = {}
for (const name of readdirSync(baseline).filter(f=>f.endsWith('.png')).map(f=>f.slice(0,-4))) {
  results[name] = JSON.parse(execFileSync(diff,[join(baseline,name+'.png'),join(out,name+'.png'),join(out,name+'-diff.png')]))
}
writeFileSync(join(out,'results.json'),JSON.stringify(results,null,2)+'\n')
console.table(results)
