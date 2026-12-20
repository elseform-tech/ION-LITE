import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

// Report physical lines without counting generated assets, binaries or dependencies.
const files = execFileSync('git',['ls-files','-co','--exclude-standard','-z'],{encoding:'utf8'}).split('\0')
const counts = {}
for (const path of files) {
  if (!/\.(?:[cm]?js|ts|rs|m|html|css|sql)$/.test(path) || path.startsWith('docs/')) continue
  const area = /(?:^tests\/|\/tests\/|\.test\.|ui-smoke|visual-oracle|\/tests\.rs|\/flows\.rs|\/performance\.rs|^fuzz\/)/.test(path)
    ? 'tests and fixtures' : path.startsWith('crates/') ? path.split('/')[1] : path.split('/').length === 1 ? 'root tooling' : path.split('/')[0]
  counts[area] = (counts[area] ?? 0) + readFileSync(path,'utf8').split(/\n/).length - 1
}
console.table(counts)

const metadata = JSON.parse(execFileSync('cargo',['metadata','--locked','--no-deps','--format-version','1'],{encoding:'utf8'}))
const core = metadata.packages.find(pkg=>pkg.name==='ion-core')
for (const dep of core.dependencies) {
  assert(!/^(?:tauri|ion-(?:mcp|acp|storage)|codex|openai)/.test(dep.name),'The core must remain independent of provider, host and storage')
}
