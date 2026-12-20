#!/usr/bin/env node
import { execFileSync, spawn } from 'node:child_process'
import assert from 'node:assert/strict'
import { appendFileSync, existsSync, lstatSync, readFileSync, realpathSync, unlinkSync, writeFileSync } from 'node:fs'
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
const routingProbe = process.env.CODEX_PATH===join(process.cwd(),'fixture-codex')
const accountProbe = process.argv[3]==='--account'
const trace = event => appendFileSync('routing.log',event+'\n')

// Only the Rust test creates this private directory and passes its matching nonce.
function requireWorkspace() {
  const nonce = process.argv[2]
  assert.match(nonce ?? '', /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/)
  assert.equal(process.cwd(),join(realpathSync(tmpdir()),'ion-flow-'+nonce,'work'))
  assert.ok(lstatSync('.ion-fixture').isFile())
  assert.equal(readFileSync('.ion-fixture','utf8'),nonce)
}

async function approveDispatch(args) {
  assert.equal(mode,'read-only')
  const update = data => emit({method:'session/update',params:{sessionId,update:data}})
  const start = (toolCallId,source) => update({sessionUpdate:'tool_call',toolCallId,
    title:source+': ion_dispatch',kind:'execute',status:'in_progress',
    rawInput:{server:source,tool:'ion_dispatch',arguments:args}})
  const finish = toolCallId => update({sessionUpdate:'tool_call_update',toolCallId,status:'completed'})
  async function check(toolCallId,allow,command=false) {
    const id = randomUUID()
    const toolCall = {toolCallId,kind:'execute',status:'pending'}
    const params = {sessionId,toolCall,options:[
      {optionId:'allow_once',kind:'allow_once',name:'Allow'},
      {optionId:'cancel',kind:'reject_once',name:'Cancel'},
    ]}
    if (command) toolCall.rawInput = {command:'/bin/echo probe',cwd:process.cwd()}
    else params._meta = {is_mcp_tool_approval:true}
    emit({id,method:'session/request_permission',params})
    const response = JSON.parse((await input.next()).value)
    assert.equal(response.id,id)
    const result = response.result.outcome
    if (allow) assert.deepEqual(result,{outcome:'selected',optionId:'allow_once'})
    else assert.ok(result.outcome==='cancelled' || (result.outcome==='selected' && result.optionId==='cancel'),
      'Unexpected permission for '+toolCallId)
  }
  await check('missing',false)
  await check('command',false,true)
  start('foreign','ion_'+randomUUID().replaceAll('-',''))
  await check('foreign',false)
  finish('foreign')
  start('stale',server.name)
  finish('stale')
  await check('stale',false)
  start('stale',server.name)
  await check('stale',false)
  start('dispatch',server.name)
  await check('dispatch',true)
  await check('dispatch',false)
  start('dispatch',server.name)
  await check('dispatch',false)
  update({sessionUpdate:'tool_call_update',toolCallId:'dispatch',status:'in_progress'})
  await invoke('ion_dispatch',args)
  finish('dispatch')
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
    if (name==='ion_dispatch') {
      const retry = call(4,'tools/call',request)
      if (process.argv[3]==='--exit-after-write') await assert.rejects(retry,/Inspect before retrying/)
      else assert.deepEqual(await retry,first)
    }
    return first.content[0].text
  } finally {
    child.stdin.end()
  }
}

for await (const line of input) {
  const {id,method,params:p} = JSON.parse(line)
  const reply = result => emit({id,result})
  if (method==='initialize') {
    if (routingProbe) {
      requireWorkspace()
      trace('launch')
    }
    if (accountProbe) requireWorkspace()
    reply({protocolVersion:1,agentInfo:info,authMethods:[],agentCapabilities:{loadSession:true,sessionCapabilities:{options:{}},auth:accountProbe?{status:{}}:undefined}})
  } else if (accountProbe && method==='auth/status') {
    const account = readFileSync('account','utf8')
    trace('auth '+account)
    reply({state:'authenticated',accounts:[{active:true,email:account+'@example.invalid'}]})
  } else if (method==='session/new' || method==='session/load') {
    if (accountProbe) trace(method)
    sessionId = p.sessionId ?? randomUUID()
    mode = p.configOptions?.find(o=>o.configId==='mode')?.value
    server = p.mcpServers.find(s=>/^ion_[0-9a-f]{32}$/.test(s.name))
    if (routingProbe) {
      const option = key => p.configOptions.find(o=>o.configId===key)?.value
      trace(['prepare',server?'chief':'router',mode,option('model'),option('reasoning_effort')].join(' '))
      if (server && mode==='read-only') {
        await assert.rejects(invoke('ion_dispatch',{operationId:'premature',assignments:[]}),/Assignment not active/)
        writeFileSync('coordinator.ready','',{flag:'wx'})
        if (existsSync('fail-setup')) {
          emit({id,error:{code:-32603,message:'Coordinator setup failed'}})
          continue
        }
      }
    }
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
    if (accountProbe) trace('sent '+JSON.stringify(wrapped))
    if (accountProbe && wrapped.startsWith('ION_ROUTE\n') && wrapped.includes('Router failure probe')) {
      emit({id,error:{code:-32603,message:'Temporary classifier failure'}})
      continue
    }
    const prompt = wrapped.split('\nUser request:\n').at(-1)
    const assignment = wrapped.split('\nAssignment:\n')[1]
    let text = 'Counted archives'
    if (process.argv[2]?.startsWith('--reviewed-')) {
      assert.equal(wrapped,'After')
      assert.equal(mode,'read-only')
      assert.equal(server,undefined)
      const toolCall = {toolCallId:'unexpected',title:'Unexpected operation',kind:'execute',status:'pending',rawInput:{command:'true'}}
      if (process.argv[2]==='--reviewed-permission') {
        emit({id:'approval',method:'session/request_permission',params:{sessionId,toolCall,
          options:[{optionId:'yes',kind:'allow_once',name:'Allow once'},{optionId:'no',kind:'reject_once',name:'Deny'}]}})
        const answer = JSON.parse((await input.next()).value)
        assert.notEqual(answer.result?.outcome?.optionId,'yes')
      } else emit({method:'session/update',params:{sessionId,update:{sessionUpdate:'tool_call',...toolCall}}})
      text = 'Unexpected continuation'
    } else if (routingProbe) {
      const route = wrapped.startsWith('ION_ROUTE\n')
      trace('prompt '+(route?'router':'chief')+' '+mode)
      const review = prompt.includes('Test pinned review')
      if (route) {
        // A serial classifier cannot complete this handshake.
        const deadline = Date.now()+5000
        while (!existsSync('coordinator.ready')) {
          assert.ok(Date.now()<deadline,'Coordinator did not start alongside classifier')
          await new Promise(resolve=>setTimeout(resolve,10))
        }
        text = JSON.stringify({direct:true,reviewRequired:review})
      } else {
        assert.ok(wrapped.startsWith(review?'You are Chief, read-only coordinator':'You are Chief, sole author'))
        text = review?'No review supplied':'Direct edit selected'
      }
    } else if (wrapped.startsWith('ION_ROUTE\n')) {
      text = JSON.stringify({direct:!wrapped.includes('Test temporary department'),reviewRequired:false})
    } else if (assignment?.startsWith('Check locale ')) {
      assert.equal(mode,'read-only')
      assert.ok(wrapped.includes('Department: Localization. Purpose: Check translations.'))
      text = 'Checked '+assignment.slice('Check locale '.length)
    } else if (!assignment && prompt.includes('Test temporary department')) {
      const invalid = prompt.includes('missing prefix')
      const departmentId = invalid ? 'localization' : 'temp:localization'
      const args = {operationId:'locales',
        temporaryDepartment:{id:departmentId,name:'Localization',description:'Check translations'},
        assignments:['French','Spanish'].map(name=>({
          botId:'temp:'+name.toLowerCase(),name,role:name+' translator',roleReason:name+' expertise',
          departmentId,readOnly:true,prompt:'Check locale '+name
        }))}
      if (invalid) {
        await assert.rejects(approveDispatch(args),/temp:slug for temporaryDepartment\.id/)
        text = 'Invalid department rejected'
      } else {
        await approveDispatch(args)
        text = 'Localization complete'
      }
    } else if (assignment==='Verify release file') {
      requireWorkspace()
      assert.equal(mode,'read-only')
      const contents = readFileSync('release.txt','utf8')
      text = JSON.stringify({verdict:contents==='ready'?'pass':'changes',summary:'Read release.txt: '+contents})
    } else if (assignment?.startsWith('Write release ')) {
      requireWorkspace()
      assert.equal(mode,'workspace-write')
      writeFileSync('release.txt',assignment.slice('Write release '.length),{flag:'wx'})
      if (process.argv[3]==='--exit-after-write') process.exit(72)
      if (process.argv[3]==='--interrupt-write') {
        // The disposable host exits before we can report success. EOF releases this worker.
        writeFileSync('.written','ready',{flag:'wx'})
        assert.ok((await input.next()).done)
        unlinkSync('.written')
        break
      }
      text = 'Wrote release.txt'
    } else if (prompt==='Measure stream' || prompt==='Measure smoothness') {
      for (let i=0;i<100;i++) {
        const text = prompt==='Measure stream' ? 't'+Date.now()+' '
          : 'Paragraph '+(i+1)+' · '+ 'This is a streaming response for a scrolling check. '.repeat(3)+'\n\n'
        const content = {type:'text',text}
        emit({method:'session/update',params:{sessionId,update:{sessionUpdate:'agent_message_chunk',content}}})
        await new Promise(resolve=>setTimeout(resolve,40))
      }
      reply({stopReason:'end_turn'})
      continue
    } else if (prompt==='Test progress') {
      emit({method:'session/update',params:{sessionId,update:{sessionUpdate:'agent_message_chunk',messageId:'progress',content:{type:'text',text:'Counting'}}}})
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
      await approveDispatch(args)
      text = 'Dispatch complete'
    }
    for (const chunk of [text.slice(0,3),text.slice(3)]) {
      emit({method:'session/update',params:{sessionId,update:{sessionUpdate:'agent_message_chunk',messageId:'answer',content:{type:'text',text:chunk}}}})
    }
    reply({stopReason:'end_turn'})
  } else if (id!=null) emit({id,error:{code:-32601,message:'Unknown method'}})
}
