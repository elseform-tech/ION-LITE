import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setImmediate } from 'node:timers/promises'
import { Codex } from './codex.mjs'

async function workspace(t, run) {
  const home = await mkdtemp(join(tmpdir(), 'ion-requests-'))
  const previous = process.env.ION_HOME
  process.env.ION_HOME = home
  let server
  t.after(async () => {
    await server?.shutdown()
    if (previous === undefined) delete process.env.ION_HOME
    else process.env.ION_HOME = previous
    await rm(home, { recursive:true, force:true })
  })
  t.mock.method(Codex.prototype, 'run', run)
  server = await import('./server.mjs?' + t.name)
  const { update, state } = server
  const project = update('/api/project', { cwd:home })
  const runtime = { model:'mock', effort:'low', executable:'unused' }
  return {
    state,
    start: (access, task) => update('/api/turn', { project, prompt:'Check', access, task }, runtime),
    decide: (id, decision, answers) => update('/api/decision', { project, id, decision, answers }),
    stop: turn => update('/api/stop', { project, turn }),
    current: () => JSON.parse(state().body)[0],
    history: () => readFile(join(home, 'projects.json'), 'utf8'),
  }
}

test('full access requires a grant for each task and stop expires a pending grant', async t => {
  let runs = 0
  const { start, current, decide, stop, history } = await workspace(t, async () => {
    runs++
    return 'Done'
  })
  const task = start('full')
  const first = current().request
  assert.equal(first.kind, 'full')
  assert.equal(runs, 0)
  decide(first.id, 'accept')
  await setImmediate()
  assert.equal(current().tasks[0].turns[0].grant, 'Allowed')
  start('full', task)
  await setImmediate()
  assert.equal(runs, 2)
  start('full')
  const second = current().request
  assert.throws(() => decide(first.id, 'accept'), /expired/)
  decide(second.id, 'decline')
  await setImmediate()
  assert.equal(current().tasks[0].turns[0].grant, 'Declined')
  start('full')
  const pending = current()
  stop(pending.tasks[0].turns[0].id)
  assert.throws(() => decide(pending.request.id, 'accept'), /expired/)
  await setImmediate()
  assert.equal(runs, 2)
  assert.equal(current().request, undefined)
  const [saved] = JSON.parse(await history())
  assert.deepEqual(saved.tasks.map(task => task.turns[0].status), ['stopped','stopped','done'])
})

test('queued command and questions preserve inputs and decisions without storing answers', async t => {
  let replies
  const { state, start, current, decide, history } = await workspace(t, async options => {
    const { onTool, approve, onActivity, onMessage, readOnly } = options
    if (onTool) await onTool('dispatch', { assignments:[{ botId:'engineering', prompt:'Inspect' }] })
    if (options.outputSchema) return JSON.stringify({summary:'Verified',evidence:'Checked',blockers:[],unverified:[],resolved:[],notes:[]})
    if (readOnly) return 'Report'
    onMessage({ phase:'commentary', text:'Inspecting' })
    onActivity({ id:'1', kind:'commandExecution', title:'Check', detail:'ls', status:'pending' })
    replies = await Promise.all([
      approve({ kind:'command', detail:'Mock only' }),
      approve({ kind:'question', questions:[{ id:'name', question:'Name?' }, { id:'key', question:'Key?', isSecret:true }] }),
    ])
    onActivity({ id:'1', status:'completed', decision:replies[0] ? 'accept' : 'decline' })
    return 'Finished'
  })
  start('approval')
  await setImmediate()
  const command = current().request
  assert.equal(command.kind, 'command')
  assert.equal(command.bot, 'Engineering')
  const { etag } = state()
  decide(command.id, 'decline')
  const delta = JSON.parse(state(etag).body)
  assert.equal(delta.updates[0].request.kind,'question')
  assert.equal(delta.updates[0].turn.id,current().tasks[0].turns[0].id)
  assert.equal(delta.updates[0].tasks,undefined)
  assert.throws(() => decide(command.id, 'accept'), /expired/)
  const question = current().request
  assert.equal(question.questions.length, 2)
  assert.throws(() => decide(question.id, 'accept'), /Answer/)
  const answers = { name:{ answers:['Example'] }, key:{ answers:['synthetic-secret'] } }
  assert.throws(() => decide(question.id, 'answer', { name:answers.name }), /each question/)
  decide(question.id, 'answer', answers)
  await setImmediate()
  assert.equal(replies[0], false)
  assert.deepEqual({ ...replies[1].answers }, answers)
  assert.equal(current().request, undefined)
  const raw = await history()
  assert.doesNotMatch(raw, /synthetic-secret|Example|Mock only/)
  const turn = JSON.parse(raw)[0].tasks[0].turns[0]
  assert.equal(turn.status, 'done')
  assert.equal(turn.model, 'mock')
  assert.equal(turn.effort, 'low')
  const [job] = turn.jobs
  assert.equal(job.text, 'Finished')
  assert.equal(job.messages[0].text, 'Inspecting')
  assert.equal(job.activity.length, 1)
  assert.equal(job.activity[0].title, 'Check')
  assert.equal(job.activity[0].decision, 'decline')
  assert.equal(job.activity[0].detail, 'ls')
  assert.ok(!('output' in job.activity[0]))
})

test('stop declines all outstanding questions and rejects late replies', async t => {
  let replies
  const { start, current, decide, stop } = await workspace(t, async ({ approve }) => {
    replies = await Promise.all(['one','two'].map(id =>
      approve({ kind:'question', questions:[{ id, question:id }] })))
    return 'Interrupted'
  })
  start('approval')
  await setImmediate()
  const { request, tasks } = current()
  assert.equal(request.questions[0].id, 'one')
  stop(tasks[0].turns[0].id)
  assert.equal(current().request, undefined)
  assert.throws(() => decide(request.id, 'answer', { one:{ answers:['late'] } }), /expired/)
  await setImmediate()
  assert.deepEqual(replies, [false,false])
  assert.equal(current().tasks[0].turns[0].status, 'stopped')
})

test('expiring a question exposes the next prompt and finishes interrupted activity', async t => {
  const controller = new AbortController()
  const { start, current, decide } = await workspace(t, async ({ approve, onActivity }) => {
    onActivity({ id:'cmd', status:'inProgress' })
    const first = approve({ kind:'question', questions:[], signal:controller.signal })
    const next = approve({ kind:'question', questions:[] })
    await Promise.all([first, next])
    throw Error('interrupted')
  })
  start('approval')
  await setImmediate()
  const expired = current().request.id
  controller.abort()
  const next = current().request.id
  assert.notEqual(expired, next)
  assert.throws(() => decide(expired, 'decline'), /expired/)
  decide(next, 'decline')
  await setImmediate()
  const record = current().tasks[0].turns[0].activity[0]
  assert.equal(record.status, 'stopped')
  assert.ok(record.endedAt)
})

test('unreadable review stays partial unless a fresh read-only check succeeds',async t=>{
  let retry=false
  const {start,current}=await workspace(t,async ({onTool,outputSchema})=>{
    if (onTool) {
      await onTool('dispatch',{assignments:[{botId:'engineering',prompt:'Build'}]})
      if (retry) await onTool('dispatch',{assignments:[{botId:'qa',prompt:'Check',reviewOnly:true}]})
    }
    if (outputSchema && retry && current().tasks[0].turns[0].jobs.length===3)
      return JSON.stringify({summary:'Verified',evidence:'Rechecked totals',blockers:[],notes:[],resolved:[],unverified:[]})
    return 'Done'
  })
  for (retry of [false,true]) {
    start('approval')
    await setImmediate()
    const turn=current().tasks[0].turns[0]
    assert.equal(turn.status,retry?'done':'partial')
    assert.equal(turn.jobs[1].status,'failed')
    assert.equal(turn.reviewState,retry?'pass':'incomplete')
  }
})
