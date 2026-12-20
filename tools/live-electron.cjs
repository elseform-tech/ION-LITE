// Live benchmark. Uses the signed-in Codex account and consumes model quota.
// export ION_ELECTRON_ROOT=/absolute/trusted/electron-0.1.0
// "$ION_ELECTRON_ROOT/node_modules/.bin/electron" tools/live-electron.cjs
const {app} = require('electron')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const {tmpdir} = require('node:os')
const {isAbsolute,join,sep} = require('node:path')
const {pathToFileURL} = require('node:url')
const {setTimeout:wait} = require('node:timers/promises')

const checkout = fs.realpathSync(join(__dirname,'..'))
const external = process.env.ION_ELECTRON_ROOT
assert.ok(external && isAbsolute(external),'Set ION_ELECTRON_ROOT to a trusted external Electron 0.1.0 source directory')
const root = fs.realpathSync(external)
assert.ok(root!==checkout && !root.startsWith(checkout+sep),'Use a separate Electron checkout')
const pkg = JSON.parse(fs.readFileSync(join(root,'package.json'),'utf8'))
assert.equal(pkg.name,'ion-lite')
assert.equal(pkg.version,'0.1.0')
assert.ok(!process.argv.some(arg=>arg.startsWith('--project=')),'Only the disposable project is allowed')
const executable = join(checkout,'src-tauri/runtime/bin/codex')
fs.accessSync(executable,fs.constants.X_OK)
const team = process.argv.includes('--live-team')
let source = fs.readFileSync(join(__dirname,team?'visual-oracle/live-team.js':'visual-oracle/live-stream.js'),'utf8')
const home = fs.realpathSync(fs.mkdtempSync(join(tmpdir(),'ion-live-electron-')))
process.env.ION_HOME = home
app.getAppPath = () => root
app.once('quit',()=>fs.rmSync(home,{recursive:true,force:true}))
const original = file => import(pathToFileURL(join(root,file)))

async function measure(win) {
  const js = code => win.webContents.executeJavaScript(code)
  const deadline = Date.now()+45000
  while (!await js("document.querySelector('#project')?.innerText.trim()==='Northstar' && document.querySelector('#model')?.disabled===false")) {
    if (Date.now()>=deadline) throw Error('Catalog unavailable. Check the bundled Codex login and model access.')
    await wait(50)
  }
  const result = await js(`(${source}\n)('${team?'live-team':'live-stream'}')`)
  const [project] = JSON.parse(fs.readFileSync(join(home,'projects.json'),'utf8'))
  const turn = project.tasks[0].turns.at(-1)
  if (turn.status!=='done') {
    console.error('ION_OUTCOME '+JSON.stringify({status:turn.status,dispatchError:!!turn.dispatchError,
      reviewState:turn.reviewState,jobStates:turn.jobs.map(job=>job.status)}))
  }
  if (team) {
    const {verify}=await import('./visual-oracle/team-workload.mjs')
    verify(result,turn,turn.jobs)
  }
  assert.equal(turn.status,'done','The original Electron turn did not complete successfully')
  console.log('ION_METRICS '+JSON.stringify(result))
  app.quit()
}

async function start() {
  console.error('Live Electron benchmark uses the signed-in account and consumes model quota.')
  const cwd = join(home,'Northstar')
  fs.mkdirSync(cwd)
  if (team) {
    const {seed}=await import('./visual-oracle/team-workload.mjs')
    const data=seed(cwd)
    source=source.replace('const task = null',()=> 'const task = '+JSON.stringify(data))
  }
  fs.writeFileSync(join(home,'server.json'),JSON.stringify({executable}),{mode:0o600})
  const {update} = await original('server.mjs')
  update('/api/project',{cwd})
  await original('desktop.mjs')
}

async function fail(error) {
  console.error(error.message)
  try {
    const {shutdown} = await original('server.mjs')
    await shutdown()
  } finally { app.exit(1) }
}
app.once('browser-window-created',(_,win)=>win.webContents.once('did-finish-load',()=>measure(win).catch(fail)))
setTimeout(()=>fail(Error('Live Electron benchmark timed out')),420000).unref()
start().catch(fail)
