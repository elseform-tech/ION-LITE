// macOS, after npm run prepare:desktop. No screen recording privileges required.
import assert from 'node:assert/strict'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { accessSync, chmodSync, closeSync, constants, fchmodSync, fstatSync, openSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { randomUUID } from 'node:crypto'
import { tmpdir } from 'node:os'
import { isAbsolute, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { seedSQLite } from './package-smoke-v3.mjs'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
if (process.platform !== 'darwin') throw Error('Requires macOS WebKit')
for (const name of readdirSync('public')) {
  if (name==='index.html') continue
  const src = readFileSync(join('public',name))
  const expected = name==='style.css' ? Buffer.concat([src,Buffer.from('\n'),readFileSync('ui/desktop.css')]) : src
  const dst = join('ui/dist',name)
  if (!existsSync(dst) || !expected.equals(readFileSync(dst))) throw Error('Missing or stale '+dst+'. Run npm run prepare:desktop first.')
}
const args = process.argv.slice(2)
const v3 = args.includes('--v3')
const migrate = args.includes('--migrate')
const sqlite = process.env.ION_SQLITE_SOURCE
const effects = args.includes('--effects')
const modes = args.filter(flag=>!['--slim','--v3','--migrate','--effects'].includes(flag))
const mode = modes[0]?.slice(2)
if (effects && (mode || v3 || migrate || args.includes('--slim'))) throw Error('Run --effects by itself')
const supported = ['smoke','renderer','denied-save','denied-reply','account','memory','live-memory','paging','stream','smooth','department','live','live-stream','live-team','challenge','schedule','live-department','live-temporary-department']
if (modes.length>1 || (modes.length && (!modes[0].startsWith('--') || !supported.includes(mode)))) {
  throw Error('Choose a single visual scenario, optionally with --slim or --v3')
}
if (migrate && mode==='live-stream' && args.includes('--slim')) throw Error('Reviewed recovery requires the full bundled runtime')
if (sqlite!==undefined && (!['1','2'].includes(sqlite) || !v3 || !migrate || mode!=='smoke')) {
  throw Error('Use ION_SQLITE_SOURCE=1 or 2 with --v3 --migrate --smoke')
}
const denyReply = mode==='denied-reply'
const singleSend = mode==='renderer' || mode==='denied-save' || denyReply
if (singleSend && (!migrate || args.includes('--slim'))) throw Error('Use --v3 --migrate --'+mode)
if (mode==='account' && !migrate) throw Error('Use --v3 --migrate --account')
if (mode==='live-memory' && (!v3 || migrate || args.includes('--slim'))) throw Error('Use --v3 --live-memory')
if (mode==='memory' && (!v3 || migrate || args.includes('--slim'))) throw Error('Use --v3 --memory')
if (mode==='paging' && !migrate) throw Error('Use --v3 --migrate --paging')
const skew = mode==='paging' && process.env.ION_PAGING_SKEW==='1'
if (migrate && (!v3 || !['smoke','renderer','denied-save','denied-reply','account','paging','live','live-stream','live-team'].includes(mode))) {
  throw Error('Use --v3 --migrate with --smoke, --renderer, --denied-save, --denied-reply, --account, --paging, --live, --live-stream or --live-team')
}
const schedule = mode==='schedule'
const challenge = schedule || mode==='challenge'
const team = mode==='live-team'
const interrupt = process.env.ION_INTERRUPT_DISPATCH
const cuts = new Map([['claim',74],['result',75],['reply',76]])
if (interrupt && (!team || !migrate || args.includes('--slim') || !cuts.has(interrupt))) {
  throw Error('Choose claim, result or reply with --v3 --migrate --live-team')
}
const liveStream = mode==='live-stream'
const department = mode?.endsWith('department') ? mode : null
const live = challenge || mode?.startsWith('live')
const streaming = mode==='stream' || mode==='smooth'
const smoke = !!mode
const out = realpathSync(mkdtempSync(join(tmpdir(), 'ion-oracle-')))
console.log('Visual artifacts:', out)
const run = (cmd, args, options) => execFileSync(cmd, args, { stdio:'inherit', ...options })
let fixture = resolve('tests/fixtures/agent.mjs')
const baseline = 'docs/refactoring/baselines/electron-0.1.0'
const object = join(out,'capture.o')
const diff = join(out,'diff')
const lab = migrate ? join(out,'lab') : out
if (migrate) mkdirSync(lab,{mode:0o700})
const project = join(lab,'Northstar')
const home = join(lab,'profile')
const sourcePath = join(lab,sqlite ? 'closed.sqlite3' : 'projects.json')
mkdirSync(project)
let original, electronJSON
if (migrate) {
  mkdirSync(home,{mode:0o700})
  // Electron 0.1.0 /api/project defaults, with a deterministic ID and no runtime credentials.
  const bots = [
    ['engineering','Engineering','Implement changes in the project and verify the result.'],
    ['design','Design','Design clear interfaces and review usability and accessibility.'],
    ['research','Research','Investigate questions and separate evidence from assumptions.'],
    ['qa','QA','Test behavior, reproduce defects and identify regressions.']
  ].map(([id,name,role])=>({id,name,role,kind:id,reviewer:id==='qa'}))
  const tasks = ['smoke','account'].includes(mode) ? [{id:'archive',title:'Original history',turns:[
    {id:'baseline',at:1,prompt:'Original history',access:'approval',status:'done',text:'Archived answer',jobs:[]}
  ]}] : []
  if (mode==='paging') {
    const pixel = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
    writeFileSync(join(project,'pixel.png'),pixel,'base64')
    const turn=(id,prompt,text)=>({id,at:1,prompt,text,status:'done',access:'approval',jobs:[]})
    tasks.push({id:'long',title:'Long history',turns:Array.from({length:23},(_,i)=>
      turn('question'+(i+1),'Question '+(i+1),'Answer '+(i+1)))})
    tasks[0].turns.at(-1).messages=Array.from({length:103},(_,i)=>
      ({id:'step'+(i+1),at:100+i,text:'Step '+(i+1),phase:'commentary'}))
    for (const archived of [false,true]) {
      for(let i=1;i<=(archived?54:53);i++) {
        const id=(archived?'archived':'active')+i, title=(archived?'Archived ':'Active ')+i
        const image = id==='active3' ? '\n\n![Pixel](pixel.png)' : ''
        tasks.push({id,title,archived,turns:[turn('t'+id,title,'Saved '+title+image)]})
      }
    }
    if (skew) tasks.push({id:'skew',title:'Deep history',turns:Array.from({length:10000},(_,i)=>
      turn('deep'+(i+1),'Deep entry '+(i+1),(i===0?'rare-cobalt-needle':'Reply '+(i+1)).padEnd(1024,'x')))})
  }
  const seed = {id:'northstar',name:'Northstar',cwd:project,bots,departments:[],tasks}
  electronJSON = Buffer.from(JSON.stringify([seed]))
  if (sqlite) seedSQLite(sourcePath,Number(sqlite),seed)
  else writeFileSync(sourcePath,electronJSON,{mode:0o600})
  original = sqlite ? readFileSync(sourcePath) : electronJSON
}
let script = resolve(smoke ? 'tools/visual-oracle/smoke.js' : 'tools/visual-oracle/states.js')
const deliveries = join(out,'archive-prompts.txt')
if (v3 && mode==='smoke') {
  const probe = readFileSync(script,'utf8').replace('const lostAck = false','const lostAck = true')
  script = join(out,'smoke.js')
  writeFileSync(script,probe)
}
if (singleSend) script=resolve('tools/visual-oracle/'+mode+'.js')
if (v3 && (mode==='smoke' || singleSend)) {
  // Instrument only this disposable scripted peer. Never record prompt contents.
  const agent = readFileSync(fixture,'utf8')
  const marker = "    const assignment = wrapped.split"
  assert.ok(agent.includes(marker))
  fixture = join(out,'counted-agent.mjs')
  // Release the reply only once the intended interruption is in place.
  const gate = denyReply ? 'release-reply' : 'reloaded.png'
  const hold = mode==='renderer' || denyReply ? `
    assert(!wrapped.includes('Unsent edit') && !wrapped.includes('Unsent follow-up'))
    if (!wrapped.startsWith('ION_ROUTE')) {
      const deadline = Date.now()+35000
      while (!existsSync(${JSON.stringify(join(out,gate))})) {
        assert(Date.now()<deadline, 'Scripted reply was never released')
        await new Promise(resolve=>setTimeout(resolve,25))
      }
    }
` : ''
  writeFileSync(fixture,agent.replace(marker,()=>
    `    if (${singleSend} || wrapped.endsWith('Count the archives') || wrapped.endsWith('Request: '+JSON.stringify('Count the archives'))) appendFileSync(${JSON.stringify(deliveries)},wrapped.startsWith('ION_ROUTE')?'router\\n':'chief\\n')\n`+hold+marker),{mode:0o700})
}
if (mode==='paging') script=resolve('tools/visual-oracle/paging.js')
let workload
if (team) {
  const {seed}=await import('./visual-oracle/team-workload.mjs')
  workload=seed(project)
  const source=readFileSync('tools/visual-oracle/live-team.js','utf8')
  script=join(out,'team.js')
  writeFileSync(script,source.replace('const task = null',()=> 'const task = '+JSON.stringify(workload)))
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
  if (mode==='live-memory') {
    writeFileSync(join(project,'pnpm-lock.yaml'),"lockfileVersion: '9.0'\n")
    writeFileSync(join(project,'pytest.ini'),'[pytest]\n')
    writeFileSync(join(project,'vitest.config.ts'),'export default {}\n')
    script = resolve('tools/visual-oracle/live-memory.js')
  } else if (department==='live-temporary-department') {
    writeFileSync(join(project,'fr.txt'),'bleu-714\n')
    writeFileSync(join(project,'de.txt'),'gruen-285\n')
  } else if (!team && !challenge && !liveStream) writeFileSync(join(project,'sample.txt'), 'olive-48391\n')
}
if (!smoke && !effects) run('clang', ['-fobjc-arc','tools/visual-oracle/diff.m','-framework','AppKit','-o',diff])
run('clang', ['-fobjc-arc','-c','tools/visual-oracle/capture.m','-o',object])
accessSync(fixture, constants.X_OK)
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json'))
// AppKit caps visible windows at the runner's display height. Render the
// baseline offscreen at its native dimensions, as in the Memory scenarios.
const offscreen = (!smoke && !effects) || ['memory','live-memory'].includes(mode)
const windows = [{...config.app.windows[0], height:787, incognito:true,...(offscreen && {focus:false,visible:false})}]
run('cargo', ['rustc','--offline','-p','ion-lite','--bin','ion-lite',...(args.includes('--slim') ? ['--features','slim'] : []),'--','--cfg','ion_visual_oracle',
  '-C','link-arg='+object], {env:{...process.env, TAURI_CONFIG:JSON.stringify({app:{windows}})}})
const binary = resolve(process.env.CARGO_TARGET_DIR || 'target','debug/ion-lite')
if (effects) {
  const env = {...process.env,ION_EFFECT_CAPTURE:out}
  delete env.ION_EFFECT_APP
  if (env.ION_RECOVERY_APP) {
    recoveryPackage(env.ION_RECOVERY_APP)
    env.ION_EFFECT_APP = realpathSync(env.ION_RECOVERY_APP)
  }
  delete env.ION_RECOVERY_APP
  run('cargo',['test','--offline','--locked','-p','ion-lite','--bin','ion-lite',
    'v3_rehearsal::interrupted_dispatch_preserves_unknown_effect','--','--exact','--nocapture'],
    {env})
  for (const phase of ['pending','retained','reply']) {
    accessSync(join(out,phase,'history.png'))
    assert.equal(JSON.parse(readFileSync(join(out,phase,'history.json'),'utf8')).state,phase)
  }
  process.exit(0)
}
function electronRecoveryView(root) {
  assert.ok(isAbsolute(root),'Set ION_ELECTRON_ROOT to an absolute Electron 0.1.0 archive path')
  const server = realpathSync(join(root,'server.mjs'))
  assert.ok(!server.startsWith(realpathSync('.')+sep))
  const pkg = JSON.parse(readFileSync(join(root,'package.json')))
  assert.equal(pkg.name,'ion-lite')
  assert.equal(pkg.version,'0.1.0')
  const isolated = realpathSync(mkdtempSync(join(tmpdir(),'ion-reverse-')))
  try {
    const reader = mkdtempSync(join(isolated,'reader-'))
    const copy = join(reader,'projects.json')
    writeFileSync(copy,electronJSON,{mode:0o600,flag:'wx'})
    writeFileSync(join(reader,'server.json'),JSON.stringify({executable:'/usr/bin/false'}),{mode:0o600,flag:'wx'})
    const output = execFileSync(join(root,'node_modules/.bin/electron'),[resolve('tools/rollback-electron.cjs')],{
      env:{PATH:process.env.PATH,HOME:isolated,CODEX_HOME:join(isolated,'codex'),ION_HOME:reader,
        ION_ELECTRON_ROOT:root,ION_COMPARE_RECOVERY:'1'},
      encoding:'utf8',timeout:30000,stdio:['ignore','pipe','inherit']
    })
    assert.deepEqual(readFileSync(copy),electronJSON)
    assert.deepEqual(readFileSync(sourcePath),original)
    const lines = output.split(/\r?\n/).filter(line=>line.startsWith('ION_RECOVERY_VIEW '))
    assert.equal(lines.length,1,'Expected one Electron recovery view')
    const view = JSON.parse(lines[0].slice('ION_RECOVERY_VIEW '.length))
    assert.deepEqual(view,{id:'archive',title:'Original history',prompt:'Original history',
      answer:'Archived answer',activityOpen:false,draft:''})
    return view
  } finally {
    rmSync(isolated,{recursive:true,force:true})
  }
}
const electronView = migrate && mode==='smoke' && process.env.ION_ELECTRON_ROOT
  ? electronRecoveryView(process.env.ION_ELECTRON_ROOT) : null
const custody = migrate && !singleSend && !['paging','account'].includes(mode) && realpathSync(mkdtempSync(join(tmpdir(),'ion-custody-')))
function recoveryProbe(command,request,missing=false) {
  const result = spawnSync(binary,[command],{
    env:{HOME:out,TMPDIR:out,ION_HOME:home,ION_V3_SANDBOX:'1',ION_V3_MIGRATE_FROM:sourcePath,
      ...(missing ? {} : {ION_RECOVERY_CUSTODY:custody})},
    input:JSON.stringify(request),timeout:60000,stdio:['pipe','pipe','ignore']
  })
  if (missing) {
    if (result.status!==1 || result.stdout?.length) throw Error('Expected refusal without custody')
  } else if (result.status!==0 || result.stdout.toString().trim()!=='verified') {
    throw Error('Offline recovery probe failed: '+(request?.phase || command))
  }
}
const recoveryApp = custody && mode==='smoke' && process.env.ION_RECOVERY_APP && recoveryPackage(process.env.ION_RECOVERY_APP,custody)
function checkpointProbe(command) {
  if (!recoveryApp) return recoveryProbe(command)
  const env = {...recoveryApp.env,ION_V3_SANDBOX:'1',ION_V3_MIGRATE_FROM:sourcePath}
  const run = flag => spawnSync(recoveryApp.host,[flag],{
    cwd:out,env,encoding:'utf8',timeout:60000,killSignal:'SIGKILL',stdio:['ignore','pipe','ignore']
  })
  const result = run(command)
  assert.ok(result.status===0 && result.stdout==='verified\n','Packaged recovery failed: '+command)
  // Preparation precedes the first desktop write. After capture a checkpoint already exists.
  const head = join(custody,'head.json'), before = readFileSync(head)
  const refused = run('--capture-recovery')
  assert.ok(refused.status===1 && refused.stdout==='', 'Expected capture refusal after '+command)
  assert.ok(readFileSync(head).equals(before),'Refused capture changed custody')
  console.log('Verified packaged '+command+' and capture refusal with unchanged custody head')
}
if (custody) {
  chmodSync(custody,0o700)
  checkpointProbe('--prepare-recovery')
}
function recoveryPackage(app, control) {
  assert.ok(isAbsolute(app) && app.endsWith('.app'),'ION_RECOVERY_APP must be an absolute .app path')
  const contents = join(app,'Contents')
  const id = execFileSync('/usr/bin/plutil',['-extract','CFBundleIdentifier','raw','-o','-',join(contents,'Info.plist')],{encoding:'utf8'})
  assert.equal(id.trim(),'app.ionlite.desktop.recovery')
  assert.ok(!readdirSync(join(contents,'Resources')).includes('runtime'),'Recovery package includes a runtime')
  const host = join(contents,'MacOS/ion-lite')
  const base = {HOME:out,TMPDIR:out,ION_HOME:home}
  const env = {...base,ION_RECOVERY_CUSTODY:control}
  return {host,base,env}
}

function restoreWithPackage({host,base,env},held,title) {
  // Match capture.rs and desktop_read::load in project and chat position order.
  const [chat] = query(`SELECT project_id AS project,task_id AS task FROM tasks
    WHERE project_id=(SELECT project_id FROM projects ORDER BY position LIMIT 1)
    AND archived=0 AND pinned=0 ORDER BY position LIMIT 1`)
  assert.ok(chat?.project && chat.task,'Missing unpinned recovery chat')
  const edit = {...chat,title,pinned:true,archived:false}
  const source = readFileSync(sourcePath), primary = readFileSync(database)
  function run(flag, expected, input, environment=env) {
    const result = spawnSync(host,[flag],{cwd:out,env:environment,encoding:'utf8',
      input:JSON.stringify(input),stdio:['pipe','pipe','ignore'],timeout:60000,killSignal:'SIGKILL'})
    assert.ok(result.status===(expected ? 0 : 1) && result.stdout===(expected ? expected+'\n' : ''),
      'Unexpected recovery package result for '+flag+' (expected '+(expected || 'refusal')+')')
    assert.ok(readFileSync(sourcePath).equals(source) && readFileSync(heldPrimary ? held : database).equals(primary),
      'Recovery package changed the source or primary')
    if (heldPrimary) assert.ok(!existsSync(database),'Recovery package recreated the primary')
  }
  let heldPrimary = false
  run('--restore-checkpoint',null)
  renameSync(database,held)
  heldPrimary = true
  run('--restore-checkpoint',null,undefined,base)
  run('--restore-checkpoint','restored')
  const protectedFiles = [join(home,'restored','ion.sqlite3'),join(home,'revision.witness'),join(custody,'head.json')]
  const before = protectedFiles.map(file=>readFileSync(file))
  run('--restore-checkpoint',null)
  run('--edit-restored-chat',null,{...edit,task:randomUUID()})
  run('--edit-restored-chat',null,{...edit,pinned:1})
  run('--edit-restored-chat',null,{...edit,archived:undefined})
  assert.ok(protectedFiles.every((file,i)=>readFileSync(file).equals(before[i])),'Refusal changed restored history or custody')
  run('--edit-restored-chat','edited',edit)
  console.log('Verified packaged restore, metadata edit and six command refusals')
}

async function checkRecoveryPackage({host,base,env}, unchanged) {
  const recover = ['--recover-offline']
  for (const [args,environment] of [[recover,base],[[],env],[recover,{...env,ION_ACP_EXECUTABLE:fixture}]]) {
    const result = spawnSync(host,args,{cwd:out,env:environment,stdio:['ignore','pipe','ignore'],timeout:10000,killSignal:'SIGKILL'})
    assert.ok(result.status===1 && !result.stdout.includes('ION_RECOVERY_READY'),'Expected recovery package refusal')
    unchanged()
  }
  for (let i=0;i<2;i++) {
    const child = spawn(i ? realpathSync(host) : host,recover,{cwd:out,env,stdio:['ignore','pipe','pipe']})
    const pending = new Set(['ION_RECOVERY_OFFLINE','ION_RECOVERY_READY'])
    let panicked = false
    createInterface({input:child.stderr}).on('line',line=>{ if (line.includes('panicked at')) panicked = true })
    const lines = createInterface({input:child.stdout})
    const timeout = setTimeout(()=>child.kill('SIGKILL'),30000)
    lines.on('line',line=>{
      if (pending.delete(line) && pending.size===0) child.kill('SIGTERM')
    })
    try {
      const signal = await new Promise((resolve,reject)=>{
        child.once('error',reject)
        child.once('close',(_,signal)=>resolve(signal))
      })
      assert.ok(!panicked && pending.size===0 && signal==='SIGTERM','Recovery package failed offline status or history retrieval')
    } finally {
      clearTimeout(timeout)
      lines.close()
    }
    unchanged()
  }
  console.log('Verified three package refusals and two offline status and history reads')
}

async function verifyRecovery() {
  if (!custody) return
  checkpointProbe('--capture-recovery')
  const title = 'Recovery check '+randomUUID()
  const verify = (phase,missing=false) => recoveryProbe('--verify-recovery',{phase,title},missing)
  verify('preview')
  verify('preview')
  // Simulate loss only after both cold readers exit, leaving the witnesses intact.
  assert.ok(activeManifest && database===join(home,'v3',activeManifest.generation_id,'ion.sqlite3'))
  const held = join(lab,'held.sqlite3')
  if (recoveryApp) restoreWithPackage(recoveryApp,held,title)
  else {
    renameSync(database,held)
    verify('restore')
  }
  verify('reopen')
  const checkpoint = join(lab,'recovery'), detached = join(out,'detached-recovery')
  renameSync(checkpoint,detached)
  try {
    verify('independent',true)
    verify('independent')
    if (mode==='smoke') {
      // Reuse every restart assertion on the recovered copy without a provider
      // or checkpoint. Select by ID because the metadata edit renamed one chat.
      const restored = join(home,'restored','ion.sqlite3')
      const tasks = query('SELECT prompt,task_id FROM turns',restored)
      const ids = Object.fromEntries(tasks.map(row=>[row.prompt,row.task_id]))
      const pinned = query('SELECT task_id,title FROM tasks WHERE pinned=1',restored)
      assert.deepEqual(pinned.map(row=>row.title),[title])
      const disconnected = join(out,'offline-source')
      assert.deepEqual(readFileSync(sourcePath),original)
      renameSync(sourcePath, disconnected)
      renameSync(project,join(out,'offline-workspace'))
      const files = [restored,join(custody,'head.json'),join(home,'revision.witness'),join(lab,'held.sqlite3'),disconnected,deliveries]
      const frozen = files.map(file=>readFileSync(file))
      const unchanged = () => {
        assert.ok(!existsSync(project) && !existsSync(sourcePath) && !existsSync(checkpoint),'Offline view recreated missing inputs')
        assert.ok(files.every((file,i)=>readFileSync(file).equals(frozen[i])),'Offline view changed storage or dispatched work')
      }
      script = join(out,'offline.js')
      writeFileSync(script,readFileSync(restartScript,'utf8')
        .replace('const recovered = null',()=> 'const recovered = '+JSON.stringify(ids))
        .replace('const compareRecovery = false','const compareRecovery = '+Boolean(electronView)))
      for (const phase of ['offline','offline-2']) {
        const dir=join(out,phase)
        mkdirSync(dir,{mode:0o700})
        launch('1',true,dir,'offline')
        for (const name of ['chat','stop','permission','denied','dispatch','history']) accessSync(join(dir,name+'.png'))
        if (electronView) {
          const actual = JSON.parse(readFileSync(join(dir,'history.json'),'utf8'))
          const expected = pinned[0].task_id===electronView.id ? {...electronView,title} : electronView
          assert.deepEqual(actual,expected,'Recovered history differs from Electron on '+phase)
        }
        unchanged()
      }
      if (recoveryApp) await checkRecoveryPackage(recoveryApp,unchanged)
      if (electronView) console.log('Matched the original Electron conversation on both offline opens')
      console.log('Verified two desktop reopens without source, workspace or checkpoint, including stopped work, denied approval and the worker report')
    }
  } finally {
    renameSync(detached,checkpoint)
  }
  console.log('Verified two cold previews, restored edit, cold reopen, custody refusal and checkpoint-free reopen')
  if (liveStream) verifyRecoveredDesktop(title)
}
const launch = (state,reopen=false,captureDir=out,reviewed,approvedPrompt,previousEpoch) => (state==='denied-save' || state==='denied-reply' ? deniedSave : run)(binary, reopen ? [] : ['--project='+project], {
  timeout:challenge || team ? 420000 : live ? 240000 : smoke ? 90000 : 45000, killSignal:'SIGKILL',
  env:{ION_TRACE_LATENCY:live && !reviewed ? "1" : undefined,PATH:process.env.PATH, HOME:live ? process.env.HOME : out, TMPDIR:out, ION_HOME:home,
    ...(live ? {ION_LIVE:challenge || liveStream ? 'challenge' : 'basic',CODEX_HOME:process.env.CODEX_HOME} : !reviewed && {ION_ACP_EXECUTABLE:fixture}), ION_CAPTURE_DIR:captureDir, ION_CAPTURE_SCRIPT:script,
    ...(v3 ? {ION_V3_SANDBOX:'1'} : {}),
    ...(interrupt && !reopen ? {ION_INTERRUPT_DISPATCH:interrupt} : {}),
    ...(migrate ? {ION_V3_MIGRATE_FROM:sourcePath} : {}),
    ...(reviewed ? {ION_REVIEWED_RESTORE:reviewed,ION_REVIEWED_PROMPT:approvedPrompt,ION_REVIEWED_PREVIOUS:previousEpoch,ION_RECOVERY_CUSTODY:custody} : {}),
    ...(smoke ? {ION_SMOKE:state} : {})}
})
let database = join(home,v3 ? 'v3/sandbox' : 'v2','ion.sqlite3')
const query = (sql,file=database) => JSON.parse(execFileSync('/usr/bin/sqlite3',['-readonly','-json',file,sql],{encoding:'utf8'}) || '[]')
function verifyRecoveredDesktop(title) {
  const detached = database
  const files = [join(lab,'held.sqlite3'),join(lab,'recovery','history.sqlite3'),join(lab,'recovery','checkpoint.json')]
  const originals = files.map(file=>readFileSync(file))
  database = join(home,'restored','ion.sqlite3')
  const participants = [database,join(home,'revision.witness'),join(custody,'head.json')]
  let committed = participants.map(file=>readFileSync(file))
  const epoch = file => query('SELECT admission_epoch FROM profile',file)[0].admission_epoch
  const originalEpoch = epoch(files[0]), restoredEpoch = epoch()
  const receipts = file => query('SELECT * FROM submissions ORDER BY turn_id',file)
  const before = receipts()
  assert.equal(before.length,1)
  assert.ok(JSON.stringify(before)===JSON.stringify(receipts(files[0])),'Restore changed the original receipt')
  const prior = before[0]
  assert.ok(prior.client_operation_id.startsWith(originalEpoch+':') && originalEpoch!==restoredEpoch,
    'Original receipt or recovery epoch mismatch')
  const first = {prompt:'What is 357 plus 489? Reply only with digits. No tools, files or delegation.',answer:'846'}
  const second = {prompt:'What is 831 minus 247? Reply only with digits. No tools, files or delegation.',answer:'584'}
  const source = readFileSync('tools/visual-oracle/recovered.js','utf8')
  const epochs = new Set([originalEpoch,restoredEpoch])
  const cycle = ({prompt,answer},previousEpoch) => {
    const renewal = !!previousEpoch
    const saved = receipts()
    const count = saved.length+1
    let reviewedEpoch
    for (const [phase,folder] of [[renewal?'renew':'activate',renewal?'renew':'activate'],['reopen','reopen'],['reopen','reopen-2']]) {
      const approve = phase!=='reopen'
      const dir = join(out,'recovered-'+(renewal && !approve?'renew-':'')+folder)
      mkdirSync(dir,{mode:0o700})
      script = join(dir,'probe.js')
      const probe = {phase,title,prompt,answer,earlier:renewal?first:undefined}
      writeFileSync(script,source.replace('const probe = null',()=> 'const probe = '+JSON.stringify(probe)),{mode:0o600})
      launch('history',true,dir,phase,approve?prompt:undefined,approve?previousEpoch:undefined)
      accessSync(join(dir,'history.png'))
      const current = participants.map(file=>readFileSync(file))
      for (const [i, file] of ['database','revision witness','custody head'].entries()) {
        assert.equal(current[i].equals(committed[i]), !approve, 'Unexpected '+file+' state on '+phase)
      }
      if (approve) {
        committed=current
        reviewedEpoch=epoch()
        assert.ok(reviewedEpoch && !epochs.has(reviewedEpoch),'Reviewed epoch was reused')
        epochs.add(reviewedEpoch)
      } else {
        assert.ok(epoch()===reviewedEpoch,'Cold reopen changed the admission epoch')
      }
      const after = receipts()
      assert.equal(after.length,count)
      for (const receipt of saved) assert.deepEqual(after.find(r=>r.turn_id===receipt.turn_id),receipt)
      assert.deepEqual(query(`SELECT (SELECT count(*) FROM sessions) AS sessions,
        (SELECT count(*) FROM jobs) AS jobs, (SELECT count(*) FROM operations) AS operations,
        (SELECT count(*) FROM evidence) AS evidence, (SELECT count(*) FROM tasks) AS chats,
        (SELECT count(*) FROM turns) AS turns`),[{sessions:0,jobs:0,operations:0,evidence:0,chats:count,turns:count}])
      const turns = query(`SELECT t.task_id,t.turn_id,s.client_operation_id,t.prompt,t.phase,t.outcome,t.routing,t.access,
        json_array_length(t.recipients,'$.items') AS recipients,
        (SELECT count(*) FROM turn_events e WHERE e.turn_id=t.turn_id AND e.kind='activity'
          AND coalesce(e.payload->>'$.kind','')<>'think') AS tools
        FROM turns t JOIN submissions s USING(task_id,turn_id)`)
      assert.equal(turns.length,count)
      const sent = turns.filter(t=>t.prompt===prompt)
      assert.equal(sent.length,1)
      assert.ok(saved.every(r=>sent[0].task_id!==r.task_id && sent[0].turn_id!==r.turn_id) &&
        sent[0].client_operation_id.startsWith(reviewedEpoch+':'),'New receipt failed epoch or chat isolation')
      assert.ok(turns.every(t=>t.phase==='terminal' && t.outcome==='done' && t.access==='approval' &&
        t.recipients===0 && t.tools===0),'Unexpected authority, tool activity or incomplete chat')
      const {model,effort} = JSON.parse(sent[0].routing)
      assert.deepEqual([model,effort],['gpt-6.3-astra','low'])
      assert.ok(!existsSync(detached) && files.every((file,i)=>readFileSync(file).equals(originals[i])),
        'Recovery changed the detached database or checkpoint')
      assert.ok(readFileSync(sourcePath).equals(original),'Changed migration source')
    }
    return reviewedEpoch
  }
  const firstEpoch = cycle(first)
  cycle(second,firstEpoch)
  assert.equal(epochs.size,4)
}
function rows(table) {
  if (!v3) return query('SELECT body FROM '+table).map(row=>JSON.parse(row.body))
  if (table==='turns') return query('SELECT turn_id AS id, created_at AS at, outcome AS status, recipients, prompt FROM turns ORDER BY task_id,seq')
    .map(({recipients,...turn})=>({...turn,departmentMentions:JSON.parse(recipients).items.filter(r=>r.kind==='department')}))
  assert.equal(table,'jobs')
  return query(`SELECT job_id AS id, actor_key AS botId, actor_snapshot, routing, temporary, access,
    status, report AS text, started_at AS startedAt, ended_at AS endedAt FROM jobs ORDER BY turn_id,seq`)
    .map(({actor_snapshot,routing,access,temporary,...job})=>{
      const {name,department}=JSON.parse(actor_snapshot)
      const {model,effort}=JSON.parse(routing)
      const readOnly=access==='read_only'
      return {...job,name,model,effort,department,temporary:temporary===1,readOnly,reviewOnly:readOnly}
    })
}
let activeManifest
function checkMigration(firstWrite=1) {
  const marker = JSON.parse(readFileSync(join(home,'active-profile.json')))
  assert.match(marker.generation_id,/^[0-9a-f]{32}$/)
  assert.equal(marker.sandbox,true)
  activeManifest ??= marker
  assert.deepEqual(marker,activeManifest)
  database=join(home,'v3',marker.generation_id,'ion.sqlite3')
  assert.deepEqual(query('PRAGMA user_version'),[{user_version:3}])
  assert.deepEqual(query('PRAGMA integrity_check'),[{integrity_check:'ok'}])
  assert.deepEqual(query('PRAGMA foreign_key_check'),[])
  assert.deepEqual(query('SELECT generation_id,first_write_revision FROM profile'),[{generation_id:marker.generation_id,first_write_revision:firstWrite}])
  assert.deepEqual(query('SELECT source_kind FROM profile'),[{source_kind:sqlite ? 'sqlite'+sqlite : 'electron'}])
  assert.deepEqual(readFileSync(sourcePath),original)
  assert.ok(!readdirSync(home).includes('v2'))
}
// Only the private migrated fixture can enter this branch. Keep a descriptor
// through the refusal so cleanup restores the same directory even on timeout.
async function deniedSave(cmd,args,options) {
  const child = spawn(cmd,args,{...options,stdio:['pipe','pipe','inherit']})
  const exited = once(child,'close')
  let dir, before, denied = false
  child.stdin.on('error',()=>child.kill('SIGKILL'))
  const snapshot = () => [database,join(home,'revision.witness')].map(file=>readFileSync(file))
  try {
    for await (const phase of createInterface({input:child.stdout})) {
      if (phase!=='pending' && phase!=='denied') continue
      if (denyReply) {
        const deadline = Date.now()+10000
        while (!existsSync(deliveries) || !readFileSync(deliveries,'utf8').includes('chief')) {
          assert.ok(Date.now()<deadline,'Missing scripted Chief')
          await new Promise(resolve=>setTimeout(resolve,25))
        }
        checkMigration()
        assert.deepEqual(query('SELECT phase FROM turns'),[{phase:'running'}])
        assert.deepEqual(readFileSync(deliveries,'utf8').trim().split('\n'),['router','chief'])
      } else {
        checkMigration(null)
        assert.ok(!existsSync(deliveries))
      }
      assert.ok(!existsSync(database+'-journal'))
      if (phase==='pending') {
        assert.equal(dir,undefined)
        before = snapshot()
        const path = join(home,'v3',activeManifest.generation_id)
        assert.equal(realpathSync(path),path)
        dir = openSync(path,constants.O_DIRECTORY | constants.O_NOFOLLOW)
        assert.equal(fstatSync(dir).mode & 0o777,0o700)
        fchmodSync(dir,0o500)
        denied = true
        assert.throws(()=>accessSync(path,constants.W_OK),{code:'EACCES'})
        if (denyReply) writeFileSync(join(out,'release-reply'),'')
      } else {
        assert.ok(denied)
        assert.ok(snapshot().every((file,i)=>file.equals(before[i])),'Denied admission modified history')
        fchmodSync(dir,0o700)
        denied = false
        console.log('Denied write preserved database and witness bytes without additional requests')
      }
      child.stdin.write('+')
    }
    assert.deepEqual(await exited,[0,null])
    assert.ok(before && !denied,'Incomplete permission probe')
  } finally {
    if (child.exitCode===null && !child.signalCode) child.kill('SIGKILL')
    if (dir!==undefined) {
      if (denied) fchmodSync(dir,0o700)
      closeSync(dir)
    }
  }
}
if (singleSend) {
  const read = state => JSON.parse(readFileSync(join(out,state+'.json'),'utf8'))
  try {
    await launch(mode,true)
    const {task,clientOperationId} = read(mode==='denied-save' ? 'completed' : 'pending')
    if (mode==='renderer') assert.ok(read('reloaded').task===task)
    for (const state of ['completed','history']) {
      if (state==='history') launch('history',true)
      checkMigration()
      const receipts = query('SELECT task_id,client_operation_id,turn_id FROM submissions')
      assert.equal(receipts.length,1)
      assert.ok(receipts[0].client_operation_id===clientOperationId && receipts[0].task_id===task && read(state).task===task)
      const turns = query('SELECT task_id,turn_id,prompt,outcome FROM turns')
      assert.equal(turns.length,1)
      assert.ok(turns[0].task_id===task && turns[0].turn_id===receipts[0].turn_id &&
        turns[0].prompt==='Count the archives' && turns[0].outcome==='done')
      assert.deepEqual(query('SELECT count(*) AS n FROM tasks'),[{n:1}])
      if (denyReply) {
        assert.deepEqual(query("SELECT payload->>'$.text' AS answer FROM turn_events WHERE kind='message'"),[{answer:'Counted archives'}])
        assert.equal(read('denied').task,task)
      }
      assert.ok(!readFileSync(database).includes(denyReply ? 'Unsent follow-up' : 'Unsent edit'))
      assert.deepEqual(readFileSync(deliveries,'utf8').trim().split('\n'),['router','chief'])
    }
  } finally {
    for (const state of ['pending','reloaded','denied','completed','history']) rmSync(join(out,state+'.json'),{force:true})
  }
  console.log('Verified '+mode+', one receipt and delivery, and cold reopen without resubmission.')
  process.exit(0)
}
if (mode==='live-memory') {
  const {verifyMemory} = await import('./visual-oracle/live-memory.mjs')
  verifyMemory({launch,query,out})
  process.exit(0)
}
if (mode==='memory') {
  const log = join(out,'memory-events')
  const capability = 'auth:accountProbe?{status:{}}:undefined'
  const marker = "  if (method==='initialize') {"
  const agent = readFileSync(fixture,'utf8')
  assert.ok(agent.includes(marker) && agent.includes(capability))
  fixture = join(out,'memory-agent.mjs')
  writeFileSync(fixture,agent.replace(capability,'auth:{status:{}}').replace(marker,()=>`
  const record = label => appendFileSync(${JSON.stringify(log)},label+'\\n',{mode:0o600})
  if (method==='auth/status') {
    record('verified')
    reply({state:'authenticated',accounts:[{active:true,email:'memory@example.invalid'}]})
    continue
  }
  if (method==='session/prompt') {
    const text = p.prompt.map(part=>part.text).join('\\n')
    const worker = text.includes('\\nAssignment:\\n')
    const note = text.includes('Project root contains package-lock.json (npm lockfile).')
    if (note && !worker) record('wrong-recipient')
    if (worker) record(note?'with-note':'without-note')
  }
`+marker),{mode:0o700})
  writeFileSync(join(project,'package-lock.json'),'{"name":"northstar","lockfileVersion":3,"packages":{}}\n')
  script = resolve('tools/visual-oracle/memory.js')
  const phases = ['memory','memory-reopen','memory-forgotten']
  for (const [index,phase] of phases.entries()) {
    if (phase==='memory-reopen') {
      const accountA = readFileSync(fixture,'utf8')
      const before = query('SELECT mode,scope_key FROM memory_settings')
      writeFileSync(fixture,accountA.replace('memory@example.invalid','alternate@example.invalid'))
      launch('memory-account',true)
      assert.deepEqual(query('SELECT mode,scope_key FROM memory_settings'),before)
      writeFileSync(fixture,accountA)
    }
    launch(phase,phase!=='memory')
    accessSync(join(out,phase+'.png'))
    assert.deepEqual(query('PRAGMA user_version'),[{user_version:4}])
    assert.deepEqual(query('SELECT mode FROM memory_settings'),[{mode:index===1?'saved':'auto'}])
    const notes = query(`SELECT fact_key,content LIKE '%npm%' AS npm,source_job IN
      (SELECT job_id FROM jobs WHERE actor_key='engineering' AND status='done') AS linked FROM department_memory`)
    assert.deepEqual(notes,phase==='memory'?[{fact_key:'project.packages',npm:1,linked:1}]:[])
    assert.deepEqual(query('SELECT fact_key FROM forgotten_facts'),index?[{fact_key:'project.packages'}]:[])
    const events = readFileSync(log,'utf8').trim().split('\n')
    assert.ok(events.includes('verified'))
    const count = [1,3,4][index]
    assert.deepEqual(events.filter(e=>e!=='verified'),['without-note','without-note','with-note','without-note'].slice(0,count))
    assert.deepEqual(query('SELECT count(*) AS n FROM submissions'),[{n:count}])
    assert.deepEqual(query("SELECT count(*) AS n FROM jobs WHERE actor_key='engineering' AND status='done'"),[{n:count}])
  }
  console.log('Verified 200 notes, account change prompt, skipped request, new chat reuse, saved-only mode and cold forgetting.')
  process.exit(0)
}
if (mode==='account') {
  // Instrument only a disposable copy. Log event labels, never identities or prompt text.
  const log = join(out,'account-events')
  const agent = readFileSync(fixture,'utf8')
  const marker = "  if (method==='initialize') {"
  const capability = 'auth:accountProbe?{status:{}}:undefined'
  assert.ok(agent.includes(marker) && agent.includes(capability))
  fixture = join(out,'account-agent.mjs')
  writeFileSync(fixture,agent.replace(capability,'auth:{status:{}}').replace(marker,()=>`
  const log = ${JSON.stringify(log)}
  const record = label => appendFileSync(log,label+'\\n',{mode:0o600})
  const switched = existsSync(log) && readFileSync(log,'utf8').includes('answer')
  if (method==='auth/status') {
    record(switched?'changed':'original')
    reply({state:'authenticated',accounts:[{active:true,email:(switched?'b':'a')+'@example.invalid'}]})
    continue
  }
  if (method==='session/load' || method==='session/resume') record('reuse')
  if (method==='session/prompt') {
    const route = p.prompt.some(part=>part.text?.startsWith('ION_ROUTE'))
    record(switched?'unexpected':route?'route':'answer')
  }
`+marker),{mode:0o700})
  script = resolve('tools/visual-oracle/account.js')
  const events = () => readFileSync(log,'utf8').trim().split('\n')
  for (const phase of ['initial','cold','cold-2']) {
    const dir = join(out,phase)
    mkdirSync(dir,{mode:0o700})
    const cold = phase!=='initial'
    launch(cold?'account':'history',cold,dir)
    checkMigration()
    for (const name of cold?['refused','empty']:['history']) accessSync(join(dir,name+'.png'))
    assert.deepEqual(query("SELECT outcome,reason_code FROM turns WHERE task_id='archive' ORDER BY seq"),[
      {outcome:'done',reason_code:null},{outcome:'done',reason_code:null},
      {outcome:'failed',reason_code:'account_unverified'}
    ])
    assert.deepEqual(query('SELECT count(*) AS n FROM submissions'),[{n:2}])
    assert.deepEqual(events(),['route','original','answer','changed'])
  }
  console.log('Verified account refusal, two cold reopens and keyboard Start empty without delivery')
  process.exit(0)
}
let restartScript=resolve('tools/visual-oracle/restart.js')
if (migrate && mode==='smoke') {
  const probe = readFileSync(restartScript,'utf8').replace('const imported = false','const imported = true')
  assert.ok(probe.includes('const imported = true'))
  restartScript=join(out,'restart.js')
  writeFileSync(restartScript,probe)
  const before=join(out,'before')
  mkdirSync(before)
  const smokeScript=script
  script=restartScript
  launch('history',false,before)
  checkMigration(null)
  assert.deepEqual(query('SELECT revision FROM profile'),[{revision:0}])
  assert.deepEqual(query('SELECT * FROM submissions'),[])
  script=smokeScript
}
if (interrupt) {
  const workspace = () => readdirSync(project).sort().map(name=>[name,readFileSync(join(project,name))])
  const originalFiles = workspace()
  assert.throws(()=>launch('live-team'),error=>error.status===cuts.get(interrupt))
  checkMigration()
  const turns = rows('turns'), jobs = rows('jobs')
  const operations = () => query('SELECT operation_id,turn_id,state,result FROM operations')
  const receipts = () => query('SELECT * FROM submissions')
  const before = operations(), saved = receipts()
  assert.deepEqual([turns.length,jobs.length,before.length,saved.length],[1,2,1,1])
  const [turn] = turns, [op] = before, [receipt] = saved
  assert.equal(turn.prompt,workload.prompt)
  assert.ok(turn.id===op.turn_id && turn.id===receipt.turn_id && !turn.status)
  const committed = interrupt==='reply'
  assert.equal(op.state,committed?'succeeded':interrupt==='claim'?'admitted':'running')
  assert.ok(workload.teams.every(team=>jobs.some(job=>job.readOnly && job.department?.name===team.department && job.name===team.name)))
  if (committed) {
    assert.deepEqual(JSON.parse(op.result),{version:1,kind:'dispatch',jobIds:jobs.map(job=>job.id),status:'succeeded'})
    for (const team of workload.teams) {
      const job = jobs.find(job=>job.name===team.name)
      assert.equal(job.status,'done')
      assert.equal(job.text.trim().replace(/^`(.*)`$/,'$1'),team.report)
    }
  } else {
    assert.equal(op.result,null)
    assert.ok(jobs.every(job=>!job.text && (job.status==='queued' || (interrupt==='result' && job.status==='running'))))
    if (interrupt==='result') assert.ok(jobs.some(job=>job.status==='running'))
  }
  const retry = {project:'northstar',clientOperationId:receipt.client_operation_id,prompt:turn.prompt,
    mentions:turn.departmentMentions,model:'gpt-6.3-astra',effort:'low',access:query('SELECT access FROM turns')[0].access}
  const revision = () => query('SELECT revision FROM profile')[0].revision
  const expectedRevision = revision()+1
  for (let i=0;i<2;i++) {
    recoveryProbe('--verify-recovery',{phase:'interrupted',task_id:receipt.task_id,retry})
    assert.equal(revision(),expectedRevision)
    assert.deepEqual(receipts(),saved)
    const [recovered] = operations()
    if (interrupt==='claim') {
      assert.deepEqual(operations(),[{...op,state:'cancelled',result:recovered.result}])
      assert.deepEqual(JSON.parse(recovered.result),{version:1,kind:'dispatch',jobIds:jobs.map(job=>job.id),status:'cancelled'})
    } else assert.deepEqual(operations(),committed?before:[{...op,state:'unknown'}])
    assert.deepEqual(rows('turns'),[{...turn,status:'stopped'}])
    assert.deepEqual(rows('jobs').map(j=>[j.id,j.status,j.text]),jobs.map(j=>[j.id,committed?'done':'stopped',j.text]))
    assert.deepEqual(workspace(),originalFiles)
    checkMigration()
  }
  if (committed || interrupt==='claim') await verifyRecovery()
  console.log('Verified live '+interrupt+' interruption, one receipt, two offline opens and unchanged inputs')
  process.exit(0)
}
function verifyPaging(dir) {
  checkMigration(null)
  assert.deepEqual(query('SELECT revision FROM profile'),[{revision:0}])
  const report = JSON.parse(readFileSync(join(dir,'paging.json'),'utf8'))
  assert.equal(report.active,skew ? 55 : 54)
  if (skew) {
    assert.deepEqual(query("SELECT count(*) AS n FROM turns WHERE task_id='skew'"),[{n:10000}])
    assert.deepEqual(report.skew.pages,[10,10])
    assert.deepEqual(report.skew.articles,[10,20])
    for (const ms of [report.skew.firstPageMs,report.skew.nextPageMs,report.skew.rareSearchMs])
      assert.ok(Number.isFinite(ms) && ms>=0)
  }
  const {peakRssBytes,startToWebViewHandleMs,startToProbeEndMs,probeMs} = report.nativeHost
  assert.ok(Number.isSafeInteger(peakRssBytes) && peakRssBytes>0)
  assert.ok([startToWebViewHandleMs,startToProbeEndMs,probeMs].every(n=>Number.isFinite(n) && n>0))
  // The host interval includes the capture driver's delay before the probe.
  assert.ok(startToProbeEndMs>=startToWebViewHandleMs+probeMs)
  return report
}
launch(department || (streaming || team || mode==='paging' ? mode : '1'))
if (mode==='paging') {
  console.log(skew ? 'Verified history pages on initial import' : 'Verified history pages',verifyPaging(out))
  if (skew) {
    const marker = join(home,'active-profile.json')
    const originalMarker = readFileSync(marker)
    const dir = join(out,'reopen')
    mkdirSync(dir,{mode:0o700})
    launch('paging',true,dir)
    const report = verifyPaging(dir)
    assert.deepEqual(readFileSync(marker),originalMarker)
    console.log('Verified history pages on cold process reopen',report)
  }
  process.exit(0)
}
if (migrate) checkMigration()
if (department || team) {
  const report = name => JSON.parse(readFileSync(join(out,name+'.json'),'utf8'))
  if (team) {
    const {verify}=await import('./visual-oracle/team-workload.mjs')
    const result=report('live-team')
    verify(result,rows('turns')[0],rows('jobs'))
    await verifyRecovery()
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
  const restart = temporary ? 'temporary-department-restart' : live ? 'live-department-restart' : 'department-restart'
  launch(restart,true)
  assert.deepEqual(report(restart),created)
  if (v3) {
    const groups=query('SELECT department_id AS id,name FROM departments ORDER BY name')
    const members=query('SELECT name,member_id AS id, department_id AS dept FROM members WHERE department_id IS NOT NULL ORDER BY name')
    const expectedGroups=[{id:created.departmentId,name:temporary?'Localization':'Performance'}]
    const expectedMembers=(temporary ? created.members : [[created.member,created.botId]]).map(([name,id])=>({name,id,dept:created.departmentId}))
    if (!live) {
      assert.equal(groups[0].name,'Delivery')
      expectedGroups.unshift(groups[0])
      expectedMembers.unshift({name:'Design',id:'design',dept:groups[0].id},{name:'Engineering',id:'engineering',dept:groups[0].id})
      expectedMembers.push({name:'QA',id:'qa',dept:groups[0].id})
    }
    assert.deepEqual(groups,expectedGroups)
    assert.deepEqual(members,expectedMembers)
  }
  console.log('Passed',department,'and cold restart',created)
  process.exit(0)
}
if (liveStream) {
  await verifyRecovery()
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
    const matches=rows('jobs').filter(j=>j.status==='done' && j.botId==='engineering' && j.readOnly===true)
    assert.equal(matches.length,1,'Expected one completed read-only Engineering assignment')
    console.log('Passed live schedule and Engineering dispatch')
  } else {
    const {verify} = await import('./visual-oracle/challenge.mjs')
    console.log('Passed live stock ledger:',verify(project),'sandboxed checks')
  }
  process.exit(0)
}
if (live) {
  for (const step of ['live-chat','live-dispatch']) accessSync(join(out,step+'.png'))
  if (migrate) {
    assert.deepEqual(rows('turns').map(t=>t.status),['done','done'])
    assert.deepEqual(rows('jobs').map(j=>[j.botId,j.status,j.readOnly,j.text.includes('olive-48391')]),
      [['engineering','done',true,true]])
  }
  await verifyRecovery()
  console.log('Passed live Codex chat and Engineering file read.')
  process.exit(0)
}
if (smoke) {
  for (const step of ['chat','stop','permission','denied','dispatch','history']) accessSync(join(out,step+'.png'))
  if (v3) {
    const turns=rows('turns'), jobs=rows('jobs')
    if (migrate) assert.equal(turns.find(t=>t.id==='baseline')?.status,'done')
    assert.equal(turns.length,migrate ? 5 : 4)
    assert.deepEqual(Object.fromEntries(turns.map(t=>[t.prompt,t.status])),{
      ...(migrate ? {'Original history':'done'} : {}),
      'Count the archives':'done','Test stop':'stopped','Test approval':'done','@Engineering Test dispatch':'done'
    })
    assert.equal(jobs.length,1)
    assert.deepEqual([jobs[0].botId,jobs[0].status,jobs[0].text],['engineering','done','Counted archives'])
    const checkRetry = () => {
      const receipts=query(`SELECT t.turn_id FROM turns t JOIN submissions s USING(task_id,turn_id)
        WHERE t.prompt='Count the archives'`)
      assert.equal(receipts.length,1)
      assert.deepEqual(query('SELECT count(*) AS total FROM submissions'),[{total:4}])
      assert.deepEqual(query("SELECT turn_id FROM submissions WHERE turn_id='baseline'"),[])
      assert.deepEqual(query('SELECT tool_name,state,result IS NOT NULL AS saved FROM operations'),
        [{tool_name:'ion_dispatch',state:'succeeded',saved:1}])
      assert.deepEqual(readFileSync(deliveries,'utf8').trim().split('\n'),['router','chief'])
    }
    checkRetry()
    const restart=join(out,'restart')
    mkdirSync(restart)
    script=restartScript
    launch('1',true,restart)
    if (migrate) checkMigration()
    assert.deepEqual(rows('turns'),turns)
    assert.deepEqual(rows('jobs'),jobs)
    checkRetry()
    console.log('Passed lost acknowledgement, retry, newer draft and cold v3 restart checks.')
  }
  await verifyRecovery()
  console.log('Passed native chat, stop, permission, denial, Engineering dispatch and chat history.')
  process.exit(0)
}
const results = {}
for (const name of readdirSync(baseline).filter(f=>f.endsWith('.png')).map(f=>f.slice(0,-4))) {
  results[name] = JSON.parse(execFileSync(diff,[join(baseline,name+'.png'),join(out,name+'.png'),join(out,name+'-diff.png')]))
}
writeFileSync(join(out,'results.json'),JSON.stringify(results,null,2)+'\n')
console.table(results)
