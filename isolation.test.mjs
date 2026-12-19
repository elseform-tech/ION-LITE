import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import { chmod, link, mkdir, mkdtemp, readFile, readdir, realpath, rm, symlink, truncate, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { prepareEdits } from './isolation.mjs'

const groups = [['left.txt'],['src/right.txt']]
const read = file => readFile(file,'utf8')
async function fixture(t) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(),'ion-fixture-')))
  t.after(() => rm(cwd,{recursive:true,force:true}))
  await mkdir(join(cwd,'src'))
  await writeFile(join(cwd,'left.txt'),'original')
  await writeFile(join(cwd,'src/right.txt'),'right')
  return cwd
}
async function stage(t,cwd,signal) {
  const edits = await prepareEdits(cwd,groups,signal)
  assert.ok(edits)
  t.after(edits.cleanup)
  await writeFile(join(edits.folders[0],'left.txt'),'changed')
  await writeFile(join(edits.folders[1],'src/right.txt'),'updated')
  return edits
}

test('private copies share the same starting contents and integrate new and changed files',async t=>{
  const cwd = await fixture(t)
  await mkdir(join(cwd,'.git'))
  await writeFile(join(cwd,'.git/config'),'private')
  await rm(join(cwd,'src/right.txt'))
  const edits = await stage(t,cwd)
  assert.equal(await read(join(edits.folders[1],'left.txt')),'original')
  assert.equal(await read(join(cwd,'left.txt')),'original')
  for (const folder of edits.folders) {
    assert.ok(!folder.startsWith(cwd+'/'))
    assert.ok(!(await readdir(folder)).includes('.git'))
  }
  await edits.integrate()
  assert.equal(await read(join(cwd,'left.txt')),'changed')
  assert.equal(await read(join(cwd,'src/right.txt')),'updated')
  await assert.rejects(edits.integrate())
  await edits.cleanup()
  for (const folder of edits.folders) await assert.rejects(readdir(folder),{code:'ENOENT'})
})

test('ineligible scopes never start',async t=>{
  const cwd = await fixture(t)
  for (const path of ['left.txt','LEFT.txt','../escape','/absolute','src//bad','src/./bad','src/../bad',
    'x\\y','src','src/missing/a','.env','credentials.json','.git/HEAD','LEFT.TXT','SRC/alias','x\0y','x\ny']) {
    assert.equal(await prepareEdits(cwd,[['left.txt'],[path]]),null,path)
  }
  assert.equal(await prepareEdits(cwd,[[],['left.txt']]),null)
  assert.equal(await prepareEdits(cwd,[['LEFT.txt'],['other']]),null)
  await symlink('src',join(cwd,'alias'))
  assert.equal(await prepareEdits(cwd,groups),null)
  await rm(join(cwd,'alias'))
  await link(join(cwd,'left.txt'),join(cwd,'copy'))
  assert.equal(await prepareEdits(cwd,groups),null)
  await rm(join(cwd,'copy'))
  await truncate(join(cwd,'left.txt'),33*1024**2)
  assert.equal(await prepareEdits(cwd,groups),null)
})

for (const [label,mutate] of [
  ['another writer’s file',folder=>writeFile(join(folder,'src/right.txt'),'oops')],
  ['rewritten unassigned file',folder=>writeFile(join(folder,'src/right.txt'),'right')],
  ['unexpected file',folder=>writeFile(join(folder,'extra'),'oops')],
  ['unexpected directory',folder=>mkdir(join(folder,'.git'))],
  ['deleted target',folder=>rm(join(folder,'left.txt'))],
  ['mode change',folder=>chmod(join(folder,'left.txt'),0o777)],
  ['symlink',folder=>symlink('left.txt',join(folder,'other'))],
  ['hard link',folder=>link(join(folder,'left.txt'),join(folder,'other'))],
]) test('rejects '+label+' before installing any edits',async t=>{
  const cwd = await fixture(t)
  const edits = await stage(t,cwd)
  await mutate(edits.folders[0])
  await assert.rejects(edits.integrate())
  assert.equal(await read(join(cwd,'left.txt')),'original')
  assert.equal(await read(join(cwd,'src/right.txt')),'right')
})

test('a missing new file prevents installation of its sibling',async t=>{
  const cwd = await fixture(t)
  await rm(join(cwd,'src/right.txt'))
  const edits = await stage(t,cwd)
  await rm(join(edits.folders[1],'src/right.txt'))
  await assert.rejects(edits.integrate(),/missing/)
  assert.equal(await read(join(cwd,'left.txt')),'original')
})

test('stale base preserves user edits and rejects the whole batch',async t=>{
  const cwd = await fixture(t)
  const edits = await stage(t,cwd)
  await writeFile(join(cwd,'src/right.txt'),'other')
  await assert.rejects(edits.integrate())
  assert.equal(await read(join(cwd,'left.txt')),'original')
  assert.equal(await read(join(cwd,'src/right.txt')),'other')
})

test('cancellation stops preparation and integration',async t=>{
  const cwd = await fixture(t)
  const controller = new AbortController()
  const edits = await stage(t,cwd,controller.signal)
  controller.abort()
  await assert.rejects(prepareEdits(cwd,groups,controller.signal),{name:'AbortError'})
  await assert.rejects(edits.integrate(),{name:'AbortError'})
  assert.equal(await read(join(cwd,'left.txt')),'original')
})

test('a later installation failure rolls back the first edit and removes staging files',async t=>{
  const cwd = await fixture(t)
  const edits = await stage(t,cwd)
  const rename = fs.renameSync
  t.mock.method(fs,'renameSync',(from,to)=>{
    if (to === join(cwd,'src/right.txt')) throw Error('simulated installation failure')
    return rename(from,to)
  })
  await assert.rejects(edits.integrate(),/simulated/)
  assert.equal(await read(join(cwd,'left.txt')),'original')
  assert.equal(await read(join(cwd,'src/right.txt')),'right')
  assert.deepEqual((await readdir(cwd)).sort(),['left.txt','src'])
})

test('private scratch cleans up even if the source changes while copies are prepared',async t=>{
  const cwd = await fixture(t)
  const chmodFile = fs.promises.chmod
  let scratch
  t.mock.method(fs.promises,'chmod',async (file,mode)=>{
    if (!scratch) {
      scratch = join(file,'..')
      assert.equal(fs.statSync(scratch).mode & 0o777,0o700)
      await writeFile(join(cwd,'left.txt'),'user change')
    }
    await chmodFile(file,mode)
  })
  await assert.rejects(prepareEdits(cwd,groups),/changed workspace/)
  await assert.rejects(readdir(scratch),{code:'ENOENT'})
  assert.equal(await read(join(cwd,'left.txt')),'user change')
})

test('rollback preserves a concurrent edit and retains the original for recovery',async t=>{
  const cwd = await fixture(t)
  const edits = await stage(t,cwd)
  const rename = fs.renameSync
  t.mock.method(fs,'renameSync',(from,to)=>{
    if (to === join(cwd,'src/right.txt')) {
      fs.writeFileSync(join(cwd,'left.txt'),'new user content')
      throw Error('interrupted')
    }
    return rename(from,to)
  })
  await assert.rejects(edits.integrate(),{recovery:true,message:/Rollback incomplete/})
  assert.equal(await read(join(cwd,'left.txt')),'new user content')
  const recovery = (await readdir(cwd)).find(f=>f.startsWith('.ion-edits-'))
  assert.equal(await read(join(cwd,recovery,'0.bak')),'original')
})
