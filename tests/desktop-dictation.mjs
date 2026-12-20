// Exercise the renderer against synthetic recognition events only.
import assert from 'node:assert/strict'
import {setImmediate as tick} from 'node:timers/promises'
import {dictation} from '../public/dictation.js'

const page = new EventTarget()
const mic = Object.assign(new EventTarget(), {
  hidden:false, disabled:false, dataset:{}, setAttribute(key,value) { this[key]=value }
})
const status = {hidden:true,textContent:''}
page.getElementById = id => ({dictate:mic,'dictation-status':status})[id]
const input = Object.assign(new EventTarget(), {
  value:'Before old after',selectionStart:7,selectionEnd:10,maxLength:32000,
  focus() { page.activeElement=this },
  setSelectionRange(start,end) { this.selectionStart=start;this.selectionEnd=end },
  setRangeText(text,start,end,mode) {
    assert.equal(mode,'end')
    this.value=this.value.slice(0,start)+text+this.value.slice(end)
    this.selectionStart=this.selectionEnd=start+text.length
  }
})
const desktop = {}
Object.assign(globalThis,{document:page,window:{ionDesktop:desktop}})
const notices = []
const notice = message => notices.push(message)
const click = () => mic.dispatchEvent(new Event('click'))
dictation(input,notice)
assert.equal(mic.hidden,true)

let receive, edits = 0
const stops = []
desktop.dictate = async callback => { receive=callback }
let pulse, beats = 0
globalThis.setInterval = (callback,ms) => {
  assert.equal(ms,5000)
  assert.equal(pulse,undefined)
  pulse = callback
  return 1
}
globalThis.clearInterval = id => { assert.equal(id,1); pulse=undefined }
desktop.keepDictating = async () => { beats++ }
desktop.endDictation = async cancel => { stops.push(cancel) }
input.addEventListener('input',()=>{ edits++ })
const controller = dictation(input,notice)
assert.equal(mic.hidden,false)
async function begin(listening=true) {
  const prior = receive
  click()
  await tick()
  assert.notEqual(receive,prior)
  receive({state:'requesting'})
  if (listening) receive({state:'listening'})
  return receive
}

const first = await begin()
first({state:'partial',text:'new'})
assert.equal(input.value,'Before new after')
first({state:'partial',text:'new words'})
assert.equal(input.value,'Before new words after')
assert.equal(edits,2)
click()
await tick()
assert.deepEqual(stops,[false])
first({state:'final',text:'new words'})
assert.equal(input.value,'Before new words after')
assert.equal(input.selectionEnd,16)
assert.equal(edits,2)
assert.deepEqual(notices,[])

const stale = await begin()
stale({state:'partial',text:' more'})
controller.cancel()
await tick()
assert.deepEqual(stops,[false,true])
input.value='Draft in another chat'
input.selectionStart=input.selectionEnd=input.value.length
const next = await begin(false)
const before = edits
stale({state:'partial',text:'late'})
stale({state:'final',text:'late'})
stale({state:'error',text:'old error'})
assert.equal(input.value,'Draft in another chat')
assert.equal(edits,before)
assert.deepEqual(notices,[])
next({state:'error',text:'Microphone access denied'})
assert.equal(input.value,'Draft in another chat')
assert.deepEqual(notices,['Microphone access denied'])
assert.equal(mic['aria-pressed'],'false')
assert.equal(status.hidden,true)
assert.equal(mic.disabled,false)

const append = await begin()
append({state:'partial',text:'last'})
append({state:'final',text:'last phrase'})
assert.equal(input.value,'Draft in another chat last phrase')
const interrupted = await begin()
input.value += ' typed'
input.dispatchEvent(new Event('input'))
interrupted({state:'final',text:'delayed'})
assert.equal(input.value,'Draft in another chat last phrase typed')
assert.equal(stops.at(-1),true)

input.value='foobar'
input.setSelectionRange(3,6)
const replacement=await begin()
replacement({state:'partial',text:'baz'})
assert.equal(input.value,'foobaz')
page.dispatchEvent(Object.assign(new Event('keydown'),{key:'Escape'}))
replacement({state:'final',text:'late'})
assert.equal(input.value,'foobar')
assert.deepEqual([input.selectionStart,input.selectionEnd],[3,6])

const continuous = await begin()
continuous({state:'partial',text:'one'})
continuous({state:'segment',text:'one'})
for (let i=0;i<15;i++) pulse()
assert.equal(beats,15)
assert.equal(mic['aria-pressed'],'true')
continuous({state:'partial',text:'two'})
continuous({state:'segment',text:'two words'})
continuous({state:'segment',text:'two words'})
assert.equal(input.value,'fooone two words two words')
page.dispatchEvent(Object.assign(new Event('keydown'),{key:'Escape'}))
assert.equal(input.value,'foobar')
assert.deepEqual([input.selectionStart,input.selectionEnd],[3,6])
assert.equal(pulse,undefined)

input.value='Draft'
input.setSelectionRange(5,5)
const multiple = await begin()
multiple({state:'segment',text:'first'})
multiple({state:'partial',text:'second'})
click()
multiple({state:'final',text:'second phrase'})
assert.equal(input.value,'Draft first second phrase')
assert.equal(stops.at(-1),false)
assert.equal(pulse,undefined)

input.value='x'.repeat(input.maxLength)
input.setSelectionRange(input.maxLength-1,input.maxLength)
const full=await begin()
full({state:'partial',text:'y'})
full({state:'final',text:'words'})
assert.equal(input.value,'x'.repeat(input.maxLength-1)+'words')

// The space inserted before a new phrase also counts towards the draft limit.
input.value='x'.repeat(input.maxLength-5)
input.setSelectionRange(input.value.length,input.value.length)
const edge=await begin()
edge({state:'segment',text:'team'})
assert.equal(input.value.length,input.maxLength)
assert.equal(mic['aria-pressed'],'true')
edge({state:'partial',text:'extra'})
assert.equal(input.value,'x'.repeat(input.maxLength-5)+' team extra')
assert.equal(mic['aria-pressed'],'true')
edge({state:'segment',text:'extra words'})
edge({state:'partial',text:'another'})
click()
edge({state:'final',text:'another phrase'})
assert.equal(input.value,'x'.repeat(input.maxLength-5)+' team extra words another phrase')
assert.equal(mic['aria-pressed'],'false')
assert.equal(stops.at(-1),false)
