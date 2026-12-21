// node tools/package-smoke.mjs [--v3 | --slim /absolute/path/to/codex] [bundle/Contents]
// Linux: xvfb-run -a node tools/package-smoke.mjs [--v3] /absolute/extracted-root
import { smokeLab } from './package-smoke-v3.mjs'
import pkg from '../package.json' with {type:'json'}
import assert from 'node:assert/strict'
import { spawn, spawnSync, execFileSync } from 'node:child_process'
import { accessSync, constants, statSync, mkdtempSync, mkdirSync, rmSync, existsSync, realpathSync, writeFileSync, readdirSync, symlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { isAbsolute, join, resolve, sep } from 'node:path'
import { createInterface } from 'node:readline'
import { once } from 'node:events'
import { setTimeout as wait } from 'node:timers/promises'

const slim=process.argv[2]==='--slim'
const lab=process.argv[2]==='--v3'
const bundle=lab?'Ion Lite V3 Lab':'Ion Lite'
const linux=process.platform==='linux'
const supplied=process.argv[slim?4:lab?3:2]
if(linux){
  assert(!slim && isAbsolute(supplied || ''),'Linux requires an absolute extracted Full or V3 Lab package directory')
  assert(process.env.DISPLAY,'Run under xvfb-run -a')
}
const root=realpathSync(resolve(supplied || 'target/release/bundle/macos/'+bundle+'.app/Contents'))
const host=linux?join(root,'usr/bin',lab?'ion-lite-v3':'ion-lite'):join(root,'MacOS/ion-lite')
// Tauri resolves ../lib/<productName> relative to the installed executable.
const runtime=linux?join(root,'usr/lib',bundle,'runtime'):join(root,'Resources/runtime')
if(linux){
  assert.notEqual(root,'/','Use a disposable extracted package')
  const voice=join(runtime,'dictation')
  accessSync(join(voice,'ion-dictation'),constants.X_OK)
  for(const name of ['libvosk.so','model/am/final.mdl','model/README','LICENSE-APACHE-2.0','NOTICE']){
    assert(statSync(join(voice,name)).size>0,'Missing dictation resource '+name)
  }
  for(const path of [host,...['node','bin/codex','bin/codex-code-mode-host','codex-resources/bwrap','codex-path/rg',
    'node.LICENSE','codex-acp.mjs','codex-acp.LICENSE'].map(asset=>join(runtime,asset))]){
    assert.equal(realpathSync(path),path,'Unexpected package symlink')
    assert(statSync(path).isFile())
    accessSync(path,/\.(LICENSE|mjs)$/.test(path)?constants.R_OK:constants.X_OK)
  }
}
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
// AppKit can offer to restore a previously crashed window before Tauri setup.
// Keep macOS saved state inside the same disposable home as the test profile.
const display=process.platform==='darwin'?{CFFIXED_USER_HOME:home}:{}
if(linux){
  Object.assign(display,{DISPLAY:process.env.DISPLAY,GDK_BACKEND:'x11',LANG:'C.UTF-8',
    XDG_RUNTIME_DIR:join(home,'run'),XDG_CACHE_HOME:join(home,'cache'),XDG_DATA_HOME:join(home,'data'),
    XDG_CONFIG_HOME:join(home,'config'),XDG_STATE_HOME:join(home,'state'),WEBKIT_DISABLE_DMABUF_RENDERER:'1'})
  if(process.env.XAUTHORITY) display.XAUTHORITY=resolve(process.env.XAUTHORITY)
  mkdirSync(display.XDG_RUNTIME_DIR,{mode:0o700})
}
const env={...display,HOME:home, ION_HOME:join(home,'ion'), CODEX_HOME:join(home,'codex'), TMPDIR:home,
  PATH:runtime+':/usr/bin:/bin', CODEX_PATH:join(runtime,'bin/codex')}
mkdirSync(env.CODEX_HOME)
env.TMPDIR=join(home,"tmp")
mkdirSync(env.TMPDIR)
const children=new Set()
function running(child){
  return child.pid>1 && child.exitCode===null && child.signalCode===null
}
function start(executable,args,vars=env){
  const child=spawn(executable,args,{cwd:home,env:vars,detached:true,stdio:['pipe','pipe','ignore']})
  if(linux){
    // Each of the six Lab launches gets its own deadline under software rendering.
    const timer=setTimeout(()=>{
      if(running(child)) process.kill(-child.pid,'SIGKILL')
    },30000)
    child.once('close',()=>clearTimeout(timer))
  }
  children.add(child)
  return child
}
async function stop(child){
  children.delete(child)
  if(!running(child)) return
  const exit=once(child,'exit')
  process.kill(-child.pid,'SIGTERM')
  await exit
}
const watchdog=linux?undefined:setTimeout(()=>{ for(const child of children)if(running(child))process.kill(-child.pid,'SIGKILL') },30000)
try {
  if(lab) await smokeLab({root,host,runtime,home,start,stop,display})
  else await ordinary()
} finally {
  clearTimeout(watchdog)
  for(const child of children)await stop(child)
  rmSync(home,{recursive:true,force:true})
}

async function ordinary(){
  const hostEnv=linux?{...env,CODEX_PATH:undefined}:env
  // A stray rehearsal flag must never start the packaged app on a fallback profile.
  for (const args of [['--prepare-recovery'],['--capture-recovery'],['--inspect-effects'],['--other','--inspect-effects'],['--recover-offline'],['--restore-checkpoint'],['--edit-restored-chat']]) {
    const result=spawnSync(host,args,{cwd:home,env:hostEnv,timeout:5000,killSignal:'SIGKILL',encoding:'utf8'})
    assert.equal(result.status,1,result.error?.message)
    assert.ok(result.stderr.includes(args.at(-1)==='--recover-offline' ? 'Use the separate Ion Lite Recovery package' : args.at(-1)+' refused'))
    assert(!existsSync(env.ION_HOME),'Offline command opened a packaged profile')
  }
  const recovery={ION_RECOVERY_CUSTODY:join(home,'custody'),
    ION_V3_SANDBOX:'1',ION_V3_MIGRATE_FROM:join(home,'projects.json'),
    ION_CAPTURE_DIR:home,ION_CAPTURE_SCRIPT:join(home,'probe.js')}
  for (const flags of [
    {ION_RECOVERY_CUSTODY:recovery.ION_RECOVERY_CUSTODY},
    {ION_REVIEWED_PREVIOUS:'previous'},
    {...recovery,ION_REVIEWED_RESTORE:'offline'},
    {...recovery,ION_REVIEWED_RESTORE:'renew',ION_REVIEWED_PREVIOUS:'previous',ION_REVIEWED_PROMPT:'next'}
  ]) {
    const result=spawnSync(host,[],{cwd:home,env:{...hostEnv,...flags},timeout:5000,killSignal:'SIGKILL',encoding:'utf8'})
    assert.equal(result.status,1,result.error?.message)
    assert.match(result.stderr,/Reviewed recovery requires the full native rehearsal runner/)
    assert(!existsSync(env.ION_HOME),'Recovery refusal created a profile')
  }
  console.log('Packaged host refused partial and complete recovery requests before opening a profile.')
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
  agent.stdin.write(JSON.stringify({jsonrpc:'2.0',id:1,method:'initialize',params:{protocolVersion:1,clientCapabilities:{},clientInfo:{name:'ion-lite',version:pkg.version}}})+'\n')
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
    const child=start(host,i?[]:['--project='+project],{...hostEnv,ION_ACP_EXECUTABLE:fixture})
    for(let n=0;n<150&&!existsSync(join(env.ION_HOME,'ready'))&&child.exitCode===null&&child.signalCode===null;n++)await wait(100)
    assert(existsSync(join(env.ION_HOME,'ready')),'Packaged UI never reached the ACP catalog')
    await stop(child)
    rmSync(join(env.ION_HOME,'ready'))
    const count=execFileSync('/usr/bin/sqlite3',['-init','/dev/null','-readonly',join(env.ION_HOME,'v2/ion.sqlite3'),'select count(*) from projects'],{encoding:'utf8'})
    assert.equal(count.trim(),'1')
  }
  console.log('Packaged webview connected twice with one persisted project.')
}
