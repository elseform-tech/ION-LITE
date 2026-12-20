import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { appendFileSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const run = (cmd,...args) => execFileSync(cmd,args,{encoding:'utf8',maxBuffer:16*1024*1024})
const tree = run('cargo','tree','--locked','-p','ion-core','--all-features','--target','all','--prefix','none')
assert.doesNotMatch(tree,/^(?:tauri|ion-(?:mcp|acp|storage)|codex|openai)/m,
  'The core must remain independent of provider, host and storage')

const source = path => /\.(?:[cm]?js|ts|rs|m|html|css|sql|py)$/.test(path) && !path.startsWith('docs/')
const files = run('git','ls-files','-z').split('\0').filter(path=>source(path) && existsSync(path))
const areas = new Map()
function area(path) {
  const name = /(^|\/)fixtures\//.test(path) ? 'Fixtures'
    : /(^|\/)tests\/|\.test\.|visual-oracle|[/_]tests\.rs|\/(flows|performance|v3_rehearsal)\.rs|^fuzz\//.test(path) ? 'Tests'
    : path.startsWith('crates/') ? path.split('/')[1] : path.includes('/') ? path.split('/')[0] : 'Root'
  if (!areas.has(name)) areas.set(name,{files:0,lines:0,added:0,removed:0})
  return areas.get(name)
}
for (const path of files) {
  const group = area(path)
  const text = readFileSync(path,'utf8')
  group.files++
  group.lines += text.split('\n').length - Number(!text || text.endsWith('\n'))
}

if (!process.argv.includes('--metrics')) {
  console.table(Object.fromEntries([...areas].map(([name,{files,lines}])=>[name,{files,lines}])))
  process.exit(0)
}

const base = process.env.BASE_SHA
const compare = base && !/^0+$/.test(base)
const changed = new Set()
if (compare) {
  assert.match(base,/^[a-f0-9]{40}$/)
  for (const row of run('git','diff','--no-renames','--numstat','-z',base,'--').split('\0')) {
    const [added,removed,...rest] = row.split('\t')
    const path = rest.join('\t')
    if (!source(path) || added==='-') continue
    area(path).added += Number(added)
    area(path).removed += Number(removed)
    changed.add(path)
  }
}

const report = ['## Code health','',compare ? 'Changes since '+base.slice(0,8) : 'Current snapshot','',
  '| Area | Files | Physical LOC | Added | Removed |','|---|---:|---:|---:|---:|']
const safe = value => String(value).replace(/[^a-zA-Z0-9_./:-]/g,'_')
const total = {files:0,lines:0,added:0,removed:0}
for (const [name,group] of [...areas,['Total',total]]) {
  report.push(`| ${safe(name)} | ${group.files} | ${group.lines} | ${compare?group.added:'—'} | ${compare?group.removed:'—'} |`)
  if (group!==total) for (const key of Object.keys(total)) total[key]+=group[key]
}

// The analyzer aggregates nested functions. Subtract child scopes to avoid double counting.
const functions = []
function collect(path,space) {
  if (space.kind==='function') {
    const score = metric => space.metrics[metric].sum - space.spaces.reduce((sum,c)=>sum+c.metrics[metric].sum,0)
    functions.push({path,name:space.name||'anonymous',line:space.start_line,
      size:space.end_line-space.start_line+1,cc:score('cyclomatic'),cognitive:score('cognitive')})
  }
  for (const child of space.spaces) collect(path,child)
}
const paths = files.filter(path=>/\.(?:rs|m?js|ts|py)$/.test(path))
const out = mkdtempSync(join(tmpdir(),'ion-metrics-'))
try {
  run('rust-code-analysis-cli','-m','-O','json','-o',out,...paths.flatMap(path=>['-p',path]))
  for (const path of paths) collect(path,JSON.parse(readFileSync(join(out,path+'.json'),'utf8')))
} finally {
  rmSync(out,{recursive:true,force:true})
}
assert(functions.length,'Expected function metrics')
functions.sort((a,b)=>b.cc-a.cc || b.cognitive-a.cognitive)
report.push('',`${functions.length} functions in ${paths.length} Rust, JS/ESM, TypeScript and Python files. Mean cyclomatic complexity ${(functions.reduce((n,f)=>n+f.cc,0)/functions.length).toFixed(2)}.`)
function table(title,rows) {
  if (!rows.length) return
  report.push('','### '+title,'','| Function | Location | Lines | Cyclomatic | Cognitive |','|---|---|---:|---:|---:|')
  for (const f of rows.slice(0,10)) report.push(`| ${safe(f.name)} | ${safe(f.path)}:${f.line} | ${f.size} | ${f.cc} | ${f.cognitive} |`)
}
table('Highest complexity in changed files',functions.filter(f=>changed.has(f.path)))
table('Highest complexity overall',functions)
const markdown = report.join('\n')+'\n'
console.log(markdown)
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY,markdown)
