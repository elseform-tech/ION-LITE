// macOS, after npm run prepare:desktop. No screen recording privileges required.
import { execFileSync } from 'node:child_process'
import { accessSync, constants, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
if (process.platform !== 'darwin') throw Error('Requires macOS WebKit')
const smoke = process.argv.includes('--smoke')
const out = mkdtempSync(join(tmpdir(), 'ion-oracle-'))
console.log('Visual artifacts:', out)
const run = (cmd, args, options) => execFileSync(cmd, args, { stdio:'inherit', ...options })
const fixture = resolve('tests/fixtures/agent.mjs')
const baseline = 'docs/refactoring/baselines/electron-0.1.0'
const object = join(out,'capture.o')
const diff = join(out,'diff')
const project = join(out,'Northstar')
mkdirSync(project)
if (!smoke) run('clang', ['-fobjc-arc','tools/visual-oracle/diff.m','-framework','AppKit','-o',diff])
run('clang', ['-fobjc-arc','-c','tools/visual-oracle/capture.m','-o',object])
accessSync(fixture, constants.X_OK)
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json'))
const windows = [{...config.app.windows[0], height:787, incognito:true}]
run('cargo', ['rustc','--offline','-p','ion-lite','--bin','ion-lite','--','--cfg','ion_visual_oracle',
  '-C','link-arg='+object], {env:{...process.env, TAURI_CONFIG:JSON.stringify({app:{windows}})}})
run(resolve(process.env.CARGO_TARGET_DIR || 'target','debug/ion-lite'), ['--project='+project], {
  timeout:smoke ? 90000 : 45000, killSignal:'SIGKILL',
  env:{PATH:process.env.PATH, HOME:out, TMPDIR:out, ION_HOME:join(out,'profile'),
    ION_ACP_EXECUTABLE:fixture, ION_CAPTURE_DIR:out, ION_CAPTURE_SCRIPT:resolve(smoke ? 'tools/visual-oracle/smoke.js' : 'tools/visual-oracle/states.js'),
    ...(smoke ? {ION_SMOKE:'1'} : {})}
})
if (smoke) {
  for (const step of ['chat','stop','permission','denied','dispatch','history']) accessSync(join(out,step+'.png'))
  console.log('Passed native chat, stop, permission, denial, Engineering dispatch and chat history.')
  process.exit(0)
}
const results = {}
for (const name of readdirSync(baseline).filter(f=>f.endsWith('.png')).map(f=>f.slice(0,-4))) {
  results[name] = JSON.parse(execFileSync(diff,[join(baseline,name+'.png'),join(out,name+'.png'),join(out,name+'-diff.png')]))
}
writeFileSync(join(out,'results.json'),JSON.stringify(results,null,2)+'\n')
console.table(results)
