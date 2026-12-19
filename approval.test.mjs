import {test} from 'node:test'
import assert from 'node:assert/strict'
import {summarizeCommand} from './public/approval.js'

test('plain one-shot file operations describe the visible action and both paths',()=>{
  assert.deepEqual(summarizeCommand("/bin/zsh -lc '/bin/cp -n badge.txt ../Drop/approved.txt'"),{
    action:'Copy without overwriting',target:'badge.txt → ../Drop/approved.txt',caution:'',
  })
  assert.equal(summarizeCommand('cp -n "Two words" "New name"').target,'Two words → New name')
  assert.equal(summarizeCommand('mkdir build').target,'build')
  assert.match(summarizeCommand('cp a b').caution,/replaced/)
  assert.match(summarizeCommand('rm file').caution,/Trash/)
})

test('incomplete or risky summaries never offer the simple approval path',()=>{
  for (const command of ['cp -n a b; echo hi','cp -n a b\n echo hi','cp -n a "$HOME"','cp -n a > b',
    'cp -n a b&&ls','cp -n a b\\ c','cp -n a b\u202e','/custom/bin/cp -n a b',
    'cp -n a b c','rm -rf x','cp -n a /tmp/'+'b'.repeat(220),'sh script.sh','npm install',
    'cp -n a b | cat','cp -n a "$(date)"','cp -n a {b,c}',"cp -n 'bad b", ''])
    assert.ok(summarizeCommand(command).caution,command)
  const network = summarizeCommand('curl https://name:secret@example.com/path')
  assert.ok(network.caution)
  assert.equal(network.target,'Requested host · example.com')
  assert.doesNotMatch(JSON.stringify(network),/secret/)
})
