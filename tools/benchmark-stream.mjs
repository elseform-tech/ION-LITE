// From the rebuild root after npm ci, npm run prepare:desktop and cargo fetch --locked:
// ION_ELECTRON_ROOT=/absolute/trusted/electron-0.1.0 node tools/benchmark-stream.mjs
// Backend only. Excludes IPC, rendering, real prompts and background save latency.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { tmpdir } from 'node:os'
import { isAbsolute, join, sep } from 'node:path'
import { pathToFileURL } from 'node:url'

const root = process.env.ION_ELECTRON_ROOT
assert(root && isAbsolute(root), 'Set ION_ELECTRON_ROOT to a trusted external Electron 0.1.0 checkout')
const server = realpathSync(join(root, 'server.mjs'))
assert(!server.startsWith(realpathSync(process.cwd()) + sep), 'Use a separate Electron checkout')
const pkg = JSON.parse(readFileSync(join(root, 'package.json')))
assert.equal(pkg.name, 'ion-lite')
assert.equal(pkg.version, '0.1.0')
const url = pathToFileURL(server).href

// Expose the private state and save callback in memory without launching an agent.
registerHooks({ load(specifier, context, next) {
  const module = next(specifier, context)
  if (!specifier.startsWith(url + '?turns=')) return module
  return { ...module, source: Buffer.from(module.source).toString() + '\nexport { projects, active, changed }\n' }
} })

function measure(work) {
  work(1)
  const times = []
  for (let i = 2; i <= 42; i++) {
    const start = process.hrtime.bigint()
    work(i)
    times.push(Number(process.hrtime.bigint() - start))
  }
  times.sort((a,b) => a-b)
  return [times[20], times[38]]
}

const rust = execFileSync('cargo', ['test', '--offline', '--locked', '--release', '-p', 'ion-lite',
  '--features', 'custom-protocol', 'performance::desktop_history', '--', '--ignored', '--nocapture', '--exact'],
{ encoding:'utf8', stdio:['ignore', 'pipe', 'inherit'] })
const rows = []
for (const count of [1, 1000]) {
  const report = rust.split('turns=' + count + ' text=1024 bytes/turn\n')[1]?.split('turns=')[0]
  assert(report, 'Missing Rust history benchmark')
  const home = mkdtempSync(join(tmpdir(), 'ion-js-bench-'))
  process.env.ION_HOME = home
  try {
    const file = join(home, 'projects.json')
    const turns = Array.from({length:count}, (_,i) => ({id:String(i), status:'done', text:'x'.repeat(1024), jobs:[]}))
    writeFileSync(file, JSON.stringify([{id:'p', departments:[], tasks:[{id:'t', turns}]}]))
    const { projects, active, changed, state } = await import(url + '?turns=' + count)
    const turn = projects[0].tasks[0].turns.at(-1)
    turn.status = 'working'
    const requests = new Map()
    active.set('p', {requests})
    changed(true)
    function compare(name, work) {
      const match = report.split('\n').find(line => line.startsWith(name + ' n=41 '))?.match(/median=(\d+)ns p95=(\d+)ns/)
      assert(match, 'Missing Rust measurement for ' + name)
      const [jsMedian, jsP95] = measure(work)
      rows.push({turns:count, name, jsMedian, jsP95, rustMedian:Number(match[1]), rustP95:Number(match[2])})
    }
    const full = () => state().body
    assert(report.split('\n').includes('full bytes=' + Buffer.byteLength(full())))
    compare('full payload', full)
    // Rust emits null for an absent request. Match its wire shape on this fixture.
    requests.set(1, {request:null})
    let tag = state().etag
    function stream(i) {
      turn.text = String(i).padStart(1024,'0')
      changed(false)
      const snapshot = state(tag)
      tag = snapshot.etag
      return snapshot.body
    }
    const delta = stream(1)
    assert.equal(JSON.parse(delta).updates[0].turn.text, turn.text)
    assert(report.split('\n').includes('delta bytes=' + Buffer.byteLength(delta)))
    compare('stream payload', i => stream(i+1))
    compare('durable update', i => {
      turn.text = String(i).padStart(1024,'0')
      changed(true)
    })
    assert.equal(JSON.parse(readFileSync(file))[0].tasks[0].turns.at(-1).text, '42'.padStart(1024,'0'))
  } finally {
    rmSync(home, {recursive:true, force:true})
  }
}
console.log('Backend latencies in ns, 41 samples after warmup. Node', process.version)
console.table(rows)
