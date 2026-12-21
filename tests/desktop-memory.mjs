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
const excluded=new Set()
function dashboard(id,department){
  const disabled=excluded.has(id)
  const note={id:'n',text:department==='d'?'Design only':id==='orchard'?'Orchard only':'Northstar only',origin:'manual',state:'active',updatedAt:10,revision:1}
  return structuredClone({...memory,excluded:disabled,localMode:disabled?'off':memory.mode,
    department:department||null,total:1,matched:1,entries:[note]})
}
const writes=[],turns=[],requests=[]
const releases=[]
window.ionDesktop={
  async release(check,install,progress){
    releases.push([check,install])
    if(releases.length===1) return new Promise((resolve,reject)=>{window.completeCheck=resolve;window.offline=reject})
    if(install) await new Promise(resolve=>{window.progress=progress;window.finishInstall=resolve})
    return {version:'0.2.0', enabled:true,installed:install}
  },
  restartAfterUpdate(){window.restarted=true},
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
      if(![project.id,other.id].includes(data.project))throw Error('Unexpected project')
      requests.push([!!q('#dialog[open] #preferences'),data.preferences,data.search,data.viewDepartment])
      if(data.read)return dashboard(data.project,data.viewDepartment)
      writes.push(data)
      if(typeof data.exclude==='boolean'){
        if(data.policyRevision!==memory.policyRevision)throw Error('Stale revision')
        if(data.exclude)excluded.add(data.project)
        else excluded.delete(data.project)
        memory.policyRevision++
        return dashboard(data.project,data.viewDepartment)
      }
      if(writes.length===1){
        memory.paused=true
        throw Error('Unable to persist')
      }
      if(memory.accountChanged&&data.mode!=='off'&&data.confirmScope!=='approved') return {confirmScope:'approved'}
      Object.assign(memory,{mode:data.mode,files:!!data.files,feedback:!!data.feedback,share:!!data.share,
        paused:false,accountChanged:false,policyRevision:memory.policyRevision+1})
      return dashboard(data.project,data.viewDepartment)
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
async function open(){
  await key(',',188,2)
  await wait("q('#dialog[open] #preferences')")
  await tabTo('[data-settings=memory]')
  await space()
  await wait("q('#prefs-memory input[name=memory-mode]')?.offsetWidth")
  assert.equal(await evaluate("q('#prefs-memory input[name=memory-mode]').getAttribute('type')"),'radio')
  assert.equal(await evaluate("q('#memory-project').textContent"),'All projects · Offline ACP')
  assert.equal(await evaluate("!!q('#prefs-memory :is([data-memory-tab],#memory-audience,[data-memory-note],[data-undo])')"),false)
  assert.equal(await evaluate(`['#dialog','#preferences','#prefs-memory'].every(s=>{
    const e=q(s),r=e.getBoundingClientRect()
    return e.scrollWidth<=e.clientWidth+1&&r.left>=0&&r.right<=innerWidth&&(s!=='#dialog'||(r.top>=0&&r.bottom<=innerHeight))
  })`),true,'Memory panel overflows minimum desktop size')
}
async function escape(){
  await key('Escape',27)
  await wait("!q('#dialog').open")
}
async function accessible(role,label,checked,state='checked'){
  const {nodes}=await call('Accessibility.getFullAXTree')
  const item=nodes.find(node=>!node.ignored&&node.role?.value===role&&node.name?.value===label)
  assert.ok(item,'Missing accessible '+role+' '+label)
  if(checked!==undefined)assert.equal(item.properties.find(p=>p.name===state)?.value.value,String(checked),label)
}
async function busy(){
  await open()
  // The shared dialog may reopen before the previous close event arrives.
  await evaluate("q('#dialog').dispatchEvent(new Event('close'))")
  assert.ok(await evaluate("q('#prefs-memory input[name=memory-mode]')?.offsetWidth"))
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
  await wait("!q('#prefs-memory').childElementCount")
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
async function selectProject(id,excluded){
  await evaluate("q('#project').click()")
  await wait(`q('[data-project="${id}"]')?.offsetWidth`)
  await evaluate(`q('[data-project="${id}"]').click()`)
  await wait("!q('#dialog').open")
  await open()
  await accessible('radio','Saved notes only',true)
  const name=id==='orchard'?'Orchard':'Northstar'
  await accessible('switch','Exclude this project '+name,excluded)
  assert.equal(await evaluate("q('#exclude-project').closest('label').title"),id==='orchard'?'/orchard':'/offline')
}
const shortcut=id=>`#notes-memory button[data-audience="${id}"]`
async function checkAudience(name,id){
  const expected=id?'Design only':name+' only'
  await wait(`q('#notes-memory [data-memory-note]')?.textContent==='${expected}'`)
  const active=await evaluate("[...document.querySelectorAll('#notes-memory [data-audience][aria-pressed=true]')].map(e=>e.dataset.audience)")
  assert.deepEqual(active,[id])
  await accessible('button','Project',!id,'pressed')
  await accessible('button','Department · Design',!!id,'pressed')
  const rows=await evaluate("[...document.querySelectorAll('#notes-memory [data-memory-note]')].map(e=>e.textContent)")
  assert.deepEqual(rows,[expected])
  assert.ok(await evaluate("q('#notes-memory [data-memory-forget]')?.offsetWidth"))
  assert.equal(await evaluate("q('#notes-memory').scrollWidth<=q('#notes-memory').clientWidth+1"),true)
}
async function notes(name,department=false){
  assert.ok(await evaluate("q('#views [data-view=customize] + #open-memory + [data-view=people]')?.offsetWidth"))
  const opener=department?'#team [data-memory-department=d]':'#views #open-memory'
  await accessible('button',department?'Memory for Design':'Memory')
  await tabTo(opener)
  await space()
  await wait("q('aside#knowledge:not([hidden]) #notes-memory[data-notes] [data-memory-note]')?.offsetWidth")
  assert.equal(await evaluate("!!q('dialog[open],#knowledge :is(#preferences,[name=memory-mode],[data-memory-tab],select)')"),false)
  assert.equal(await evaluate("q('#open-memory').getAttribute('aria-expanded')"),'true')
  assert.equal(await evaluate("q('#notes-memory #memory-project').textContent"),name)
  assert.equal(await evaluate("q('#notes-memory #memory-project').title"),name==='Orchard'?'/orchard':'/offline')
  await checkAudience(name,department?'d':'')
  assert.equal(await evaluate("!!q('#notes-memory :is(.department-finder,[data-above],[data-below])')"),false)
  if(!department){
    for(const id of ['d','']){
      await tabTo(shortcut(id))
      await space()
      await checkAudience(name,id)
    }
  }
  await key('Escape',27)
  await wait("q('#knowledge').hidden&&q('#open-memory').getAttribute('aria-expanded')==='false'")
}
async function team(){
  await tabTo('#views [data-view=people]')
  await space()
  await wait("q('#team [data-memory-department=d]')?.offsetWidth")
  await notes('Northstar',true)
  assert.equal(await evaluate("q('#people').hidden"),true)
}
async function switchProjects(){
  await evaluate('memory.busy=true')
  await selectProject('orchard',false)
  await tabTo('#exclude-project')
  await space()
  await wait("q('#exclude-project').checked&&excluded.has('orchard')")
  assert.equal(await evaluate("q('#exclude-project').disabled"),true,'Busy project must stay excluded')
  await escape()
  await evaluate('memory.busy=false')
  await selectProject('p',false)
  await escape()
  await notes('Northstar')
  await selectProject('orchard',true)
  await escape()
  await notes('Orchard')
  await open()
  await tabTo('#exclude-project')
  await space()
  await wait("!q('#exclude-project').checked&&!excluded.size")
  await accessible('switch','Exclude this project Orchard',false)
  await escape()
  assert.deepEqual(await evaluate("writes.filter(w=>'exclude' in w).map(w=>[w.project,w.exclude])"),
    [['orchard',true],['orchard',false]])
  await selectProject('p',false)
  await escape()
}

const finder='.department-finder input[type=search]'
async function cues(above,below){
  await wait(`q('.department-window')?.hasAttribute('data-above')===${above}&&
    q('.department-window')?.hasAttribute('data-below')===${below}`)
}
async function resize(height){
  await call('Emulation.setDeviceMetricsOverride',{width:660,height,deviceScaleFactor:1,mobile:false})
  await wait('innerHeight==='+height)
}
async function scrollCues(){
  await cues(false,true)
  await evaluate("const grid=q('.memory-departments');grid.scrollTop=grid.scrollHeight/2")
  await cues(true,true)
  await resize(780)
  await evaluate('grid.scrollTop=grid.scrollHeight')
  await cues(true,false)
  await resize(480)
  await wait('grid.scrollHeight-grid.clientHeight>grid.scrollTop+1')
  await cues(true,true)
  await evaluate('grid.scrollTop=0')
  await cues(false,true)
}
async function largeRoster(){
  await evaluate(`project.departments.unshift(...Array.from({length:44},(_,i)=>({id:'group'+i,name:'Group '+i})));refresh()`)
  await tabTo('#open-memory')
  await space()
  await wait("q('.department-finder input')?.offsetWidth")
  await accessible('searchbox','Search departments')
  await accessible('searchbox','Search notes')
  await scrollCues()
  await evaluate("q('.memory-filter input').focus()")
  await call('Input.insertText',{text:'Northstar'})
  await wait("requests.at(-1)[2]==='Northstar'&&!q('[data-results]').inert")
  const count=await evaluate('requests.length')
  await evaluate("q('.department-finder input').focus()")
  await call('Input.insertText',{text:'Absent'})
  await wait("q('.department-empty')?.offsetWidth")
  await cues(false,false)
  await key('Escape',27)
  await wait("!q('#knowledge').hidden&&q('.department-finder input').value===''")
  await cues(false,true)
  await call('Input.insertText',{text:'dEsIgN'})
  await wait("q('.memory-departments [data-audience=d]')?.offsetWidth")
  await cues(false,false)
  assert.equal(await evaluate("document.querySelectorAll('.memory-departments [data-audience]:not([hidden])').length"),1)
  assert.equal(await evaluate("q('.memory-filter input').value"),'Northstar')
  assert.equal(await evaluate('requests.length'),count)
  await tabTo(shortcut('d'))
  await space()
  await checkAudience('Northstar','d')
  assert.equal(await evaluate(`q('${finder}').value`),'')
  assert.equal(await evaluate("document.querySelectorAll('.memory-departments [data-audience]:not([hidden])').length"),45)
  assert.deepEqual(await evaluate('requests.slice('+count+').map(r=>r[3])'),['d'])
  await key('Escape',27)
  await wait("q('#knowledge').hidden")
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
async function startupUpdates(){
  assert.deepEqual(await evaluate('releases'),[[true,null]])
  assert.equal(await evaluate("q('#update-available').hidden && !q('#dialog').open"),true)
  await evaluate("q('#prompt').focus();completeCheck({version:'0.2.0',enabled:true,available:'0.2.1'})")
  await wait("!q('#update-available').hidden")
  assert.equal(await evaluate("document.activeElement===q('#prompt') && !q('#dialog').open && !q('#notice').textContent"),true)
  assert.match(await evaluate("q('#update-status').textContent"),/0\.2\.1/)
  assert.equal(await evaluate("getComputedStyle(q('#open'),'::after').width"),'6px')
  await evaluate("q('#open').click()")
  await tabTo('#update-available')
  await space()
  await wait("q('#prefs-updates span')?.textContent==='Install v0.2.1'")
  assert.deepEqual(await evaluate('releases'),[[true,null]])
  await evaluate("q('#prefs-updates button').click()")
  await evaluate("progress('42%')")
  await wait("q('#prefs-updates span').textContent==='Downloading 42%' && q('#update-available span').textContent==='42%'")
  await escape()
  await evaluate("q('#update-available').click()")
  await wait("q('#prefs-updates span')?.textContent==='Downloading 42%' && q('#prefs-updates button').disabled")
  await evaluate("progress('Installing…');finishInstall()")
  await wait("q('#update-available span').textContent==='Restart' && q('#prefs-updates span').textContent==='Restart'")
  assert.deepEqual(await evaluate('releases'),[[true,null],[true,'0.2.1']])
  await evaluate("q('#prompt').value='Keep this';q('#prefs-updates button').click()")
  await wait("q('#dialog > .error').textContent.includes('drafts') && !window.restarted")
  await evaluate("q('#prompt').value='';q('#prefs-updates button').click()")
  await wait("window.restarted")
  for (const result of ["completeCheck({version:'0.2.1',enabled:true})","offline(Error('Offline'))"]) {
    await evaluate('window.offline=null')
    await call('Page.reload')
    await wait("typeof window.offline==='function' && q('#launch')?.hidden && !q('#dialog').open")
    await evaluate(result)
    await evaluate("refresh()")
    assert.deepEqual(await evaluate('releases'),[[true,null]])
    assert.equal(await evaluate("q('#update-available').hidden && !q('#notice').textContent && !q('#update-status').textContent"),true)
  }
}
async function updates(){
  await evaluate(`window.calls=[]
    window.ionDesktop.release=async(check,install)=>{
      calls.push([check,install])
      if(calls.length===2) throw Error('Offline')
      return {version:'0.2.0', enabled:true, available:check?'0.2.1':null,installed:install}
    }`)
  await key(',',188,2)
  await wait("q('#dialog[open] [data-settings=updates]')")
  await tabTo('[data-settings=updates]')
  await space()
  await wait("q('#prefs-updates small')?.textContent==='v0.2.0'")
  await tabTo('#prefs-updates button')
  await space()
  await wait("q('#prefs-updates p').textContent==='Offline'")
  await evaluate("q('#prefs-updates button').click()")
  await wait("q('#prefs-updates span').textContent==='Install v0.2.1'")
  await evaluate("q('#prefs-updates button').click()")
  await wait("q('#prefs-updates span').textContent==='Restart'")
  assert.deepEqual(await evaluate('calls'),[[false,null],[true,null],[true,null],[true,'0.2.1']])
  await escape()
}
try {
  await start()
  await startupUpdates()
  await updates()
  await busy()
  await changedAccount()
  await sources()
  await switchProjects()
  await team()
  await largeRoster()
  await skip()
  assert.equal(await evaluate('requests.every(([settings,flag])=>settings?flag===true:flag===undefined)'),true,
    'Only configuration requests must include preferences:true')
  console.log('Desktop memory keyboard, account, exclusion, scoped notes and retry checks passed')
} finally {
  browser.kill()
  await closed
  rmSync(home,{recursive:true,force:true,maxRetries:3})
}
