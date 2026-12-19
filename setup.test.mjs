import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { serverSettings } from './settings.mjs'
import { findServer, inspectServer, installServer } from './setup.mjs'

async function temp(t) {
  const home = await mkdtemp(join(tmpdir(), 'ion-setup-'))
  t.after(() => rm(home, { recursive: true, force: true }))
  return home
}

test('custom CLI discovery, model pagination and private account fields', async t => {
  const home = await temp(t)
  const cli = join(home, 'codex')
  await assert.rejects(findServer(home, 'relative'), /absolute/)
  await assert.rejects(findServer(home, home), /executable/)
  await writeFile(cli, `#!/bin/sh
if [ "$1" = "--version" ]; then echo "codex-cli 1.2.3"; exit; fi
[ "$*" = "app-server --enable default_mode_request_user_input --disable multi_agent --disable multi_agent_v2" ] || exit 1
read line
echo '{"id":1,"result":{}}'
read line
read line
echo '{"id":2,"result":{"account":{"type":"chatgpt","email":"private"},"requiresOpenaiAuth":true}}'
read line
echo '{"id":3,"result":{"data":[],"nextCursor":"more"}}'
read line
echo '{"id":4,"result":{"data":[{"id":"test","displayName":"Test","description":"Example model","supportedReasoningEfforts":[{"reasoningEffort":"low"}],"defaultReasoningEffort":"low","isDefault":true}]}}'
`, { mode: 0o700 })
  assert.equal(await findServer(home, cli), cli)
  const settings = serverSettings(home)
  assert.deepEqual(settings.models, [])
  const info = await inspectServer(cli)
  assert.deepEqual(info, {
    version: '1.2.3', signedIn: true, requiresOpenaiAuth: true, accountType: 'chatgpt',
    models: [{ id: 'test', name: 'Test', description: 'Example model', efforts: ['low'], defaultEffort: 'low', isDefault: true }],
  })
  await settings.configure('choose', cli)
  assert.deepEqual(settings.models, info.models)
  assert.equal(settings.runtime({model:'',effort:'low'}).model,'')
  assert.equal(settings.runtime({}).effort,'')
  for (const invalid of [{model:null},{effort:false},{effort:'xhigh'},{model:'unknown'}])
    assert.throws(() => settings.runtime(invalid), /available/)
  assert.deepEqual(settings.runtime({ model:'test' }), {
    executable:cli, models:info.models, model:'test', effort:'',
  })
})

test('bad integrity leaves an existing installation untouched', async t => {
  const home = await temp(t)
  const prior = join(home, 'codex-current/bin')
  await mkdir(prior, { recursive: true })
  await writeFile(join(prior, 'codex'), 'prior')
  const platform = process.platform + '-' + process.arch
  const responses = [
    Response.json({ version: '1.0.0', optionalDependencies: { ['@openai/codex-' + platform]: 'npm:@openai/codex@1.0.0-' + platform } }),
    Response.json({ dist: { tarball: 'https://registry.npmjs.org/@openai/codex/-/codex-1.0.0-' + platform + '.tgz', integrity: 'sha512-bad' } }),
    new Response('corrupt'),
  ]
  t.mock.method(globalThis, 'fetch', async () => responses.shift())
  await assert.rejects(installServer(home), /integrity/)
  assert.equal(await readFile(join(prior, 'codex'), 'utf8'), 'prior')
})
