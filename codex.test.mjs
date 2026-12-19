import test from 'node:test'
import assert from 'node:assert/strict'
import { EventEmitter } from 'node:events'
import { PassThrough } from 'node:stream'
import { Codex } from './codex.mjs'

const cwd = process.cwd()
const tools = [{ name: 'worker', inputSchema: { type: 'object' } }]
const ids = { threadId: 't', turnId: 'u' }

function fake(handle, onClose = () => {}) {
  return new Codex((cmd, args) => {
    assert.deepEqual(args, ['app-server', '--enable', 'default_mode_request_user_input', '--disable', 'multi_agent', '--disable', 'multi_agent_v2'])
    const child = Object.assign(new EventEmitter(), {
      stdin: new PassThrough(), stdout: new PassThrough(), stderr: new PassThrough(),
    })
    const send = msg => child.stdout.write(JSON.stringify(msg) + '\n')
    child.stdin.on('finish', () => setImmediate(() => {
      onClose()
      child.emit('close', 0)
    }))
    child.stdin.on('data', data => queueMicrotask(() => {
      const msg = JSON.parse(data)
      handle(msg, send)
      if (msg.id === 1) send({ id: 1, result: {} })
      if (msg.id === 2) send({ id: 2, result: { thread: { id: 't' } } })
      if (msg.id === 3) send({ id: 3, result: { turn: { id: 'u' } } })
    }))
    return child
  })
}
const complete = status => ({ method: 'turn/completed', params: { ...ids, turn: { id: 'u', status } } })

test('starts isolated concurrent turns, handles tools and streams the final message', async () => {
  const codex = fake(({ id, params, result }, send) => {
    if (id === 2) assert.deepEqual(params.dynamicTools, tools)
    if (id === 3) {
      assert.equal(params.approvalPolicy, 'on-request')
      assert.ok(!('effort' in params) && !('model' in params))
      assert.deepEqual(params.sandboxPolicy, { type: 'workspaceWrite', writableRoots: [cwd], excludeSlashTmp:true, excludeTmpdirEnvVar:true, networkAccess:false })
      queueMicrotask(() => send({ id: 9, method: 'item/tool/call', params: { ...ids, tool: 'worker', arguments: { n: 1 } } }))
    }
    if (id === 9) {
      assert.deepEqual(result, { success: true, contentItems: [{ type: 'inputText', text: 'worker1' }] })
      for (const [itemId, delta] of [['a','draft'], ['b','o'], ['b','k']]) {
        send({ method: 'item/agentMessage/delta', params: { ...ids, itemId, delta } })
      }
      send(complete('completed'))
    }
  })
  await Promise.all([1, 2].map(async () => {
    const seen = []
    const result = await codex.run({ cwd, tools, prompt: 'go', onThread: id => seen.push(id),
      onText: text => seen.push(text), onTool: async (name, args) => name + args.n })
    assert.deepEqual(seen, ['t', 'draft', 'o', 'ok'])
    assert.equal(result, 'ok')
  }))
})

test('resumes read-only and propagates failed turns', async () => {
  const codex = fake(({ id, method, params }, send) => {
    if (id === 2) assert.equal(method, 'thread/resume')
    if (id === 3) {
      assert.equal(params.sandboxPolicy.type, 'readOnly')
      queueMicrotask(() => send(complete('failed')))
    }
  })
  await assert.rejects(codex.run({ cwd, threadId: 't', prompt: 'go', readOnly: true }), /failed/)
})

test('model and effort reach Codex when starting and resuming a worker', async () => {
  for (const threadId of [undefined, 't']) {
    const codex = fake(({id,params},send)=>{
      if (id===2 || id===3) assert.equal(params.model,'specialist')
      if (id===3) {
        assert.equal(params.effort,'high')
        queueMicrotask(()=>send(complete('completed')))
      }
    })
    await codex.run({cwd,threadId,prompt:'check',model:'specialist',effort:'high'})
  }
})

test('interrupts active turns', async () => {
  const controller = new AbortController()
  let interrupted = false
  const codex = fake(({ id, method }) => {
    if (id === 3) queueMicrotask(() => controller.abort())
    if (method === 'turn/interrupt') interrupted = true
  })
  await assert.rejects(codex.run({ cwd, prompt: 'go', signal: controller.signal }), { name: 'AbortError' })
  assert.ok(interrupted)
})

test('rejects stale tools on resume and uses the completed message without deltas', async () => {
  let called = false
  const codex = fake(({ id, result }, send) => {
    if (id === 3) queueMicrotask(() => send({ id: 8, method: 'item/tool/call', params: { ...ids, tool: 'worker' } }))
    if (id === 8) {
      assert.equal(result.success, false)
      send({ method: 'item/completed', params: { ...ids, item: { type: 'agentMessage', id: 'm', text: 'answer' } } })
      send(complete('completed'))
    }
  })
  assert.equal(await codex.run({ cwd, threadId: 't', prompt: 'go', onTool: () => { called = true } }), 'answer')
  assert.equal(called, false)
})

test('releases the previous writer before immediate resume', async () => {
  let closed = 0
  const run = fake(({ id }, send) => {
    if (id === 3) queueMicrotask(() => send(complete('completed')))
  }, () => closed++)
  await run.run({ cwd, prompt: 'first' })
  assert.equal(closed, 1)
  await run.run({ cwd, threadId: 't', prompt: 'again' })
  assert.equal(closed, 2)
})

test('rejects a project directory replaced with a symlink before launch', async t => {
  const { mkdtemp, realpath, mkdir, rmdir, symlink, rm } = await import('node:fs/promises')
  const { tmpdir } = await import('node:os')
  const root = await realpath(await mkdtemp(tmpdir() + '/ion-path-'))
  t.after(() => rm(root, { force: true, recursive: true }))
  const project = root + '/project'
  await mkdir(project)
  const saved = await realpath(project)
  await rmdir(project)
  await symlink(cwd, project, 'dir')
  const codex = new Codex(() => assert.fail('spawned'))
  await assert.rejects(codex.run({ cwd: saved }), /Project path changed/)
})

const command = { id: 8, method: 'item/commandExecution/requestApproval',
  params: { ...ids, itemId: 'cmd', command: 'touch report', cwd, reason: 'Write output' } }
const fileRequest = { id: 9, method: 'item/fileChange/requestApproval', params: { ...ids, itemId: 'patch' } }
const patch = { method: 'item/started', params: { ...ids, item: { id: 'patch', type: 'fileChange',
  changes: [{ path: 'report', kind: { type: 'update', move_path: 'result' }, diff: '+checked' }] } } }

test('thread and turn policies on start and resume, including read-only override', async () => {
  for (const threadId of [undefined, 't']) for (const [access, readOnly, policy, sandbox, type] of [
    [undefined, false, 'on-request', 'workspace-write', 'workspaceWrite'],
    ['full', false, 'never', 'danger-full-access', 'dangerFullAccess'],
    ['full', true, 'never', 'read-only', 'readOnly'],
  ]) {
    const codex = fake(({ id, params }, send) => {
      if (id === 2 || id === 3) {
        assert.equal(params.approvalPolicy, policy)
        assert.equal(params.approvalsReviewer, 'user')
      }
      if (id === 2) assert.equal(params.sandbox, sandbox)
      if (id === 3) {
        assert.equal(params.sandboxPolicy.type, type)
        queueMicrotask(() => send(complete('completed')))
      }
    })
    await codex.run({ cwd, threadId, access, readOnly, prompt: 'go' })
  }
})

test('a private edit session cannot resume, escalate or enable network access', async () => {
  let requests = 0
  const codex = fake(({id,params,result},send)=>{
    if (id===2) {
      assert.equal(params.ephemeral,true)
      assert.equal(params.approvalPolicy,'never')
      assert.equal(params.sandbox,'workspace-write')
      assert.deepEqual(params.config.mcp_servers,{})
      assert.equal(params.config['features.apps'],false)
    }
    if (id===3) {
      assert.equal(params.approvalPolicy,'never')
      assert.deepEqual(params.sandboxPolicy,{type:'workspaceWrite',writableRoots:[cwd],excludeSlashTmp:true,excludeTmpdirEnvVar:true,networkAccess:false})
      queueMicrotask(()=>send(command))
    }
    if (id===8) {
      assert.equal(result.decision,'decline')
      send(complete('completed'))
    }
  })
  const options = {cwd,prompt:'edit',isolated:true,approve:()=>{ requests++; return true }}
  await assert.rejects(codex.run({...options,threadId:'t'}),/fresh workspace/)
  await assert.rejects(codex.run({...options,access:'full'}),/fresh workspace/)
  await codex.run(options)
  assert.equal(requests,0)
})

test('one-time command and file approvals include exact scope', async () => {
  const requests = []
  const codex = fake(({ id, result }, send) => {
    if (id === 3) queueMicrotask(() => send(command))
    if (id === 8) {
      assert.deepEqual(result, { decision: 'accept' })
      send(patch)
      send(fileRequest)
    }
    if (id === 9) {
      assert.deepEqual(result, { decision: 'accept' })
      send(complete('completed'))
    }
  })
  await codex.run({ cwd, prompt: 'go', approve: async r => { requests.push(r); return true } })
  assert.deepEqual(requests.map(r => r.kind), ['command', 'fileChange'])
  assert.equal(requests[0].command, 'touch report')
  assert.equal(requests[0].cwd, cwd)
  assert.match(requests[0].detail, /Write output/)
  assert.ok(!requests[0].detail.includes(cwd) && !requests[0].detail.includes('touch report'))
  for (const part of [cwd + '/report', cwd + '/result', '+checked']) assert.ok(requests[1].detail.includes(part))
})

test('declines missing, stale, unsupported, denied and changed requests', async () => {
  for (const [request, approve, readOnly] of [
    [command], [command, () => false], [command, () => 'yes'], [command, () => true, true],
    [command, () => { throw Error('UI unavailable') }],
    [{ ...command, params: { ...command.params, turnId: 'stale' } }, () => true],
    [{ ...command, params: { ...command.params, kind: 'writeStdin' } }, () => true],
    [fileRequest, () => true],
    [{ ...fileRequest, params: { ...fileRequest.params, grantRoot: cwd } }, () => true],
  ]) {
    const codex = fake(({ id, result }, send) => {
      if (id === 3) queueMicrotask(() => {
        if (request.params.grantRoot) send(patch)
        send(request)
      })
      if (id === request.id) {
        assert.equal(result.decision, 'decline')
        send(complete('completed'))
      }
    })
    await codex.run({ cwd, prompt: 'go', approve, readOnly })
  }
})

test('a replaced patch invalidates an outstanding approval', async () => {
  const codex = fake(({ id, result }, send) => {
    if (id === 3) queueMicrotask(() => {
      send(patch)
      send(fileRequest)
      send({ method: 'item/fileChange/patchUpdated', params: { ...ids, itemId: 'patch', changes: [] } })
    })
    if (id === 9) {
      assert.equal(result.decision, 'decline')
      send(complete('completed'))
    }
  })
  await codex.run({ cwd, prompt: 'go', approve: async () => true })
})

test('abort closes an outstanding approval without accepting', async () => {
  const controller = new AbortController()
  const codex = fake(({ id }, send) => {
    if (id === 3) queueMicrotask(() => send(command))
    assert.notEqual(id, command.id)
  })
  await assert.rejects(codex.run({ cwd, prompt: 'go', signal: controller.signal,
    approve: () => { controller.abort(); return true } }), { name: 'AbortError' })
})

test('read-only questions return only requested answers and avoid recording secrets', async () => {
  const events = [], messages = []
  const codex = fake(({ id, params, result }, send) => {
    if (id === 3) {
      assert.equal(params.effort, 'high')
      assert.equal(params.model, 'example')
      assert.equal(params.approvalPolicy, 'never')
      queueMicrotask(() => send({ id: 21, method: 'item/tool/requestUserInput', params: {
        ...ids, itemId: 'q', questions: [{ id: 'key', isSecret: true, question: 'Enter code' }],
      } }))
    }
    if (id === 21) {
      assert.deepEqual(result, { answers: { key: { answers: ['private-value'] } } })
      for (const item of [
        { type: 'reasoning', id: 'r', text: 'hidden' },
        { type: 'agentMessage', id: 'a', text: 'private-value', phase: 'commentary' },
        { type: 'agentMessage', id: 'b', text: 'finished', phase: 'final_answer' },
      ]) send({ method: 'item/completed', params: { ...ids, item } })
      send(complete('completed'))
    }
  })
  const output = await codex.run({ cwd, readOnly: true, model: 'example', effort: 'high',
    approve: request => request.kind === 'question' && { answers: { key: { answers: ['private-value'] }, other: { answers: ['bad'] } } },
    onActivity: e => events.push(e), onMessage: m => messages.push(m) })
  assert.equal(output, 'finished')
  assert.deepEqual(messages.map(m => m.text), ['[redacted]'])
  assert.equal(events.at(-1).decision, 'answered')
  assert.doesNotMatch(JSON.stringify(events), /hidden|private-value/)
})

test('tool activity merges approval with completion, keeps only redacted inputs and metadata', async () => {
  const records = new Map()
  const item = { type: 'commandExecution', id: 'cmd', command: 'TOKEN=private-value', startedAtMs: 42 }
  const codex = fake(({ id }, send) => {
    if (id === 3) queueMicrotask(() => {
      send({ method: 'item/started', params: { ...ids, item } })
      send(command)
    })
    if (id === 8) {
      for (const entry of [
        { ...item, exitCode: 0, aggregatedOutput: 'hidden-output ' + 'x'.repeat(10000), completedAtMs: 55 },
        { type: 'mcpToolCall', id: 'm', server: 'local', tool: 'test', arguments: { password: 'private-value' }, error: 'hidden-error', result: 'hidden-result' },
        { type: 'webSearch', id: 'w', query: 'example', action: 'hidden-action' },
        { type: 'dynamicToolCall', id: 'tool', tool: 'dispatch', arguments: { note: 'x'.repeat(10000) }, contentItems: ['hidden-content'] },
        patch.params.item,
      ]) send({ method: 'item/completed', params: { ...ids, item: entry } })
      send(complete('completed'))
    }
  })
  await codex.run({ cwd, approve: () => true, onActivity: e => records.set(e.id, e) })
  const shell = records.get('cmd')
  assert.equal(shell.startedAt, 42)
  assert.equal(shell.endedAt, 55)
  assert.equal(shell.decision, 'accept')
  assert.equal(shell.exitCode, 0)
  assert.equal(records.get('tool').detail.length, 8192)
  assert.match(records.get('patch').detail, /report/)
  assert.equal(records.size, 5)
  for (const event of records.values()) assert.ok(!('output' in event))
  assert.doesNotMatch(JSON.stringify([...records]), /private-value|hidden-|\+checked/)
})

test('declined input returns empty answers, dispatch activity uses the call ID', async () => {
  const events = []
  const codex = fake(({ id, result }, send) => {
    if (id === 3) queueMicrotask(() => send({ id: 21, method: 'item/tool/requestUserInput',
      params: { ...ids, itemId: 'q', questions: [{ id: 'key', question: 'Choose' }] } }))
    if (id === 21) {
      assert.deepEqual(result, { answers: {} })
      send({ id: 22, method: 'item/tool/call', params: { ...ids, callId: 'call', tool: 'dispatch', arguments: {} } })
    }
    if (id === 22) send(complete('completed'))
  })
  await codex.run({ cwd, tools: [{ name: 'dispatch' }], approve: () => false,
    onTool: () => 'report', onActivity: e => events.push(e) })
  assert.equal(events[1].decision, 'declined')
  assert.deepEqual(events.slice(2).map(e => e.id), ['call', 'call'])
  assert.equal(events.at(-1).status, 'completed')
  assert.doesNotMatch(JSON.stringify(events), /report|"output"/)
})

test('server resolution dismisses pending prompts without a late reply', async () => {
  const events = []
  const signals = []
  const codex = fake(({ id }, send) => {
    if (id === 3) queueMicrotask(() => {
      send(command)
      send({ id: 21, method: 'item/tool/requestUserInput', params: {
        ...ids, itemId: 'q', questions: [{ id: 'key', question: 'Choose' }],
      } })
      for (const requestId of [command.id, 21]) send({ method:'serverRequest/resolved', params: { ...ids, requestId } })
      setImmediate(() => send(complete('completed')))
    })
    assert.ok(id !== command.id && id !== 21)
  })
  await codex.run({ cwd, approve: ({ signal }) => new Promise(resolve => {
    signals.push(signal)
    signal.addEventListener('abort', () => resolve(false))
  }), onActivity: e => events.push(e) })
  assert.deepEqual(signals.map(signal => signal.aborted), [true, true])
  assert.equal(events.at(-1).status, 'stopped')
})

test('progress remains separate and replays cannot replace a completed answer', async () => {
  const progress = [], stream = []
  const codex = fake(({ id }, send) => {
    if (id !== 3) return
    queueMicrotask(() => {
      const notify = (method, params) => send({ method, params: { ...ids, ...params } })
      const note = { type:'agentMessage', id:'a', phase:'commentary', text:'Checking' }
      const answer = { type:'agentMessage', id:'b', phase:'final_answer', text:'book' }
      notify('item/started', { item: note })
      notify('item/agentMessage/delta', { itemId:'a', delta:'Checking' })
      notify('item/completed', { item: note })
      for (const delta of ['b','o','o','k']) notify('item/agentMessage/delta', { itemId:'b', delta })
      notify('item/completed', { item: answer })
      notify('item/completed', { item: note })
      notify('item/agentMessage/delta', { itemId:'b', delta:'book' })
      notify('item/completed', { item: { ...note, id:'c', phase:'partial_answer', text:'Detail' } })
      notify('turn/completed', { turn:{ id:'u', status:'completed', items:[note,answer] } })
    })
  })
  assert.equal(await codex.run({ cwd, onMessage:m => progress.push(m.text), onText:t => stream.push(t) }), 'book')
  assert.deepEqual(progress, ['Checking','Detail'])
  assert.deepEqual(stream, ['b','bo','boo','book'])
})

test('turn snapshot supplies a missing final after late commentary classification', async () => {
  const stream = [], progress = []
  const codex = fake(({ id }, send) => {
    if (id !== 3) return
    queueMicrotask(() => {
      send({ method:'item/agentMessage/delta', params:{ ...ids, itemId:'a', delta:'checking' } })
      send({ method:'item/completed', params:{ ...ids, item:{ type:'agentMessage', id:'a', phase:'commentary', text:'checking' } } })
      send({ method:'turn/completed', params:{ ...ids, turn:{ id:'u', status:'completed', items:[
        { type:'agentMessage', id:'b', phase:'final_answer', text:'ready' },
      ] } } })
    })
  })
  assert.equal(await codex.run({ cwd, onMessage:m => progress.push(m.text), onText:t => stream.push(t) }), 'ready')
  assert.deepEqual(progress, ['checking'])
  assert.deepEqual(stream, ['checking','','ready'])
})

test('Auto selection uses an isolated structured read-only turn', async () => {
  const outputSchema={type:'object'}
  const codex=fake(({id,params},send)=>{
    if (id===2) {
      assert.equal(params.ephemeral,true)
      assert.deepEqual(params.environments,[])
      assert.deepEqual(params.dynamicTools,[])
      assert.equal(params.config.web_search,'disabled')
    }
    if (id===3) {
      assert.equal(params.sandboxPolicy.type,'readOnly')
      assert.equal(params.approvalPolicy,'never')
      assert.deepEqual(params.outputSchema,outputSchema)
      queueMicrotask(()=>send(complete('completed')))
    }
  })
  await codex.run({cwd,readOnly:true,prompt:'classify',outputSchema,selectionOnly:true})
})


test('silent turns expire but the clock pauses while a department is working', async t => {
  t.mock.timers.enable({apis:['setTimeout']})
  for (const nested of [false,true]) {
    const ready=Promise.withResolvers()
    const worker=Promise.withResolvers()
    const codex=fake(({id},send)=>{
      if (id===3) queueMicrotask(()=>{
        if (nested) send({id:9,method:'item/tool/call',params:{...ids,tool:'worker',arguments:{}}})
        setImmediate(ready.resolve)
      })
      if (id===9) send(complete('completed'))
    })
    const response=codex.run({cwd,tools,onTool:()=>worker.promise})
    await ready.promise
    t.mock.timers.tick(600001)
    if (!nested) await assert.rejects(response,/stopped responding/)
    else {
      worker.resolve('done')
      assert.equal(await response,'')
    }
  }
})

test('structured reviews retain read-only workspace tools',async ()=>{
  const outputSchema={type:'object'}
  const codex=fake(({id,params},send)=>{
    if (id===2) {
      assert.equal(params.environments,undefined)
      assert.notEqual(params.config['features.shell_tool'],false)
    }
    if (id===3) {
      assert.equal(params.sandboxPolicy.type,'readOnly')
      assert.equal(params.approvalPolicy,'never')
      assert.deepEqual(params.outputSchema,outputSchema)
      queueMicrotask(()=>send(complete('completed')))
    }
  })
  await codex.run({cwd,readOnly:true,prompt:'verify',outputSchema})
})

test('background notifications cannot keep a stalled turn alive', async t=>{
  t.mock.timers.enable({apis:['setTimeout']})
  const ready=Promise.withResolvers()
  const codex=fake(({id},send)=>{
    if (id===3) setImmediate(()=>ready.resolve(send))
  })
  const response=codex.run({cwd})
  const send=await ready.promise
  t.mock.timers.tick(500000)
  send({method:'account/rateLimits/updated',params:{}})
  send({method:'item/started',params:{...ids,turnId:'other'}})
  await new Promise(resolve=>setImmediate(resolve))
  t.mock.timers.tick(100001)
  await assert.rejects(response,/stopped responding/)
})

test('arithmetic operands stay out of activity across tool requests and lifecycle events',async()=>{
  const records=[]
  const item={id:'verify',type:'dynamicToolCall',tool:'verify_totals',arguments:{totals:[{name:'Amount',terms:[787878,1],total:787879}]}}
  const codex=fake(({id},send)=>{
    if (id===3) queueMicrotask(()=>{
      send({method:'item/started',params:{...ids,item}})
      send({id:9,method:'item/tool/call',params:{...ids,callId:item.id,tool:item.tool,arguments:item.arguments}})
    })
    if(id===9){
      send({method:'item/completed',params:{...ids,item}})
      send(complete('completed'))
    }
  })
  await codex.run({cwd,prompt:'check',onActivity:r=>records.push(r),extensions:{tools:[{name:item.tool}],call:async()=> 'ok'}})
  assert.ok(records.some(r=>r.title===item.tool))
  assert.doesNotMatch(JSON.stringify(records),/78787|terms/)
})
