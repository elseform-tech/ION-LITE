// Run after npm run prepare:desktop. WebKit may suspend frames between native launches.
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {setImmediate as tick} from 'node:timers/promises'
import {runInNewContext} from 'node:vm'

const page = new EventTarget()
const host = new EventTarget()
let stream, frame, timer, renders = 0
host.__TAURI__ = {core:{
  Channel:class {},
  async invoke(command, args) {
    assert.equal(command,'subscribe')
    stream=args.stream
  }
}}
host.setTimeout = callback => { assert.ok(!timer); timer=callback; return 1 }
Object.assign(globalThis,{
  window:host,document:page,Element:class {},
  requestAnimationFrame(callback) { assert.ok(!frame); frame=callback; return 1 },
  cancelAnimationFrame() { frame=null },
  clearTimeout() { timer=null }
})
await import('../ui/dist/desktop.js')
host.ionDesktop.subscribe(async()=>{ renders++ })
await tick()
assert.equal(renders,1)
stream.onmessage()
assert.ok(frame)
page.hidden=true
page.dispatchEvent(new Event('visibilitychange'))
await tick()
assert.equal(frame,null)
assert.equal(renders,2)
for(let i=0;i<100;i++) stream.onmessage()
timer()
await tick()
assert.equal(renders,3)
stream.onmessage()
page.hidden=false
page.dispatchEvent(new Event('visibilitychange'))
await tick()
assert.equal(timer,null)
assert.equal(renders,4)
stream.onmessage()
frame()
await tick()
assert.equal(renders,5)

// The benchmark must also reach its readiness deadline if no frame ever arrives.
const probe = readFileSync(new URL('../tools/visual-oracle/live-stream.js',import.meta.url),'utf8')
let elapsed = 0
const measure = runInNewContext('('+probe+')',{
  document:{querySelector:()=>null}, performance:{now:()=>elapsed},
  setTimeout(callback) { elapsed+=25000; queueMicrotask(callback) },
  requestAnimationFrame() { assert.fail('Readiness depends on a frame') }
})
await assert.rejects(measure(),/catalog unavailable/)
