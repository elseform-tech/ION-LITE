// export ION_ELECTRON_ROOT=/absolute/electron-0.1.0
// "$ION_ELECTRON_ROOT/node_modules/.bin/electron" tools/benchmark-electron.cjs
const {app} = require('electron')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const {tmpdir} = require('node:os')
const {join, isAbsolute} = require('node:path')
const {pathToFileURL} = require('node:url')
const {setTimeout: wait} = require('node:timers/promises')

const root = process.env.ION_ELECTRON_ROOT
assert.ok(root && isAbsolute(root),'Set ION_ELECTRON_ROOT to the external Electron 0.1.0 source directory')
assert.equal(JSON.parse(fs.readFileSync(join(root,'package.json'))).version,'0.1.0')
const original = file => import(pathToFileURL(join(root,file)))
const home = fs.realpathSync(fs.mkdtempSync(join(tmpdir(),'ion-electron-stream-')))
process.env.ION_HOME = home
app.getAppPath = () => root
app.on('quit',()=>fs.rmSync(home,{recursive:true,force:true}))

const emitted = []
async function start() {
  const executable = join(home,'codex')
  const data = [{id:'fixture',displayName:'Fixture',isDefault:true,
    defaultReasoningEffort:'low',supportedReasoningEfforts:[{reasoningEffort:'low'}]}]
  fs.writeFileSync(executable,`#!/bin/sh
if [ "$1" = "--version" ]; then echo "codex-cli 1.2.3"; exit; fi
read line
echo '{"id":1,"result":{}}'
read line
read line
echo '{"id":2,"result":{"requiresOpenaiAuth":false}}'
read line
echo '{"id":3,"result":${JSON.stringify({data})}}'
`,{mode:0o700})
  fs.writeFileSync(join(home,'server.json'),JSON.stringify({executable}))
  const {Codex} = await original('codex.mjs')
  Codex.prototype.run = async ({selectionOnly,onText}) => {
    if (selectionOnly) return JSON.stringify({model:'fixture',effort:'low',direct:true,
      reviewRequirement:'none',modelReason:'Offline fixture',effortReason:'Offline fixture'})
    assert.equal(emitted.length,0)
    let text = ''
    for (let i=0;i<100;i++) {
      const now = Date.now()
      emitted.push(now)
      text += 't'+now+' '
      onText(text)
      await wait(40)
    }
    return text
  }
  const {update} = await original('server.mjs')
  const project = join(home,'Northstar')
  fs.mkdirSync(project)
  update('/api/project',{cwd:project})
  await original('desktop.mjs')
}

// This function runs inside the original Chromium renderer.
/* global document, MutationObserver */
function observe() {
  const q = selector => document.querySelector(selector)
  return new Promise(resolve=>{
    const seen = new Map()
    let updates = 0
    const observer = new MutationObserver(()=>{
      const now = Date.now()
      const answer = q('article:last-child > .reply .answer')?.textContent || ''
      const previous = seen.size
      for (const [,value] of answer.matchAll(/t(\d{13})/g)) {
        const timestamp = Number(value)
        if (!seen.has(timestamp)) seen.set(timestamp,now-timestamp)
      }
      if (seen.size>previous) updates++
      if (seen.size===100) {
        observer.disconnect()
        resolve({updates,seen:[...seen]})
      }
    })
    observer.observe(q('#messages'),{childList:true,subtree:true,characterData:true})
    const input = q('#prompt')
    input.value = 'Measure stream'
    input.dispatchEvent(new Event('input',{bubbles:true}))
    q('#send').click()
  })
}

async function measure(win) {
  const js = code => win.webContents.executeJavaScript(code)
  while (!await js("document.querySelector('#model')?.options.length===2 && !document.querySelector('#model').disabled")) await wait(20)
  const {updates,seen} = await js('('+observe.toString()+')()')
  assert.deepEqual(seen.map(([timestamp])=>timestamp),emitted)
  while (await js("!!document.querySelector('#send.running')")) await wait(20)
  const lags = seen.map(([,lag])=>lag).sort((a,b)=>a-b)
  console.log(JSON.stringify({chunks:lags.length,updates,medianMs:(lags[49]+lags[50])/2,
    p95Ms:lags[94],elapsedEmitMs:emitted.at(-1)-emitted[0],lags}))
  app.quit()
}

function fail(error) { console.error(error); app.exit(1) }
app.once('browser-window-created',(_,win)=>win.webContents.once('did-finish-load',()=>measure(win).catch(fail)))
setTimeout(()=>fail(Error('Timed out waiting for all 100 timestamps')),30000).unref()
start().catch(fail)
