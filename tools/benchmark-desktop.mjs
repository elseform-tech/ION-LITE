// macOS only. Pass the original Ion.app path and optionally the number of pairs.
import {spawn,execFileSync} from 'node:child_process'
import {once} from 'node:events'
import {mkdtempSync,mkdirSync,readFileSync,writeFileSync,realpathSync,existsSync,rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {setTimeout as wait} from 'node:timers/promises'
import assert from 'node:assert/strict'

const bundles={Electron:realpathSync(process.argv[2]),Tauri:realpathSync('dist/tauri/Ion Lite.app')}
const pairs=Number(process.argv[3]||5)
const fixture=`#!${process.execPath}
if(process.argv.includes('--version')){console.log('codex 0.178.0');process.exit()}
require('node:readline').createInterface({input:process.stdin}).on('line',line=>{
 const {id,method}=JSON.parse(line)
 if(id==null)return
 if(['model/list','session/new'].includes(method))require('node:fs').writeFileSync(process.env.HOME+'/ready',String(process.hrtime.bigint()),{flag:'wx'})
 const result=method==='model/list'?{data:[]}:method==='account/read'?{account:null,requiresOpenaiAuth:true}:method==='session/new'?{sessionId:'fixture',configOptions:[]}:{protocolVersion:1,agentCapabilities:{}}
 console.log(JSON.stringify({jsonrpc:'2.0',id,result}))
})
`
function processes(){
 return execFileSync('ps',['-axo','pid=,ppid=,rss=,comm='],{encoding:'utf8'}).trim().split('\n').map(line=>{
   const [pid,parent,rss,...command]=line.trim().split(/\s+/)
   return {pid:+pid,parent:+parent,rss:+rss,webkit:command.join(' ').includes('/com.apple.WebKit.')}
 })
}
async function run(name,home,warm){
 const project=join(home,'Sample'), mock=join(home,'codex'), marker=join(home,'ready')
 const env={HOME:home,ION_HOME:join(home,'ion'),CODEX_HOME:join(home,'auth'),TMPDIR:home,ION_ACP_EXECUTABLE:mock,PATH:home+':/usr/bin:/bin'}
 if(!warm){
   for(const dir of [project,env.ION_HOME,env.CODEX_HOME])mkdirSync(dir)
   writeFileSync(mock,fixture,{mode:0o700})
   if(name==='Electron')writeFileSync(join(env.ION_HOME,'server.json'),JSON.stringify({executable:mock}))
 }
 const before=new Set(processes().map(p=>p.pid))
 const host=join(bundles[name],'Contents/MacOS',name==='Electron'?'Ion':'ion-lite')
 const start=process.hrtime.bigint()
 const child=spawn(host,warm?[]:['--project='+project],{cwd:home,env,detached:true,stdio:'ignore'})
 try{
   for(let i=0;i<500&&!existsSync(marker)&&child.exitCode===null;i++)await wait(20)
   assert(existsSync(marker),name+' missing catalog request')
   const ms=Number(BigInt(readFileSync(marker,'utf8'))-start)/1e6
   await wait(1500)
   const all=processes()
   const ids=new Set([child.pid])
   if(name==='Tauri')for(const p of all)if(p.webkit&&!before.has(p.pid))ids.add(p.pid)
   for(let n=0;n!==ids.size;){
     n=ids.size
     for(const p of all)if(ids.has(p.parent))ids.add(p.pid)
   }
   const tree=all.filter(p=>ids.has(p.pid))
   assert(tree.some(p=>p.pid===child.pid))
   // WebKit XPC helpers are parented to launchd. Reject overlapping launches.
   if(name==='Tauri')assert.equal(tree.filter(p=>p.webkit).length,3,'Unexpected WebKit helper count')
   const result={name,warm,ms,processes:tree.length,webkit:tree.filter(p=>p.webkit).length,rssMiB:tree.reduce((a,p)=>a+p.rss,0)/1024}
   console.log(JSON.stringify(result))
   return result
 }finally{
   if(child.exitCode===null&&child.signalCode===null){
     const done=once(child,'exit')
     process.kill(-child.pid,'SIGTERM')
     await done
   }
   if(existsSync(marker))rmSync(marker)
 }
}
const rows=[]
for(const [name,path] of Object.entries(bundles))console.log(name,'apparent MiB',parseInt(execFileSync('du',['-skA',path]))/1024)
for(let i=0;i<pairs;i++){
 const names=Object.keys(bundles)
 for(const name of i%2?names.reverse():names){
   const home=realpathSync(mkdtempSync(join(tmpdir(),'ion-bench-')))
   try{for(const warm of [false,true])rows.push(await run(name,home,warm))}
   finally{rmSync(home,{recursive:true,force:true})}
 }
}
for(const name of Object.keys(bundles))for(const warm of [false,true]){
 const subset=rows.filter(r=>r.name===name&&r.warm===warm)
 const median=k=>{const a=subset.map(r=>r[k]).sort((a,b)=>a-b);return (a[Math.floor((pairs-1)/2)]+a[Math.floor(pairs/2)])/2}
 console.log({name,warm,pairs,ms:median('ms'),rssMiB:median('rssMiB')})
}
