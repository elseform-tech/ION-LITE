// Materialize the exact oracle assets in a self-contained, network-free webview bundle.
import { readFileSync, writeFileSync, mkdirSync, cpSync, copyFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
const output='ui/dist'
mkdirSync(output,{recursive:true})
const read=path=>readFileSync(path,'utf8')
const write=(name,body)=>writeFileSync(join(output,name),body)
cpSync('public',output,{recursive:true})
const icons='microphone rotate-clockwise users pencil arrows-diagonal layout-sidebar users-group folder folder-plus chevron-down edit search plus x arrow-up check lock-open trash circle-check circle-x player-stop at shield-check settings download refresh login folder-open copy cpu text-wrap arrows-maximize zoom-in zoom-out archive archive-off dots pin pin-off file-description'.split(' ')
write('icons.js','export default '+JSON.stringify(Object.fromEntries(icons.map(name=>[name,
  read('node_modules/@tabler/icons/icons/outline/'+name+'.svg').replace('stroke-width="2"','stroke-width="1.75"')]))))
for(const [target,source] of Object.entries({
  'marked.js':'marked/lib/marked.esm.js', 'purify.js':'dompurify/dist/purify.es.mjs',
  'highlight.js':'@highlightjs/cdn-assets/es/highlight.min.js', 'mermaid.min.js':'mermaid/dist/mermaid.min.js'
}))copyFileSync('node_modules/'+source,join(output,target))
write('index.html',read('public/index.html')
  .replace('<html ', '<html class="'+process.platform+'" ')
  .replace('<script type="module" src="/app.js">','<script type="module" src="/desktop.js"></script>\n  <script type="module" src="/app.js">')
  .replaceAll('<header>','<header data-tauri-drag-region>'))
const target=process.platform+'-'+process.arch
const runtime='src-tauri/runtime'
mkdirSync(runtime,{recursive:true})
const nodePackage=target==='darwin-arm64'?'node-bin-darwin-arm64':'node-'+target
const adapter='node_modules/@agentclientprotocol/codex-acp'
const vendor='node_modules/@openai/codex-'+target+'/vendor'
const binaryDir=join(vendor,readdirSync(vendor)[0])
copyFileSync('node_modules/'+nodePackage+'/bin/node',runtime+'/node')
copyFileSync("node_modules/"+nodePackage+"/LICENSE",runtime+"/node.LICENSE")
copyFileSync(adapter+'/dist/index.js',runtime+'/codex-acp.mjs')
copyFileSync(adapter+'/LICENSE',runtime+'/codex-acp.LICENSE')
for (const name of ['bin','codex-path']) cpSync(join(binaryDir,name),join(runtime,name),{recursive:true})
if(process.platform==='linux'){
  const {prepareDictation}=await import('./prepare-dictation.mjs')
  prepareDictation(runtime)
  mkdirSync(runtime+'/codex-resources',{recursive:true})
  copyFileSync(join(binaryDir,'codex-resources/bwrap'),runtime+'/codex-resources/bwrap')
}
write('style.css',read('public/style.css')+'\n'+read('ui/desktop.css'))
