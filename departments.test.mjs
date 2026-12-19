import test from 'node:test'
import assert from 'node:assert/strict'
import { runTurn } from './run.mjs'

const group = {id:'print', name:'Print', description:'Prepare printed materials'}
const temporaryDepartment = {id:'temp:audio', name:'Audio', description:'Master the soundtrack'}
const choice = {model:'local', effort:'low', modelReason:'Small fixture', effortReason:'Focused check'}
const read = botId => ({...choice, botId, reviewOnly:true, prompt:'Inspect the draft', roleReason:'Check the draft in this specialty'})
const specialists = ['Mix','Voice'].map(name => ({
  ...read('temp:' + name.toLowerCase()), name, role:'Assess the ' + name + ' track',
  departmentId:temporaryDepartment.id, roleReason:'Missing ' + name + ' expertise',
}))

async function simulate(plan, worker = () => 'Complete', departmentMentions = []) {
  const calls = []
  const bots = ['layout','ink','external'].map(id => ({
    id, name:id, kind:'custom', role:id, departmentId:id === 'external' ? undefined : group.id,
  }))
  const project = {cwd:process.cwd(), name:'Test', bots, departments:[{...group}]}
  const turn = {prompt:'Check draft materials', text:'', jobs:[], departmentMentions}
  await runTurn({project, turn, task:{threads:{}}, save() {},
    models:[{id:'local', efforts:['low'], defaultEffort:'low'}],
    codex:{async run(options) {
      if (options.onTool) {
        await plan(args => options.onTool('dispatch', args))
        return 'Finished'
      }
      calls.push(options)
      if (options.outputSchema?.properties?.evidence)
        return JSON.stringify({summary:'Verified', evidence:'Checked tracks', blockers:[], unverified:[], notes:[], resolved:[]})
      return worker(options, calls.length)
    }},
  })
  return {calls, turn, project}
}

test('two new specialists retain their temporary group on reuse without adding it to the project', async () => {
  const {turn, project} = await simulate(async send => {
    await send({temporaryDepartment, assignments:specialists})
    await send({assignments:[read(specialists[0].botId)]})
  })
  assert.equal(turn.jobs.length, 3)
  for (const job of turn.jobs) assert.deepEqual(job.department, {...temporaryDepartment, temporary:true})
  assert.deepEqual(project.departments, [group])
  assert.equal(project.bots.length, 3)
})

test('one new specialist cannot create a department, even alongside a permanent worker', async () => {
  const {calls,turn} = await simulate(send => assert.rejects(async () =>
    send({temporaryDepartment, assignments:[specialists[0],read('layout')]})))
  assert.ok(turn.dispatchError)
  assert.equal(calls.length, 0)
  assert.deepEqual(turn.jobs, [])
})

const mentions = [{id:group.id, name:group.name}]
test('a named group must participate before edits, including through independent review', async () => {
  const {turn} = await simulate(async send => {
    const assignments = [{...read('external'),reviewOnly:false}]
    await assert.rejects(async () => send({assignments,review:choice}), /Print/)
    await send({assignments,review:{...choice,botId:'ink'}})
  }, undefined, mentions)
  assert.deepEqual(turn.jobs.map(j => j.botId), ['external','ink'])
  assert.equal(turn.jobs[1].reviewState,'pass')
  assert.equal(turn.dispatchError,undefined)
})

test('temporary assignments cannot move permanent members or leave a rejected group behind', async () => {
  const {turn} = await simulate(async send => {
    const moved = {...read('ink'),departmentId:temporaryDepartment.id}
    await assert.rejects(async () => send({temporaryDepartment,assignments:[specialists[0],moved]}), /change departments/)
    await assert.rejects(async () => send({assignments:specialists}), /declared/)
    await send({temporaryDepartment,assignments:specialists})
  })
  assert.deepEqual(turn.jobs.map(j => j.name), ['Mix','Voice'])
  assert.equal(turn.dispatchError,undefined)
})

test('one successful member satisfies a department mention and keeps a historical snapshot', async () => {
  const {turn,project} = await simulate(send => send({assignments:[read('ink')]}), undefined, mentions)
  assert.equal(turn.jobs.length, 1)
  assert.ok(!turn.dispatchError)
  project.departments[0].name = 'Renamed'
  assert.deepEqual(turn.jobs[0].department, group)
})

test('an unrelated success cannot satisfy a failed department mention', async () => {
  const {turn} = await simulate(send => send({assignments:[read('layout'), read('external')]}),
    (_,index) => { if (index === 1) throw Error('Missing layout'); return 'Checked' }, mentions)
  assert.deepEqual(turn.jobs.map(j => j.status), ['failed','done'])
  assert.match(turn.dispatchError, /Print/)
})

test('bounded handoff goes to another member only, excluding failed reports', async () => {
  const {calls} = await simulate(async send => {
    for (const id of ['layout','layout','ink','external']) await send({assignments:[read(id)]})
  }, ({onText},index) => {
    if (index === 1) return 'proof-782 ' + 'x'.repeat(50000) + 'unbounded-tail'
    if (index === 2) { onText('failed-proof-449'); throw Error('No source') }
    return 'Complete'
  })
  assert.doesNotMatch(calls[1].prompt, /proof-782/)
  assert.match(calls[2].prompt, /proof-782/)
  assert.doesNotMatch(calls[2].prompt, /unbounded-tail|failed-proof-449/)
  assert.doesNotMatch(calls[3].prompt, /proof-782/)
})

test('an explicit dependency carries a department report exactly once', async () => {
  const {calls} = await simulate(send => send({assignments:[read('layout'), {...read('ink'), dependsOn:['layout']}]}),
    () => 'proof-827')
  assert.equal(calls[1].prompt.split('proof-827').length, 2)
})

test('grouped edits receive one independent read-only review outside the temporary group', async () => {
  const {turn,calls} = await simulate(send => send({temporaryDepartment,
    assignments:specialists.map(s => ({...s,reviewOnly:false})), review:{...choice,roleReason:'Check the finished mix'}}))
  const checks = turn.jobs.filter(j => j.review)
  assert.equal(checks.length, 1)
  assert.equal(checks[0].reviewState, 'pass')
  assert.ok(!specialists.some(s => s.botId === checks[0].botId))
  assert.notEqual(checks[0].department?.id, temporaryDepartment.id)
  assert.equal(calls.at(-1).readOnly, true)
})
