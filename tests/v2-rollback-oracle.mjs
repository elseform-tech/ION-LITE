// Compile the original reader outside this workspace, with offline dependencies.
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdtempSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const revision = '901aac16b3d3160abe7ca5edaa3da87f12aa587c'
const scratch = realpathSync(mkdtempSync(join(tmpdir(), 'ion-oracle-')))
const reader = join(scratch, 'reader')
const test = 'v3_rehearsal::sqlite_v2_downgrade_preserves_metadata_but_refuses_new_work'
const options = {cwd:root, stdio:['ignore','pipe','pipe']}
let step = 'extract archived storage'
try {
  const archive = execFileSync('git',['archive',revision,'crates/ion-storage','Cargo.lock'],options)
  execFileSync('tar',['-xf','-','-C',scratch],{...options, input:archive, stdio:'pipe'})
  const crate = join(scratch,'crates/ion-storage')
  copyFileSync(join(scratch,'Cargo.lock'),join(crate,'Cargo.lock'))
  copyFileSync(join(import.meta.dirname,'v2-reader.rs'),join(crate,'src/main.rs'))
  if (process.argv[2] === '--fetch') {
    step = 'fetch archived dependencies'
    execFileSync('cargo',['fetch'],{...options,cwd:crate,stdio:'inherit'})
  } else {
    verify(crate)
  }
} catch {
  throw new Error('SQLite v2 oracle failed to '+step)
} finally {
  rmSync(scratch,{recursive:true,force:true})
}

function verify(crate) {
  step = 'build archived reader offline'
  const target = join(scratch,'target')
  execFileSync('cargo',['build','--offline','--bin','ion-storage','--target-dir',target],{...options,cwd:crate})
  copyFileSync(join(target,'debug/ion-storage'),reader)
  step = 'verify both rollback branches twice'
  execFileSync('cargo',['test','--offline','--locked','-p','ion-lite',test,'--','--exact'],
    {...options,env:{...process.env,TMPDIR:scratch,ION_V2_ORACLE:reader}})
  if (!existsSync(join(scratch,'verified-before')) || !existsSync(join(scratch,'verified'))) throw new Error()
  console.log('Archived v2 reader verified two opens before and after edits with unchanged database bytes.')
}
