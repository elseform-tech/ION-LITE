import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { once } from 'node:events'
import { accessSync, existsSync, mkdirSync, readdirSync, readFileSync, symlinkSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

export async function smokeLab({root,host,runtime,home,start,stop,display}) {
  if(process.platform==='darwin'){
    const id=execFileSync('/usr/bin/plutil',['-extract','CFBundleIdentifier','raw','-o','-',join(root,'Info.plist')],{encoding:'utf8'})
    assert.equal(id.trim(),'app.ionlite.desktop.v3lab')
  }
  for(const asset of ['node','node.LICENSE','codex-acp.mjs','codex-acp.LICENSE','bin/codex','codex-path']) accessSync(join(runtime,asset))
  for(const version of [0,1,2]) await smokeSource({host,home,start,stop,display},version)
}

export function seedSQLite(source,version,project) {
  const migration=n=>readFileSync(new URL('../crates/ion-storage/migrations/00'+n+'.sql',import.meta.url),'utf8')
  const task=project.tasks[0], turn=task.turns[0]
  // Legacy child rows live in their own tables, with empty arrays on their parents.
  const body=row=>JSON.stringify(row).replaceAll("'","''")
  writeFileSync(source,'',{mode:0o600,flag:'wx'})
  execFileSync('/usr/bin/sqlite3',['-init','/dev/null','-bail',source],{input:`
    PRAGMA foreign_keys=ON;
    ${migration(1)}
    ${version===2 ? migration(2) : ''}
    UPDATE profile SET used=1;
    INSERT INTO projects VALUES('northstar',0,'${body({...project,tasks:[]})}');
    INSERT INTO tasks VALUES('archive','northstar',0,'${body({...task,turns:[]})}');
    INSERT INTO turns VALUES('baseline','archive',0,'${body({...turn,jobs:[]})}');
    INSERT INTO jobs SELECT json_extract(value,'$.id'),'baseline',key,value FROM json_each('${body(turn.jobs ?? [])}');
  `})
}

async function smokeSource({host,home,start,stop,display},version) {
  const lab=join(home,version?'lab-v'+version:'lab'), profile=join(lab,'profile'), cwd=join(lab,'Northstar')
  const source=join(lab,version?'closed.sqlite3':'projects.json')
  for(const path of [lab,profile,cwd]) mkdirSync(path,{mode:0o700})
  const jobs=[{id:'queued-engineering',botId:'engineering',name:'engineering',role:'Review the fixture.',
    prompt:'Review the fixture.',dependsOn:[],reviewOnly:false,text:'',status:'queued'}]
  const sentinel='PRIVATE-QUALITY-SMOKE-9472'
  const quality={checks:[{summary:'Public observation',status:'pass'},{summary:sentinel,private:true,status:'pass'}]}
  const tasks=[{id:'archive',title:'Original history',turns:[
    {id:'baseline',at:1,prompt:'Original history',access:'approval',status:'done',text:'Archived answer',jobs,quality}
  ]}]
  const bots=['engineering','design','research','qa'].map(kind=>({id:kind,name:kind,kind,role:'Review the fixture.',reviewer:kind==='qa'}))
  const project={id:'northstar',name:'Northstar',cwd,bots,departments:[],tasks}
  if(version) seedSQLite(source,version,project)
  else writeFileSync(source,JSON.stringify([project]),{mode:0o600})
  const original=readFileSync(source)
  const vars={...display,HOME:home,TMPDIR:join(home,'tmp'),ION_HOME:profile,ION_V3_SANDBOX:'1',ION_V3_MIGRATE_FROM:source}
  if(!version && process.platform==='darwin'){
    // Tauri rejects symlinks in the macOS executable path. Refuse before opening the profile.
    const alias=join(home,'alias')
    symlinkSync(host,alias)
    const result=spawnSync(alias,[],{cwd:home,env:vars,timeout:15000,killSignal:'SIGKILL',encoding:'utf8'})
    assert.equal(result.status,1,result.signal || result.error?.message)
    assert.match(result.stderr,/original app path/)
    assert.deepEqual(readdirSync(profile),[])
  }
  for(const [args,overrides] of [
    [[],{ION_HOME:undefined}],[[],{ION_V3_SANDBOX:undefined}],[[],{ION_V3_SANDBOX:'0'}],
    [[],{ION_V3_MIGRATE_FROM:undefined}],[[],{ION_V3_MIGRATE_FROM:join(lab,'missing.json')}],
    [['--project='+cwd],{}],[['--inspect-effects'],{}],[[],{ION_ACP_EXECUTABLE:join(home,'adapter')}]
  ]){
    const result=spawnSync(host,args,{cwd:home,env:{...vars,...overrides},timeout:5000,killSignal:'SIGKILL',encoding:'utf8'})
    assert.equal(result.status,1,result.error?.message)
    assert.match(result.stderr,/V3 Lab refused/)
    assert.deepEqual(readdirSync(profile),[])
    assert(!existsSync(join(home,'.ion-lite')))
    assert.ok(readFileSync(source).equals(original))
  }
  console.log('V3 Lab refused missing or invalid scope, project arguments and adapter overrides.')
  if(!version){
    const rejected=JSON.parse(original)
    Object.assign(rejected[0].tasks[0].turns[0],{private:true,text:'PRIVATE-TURN-SMOKE-9472'})
    const bytes=Buffer.from(JSON.stringify(rejected))
    writeFileSync(source,bytes)
    const result=spawnSync(host,[],{cwd:home,env:vars,timeout:15000,killSignal:'SIGKILL',encoding:'utf8'})
    assert.equal(result.status,1,result.signal || result.error?.message)
    assert.match(result.stderr,/V3 Lab refused/)
    assert.doesNotMatch(result.stdout+result.stderr,/PRIVATE-TURN-SMOKE-9472|PRIVATE-QUALITY-SMOKE-9472|panic/i)
    assert.deepEqual(readdirSync(profile),[])
    assert(!existsSync(join(home,'.ion-lite')))
    assert.ok(readFileSync(source).equals(bytes))
    writeFileSync(source,original)
  }
  let manifest
  for(let i=0;i<2;i++){
    const child=start(host,[],vars)
    const lines=createInterface({input:child.stdout})
    let ready=false
    for await(const line of lines){
      if(line==='ION_V3_READY'){ready=true;break}
    }
    if(!ready){
      // stdout can close before Node records the exit. Leave the launch deadline armed.
      if(child.exitCode===null && child.signalCode===null) await once(child,'exit')
      assert.fail('V3 Lab did not reach readiness ('+(child.signalCode || 'exit '+child.exitCode)+')')
    }
    await stop(child)
    const marker=JSON.parse(readFileSync(join(profile,'active-profile.json')))
    assert.match(marker.generation_id,/^[0-9a-f]{32}$/)
    assert.equal(marker.sandbox,true)
    manifest??=marker
    assert.deepEqual(marker,manifest)
    assert.deepEqual(readdirSync(join(profile,'v3')),[marker.generation_id])
    assert(!existsSync(join(profile,'v2')) && !existsSync(join(home,'.ion-lite')))
    assert.ok(readFileSync(source).equals(original))
    const db=join(profile,'v3',marker.generation_id,'ion.sqlite3')
    const query=sql=>JSON.parse(execFileSync('/usr/bin/sqlite3',['-init','/dev/null','-readonly','-json',db,sql],{encoding:'utf8'}) || '[]')
    assert.deepEqual(query('PRAGMA user_version'),[{user_version:3}])
    if(version) assert.deepEqual(query('SELECT source_kind FROM profile'),[{source_kind:'sqlite'+version}])
    assert.deepEqual(query('PRAGMA integrity_check'),[{integrity_check:'ok'}])
    assert.deepEqual(query('PRAGMA foreign_key_check'),[])
    assert.deepEqual(query("SELECT count(*) AS n FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'"),[{n:13}])
    assert.deepEqual(query('SELECT generation_id,revision,first_write_revision FROM profile WHERE activated_at IS NOT NULL'),
      [{generation_id:marker.generation_id,revision:0,first_write_revision:null}])
    assert.deepEqual(query('SELECT project_id,workspace_path FROM projects'),[{project_id:'northstar',workspace_path:cwd}])
    assert.deepEqual(query('SELECT task_id,title FROM tasks'),[{task_id:'archive',title:'Original history'}])
    assert.deepEqual(query('SELECT turn_id,prompt FROM turns'),[{turn_id:'baseline',prompt:'Original history'}])
    assert.deepEqual(query("SELECT payload->>'$.text' AS answer FROM turn_events WHERE payload->>'$.channel'='final'"),[{answer:'Archived answer'}])
    assert.deepEqual(query('SELECT job_id,turn_id,actor_key,status,report FROM jobs'),
      [{job_id:'queued-engineering',turn_id:'baseline',actor_key:'engineering',status:'stopped',report:null}])
    assert.deepEqual(query("SELECT observed FROM evidence WHERE turn_id='baseline' AND check_key='checks' AND summary='Public observation'"),
      [{observed:'unverified'}])
    assert.ok(!readFileSync(db).includes(sentinel),'Private quality summary in active database')
    for(const table of ['submissions','operations','sessions']) assert.deepEqual(query('SELECT count(*) AS n FROM '+table),[{n:0}])
  }
  console.log(version?'SQLite v'+version:'Electron','V3 Lab activated 13 tables and reopened the same imported history twice without new work or source changes.')
}
