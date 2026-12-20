import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {join} from 'node:path'

const files = ['pnpm-lock.yaml','pytest.ini','vitest.config.ts']
const cases = {
  learn:['engineering'],
  recall:['engineering','research'],
  isolation:['design'],
  skip:['engineering'],
  forgotten:['engineering']
}

export function verifyMemory({launch,query,out}) {
  for (const [phase,actors] of Object.entries(cases)) {
    const state='memory-live-'+phase
    launch(state,phase!=='learn')
    const result=JSON.parse(readFileSync(join(out,state+'.json'),'utf8'))
    const turn = query('SELECT turn_id, prompt, outcome, recipients FROM turns ORDER BY created_at DESC LIMIT 1')[0]
    assert.equal(turn.outcome,'done')
    const jobs = query('SELECT job_id,actor_key,status,assignment,report,routing FROM jobs WHERE turn_id=(SELECT turn_id FROM turns ORDER BY created_at DESC LIMIT 1) ORDER BY actor_key')
    assert.deepEqual(jobs.map(j=>j.actor_key),actors)
    assert.equal(result.final,actors.length+' done')
    assert.ok(result.progress.some(label=>label.includes('working')))
    if (phase==='recall') {
      assert.equal(result.overlap,true)
      const picked = JSON.parse(turn.recipients).items
      assert.deepEqual(picked.filter(r=>r.kind==='member').map(r=>r.id).sort(),actors)
    }
    const previews = new Map(result.previews)
    for (const j of jobs) {
      assert.ok(result.reports.includes(j.job_id))
      assert.equal(previews.get(j.job_id),j.assignment.trim().slice(0,240).replace(/\s+/g,' '))
      assert.equal(j.status,'done')
      for (const f of files) {
        assert.ok(!turn.prompt.includes(f) && !j.assignment.includes(f))
        assert.equal(j.report.includes(f),phase==='recall',phase+' '+j.actor_key+' '+f)
      }
      if (phase==='learn') assert.match(j.report,/\b391\b/)
      else if (phase!=='recall') assert.match(j.report,/\bNONE\b/i)
    }
    const facts = query("SELECT fact_key,content FROM department_memory JOIN departments USING(project_id,department_id) WHERE name='Release' ORDER BY fact_key")
    assert.equal(facts.length,phase==='forgotten'?0:2)
    if (phase==='learn') {
      assert.deepEqual(facts.map(f=>f.fact_key),['project.packages','project.tests'])
      for (const f of files) assert.ok(facts.some(row=>row.content.includes(f)))
    }
    if (phase==='forgotten') assert.equal(query('SELECT count(*) AS n FROM forgotten_facts')[0].n,2)
    console.log(phase,jobs.map(j=>JSON.parse(j.routing).model),result.progress,result.final,'parallel:',result.overlap,'previews:',result.previews.length)
  }
  assert.deepEqual(query('SELECT count(*) AS turns,count(DISTINCT task_id) AS chats FROM turns'),[{turns:5,chats:5}])
  assert.deepEqual(query('PRAGMA foreign_key_check'),[])
  assert.deepEqual(query('PRAGMA integrity_check'),[{integrity_check:'ok'}])
}
