// Build a portable comparison without copying test profiles or runtime logs.
import { readFileSync, writeFileSync, mkdirSync, copyFileSync } from 'node:fs'
import { join } from 'node:path'
import { createHash } from 'node:crypto'
import assert from 'node:assert/strict'

const source=process.argv[2]
if (!source) throw Error('Supply the output directory from node tools/visual-oracle.mjs')
const out=join(source,'comparison')
mkdirSync(out,{recursive:true})
const baseline='docs/refactoring/baselines/electron-0.1.0'
const report=JSON.parse(readFileSync(join(source,'results.json')))
const options=[]
for(const line of readFileSync(join(baseline,'SHA256SUMS'),'utf8').trim().split('\n')){
  const [hash,file]=line.split(/\s+/)
  const name=file.slice(0,-4)
  assert.match(name,/^[a-z]+-(light|dark)$/)
  const original=readFileSync(join(baseline,file))
  assert.equal(createHash('sha256').update(original).digest('hex'),hash)
  writeFileSync(join(out,'original-'+file),original)
  for(const suffix of ['.png','-diff.png'])copyFileSync(join(source,name+suffix),join(out,name+suffix))
  const {width,height,meanAbsoluteRGB,changedPixels}=report[name]
  assert([width,height,meanAbsoluteRGB,changedPixels].every(Number.isFinite))
  options.push(`<option value="${name}" data-width="${width}" data-summary="${width} × ${height} · ${changedPixels.toLocaleString('en-US')} changed pixels · Mean RGB difference ${meanAbsoluteRGB.toFixed(3)} / 255">${name.replace('-',' · ')}</option>`)
}
assert.equal(options.length,14)
copyFileSync(join(source,'results.json'),join(out,'results.json'))
writeFileSync(join(out,'index.html'),`<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>ION-Lite · Visual comparison</title>
<style>
*{box-sizing:border-box}body{max-width:1228px;margin:24px auto;padding:0 24px;color:#242832;background:#f6f7fa;font:14px/1.5 system-ui}
h1{font-size:20px;margin:0}header,nav{display:flex;align-items:center;gap:12px;flex-wrap:wrap}header{justify-content:space-between}
nav{margin:16px 0}select,button{padding:7px 10px;border:1px solid #c8cbd2;border-radius:7px;background:white;font:inherit;color:inherit}
input{flex:1;accent-color:#395ae7;min-width:100px}figure{position:relative;margin:0 auto;max-width:100%;outline:1px solid #d5d9de;background:white}
figure.compare{cursor:ew-resize;touch-action:pan-y;user-select:none}figure.compare img{pointer-events:none}
img{display:block;width:100%}#rebuild{position:absolute;inset:0}#split{position:absolute;top:0;bottom:0;width:1px;background:#395ae7}p,output{color:#58606c}
</style>
<header><h1>ION-Lite · Visual comparison</h1><select aria-label="Screen and theme">${options.join('')}</select><output></output></header>
<nav>Electron 0.1.0<input aria-label="Move comparison divider" type="range" min="0" max="100" value="50">Tauri <button type="button">View pixel differences</button></nav>
<figure><img id="original" alt="Original Electron view"><img id="rebuild" alt="Native Tauri view"><i id="split"></i></figure>
<p>Drag the divider or use the arrow keys to compare. Start and limits use a scripted agent. The other screens use synthetic project snapshots in the native webview. Measurements include font rendering, animated avatars and system controls.</p>
<script>
const q=s=>document.querySelector(s),menu=q('select'),slider=q('input'),button=q('button'),figure=q('figure')
let diff=false
function render(){
  const {width,summary}=menu.selectedOptions[0].dataset
  q('output').textContent=summary
  figure.style.width=width+'px'
  figure.classList.toggle('compare',!diff)
  q('#original').alt=(diff?'Absolute pixel differences':'Original Electron view')+' for '+menu.value
  q('#rebuild').alt='Native Tauri view for '+menu.value
  q('#original').src=(diff?menu.value+'-diff':'original-'+menu.value)+'.png'
  q('#rebuild').src=menu.value+'.png'
  slider.disabled=diff
  button.textContent=diff?'Compare screenshots':'View pixel differences'
  q('#rebuild').style.display=q('#split').style.display=diff?'none':'block'
  slider.oninput()
}
slider.oninput=()=>{
  q('#split').style.left=slider.value+'%'
  q('#rebuild').style.clipPath='inset(0 0 0 '+slider.value+'%)'
  slider.setAttribute('aria-valuetext',slider.value+'% Electron, '+(100-slider.value)+'% Tauri')
}
figure.onpointerdown=e=>{
  if(diff || e.button!==0)return
  e.preventDefault()
  figure.setPointerCapture(e.pointerId)
  slider.focus({preventScroll:true})
  figure.onpointermove(e)
}
figure.onpointermove=e=>{
  if(diff || !figure.hasPointerCapture(e.pointerId))return
  const box=figure.getBoundingClientRect()
  slider.value=(e.clientX-box.left)*100/box.width
  slider.oninput()
}
menu.onchange=render
button.onclick=()=>{diff=!diff;render()}
menu.value='start-light'
render()
</script></html>`)
console.log(join(out,'index.html'))
