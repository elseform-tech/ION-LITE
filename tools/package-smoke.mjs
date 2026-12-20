// node tools/package-smoke.mjs [--slim /absolute/path/to/codex] [bundle/Contents]
import assert from 'node:assert/strict'
import { spawn, execFileSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, rmSync, existsSync, realpathSync, writeFileSync, readdirSync, symlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { isAbsolute, join, resolve, sep } from 'node:path'
import { createInterface } from 'node:readline'
import { once } from 'node:events'
import { setTimeout as wait } from 'node:timers/promises'

const slim=process.argv[2]==='--slim'
const root=realpathSync(resolve(process.argv[slim?4:2] || 'target/release/bundle/macos/Ion Lite.app/Contents'))
const host=join(root,'MacOS/ion-lite')
const runtime=join(root,'Resources/runtime')
if(slim){
  assert(isAbsolute(process.argv[3] || ''),'--slim requires an absolute path to the external Codex executable')
  assert(!realpathSync(process.argv[3]).startsWith(root+sep),'Codex must be outside the app')
  const files=readdirSync(runtime,{withFileTypes:true})
  assert(files.every(file=>file.isFile()),'Slim runtime must contain only regular files')
  assert.deepEqual(files.map(file=>file.name).sort(),['codex-acp.LICENSE','codex-acp.mjs','node','node.LICENSE'])
}
const home=realpathSync(mkdtempSync(join(tmpdir(),'ion-package-')))
const project=join(home,'Sample')
mkdirSync(project)
const env={HOME:home, ION_HOME:join(home,'ion'), CODEX_HOME:join(home,'codex'), TMPDIR:home,
  PATH:runtime+':/usr/bin:/bin', CODEX_PATH:join(runtime,'bin/codex')}
mkdirSync(env.CODEX_HOME)
env.TMPDIR=join(home,"tmp")
mkdirSync(env.TMPDIR)
const children=new Set()
function start(executable,args,vars=env){
  const child=spawn(executable,args,{cwd:home,env:vars,detached:true,stdio:['pipe','pipe','ignore']})
  children.add(child)
  return child
}
async function stop(child){
  children.delete(child)
  if (child.exitCode!==null || child.signalCode!==null) return
  const exit=once(child,'exit')
  process.kill(-child.pid,'SIGTERM')
  await exit
}
const watchdog=setTimeout(()=>{ for(const child of children)process.kill(-child.pid,'SIGKILL') },30000)
try {
  if(slim){
    const bin=join(home,'.local/bin')
    mkdirSync(bin,{recursive:true})
    env.CODEX_PATH=join(bin,'codex')
    symlinkSync(process.argv[3],env.CODEX_PATH)
    env.PATH=bin+':'+env.PATH
  }
  const versions=[[join(runtime,'node'),'v24.24.0'],[env.CODEX_PATH,'0.178.0']]
  for(const [executable,version] of versions){
    const value=execFileSync(executable,['--version'],{cwd:home,env,encoding:'utf8'}).trim()
    assert(value.split(/\s+/).includes(version),value)
    console.log(value)
  }
  const agent=start(join(runtime,'node'),[join(runtime,'codex-acp.mjs')])
  const lines=createInterface({input:agent.stdout})
  agent.stdin.write(JSON.stringify({jsonrpc:'2.0',id:1,method:'initialize',params:{protocolVersion:1,clientCapabilities:{},clientInfo:{name:'ion-lite',version:'0.2.0-alpha.4'}}})+'\n')
  const [line]=await Promise.race([once(lines,'line'), once(lines,'close').then(()=>{throw Error('Adapter disconnected')})])
  const {result,error}=JSON.parse(line);assert(!error,JSON.stringify(error))
  assert.equal(result.protocolVersion,1)
  assert.equal(result.agentInfo.version,'2.16.1')
  assert.equal(result.agentCapabilities.loadSession,true)
  await stop(agent)
  console.log('Packaged Codex ACP initialized without a prompt.')
  if(slim){
    // Probe host discovery without signing in. The ACP override used below bypasses this path.
    rmSync(env.CODEX_PATH)
    const marker=join(home,'discovered')
    writeFileSync(env.CODEX_PATH,'#!/bin/sh\n[ "$*" = "login status" ] && touch "$HOME/discovered"\nexit 1\n',{mode:0o700})
    const probe=start(host,[],{...env,ION_HOME:join(home,'probe')})
    for(let n=0;n<100&&!existsSync(marker)&&probe.exitCode===null;n++)await wait(100)
    assert(existsSync(marker),'Packaged UI did not discover installed Codex')
    await stop(probe)
    console.log('Slim host discovered the external login probe.')
  }
  // The marker is written only on session/new, after the webview asks for the catalog.
  const fixture=join(home,'catalog')
  writeFileSync(fixture,`#!/usr/bin/env node
const lines=require('node:readline').createInterface({input:process.stdin})
lines.on('line',line=>{
 const {id,method}=JSON.parse(line)
 if(method==='session/new')require('node:fs').writeFileSync('ready','ok')
 console.log(JSON.stringify({jsonrpc:'2.0',id,result:method==='initialize'?{protocolVersion:1,agentCapabilities:{}}:{sessionId:'fixture',configOptions:[]}}))
})
`,{mode:0o700})
  for (let i=0;i<2;i++){
    const child=start(host,i?[]:['--project='+project],{...env,ION_ACP_EXECUTABLE:fixture})
    for(let n=0;n<150&&!existsSync(join(env.ION_HOME,'ready'))&&child.exitCode===null&&child.signalCode===null;n++)await wait(100)
    assert(existsSync(join(env.ION_HOME,'ready')),'Packaged UI never reached the ACP catalog')
    await stop(child)
    rmSync(join(env.ION_HOME,'ready'))
    const count=execFileSync('/usr/bin/sqlite3',['-readonly',join(env.ION_HOME,'v2/ion.sqlite3'),'select count(*) from projects'],{encoding:'utf8'})
    assert.equal(count.trim(),'1')
  }
  console.log('Packaged webview connected twice with one persisted project.')
} finally {
  clearTimeout(watchdog)
  for(const child of children)await stop(child)
  rmSync(home,{recursive:true,force:true})
}
