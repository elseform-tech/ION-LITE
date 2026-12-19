import test from 'node:test'
import assert from 'node:assert/strict'
import { runTurn } from './run.mjs'

async function exercise(chief, worker, models = []) {
  const turn = {prompt:'Inspect the report', text:'', jobs:[]}
  const bots = ['author','helper','backup'].map(id => ({id,name:id,role:id}))
  const codex = {async run(options) {
    if (!options.onTool) return worker(options)
    const send = (botId, args = {}, fields = {}) => options.onTool('dispatch', {
      assignments:[{botId, prompt:'Check totals', reviewOnly:true, ...fields}], ...args,
    })
    await chief(send,turn,options.onTool)
    return 'Finished'
  }}
  await runTurn({project:{cwd:process.cwd(),bots},task:{threads:{}},turn,models,save(){},codex})
  return turn
}

for (const models of [[],[{id:'fixed',efforts:[]}]]) {
  test('peer consultation accepts ' + (models.length ? 'a model without effort options' : 'an empty catalog'), async () => {
    const routing = models.length ? {model:'fixed',modelReason:'Only available model'} : {}
    let peer, answer, reports = 0
    const turn = await exercise(async send => {
      await send('author',{},routing)
      await send('helper',{},routing)
    }, async options => {
      if (options.selectionOnly) {
        peer = options
        return 'Seven rows'
      }
      if (++reports === 2) {
        answer = await options.extensions.call('ask_peer',{botId:'author',question:'How many rows?'},options.signal)
      }
      return 'Checked seven rows'
    }, models)
    assert.deepEqual(turn.jobs.map(j=>j.status),['done','done'])
    assert.equal(answer,'Seven rows')
    assert.equal(peer.model,models[0]?.id)
    assert.equal(peer.readOnly,true)
    assert.equal(peer.threadId,undefined)
    assert.equal(peer.extensions,undefined)
    assert.equal(peer.onTool,undefined)
  })
}

async function ask({extensions,signal}) {
  await extensions.call('request_help',{question:'Can someone confirm the total?'},signal)
  return 'Awaiting confirmation'
}

test('a requester cannot satisfy its own help request with another assignment', async () => {
  let first = true
  const turn = await exercise(async (send,turn) => {
    await send('author')
    const helpFor = turn.jobs[0].id
    assert.throws(() => send('author',{helpFor}))
    assert.equal(turn.exchanges[0].status,'requested')
    await send('helper',{helpFor})
  }, options => {
    if (!first) return 'Confirmed seven'
    first = false
    return ask(options)
  })
  assert.equal(turn.exchanges[0].status,'answered')
  assert.deepEqual(turn.jobs.map(j=>j.botId),['author','helper'])
})

test('a failed requester needs successful recovery before its help can be resolved', async () => {
  let first = true
  const turn = await exercise(async (send,turn,onTool) => {
    await send('author')
    const jobId = turn.jobs[0].id
    const resolve = () => onTool('resolve_help',{jobId,evidence:'Backup found seven rows.'})
    assert.throws(resolve,/finished/)
    await send('backup',{evidence:'Inspected the interrupted read'},{recoveryOf:jobId})
    resolve()
  },async options=>{
    if (!first) return 'Verified seven'
    first = false
    await ask(options)
    throw Error('Read interrupted')
  })
  assert.equal(turn.exchanges[0].status,'resolved')
  assert.equal(turn.dispatchError,undefined)
})

test('after helper failure and recovery, Chief can close the gap with evidence', async () => {
  let calls = 0
  const turn = await exercise(async (send,turn,onTool) => {
    await send('author')
    const jobId = turn.jobs[0].id
    await send('helper',{helpFor:jobId})
    assert.equal(turn.jobs[1].status,'failed')
    await send('backup',{evidence:'Inspected the interrupted read'},{recoveryOf:turn.jobs[1].id})
    assert.equal(turn.jobs[1].resolvedBy,turn.jobs[2].id)
    onTool('resolve_help',{jobId,evidence:'Backup counted seven rows in the source.'})
  }, options => {
    if (++calls === 1) return ask(options)
    if (calls === 2) throw Error('Read interrupted')
    return 'Seven source rows'
  })
  assert.equal(turn.exchanges[0].status,'resolved')
  assert.equal(turn.dispatchError,undefined)
})

test('writes cannot queue behind a pending preflight that may fail', async () => {
  const launched = []
  const turn = await exercise(async send => {
    const preflight = send('author')
    assert.throws(() => send('helper',{},{reviewOnly:false}))
    await preflight
    assert.throws(() => send('helper',{},{reviewOnly:false}),/prerequisite|recovery/i)
  }, ({readOnly}) => {
    launched.push(readOnly)
    throw Error('Preflight failed')
  })
  assert.deepEqual(launched,[true])
  assert.deepEqual(turn.jobs.map(j=>j.status),['failed'])
})
