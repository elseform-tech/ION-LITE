// node tools/package-smoke-recovery.mjs /absolute/path/to/ion-lite
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { isAbsolute, join } from 'node:path'
import { seedSQLite } from './package-smoke-v3.mjs'

assert(process.argv.length===3 && isAbsolute(process.argv[2]),'Supply one absolute Recovery executable path')
const host=realpathSync(process.argv[2])
const hash=value=>'sha256:'+createHash('sha256').update(value).digest('hex')
const query=(db,sql)=>JSON.parse(execFileSync('/usr/bin/sqlite3',['-init','/dev/null','-readonly','-json',db,sql],{encoding:'utf8'}))
function snapshot(dir) {
  return readdirSync(dir,{withFileTypes:true}).map(entry=>{
    const path=join(dir,entry.name)
    assert(entry.isFile() || entry.isDirectory())
    return [entry.name,entry.isDirectory()?snapshot(path):hash(readFileSync(path))]
  })
}

function check(root,version) {
  const home=join(root,'home'), tmp=join(home,'tmp'), custody=join(root,'custody')
  const lab=join(home,'lab'), profile=join(lab,'profile'), cwd=join(lab,'Northstar')
  for(const path of [home,tmp,custody,lab,profile,cwd]) mkdirSync(path,{mode:0o700})
  const source=join(lab,'closed.sqlite3')
  process.env.HOME=home
  process.env.TMPDIR=tmp
  const env={HOME:home,TMPDIR:tmp,ION_HOME:profile,ION_V3_SANDBOX:'1',ION_V3_MIGRATE_FROM:source,ION_RECOVERY_CUSTODY:custody}
  const turn={id:'baseline',at:1,prompt:'Original history',access:'approval',status:'done',text:'Archived answer',jobs:[]}
  seedSQLite(source,version,{id:'northstar',name:'Northstar',cwd,bots:[],departments:[],
    tasks:[{id:'archive',title:'Original history',turns:[turn]}]})
  const original=readFileSync(source)
  assert.deepEqual(query(source,'PRAGMA user_version'),[{user_version:version}])
  function run(flag,overrides={},success=false,input) {
    const before=[snapshot(lab),snapshot(custody)]
    const result=spawnSync(host,[flag],{cwd:home,env:{...env,...overrides},input,encoding:'utf8',timeout:20000,killSignal:'SIGKILL'})
    assert.equal(result.status,success?0:1,result.error?.message || flag)
    assert.equal(result.stdout,success?'verified\n':'')
    if(!success) {
      assert.match(result.stderr,/refused/)
      assert.deepEqual([snapshot(lab),snapshot(custody)],before,flag)
    }
    assert.ok(readFileSync(source).equals(original))
  }
  const prepare='--prepare-recovery', capture='--capture-recovery'
  run(capture)
  run(prepare,{ION_RECOVERY_CUSTODY:undefined})
  run(prepare,{ION_V3_SANDBOX:'0'})
  run(prepare,{ION_ACP_EXECUTABLE:join(home,'unexpected')})
  run(prepare,{},true)

  const marker=readFileSync(join(profile,'active-profile.json'))
  const manifest=JSON.parse(marker)
  assert.match(manifest.generation_id,/^[0-9a-f]{32}$/)
  assert.equal(manifest.sandbox,true)
  assert.equal(manifest.file_seals.source,hash(original))
  const db=join(profile,'v3',manifest.generation_id,'ion.sqlite3')
  assert.deepEqual(query(db,'SELECT profile_id,generation_id,source_kind,revision,first_write_revision FROM profile WHERE activated_at IS NOT NULL'),
    [{profile_id:manifest.profile_id,generation_id:manifest.generation_id,source_kind:'sqlite'+version,revision:0,first_write_revision:null}])
  assert.deepEqual(query(db,'SELECT turn_id,origin,outcome FROM turns'),[{turn_id:'baseline',origin:'sqlite'+version,outcome:'done'}])
  assert.deepEqual(query(join(profile,'revision.witness'),'SELECT seal,revision,inverse FROM revision_guard'),
    [{seal:hash(marker),revision:0,inverse:-1}])
  assert.equal(readFileSync(join(lab,'journal/deletions.jsonl')).length,0)
  assert.deepEqual(readdirSync(custody),['head.json'])
  const head={digest:hash('[]'),lab:hash(lab),lineage:manifest.profile_id,proof:null,sequence:0,version:1}
  assert.deepEqual(JSON.parse(readFileSync(join(custody,'head.json'))),{...head,checksum:hash(JSON.stringify(head))})
  run(prepare)
  run(capture)
  const offline={ION_V3_SANDBOX:undefined,ION_V3_MIGRATE_FROM:undefined}
  run('--restore-checkpoint',offline)
  run('--edit-restored-chat',offline,false,JSON.stringify({project:'northstar',task:'archive',title:'Renamed',pinned:true,archived:false}))
  console.log('SQLite v'+version+' prepared at sealed revision zero, eight refusals preserved all lab and custody bytes.')
}

const parent=realpathSync(tmpdir())
for(const version of [1,2]) {
  const root=mkdtempSync(join(parent,'ion-recovery-smoke-'))
  try { check(root,version) } finally { rmSync(root,{recursive:true,force:true}) }
}
