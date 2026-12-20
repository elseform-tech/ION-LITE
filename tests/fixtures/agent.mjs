#!/usr/bin/env node
import { execFileSync, spawn } from 'node:child_process'
import assert from 'node:assert/strict'
import { lstatSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { createInterface } from 'node:readline'

const send = (stream, message) => stream.write(JSON.stringify({jsonrpc:'2.0', ...message}) + '\n')
const lines = stream => createInterface({input:stream})[Symbol.asyncIterator]()
const input = lines(process.stdin)
const emit = message => send(process.stdout, message)
const info = {name:'ion-fixture',version:'1.0.0'}
let sessionId, server, mode

// Only the Rust test creates this private directory and passes its matching nonce.
function requireWorkspace() {
  const nonce = process.argv[2]
  assert.match(nonce ?? '', /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/)
  assert.equal(process.cwd(),join(realpathSync(tmpdir()),'ion-flow-'+nonce,'work'))
  assert.ok(lstatSync('.ion-fixture').isFile())
  assert.equal(readFileSync('.ion-fixture','utf8'),nonce)
}

async function invoke(name,args) {
  const env = Object.fromEntries(server.env.map(({name,value}) => [name,value]))
  const child = spawn(server.command,server.args,{env:{...process.env,...env},stdio:['pipe','pipe','inherit']})
  const output = lines(child.stdout)
  async function call(id,method,params) {
    send(child.stdin,{id,method,params})
    const response = JSON.parse((await output.next()).value)
    if (response.id !== id || response.error || response.result.isError) throw Error(JSON.stringify(response))
    return response.result
  }
  try {
    await call(1,'initialize',{protocolVersion:'2025-06-18',capabilities:{},clientInfo:info})
    send(child.stdin,{method:'notifications/initialized'})
    const {tools} = await call(2,'tools/list',{})
    assert.ok(tools.some(t=>t.name===name), 'Missing '+name)
    const request = {name,arguments:args}
    const first = await call(3,'tools/call',request)
    if (name==='ion_dispatch') assert.deepEqual(await call(4,'tools/call',request),first)
    return first.content[0].text
  } finally {
    child.stdin.end()
  }
}

for await (const line of input) {
  const {id,method,params:p} = JSON.parse(line)
  const reply = result => emit({id,result})
  if (method==='initialize') {
    reply({protocolVersion:1,agentInfo:info,authMethods:[],agentCapabilities:{loadSession:true,sessionCapabilities:{options:{}}}})
  } else if (method==='session/new' || method==='session/load') {
    sessionId = p.sessionId ?? randomUUID()
    mode = p.configOptions?.find(o=>o.configId==='mode')?.value
    server = p.mcpServers.find(s=>s.name==='ion')
    const select = (id,category,values) => ({
      id,name:id,type:'select',category,
      currentValue:p.configOptions?.find(o=>o.configId===id)?.value ?? values[0],
      options:values.map(value=>({value,name:value})),
    })
    reply({sessionId,configOptions:[
      select('model','model',['gpt-6.3-astra','gpt-6.3-sol']),
      select('reasoning_effort','thought_level',['low','high']),
      select('mode','mode',['read-only','workspace-write','agent-full-access']),
    ]})
  } else if (method==='session/prompt') {
    const wrapped = p.prompt.map(part=>part.text).join('\n')
    const prompt = wrapped.split('\nUser request:\n').at(-1)
    const assignment = wrapped.split('\nAssignment:\n')[1]
    let text = 'Counted archives'
    if (wrapped.startsWith('ION_ROUTE\n')) {
      text = JSON.stringify({direct:true,reviewRequired:false})
    } else if (assignment==='Verify release file') {
      requireWorkspace()
      assert.equal(mode,'read-only')
      const contents = readFileSync('release.txt','utf8')
      text = JSON.stringify({verdict:contents==='ready'?'pass':'changes',summary:'Read release.txt: '+contents})
    } else if (assignment?.startsWith('Write release ')) {
      requireWorkspace()
      assert.equal(mode,'workspace-write')
      writeFileSync('release.txt',assignment.slice('Write release '.length),{flag:'wx'})
      text = 'Wrote release.txt'
    } else if (prompt.includes('Test question')) {
      const response = await invoke('ion_ask_user',{question:'Which channel?'})
      text = JSON.parse(response).answers.answer.answers[0]
    } else if (prompt.includes('Test stop')) {
      emit({method:'session/update',params:{sessionId,update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:'Waiting'}}}})
      await input.next()
      reply({stopReason:'cancelled'})
      continue
    } else if (prompt.includes('Test approval') || assignment==='Read only copy') {
      // Visual profiles display the original command and never execute it.
      const local = process.argv[2] !== undefined
      if (local) requireWorkspace()
      const command = local ? '/bin/cp -n badge.txt approved.txt' : '/bin/cp -n badge.txt ../Drop/approved.txt'
      emit({id:'approval',method:'session/request_permission',params:{sessionId,
        toolCall:{toolCallId:'copy',title:'Copy badge',kind:'execute',rawInput:{command,cwd:process.cwd()}},
        options:[{optionId:'yes',kind:'allow_once',name:'Allow once'},{optionId:'no',kind:'reject_once',name:'Deny'}]}})
      const answer = JSON.parse((await input.next()).value)
      const accepted = answer.result?.outcome?.optionId==='yes'
      if (accepted && local) {
        requireWorkspace()
        assert.equal(mode,'workspace-write')
        assert.ok(lstatSync('badge.txt').isFile())
        assert.throws(()=>lstatSync('approved.txt'),{code:'ENOENT'})
        execFileSync('/bin/cp',['-n','badge.txt','approved.txt'])
      }
      text = accepted ? 'Approved' : 'Denied'
    } else if (!assignment && prompt.includes('Test dispatch')) {
      const write = prompt.includes('write')
      const work = write ? 'Write release '+(prompt.includes('draft')?'draft':'ready')
        : prompt.includes('copy') ? 'Read only copy' : 'Check release'
      const args = {operationId:'fixture-1',assignments:[{botId:'engineering',prompt:work,readOnly:!write}]}
      if (write) args.review = {botId:'qa',prompt:'Verify release file'}
      await invoke('ion_dispatch',args)
      text = 'Dispatch complete'
    }
    for (const chunk of [text.slice(0,3),text.slice(3)]) {
      emit({method:'session/update',params:{sessionId,update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:chunk}}}})
    }
    reply({stopReason:'end_turn'})
  } else if (id!=null) emit({id,error:{code:-32601,message:'Unknown method'}})
}
