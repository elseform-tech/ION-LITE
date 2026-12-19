import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, readFile, realpath, rm, rmdir, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setImmediate } from 'node:timers/promises'
import { Codex } from './codex.mjs'

test('desktop history, nested writers and partial department failures', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-server-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home, { recursive: true, force: true })
  })
  t.mock.method(Codex.prototype, 'run', async ({ onThread, onTool, prompt, signal }) => {
    onThread('saved-thread')
    if (!onTool) throw Error('worker failed')
    if (prompt.endsWith('ordinary conversation')) return 'Direct answer'
    if (prompt.endsWith('hold')) await new Promise(resolve => signal.addEventListener('abort', resolve))
    else await onTool('dispatch', { assignments: [{ botId: 'qa', prompt: 'check' }] })
    return 'report'
  })
  const { state, update, shutdown, busy } = await import('./server.mjs')
  const projects = () => JSON.parse(state().body)
  assert.deepEqual(projects(), [])
  const { etag } = state()
  assert.match(etag, /^"\d+"$/)
  assert.equal(state(etag).body, undefined)
  const cwd = join(home, 'project')
  await mkdir(join(cwd, 'child'), { recursive: true })
  const parent = update('/api/project', { cwd })
  const child = update('/api/project', { cwd: join(cwd, 'child') })
  assert.ok(state(etag).body)
  const full = { project: parent, prompt: 'hold', access: 'full' }
  assert.throws(() => update('/api/turn', { ...full, access: 'invalid' }), /Unknown access/)
  update('/api/bot', { project: child, id: 'qa', remove: true })
  assert.ok(!projects()[1].bots.some(b => b.reviewer))
  update('/api/bot', { project: child, name: 'Test', kind: 'design', role: 'Check work', reviewer: true })
  assert.ok(update('/api/turn', { ...full, project: child }))
  await shutdown()
  const file = join(home, 'projects.json')
  const disk = async () => JSON.parse(await readFile(file, 'utf8'))
  const write = project => update('/api/turn', { project, prompt: 'hold' })
  await mkdir(file + '.tmp')
  assert.throws(() => write(parent), /Could not save/)
  assert.match(state().saveError, /Could not save/)
  assert.equal(projects()[0].tasks.length, 0)
  assert.equal(busy(), false)
  await rmdir(file + '.tmp')
  for (const [first, second] of [[parent, child], [child, parent]]) {
    assert.ok(write(first))
    assert.equal(busy(), true)
    assert.equal(state().saveError, undefined)
    await setImmediate()
    const task = (await disk()).find(p => p.id === first).tasks[0]
    assert.equal(task.turns[0].access, 'approval')
    assert.equal(task.threads.chief, 'saved-thread')
    assert.throws(() => write(second), /parent or child/)
    update('/api/stop', { project: first, turn: task.turns[0].id })
    await setImmediate()
    assert.equal(busy(), false)
  }
  await writeFile(join(home,'regressions.json'),'{bad')
  update('/api/turn', { project: parent, prompt: 'ordinary conversation' })
  await setImmediate()
  const direct = projects()[0].tasks[0].turns[0]
  assert.equal(direct.status,'done')
  assert.equal(direct.checksUnavailable,true)
  assert.equal(direct.quality,undefined)
  await rm(join(home,'regressions.json'))
  update('/api/turn', { project: parent, prompt: 'review' })
  await setImmediate()
  assert.equal(projects()[0].tasks[0].turns[0].status, 'partial')
  assert.equal(projects()[0].tasks[0].threads, undefined)
  write(parent)
  await setImmediate()
  await mkdir(file + '.tmp')
  update('/api/stop', { project: parent, turn: projects()[0].tasks[0].turns[0].id })
  await setImmediate()
  assert.match(projects()[0].tasks[0].turns[0].error, /Could not save/)
  await rmdir(file + '.tmp')
  update('/api/turn', full)
  await setImmediate()
  assert.equal((await disk())[0].tasks[0].turns[0].access, 'full')
  const interrupted = await disk()
  await shutdown()
  assert.equal(busy(), false)
  assert.equal((await disk())[0].tasks[0].turns[0].status, 'stopped')
  interrupted[0].tasks[0].turns[0].jobs.push({status:'queued'})
  interrupted[0].tasks[0].turns[0].activity = [{ id:'tool', status:'inProgress' }]
  await writeFile(file, JSON.stringify(interrupted))
  await import('./server.mjs?restart')
  assert.equal((await disk())[0].tasks[0].turns[0].jobs[0].status, 'stopped')
  assert.equal((await disk())[0].tasks[0].turns[0].activity[0].status, 'stopped')
  assert.equal((await disk())[0].tasks[0].turns[0].status, 'stopped')
})

test('bot overrides persist independently, validate together and can be cleared offline', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-models-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home, { recursive:true, force:true })
  })
  const { update, state } = await import('./server.mjs?models')
  const project = update('/api/project', { cwd: home })
  const bot = () => JSON.parse(state().body)[0].bots[0]
  const runtime = { models: [{ id:'fast', efforts:['low'] }, { id:'deep', efforts:['high'] }] }
  const edit = (values, catalog = runtime) => update('/api/bot', {
    project, id:bot().id, name:bot().name, kind:bot().kind, role:bot().role, ...values,
  }, catalog)
  edit({ model:'fast' })
  assert.equal(bot().model,'fast')
  assert.throws(() => edit({ effort:'high' }), /compatible/)
  assert.throws(() => edit({ model:'missing' }), /available/)
  assert.throws(() => edit({ effort:null }))
  edit({ effort:'low' })
  edit({ role:'New role', model:'fast', effort:'low' }, {})
  assert.equal(bot().role,'New role')
  assert.throws(() => edit({ model:'deep' }, {}), /Connect/)
  edit({ model:'' }, {})
  assert.equal(bot().model,undefined)
  assert.equal(bot().effort,'low')
  edit({ effort:'high' })
  assert.throws(() => edit({ effort:'unknown' }), /compatible/)
  edit({ model:'deep' })
  edit({ effort:'' }, {})
  const saved = JSON.parse(await readFile(join(home, 'projects.json'), 'utf8'))[0].bots[0]
  assert.equal(saved.model,'deep')
  assert.ok(!('effort' in saved))
  edit({ model:'' }, {})
  assert.equal(bot().model,undefined)
})

test('explicit mentions bind to current roster IDs, validate overrides and preserve full confirmation', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-mentions-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home, { recursive:true, force:true })
  })
  t.mock.method(Codex.prototype, 'run', async () => 'No delegation')
  const { update, state, shutdown } = await import('./server.mjs?mentions')
  const project = update('/api/project', { cwd: home })
  const current = () => JSON.parse(state().body)[0]
  const send = (prompt, mentions) => update('/api/turn', {project, prompt, mentions, access:'full'})
  const edit = changes => update('/api/bot', {project, name:'QA Lab', kind:'qa', role:'Verify', ...changes},
    {models:[{id:'pinned', efforts:['low']}]})
  edit({})
  const lab = current().bots.at(-1)
  const selected = [{id:lab.id, name:lab.name}]
  assert.throws(() => send('@Missing do this'), /not on this team/)
  assert.throws(() => send('@QA', [{}]), /removed or renamed/)
  assert.throws(() => send('No mention', selected), /selected mention/)
  send('@QA Lab, ask @design. @QA Lab: review me@example.com and @scope/package. "@Missing" \x60@QA\x60\n> @Missing\n~~~js\n@Unknown\n~~~', selected)
  assert.deepEqual(current().tasks[0].turns[0].mentions, [...selected,{id:'design',name:'Design'}])
  await shutdown()
  edit({id:lab.id,name:'Renamed'})
  edit({model:'pinned'})
  assert.throws(() => send('@QA Lab', selected), /removed or renamed/)
  assert.throws(() => send('@QA Lab'), /unavailable/)
  update('/api/turn', {project,prompt:'@Design review'})
  await setImmediate()
  assert.equal(current().tasks[0].turns[0].status,'partial')
  for (const bot of current().bots) edit({id:bot.id,remove:true})
  send('Work')
  assert.equal(current().request.kind,'full')
  await shutdown()
})

test('department membership, current mentions and atomic temporary promotion on legacy projects', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-departments-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home, {recursive:true,force:true})
  })
  const file = join(home, 'projects.json')
  const project = 'p'
  const temporary = {id:'temp:ops',name:'Operations',description:'Operate',temporary:true}
  const job = {botId:'temp:one',name:'One',kind:'research',role:'Investigate',model:'old',effort:'low',
    temporary:true,department:temporary,status:'done'}
  const turn = {id:'turn',status:'done',jobs:[job,job,{...job,botId:'temp:two',name:'Two'}, {...job,temporary:false,name:'Skip'}]}
  const first = {id:'one',name:'Pinned',model:'gone',kind:'design',role:'Design'}
  const second = {id:'two',name:'Free',kind:'qa',role:'Test'}
  await writeFile(file,JSON.stringify([{id:project,cwd:await realpath(home),
    bots:[first,second],tasks:[{id:'task',turns:[turn]}]}]))
  const {update,state,shutdown} = await import('./server.mjs?departments')
  const read = () => JSON.parse(state().body)[0]
  const group = data => update('/api/department',{project,...data})
  const bot = data => update('/api/bot',{project,...second,...data})
  const send = (prompt,mentions) => update('/api/turn',{project,prompt,mentions,access:'full'})
  assert.deepEqual(read().departments,[])
  const id = group({name:'Quality Team',memberIds:['one']})
  assert.throws(()=>send('@Quality Team'),/available model/)
  assert.throws(()=>group({name:'pinned'}),/unique/)
  assert.throws(()=>bot({name:'QUALITY TEAM'}),/unique/)
  assert.throws(()=>bot({departmentId:'invalid'}),/not found/)
  bot({departmentId:id})
  const selected = [{id,name:'Quality Team'}]
  send('@Quality Team and @Free',selected)
  const sent = read().tasks[0].turns[0]
  assert.deepEqual(sent.departmentMentions,selected)
  assert.deepEqual(sent.mentions,[{id:'two',name:'Free'}])
  await shutdown()
  bot({departmentId:''})
  assert.equal(read().bots[1].departmentId,undefined)
  group({id,name:'Checks',memberIds:[]})
  assert.throws(()=>send('@Quality Team',selected),/renamed/)
  assert.throws(()=>send('@Checks'),/no members/)
  assert.throws(()=>group({id,name:'Edited',memberIds:['missing']}),/current team/)
  assert.equal(read().departments[0].name,'Checks')
  group({id,name:'Checks',memberIds:['two']})
  group({id,remove:true})
  assert.deepEqual(read().bots,[first,second])
  const promote = {turnId:turn.id,temporaryId:temporary.id,name:'Ops',description:'Scope'}
  assert.throws(()=>group({...promote,name:'Two'}),/unique/)
  assert.deepEqual(read().bots,[first,second])
  assert.deepEqual(read().departments,[])
  await mkdir(file+'.tmp')
  assert.throws(()=>group(promote),/Could not save/)
  assert.deepEqual(read().bots,[first,second])
  await rmdir(file+'.tmp')
  const saved = group(promote)
  assert.throws(()=>group({...promote,name:'Again'}),/already saved/)
  const history = JSON.parse(await readFile(file,'utf8'))[0]
  assert.equal(history.departments[0].sourceTurnId,turn.id)
  assert.equal(history.departments[0].sourceTemporaryId,temporary.id)
  assert.deepEqual(history.bots.slice(2).map(b=>b.name),['One','Two'])
  for (const b of history.bots.slice(2)) {
    assert.equal(b.departmentId,saved)
    assert.ok(!b.model && !b.effort && !b.reviewer && !b.id.startsWith('temp:'))
  }
  assert.deepEqual(history.tasks.at(-1).turns[0],turn)
})

test('chat metadata preserves legacy history, project scope and the active stream', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-history-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home,{recursive:true,force:true})
  })
  const file = join(home,'projects.json')
  const old = {id:'old',title:'Original',threads:{chief:'private'},turns:[{id:'one',status:'done',jobs:[],text:'history'}]}
  const cwd = await realpath(home)
  await writeFile(file,JSON.stringify([
    {id:'a',cwd,bots:[],tasks:[old]},
    {id:'b',cwd:join(cwd,'other'),bots:[],tasks:[]},
  ]))
  const {update,state,shutdown} = await import('./server.mjs?history')
  const chats = () => JSON.parse(state().body)[0].tasks
  const edit = changes => update('/api/chat',{project:'a',task:'old',...changes})
  const send = () => update('/api/turn',{project:'a',task:'old',prompt:'Continue',access:'full'})
  assert.throws(()=>edit({project:'b',pinned:true}),/not found/)
  for (const invalid of [{title:' '},{title:'x'.repeat(121)},{archived:1},{pinned:null},{remove:true}])
    assert.throws(()=>edit(invalid))
  await mkdir(file+'.tmp')
  assert.throws(()=>edit({title:'No',archived:true}),/Could not save/)
  assert.deepEqual(chats()[0],{id:'old',title:'Original',turns:old.turns})
  await rmdir(file+'.tmp')
  assert.equal(edit({title:'  Saved  ',pinned:true}), 'old')
  assert.equal(chats()[0].title,'Saved')
  assert.equal(chats()[0].pinned,true)
  edit({pinned:false})
  assert.equal(chats()[0].pinned,false)
  edit({pinned:true})
  const active = update('/api/turn',{project:'a',prompt:'Hold',access:'full'})
  const tag = state().etag
  assert.throws(()=>edit({task:active,archived:true}),/running/)
  edit({task:active,title:'In progress',pinned:true})
  edit({archived:true})
  assert.ok(Array.isArray(JSON.parse(state(tag).body)))
  assert.deepEqual(chats().map(c=>c.id),[active,'old'])
  assert.equal(chats()[1].pinned,false)
  assert.equal(chats()[1].archived,true)
  assert.throws(()=>edit({pinned:true}),/Restore/)
  await shutdown()
  assert.throws(send,/Restore/)
  const saved = JSON.parse(await readFile(file,'utf8'))[0].tasks
  assert.equal(saved[0].turns[0].status,'stopped')
  assert.equal(saved[0].title,'In progress')
  assert.deepEqual(saved[1],{...old,title:'Saved',archived:true,pinned:false})
  edit({archived:false})
  assert.equal(send(),'old')
  assert.equal(chats()[0].turns.length,2)
  await shutdown()
})

test('routing validates inherited settings, membership moves and temporary queued work', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-routing-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home,{recursive:true,force:true})
  })
  const {update,state,shutdown} = await import('./server.mjs?routing')
  const project = update('/api/project',{cwd:home})
  const read = () => JSON.parse(state().body)[0]
  const runtime = {model:'fast',effort:'low',models:[
    {id:'fast',efforts:['low'],defaultEffort:'low'}, {id:'deep',efforts:['high'],defaultEffort:'high'},
  ]}
  const route = values => update('/api/routing',{project,model:'',effort:'',...values},runtime)
  const departmentId = update('/api/department',{project,name:'Lab',memberIds:['engineering']})
  route({departmentId,model:'fast'})
  assert.throws(()=>route({botId:'engineering',effort:'high'}),/compatible/)
  assert.equal(read().bots[0].effort,undefined)
  route({botId:'engineering',model:'deep',effort:'high'})
  assert.throws(()=>route({botId:'engineering',departmentId}),/one agent/)
  assert.throws(()=>route({botId:'bad'}),/active turn/)
  assert.throws(()=>route({botId:'engineering',model:'gone'}),/available/)
  route({botId:'engineering'})
  assert.throws(()=>update('/api/turn',{project,prompt:'@Engineering hi'}),/unavailable/)
  assert.throws(()=>update('/api/turn',{project,prompt:'@Lab hi'}),/available model/)
  route({botId:'design',effort:'high'})
  assert.throws(()=>update('/api/bot',{project,...read().bots[1],departmentId},runtime),/compatible/)
  assert.throws(()=>update('/api/department',{project,id:departmentId,name:'Lab',memberIds:['design']},runtime),/compatible/)
  assert.equal(read().bots[0].departmentId,departmentId)
  assert.equal(read().bots[1].departmentId,undefined)
  await mkdir(join(home,'projects.json.tmp'))
  assert.throws(()=>route({departmentId,model:'deep'}),/Could not save/)
  assert.equal(read().departments[0].model,'fast')
  await rmdir(join(home,'projects.json.tmp'))
  const resume = Promise.withResolvers()
  t.mock.method(Codex.prototype,'run',async ({onTool,selectionOnly})=>{
    if (selectionOnly) return JSON.stringify({model:'fast',effort:'low',modelReason:'Small checks',effortReason:'Simple evidence',direct:false,reviewRequirement:'none'})
    if (!onTool) { await resume.promise; return 'checked' }
    await onTool('dispatch',{
      temporaryDepartment:{id:'temp:audio',name:'Audio',description:'Mix'},
      assignments:['mix','sound'].map((name,i)=>({
        botId:'temp:'+name,name,role:'Check '+name,roleReason:'Audio gap',departmentId:'temp:audio',prompt:'Inspect',reviewOnly:true,
        model:'fast',effort:'low',modelReason:'Small checks',effortReason:'Simple evidence',
        dependsOn:i ? ['temp:mix'] : [],
      })),
    })
    return 'done'
  })
  update('/api/turn',{project,prompt:'Check audio'},runtime)
  const turn = () => read().tasks[0].turns[0]
  const turnId = turn().id
  await setImmediate()
  assert.equal(turn().jobs.length,2,turn().error)
  assert.throws(()=>route({departmentId:'temp:audio',turnId:'other'}),/active turn/)
  assert.throws(()=>route({botId:'temp:missing',turnId}),/not found/)
  route({departmentId:'temp:audio',turnId,model:'deep',effort:'high'})
  assert.deepEqual(turn().jobs.map(j=>j.model),['fast','deep'])
  assert.throws(()=>route({botId:'temp:sound',turnId,effort:'low'}),/compatible/)
  assert.equal(turn().overrides['temp:sound'],undefined)
  route({botId:'temp:sound',turnId,model:'fast',effort:'low'})
  assert.deepEqual(turn().jobs.map(j=>j.model),['fast','fast'])
  route({botId:'temp:sound',turnId})
  assert.deepEqual(turn().jobs.map(j=>j.model),['fast','deep'])
  resume.resolve()
  await setImmediate()
  assert.equal(turn().status,'done')
  assert.throws(()=>route({departmentId:'temp:audio',turnId}),/active turn/)
  await shutdown()
})

test('project resources validate, persist and cap mentions before creating a turn', async t => {
  const home = await mkdtemp(join(tmpdir(), 'ion-resources-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  t.after(async () => {
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home, { recursive:true, force:true })
  })
  t.mock.method(Codex.prototype, 'run', async () => 'No delegation')
  const {update,state,shutdown,busy} = await import('./server.mjs?resources')
  const project = update('/api/project',{cwd:home})
  const read = () => JSON.parse(state().body)[0]
  const set = resources => update('/api/resources',{project,resources})
  const send = prompt => update('/api/turn',{project,prompt,access:'full'})
  send('Default')
  assert.deepEqual(read().tasks[0].turns[0].resources,{mode:'auto',maxAgents:12,parallel:6})
  await shutdown()
  for (const [mode,maxAgents,parallel] of [['lean',3,2],['balanced',6,3],['swarm',12,6]]) {
    set({mode})
    assert.deepEqual(read().resources,{mode,maxAgents,parallel})
  }
  set({mode:'auto',maxAgents:2})
  assert.deepEqual(read().resources,{mode:'auto',maxAgents:2,parallel:2})
  const single = {mode:'custom',maxAgents:1,parallel:1}
  set(single)
  for (const invalid of [undefined,null,{}, {mode:'other'}, {mode:'lean',parallel:3}, {mode:'custom'},
    {...single,maxAgents:0}, {...single,maxAgents:13}, {...single,maxAgents:'2'}, {...single,parallel:2},
    {mode:'auto',parallel:7}, {mode:'auto',parallel:1.5}, {mode:'auto',maxAgents:null}]) {
    assert.throws(() => set(invalid),/mode|limit/)
    assert.deepEqual(read().resources,single)
  }
  update('/api/department',{project,name:'Lab',memberIds:['engineering','research']})
  update('/api/department',{project,name:'Studio',memberIds:['design']})
  const before = read().tasks
  for (const prompt of ['@Engineering @Design','@Lab @Studio','@Lab @Design']) {
    assert.throws(() => send(prompt),/at least 2 agents/)
    assert.equal(busy(),false)
    assert.deepEqual(read().tasks,before)
  }
  send('@Engineering @Lab')
  set({mode:'balanced'})
  assert.deepEqual(read().tasks[0].turns[0].resources,single)
  await shutdown()
  const tmp = join(home,'projects.json.tmp')
  await mkdir(tmp)
  assert.throws(() => set(single),/Could not save/)
  assert.equal(read().resources.mode,'balanced')
  await rmdir(tmp)
  await shutdown()
  const reloaded = await import('./server.mjs?resources-reloaded')
  const saved = JSON.parse(reloaded.state().body)[0]
  assert.deepEqual(saved.resources,{mode:'balanced',maxAgents:6,parallel:3})
  assert.deepEqual(saved.tasks[0].turns[0].resources,single)
})
