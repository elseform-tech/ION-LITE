import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { checkCommand } from './check-command.mjs'

async function fixture(t, response) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(), 'ion-check-')))
  t.after(() => rm(cwd, { recursive:true, force:true }))
  const executable = join(cwd, 'fake')
  await writeFile(executable, `#!${process.execPath}
const lines = require('node:readline').createInterface({input:process.stdin})
lines.on('line', line => {
  const {id,method,params} = JSON.parse(line)
  if (method === 'initialize') console.log(JSON.stringify({id,result:{}}))
  if (method === 'command/exec') {
    const assert = require('node:assert/strict')
    assert.deepEqual(params.sandboxPolicy, {type:'readOnly',networkAccess:false})
    assert.deepEqual(params.command,['/bin/echo','$(literal)'])
    assert.ok(params.timeoutMs <= 30000)
    ${response}
  }
})
`, {mode:0o700})
  return {cwd, executable, command:['/bin/echo','$(literal)']}
}

test('forwards literal argv and returns only the integer exit code', async t => {
  const check = await fixture(t, "console.log(JSON.stringify({id,result:{exitCode:7,stdout:'private',stderr:'private'}}))")
  assert.equal(await checkCommand(check), 7)
  await assert.rejects(checkCommand({...check,command:['echo']}), /absolute/)
})

test('rejects protocol errors without including tool output', async t => {
  const check = await fixture(t, "console.log(JSON.stringify({id,error:{message:'private'}}))")
  await assert.rejects(checkCommand(check), {message:'Codex could not complete the read-only check.'})
})

test('abort terminates an outstanding command', async t => {
  const check = await fixture(t, '')
  const controller = new AbortController()
  const pending = checkCommand({...check,signal:controller.signal})
  setTimeout(() => controller.abort(), 100)
  await assert.rejects(pending, {name:'AbortError'})
})

test('deadline rejects a stalled app-server before 30 seconds', async t => {
  const check = await fixture(t, '')
  t.mock.timers.enable({apis:['setTimeout']})
  const pending = checkCommand(check)
  await realpath(check.cwd)
  const deadline = setInterval(() => t.mock.timers.tick(29000), 50)
  try { await assert.rejects(pending, /timed out/) }
  finally { clearInterval(deadline) }
})

test('structured checks compare the complete JSON without returning any output values',async t=>{
  const expectedJson = {private:[true,null,{x:1.5}],total:3}
  for (const [stdout,matched] of [
    [' {"total":3.0,"private":[true,null,{"x":15e-1}]}\n',true],
    ['{"private":[null,true,{"x":1.5}],"total":3}',false],
    ['{"total":3,"private":[true,null,{"x":1.5}],"extra":0}',false],
    ['{"total":3}',false],
    ['{"private":[true,null,{"x":2,"\\u0078":1.5}],"total":3}',false],
    ['{"private":[true,null,{"x":1.5}],"total":3.00000000000000001}',false],
    [JSON.stringify(expectedJson)+'\n{}',false],
    ['private raw output',false],
  ]) {
    const check = await fixture(t,`console.log(JSON.stringify({id,result:{exitCode:0,stdout:${JSON.stringify(stdout)}}}))`)
    assert.deepEqual(await checkCommand({...check,expectedJson}),{exitCode:0,matched})
  }
})

test('incomplete structured capture is unavailable even with a valid JSON prefix',async t=>{
  for (const fields of ["stdout:'{}',stdoutTruncated:true","stdout:'{}'.padEnd(params.outputBytesCap)",'']) {
    const check = await fixture(t,`console.log(JSON.stringify({id,result:{exitCode:0,${fields}}}))`)
    await assert.rejects(checkCommand({...check,expectedJson:{}}),{message:'Codex could not complete the read-only check.'})
  }
})
