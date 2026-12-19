import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { projectFile, preview } from './artifacts.mjs'

async function workspace(t) {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'ion-media-')))
  t.after(() => rm(root, { recursive:true, force:true }))
  const cwd = join(root, 'work')
  await mkdir(cwd)
  return cwd
}

test('reveal accepts existing absolute or relative project files only', async t => {
  const cwd = await workspace(t)
  const file = join(cwd, 'notes.md')
  await writeFile(file, 'notes')
  assert.equal(await projectFile(cwd, 'notes.md'), file)
  assert.equal(await projectFile(cwd, file), file)
  const outside = cwd + '-other'
  await writeFile(outside, 'outside')
  await symlink(outside, join(cwd, 'link'))
  for (const name of ['.env', 'credentials.json', 'private.key']) await writeFile(join(cwd, name), 'secret')
  for (const name of ['.env', 'credentials.json', 'private.key', 'link', 'missing', '.', outside, '../work/notes.md']) {
    await assert.rejects(projectFile(cwd, name))
  }
  await assert.rejects(projectFile(undefined, file))
})

test('media preview enforces type, encodes paths and forwards single byte ranges', async t => {
  const cwd = await workspace(t)
  const file = join(cwd, 'demo #1.mp4')
  await writeFile(file, '\x00\x00\x00 ftypisom')
  const response = await preview(file, 'bytes=0-3', async (url, options) => {
    assert.match(url, /demo%20%231.mp4$/)
    assert.equal(options.headers.Range, 'bytes=0-3')
    return new Response('data', {status:206, headers:{'content-range':'bytes 0-3/12'}})
  })
  assert.equal(response.status, 206)
  assert.equal(response.headers.get('content-range'), 'bytes 0-3/12')
  assert.equal(response.headers.get('content-type'), 'video/mp4')
  assert.equal(response.headers.get('x-content-type-options'), 'nosniff')
  assert.equal(await response.text(), 'data')
  assert.equal((await preview(file, 'bytes=0-1,4-5')).status, 416)
  for (const ext of ['png','html','svg','js']) {
    const path = join(cwd, 'unsafe.' + ext)
    await writeFile(path, '<svg onload="alert(1)"/>')
    await assert.rejects(preview(path, null, () => assert.fail('fetched')), /regular/)
  }
})

test('Electron file fetch returns sliced bytes with status 200 and no range headers', async t => {
  const file = join(await workspace(t), 'demo.mp4')
  const data = '0000ftypisom'
  await writeFile(file, data)
  for (const [range, start, end] of [['5-7',5,7], ['9-',9,11], ['-4',8,11], ['0-99',0,11]]) {
    const slice = data.slice(start,end+1)
    const result = await preview(file, 'bytes=' + range, async (_, {headers}) => {
      assert.equal(headers.Range, `bytes=${start}-${end}`)
      return new Response(slice)
    })
    assert.equal(result.status, 206)
    assert.equal(result.headers.get('content-range'), `bytes ${start}-${end}/12`)
    assert.equal(result.headers.get('content-length'), String(slice.length))
    assert.equal(await result.text(), slice)
  }
  for (const range of ['12-', '4-3', '-0', '-', 'invalid']) {
    const result = await preview(file, 'bytes=' + range)
    assert.equal(result.status, 416)
    assert.equal(result.headers.get('content-range'), 'bytes */12')
  }
})
