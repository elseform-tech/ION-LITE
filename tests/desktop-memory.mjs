// Run after prepare:desktop. The renderer is real, the desktop bridge is synthetic.
// Chrome receives every asset over its private debugging pipe, without a server.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'

const chrome = process.env.CHROME_BIN || (process.platform==='darwin'
  ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' : 'google-chrome')
const home = mkdtempSync(join(tmpdir(),'ion-memory-'))
const browser = spawn(chrome,['--headless','--remote-debugging-pipe','--user-data-dir='+home,
  '--use-mock-keychain','--password-store=basic','--disable-background-networking','--no-first-run','--disable-sync','--no-default-browser-check',
  '--disable-component-update','--host-resolver-rules=MAP * ~NOTFOUND','about:blank'],
{env:{PATH:process.env.PATH,HOME:home,TMPDIR:home,XDG_CONFIG_HOME:home,XDG_CACHE_HOME:home},stdio:['ignore','ignore','ignore','pipe','pipe']})
const closed = new Promise(resolve=>browser.once('close',resolve))
browser.on('error',error=>{for(const respond of pending.values())respond({error})})
const pending = new Map()
const errors = []
let sequence=0, sessionId, buffer=''
function call(method,params={}) {
  const id=++sequence
  return new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error('Timeout: '+method)),25000)
    pending.set(id,msg=>{
      clearTimeout(timer)
      pending.delete(id)
      if (msg.error) reject(Error(msg.error.message))
      else resolve(msg.result)
    })
    browser.stdio[3].write(JSON.stringify({id,method,params,sessionId})+'\0')
  })
}
async function asset({requestId,request}) {
  const url = new URL(request.url)
  assert.equal(url.origin,'https://ion.invalid')
  const name=url.pathname.slice(1)
  assert.match(name,/^[a-z0-9-]+\.(js|css|html)$/)
  const generated=['icons.js','purify.js','marked.js','highlight.js'].includes(name)
  const read=file=>readFileSync(new URL('../'+file,import.meta.url),'utf8')
  let file=read((generated?'ui/dist/':'public/')+name)
  if (name==='style.css') file+='\n'+read('ui/desktop.css')
  if (name==='index.html') file=file.replace('<html ', '<html class="'+process.platform+'" ')
  const value=name.endsWith('.js')?'text/javascript':name.endsWith('.css')?'text/css':'text/html'
  return call('Fetch.fulfillRequest',{requestId,responseCode:200,responseHeaders:[{name:'Content-Type',value:value+'; charset=utf-8'}],body:Buffer.from(file).toString('base64')})
}
browser.stdio[4].setEncoding('utf8').on('data',chunk=>{
  const parts=(buffer+chunk).split('\0')
  buffer=parts.pop()
  for (const part of parts) {
    const msg=JSON.parse(part)
    if (msg.id) pending.get(msg.id)?.(msg)
    if (msg.method==='Fetch.requestPaused') asset(msg.params).catch(error=>errors.push(error))
    if (msg.method==='Runtime.exceptionThrown') errors.push(Error(msg.params.exceptionDetails.exception?.description))
  }
})
async function evaluate(expression) {
  if (errors.length) throw errors[0]
  const {result,exceptionDetails}=await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true})
  if (exceptionDetails) throw Error(result.description)
  return result.value
}
async function wait(condition) {
  const until=Date.now()+4000
  while(!await evaluate(condition)){
    if(Date.now()>until) throw Error('Timed out: '+condition)
    await delay(20)
  }
}
async function key(key,code,modifiers=0) {
  for(const type of ['keyDown','keyUp']) await call('Input.dispatchKeyEvent',{type,key,windowsVirtualKeyCode:code,modifiers})
}

const fixture=`
const q=selector=>document.querySelector(selector)
const project={id:'p',admissionEpoch:'epoch',name:'Northstar',cwd:'/offline',
  departments:[{id:'d',name:'Design'}],bots:[],tasks:[{id:'active',title:'Testing',turns:[{id:'a',status:'working',jobs:[]}]}],departmentMemory:{v5:true}}
const memory={mode:'auto',files:true,feedback:false,share:false,busy:true,paused:false,
  accountChanged:false,destination:'Offline ACP',verified:true,policyRevision:1,contentRevision:0,
  entries:[],offset:0,total:0,limit:200,nextOffset:null,department:null}
const other={...project,id:'orchard',name:'Orchard',cwd:'/orchard',tasks:[]}
const otherMemory={...memory,mode:'off',files:false,busy:false,policyRevision:0}
const writes=[],turns=[]
window.ionDesktop={
  state:async()=>Response.json([project,other]),
  subscribe(refresh){window.refresh=refresh;refresh()},
  async post(action,data){
    if(action==='server') return {models:[{id:'test',name:'Test',efforts:['low']}],executable:'offline',signedIn:true}
    if(action==='turn'){
      turns.push(data)
      if(turns.length===1) throw Error('Admission unavailable')
      return 'new'
    }
    if(action==='memory'){
      if(data.project===other.id){
        if(!data.read)throw Error('Unexpected change to Orchard')
        return structuredClone(otherMemory)
      }
      if(data.project!==project.id)throw Error('Unexpected project')
      if(data.read)return structuredClone(memory)
      writes.push(data)
      if(writes.length===1){
        memory.paused=true
        throw Error('Unable to persist')
      }
      if(memory.accountChanged&&data.mode!=='off'&&data.confirmScope!=='approved') return {confirmScope:'approved'}
      Object.assign(memory,{mode:data.mode,files:!!data.files,feedback:!!data.feedback,share:!!data.share,
        paused:false,accountChanged:false,policyRevision:memory.policyRevision+1})
      return structuredClone(memory)
    }
    throw Error('Unexpected request '+action)
  }
}
`
async function start(){
  const {targetInfos}=await call('Target.getTargets')
  const {targetId}=targetInfos.find(t=>t.type==='page')
  sessionId=(await call('Target.attachToTarget',{targetId,flatten:true})).sessionId
  await call('Runtime.enable')
  await call('Page.enable')
  await call('Fetch.enable')
  await call('Emulation.setDeviceMetricsOverride',{width:660,height:480,deviceScaleFactor:1,mobile:false})
  await call('Page.addScriptToEvaluateOnNewDocument',{source:fixture})
  await call('Page.navigate',{url:'https://ion.invalid/index.html'})
  await wait(`document.querySelector('#launch')?.hidden && !document.body.classList.contains('first-run')`)
}
async function tabTo(selector){
  for(let i=0;i<24;i++){
    if(await evaluate(`document.activeElement.matches('${selector}')`)){
      await visibleFocus(selector)
      return
    }
    await key('Tab',9)
  }
  throw Error('Unreachable by Tab: '+selector)
}
async function visibleFocus(selector){
  await wait(`(()=>{
    const e=document.activeElement, r=e.getBoundingClientRect()
    const hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2)
    return e.matches('${selector}:focus-visible')&&(e.contains(hit)||hit?.control===e)
  })()`)
}
const space=()=>key(' ',32)
async function open(name="Northstar"){
  await key(',',188,2)
  await wait("q('#dialog[open] #preferences')")
  await tabTo('[data-settings=memory]')
  await space()
  await wait("q('#prefs-memory input[name=memory-mode]')?.offsetWidth")
  assert.equal(await evaluate("q('#prefs-memory input[name=memory-mode]').getAttribute('type')"),'radio')
  assert.equal(await evaluate("q('#memory-project').textContent"),name)
  assert.equal(await evaluate("q('#memory-project').title"),name==='Orchard'?'/orchard':'/offline')
  assert.equal(await evaluate(`['#dialog','#preferences','#prefs-memory'].every(s=>{
    const e=q(s),r=e.getBoundingClientRect()
    return e.scrollWidth<=e.clientWidth+1&&r.left>=0&&r.right<=innerWidth&&(s!=='#dialog'||(r.top>=0&&r.bottom<=innerHeight))
  })`),true,'Memory panel overflows minimum desktop size')
}
async function escape(){
  await key('Escape',27)
  await wait("!q('#dialog').open")
}
async function accessible(role,label,checked){
  const {nodes}=await call('Accessibility.getFullAXTree')
  const item=nodes.find(node=>!node.ignored&&node.role?.value===role&&node.name?.value===label)
  assert.ok(item,'Missing accessible '+role+' '+label)
  if(checked!==undefined)assert.equal(item.properties.find(p=>p.name==='checked')?.value.value,String(checked),label)
}
async function busy(){
  await open()
  await accessible('radio','Automatic',true)
  await accessible('radio','Off',false)
  await accessible('switch','Project files',true)
  await accessible('switch','Decisions & feedback',false)
  await accessible('switch','Share project memory',false)
  assert.equal(await evaluate("q('#learn-files').checked&&!q('#learn-feedback').checked&&!q('#share-project').checked"),true)
  await tabTo('input[name=memory-mode]')
  if(await evaluate("document.activeElement.value!=='off'"))await key('ArrowRight',39)
  await space()
  await wait("q('[data-retry-off]')?.offsetWidth")
  await visibleFocus('[data-retry-off]')
  assert.deepEqual(await evaluate('writes.map(w=>[w.project,w.mode])'),[['p','off']])
  assert.match(await evaluate("q('#prefs-memory').innerText"),/memory paused/i)
  assert.equal(await evaluate("document.activeElement===q('[data-retry-off]')&&!!q('#prefs-memory [role=alert]')"),true)
  await space()
  await wait("memory.mode==='off'&&!q('[data-retry-off]')?.offsetWidth")
  assert.deepEqual(await evaluate('writes.map(w=>w.mode)'),['off','off'])
  await escape()
}
async function changedAccount(){
  await evaluate("project.tasks=[];Object.assign(memory,{busy:false,paused:true,accountChanged:true});refresh()")
  await open()
  assert.match(await evaluate("q('#prefs-memory').innerText"),/account changed/i)
  await tabTo('input[name=memory-mode]')
  await key('ArrowRight',39)
  await key('ArrowRight',39)
  await wait("q('#learn-files')?.offsetWidth")
  assert.match(await evaluate("q('#prefs-memory').innerText"),/Offline ACP/)
  await tabTo('#learn-feedback')
  await space()
  await tabTo('[data-memory-save]')
  await space()
  await wait("q('[data-confirm-scope]')?.offsetWidth")
  assert.equal(await evaluate("memory.mode==='off'&&document.activeElement.matches('[data-cancel]')"),true)
  await visibleFocus('[data-cancel]')
  await tabTo('[data-confirm-scope]')
  await space()
  await wait("memory.mode==='auto'&&memory.feedback")
  assert.deepEqual(await evaluate('writes.slice(2).map(w=>[w.mode,w.files,w.feedback,w.share,w.confirmScope||null])'),
    [['auto',true,true,false,null],['auto',true,true,false,'approved']])
  await escape()
}
async function sources(){
  await open()
  await tabTo('#learn-files')
  await space()
  await tabTo('#learn-feedback')
  await space()
  await accessible('radio','Saved notes only',true)
  await tabTo('[data-memory-save]')
  await space()
  await wait("memory.mode==='saved'&&!memory.files&&!memory.feedback")
  await escape()
}
async function switchProjects(){
  for (const [id,name,mode] of [['orchard','Orchard','off'],['p','Northstar','saved']]) {
    await evaluate("q('#project').click()")
    await wait(`q('[data-project="${id}"]')?.offsetWidth`)
    await evaluate(`q('[data-project="${id}"]').click()`)
    await wait("!q('#dialog').open")
    await open(name)
    await assertSelected(mode)
    await escape()
  }
}
async function assertSelected(mode){
  assert.equal(await evaluate("q('#prefs-memory input[name=memory-mode]:checked').value"),mode)
}

async function skip(){
  await evaluate("q('#access').click()")
  await tabTo('#skip-memory')
  await accessible('checkbox','Skip memory for this request',false)
  assert.match(await evaluate("q('#skip-memory').labels[0].innerText"),/Skip memory for this request/i)
  await space()
  await escape()
  await evaluate("q('#prompt').focus()")
  await call('Input.insertText',{text:'Synthetic task'})
  await key('Enter',13)
  await wait("turns.length===1&&!q('#send').disabled")
  await key('Enter',13)
  await wait("turns.length===2&&!q('#prompt').value")
  const [first,retry]=await evaluate('turns')
  assert.equal(first.skipMemory,true)
  assert.ok(first.clientOperationId)
  assert.deepEqual(first,retry)
  await evaluate("q('#access').click()")
  assert.equal(await evaluate("q('#skip-memory').checked"),false)
  await escape()
}
try {
  await start()
  await busy()
  await changedAccount()
  await sources()
  await switchProjects()
  await skip()
  console.log('Desktop memory keyboard and retry checks passed')
} finally {
  browser.kill()
  await closed
  rmSync(home,{recursive:true,force:true})
}
