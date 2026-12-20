// Summarize executable Rust lines changed since the PR base, including new files.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { relative } from 'node:path'

const [, , report, base] = process.argv
const git = (...args) => execFileSync('git', args, {encoding:'utf8', maxBuffer:16*1024*1024})
const files = new Map()
let lines
for (const row of readFileSync(report,'utf8').split(/\r?\n/)) {
  if (row.startsWith('SF:')) {
    const file = relative(process.cwd(),row.slice(3))
    if (!files.has(file)) files.set(file,new Map())
    lines = files.get(file)
  }
  if (row.startsWith('DA:')) {
    const [line,hits] = row.slice(3).split(',').map(Number)
    assert.ok(line>0 && hits>=0)
    lines.set(line,lines.get(line) || hits>0)
  }
}
for (const file of ['src-tauri/src/state.rs','crates/ion-storage/src/v3/recovery.rs']) {
  assert.ok(files.get(file)?.size,'Missing LCOV records for '+file)
}
if (base) {
  const sha = git('rev-parse','--verify','--end-of-options',base+'^{commit}').trim()
  const diff = ['diff','--no-ext-diff','--no-textconv','--no-renames','--no-color','--diff-filter=AM']
  const tracked = git(...diff,'--name-only','-z',sha,'--','*.rs').split('\0')
  const added = new Set(git('ls-files','-o','--exclude-standard','-z','--','*.rs').split('\0'))
  let measured=0, covered=0, absent=0
  for (const file of new Set([...tracked,...added])) {
    if (!/^(src-tauri|crates\/[^/]+)\/src\/.*\.rs$/.test(file)) continue
    const entries = files.get(file)
    if (!entries?.size) { absent++; continue }
    const patch = added.has(file) ? '' : git('--literal-pathspecs',...diff,'-U0',sha,'--',file)
    const ranges = [...patch.matchAll(/^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/gm)]
    for (const [line,hit] of entries) {
      if (!added.has(file) && !ranges.some(([,start,n])=>line>=+start && line<+start+Number(n??1))) continue
      measured++
      if (hit) covered++
    }
  }
  const score = measured ? (100*covered/measured).toFixed(2)+'%' : 'No instrumented changes'
  console.log('### Changed Rust source coverage\n\n'+score+' ('+covered+'/'+measured+' executable lines).')
  console.log('Changed Rust source files without LCOV records, excluded from this ratio — '+absent+'.')
}
