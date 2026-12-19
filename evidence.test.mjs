import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, writeFile, realpath, rm, symlink, link, truncate } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { snapshot, compare } from './evidence.mjs'

async function project(t) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(), 'ion-evidence-')))
  t.after(() => rm(cwd, { recursive:true, force:true }))
  return cwd
}

test('absent inputs, scoped output creation, additions, deletion and same-size edits', async t => {
  const cwd = await project(t)
  const empty = await snapshot(cwd)
  assert.equal(compare(empty, empty).inputs.status, 'unavailable')
  const options = { protectedPaths:['guide.txt'], outputs:['out/report.html'] }
  await writeFile(join(cwd, 'guide.txt'), 'abc')
  await writeFile(join(cwd, 'unrelated.txt'), 'ignored')
  const before = await snapshot(cwd, options)
  assert.deepEqual(before.inputs.missing, ['inputs'])
  assert.deepEqual(before.outputs.missing, ['out/report.html'])
  assert.deepEqual(before.inputs.files, [{path:'guide.txt',bytes:3,sha256:'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'}])
  await mkdir(join(cwd, 'inputs'))
  await mkdir(join(cwd, 'out'))
  await writeFile(join(cwd, 'inputs/data'), '')
  await writeFile(join(cwd, 'out/report.html'), 'report')
  await writeFile(join(cwd, 'guide.txt'), 'xyz')
  const after = await snapshot(cwd, options)
  const delta = compare(before, after)
  assert.deepEqual(delta.inputs, {status:'complete',added:['inputs/data'],changed:['guide.txt'],deleted:[]})
  assert.deepEqual(delta.outputs.added, ['out/report.html'])
  await rm(join(cwd, 'inputs/data'))
  assert.deepEqual(compare(after, await snapshot(cwd, options)).inputs.deleted, ['inputs/data'])
  assert.equal(compare(after, await snapshot(cwd)).inputs.status, 'unavailable')
})

test('links, sensitive names and unsafe declarations are omitted without leaking paths', async t => {
  const cwd = await project(t)
  await mkdir(join(cwd, 'inputs'))
  await writeFile(join(cwd, 'inputs/safe'), 'ok')
  await writeFile(join(cwd, 'inputs/.env'), 'private')
  await writeFile(join(cwd, 'credentials.json'), 'private')
  await link(join(cwd, 'credentials.json'), join(cwd, 'inputs/alias'))
  await symlink(tmpdir(), join(cwd, 'inputs/link'))
  const result = await snapshot(cwd, {
    protectedPaths:['../outside', '/etc/passwd', '.', 'credentials.json', 'inputs/link/elsewhere', 'a\\b'],
    outputs:['.env'],
  })
  assert.equal(result.inputs.status, 'partial')
  assert.deepEqual(result.inputs.files.map(f => f.path), ['inputs/safe'])
  assert.equal(result.outputs.status, 'unavailable')
  assert.equal(compare(result, result).inputs.status, 'partial')
  assert.doesNotMatch(JSON.stringify(result), /private|credentials|passwd|outside|\.env/)
})

test('bounded scans do not report skipped files as deletes and propagate cancellation', async t => {
  const cwd = await project(t)
  await mkdir(join(cwd, 'inputs'))
  const file = join(cwd, 'inputs/archive')
  await writeFile(file, 'original')
  const before = await snapshot(cwd)
  await truncate(file, 1024 ** 3 + 1)
  const after = await snapshot(cwd)
  assert.equal(after.inputs.status, 'unavailable')
  assert.deepEqual(compare(before, after).inputs.deleted, [])
  await assert.rejects(snapshot(cwd, {signal:AbortSignal.abort()}), {name:'AbortError'})
})
