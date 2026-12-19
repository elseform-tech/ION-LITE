import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { runTurn } from './run.mjs'

const stage = 'Check the CLI before reporting'
const summary = 'CLI fixtures passed.'
const author = prompt => ({assignments:[{botId:'author',prompt}]})

async function trial(t, scenario) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(),'ion-roles-')))
  t.after(()=>rm(cwd,{recursive:true,force:true}))
  const bots = [{id:'author',name:'Writer'},{id:'qa',name:'Reviewer',reviewer:true}]
  const turn = {jobs:[],prompt:scenario==='echo' ? 'Fix a typo' : 'Build the CLI and report the results'}
  const offered = []
  const codex = {async run({onTool,onActivity,outputSchema,prompt,tools,extensions}) {
    offered.push([...(tools || []),...(extensions?.tools || [])].map(tool=>tool.name))
    if (outputSchema) {
      const blockers = scenario==='blocker' ? [{finding:'Duplicate input accepted',impact:'Incorrect totals',
        reproduce:'Repeat one row',expected:'Reject duplicates'}] : []
      return JSON.stringify({summary:blockers.length?'Incorrect totals.':summary,evidence:'Inspected CLI output',
        blockers,totals:[],unverified:[],notes:[],resolved:[]})
    }
    if (!onTool) {
      if (prompt.endsWith('Write report')) {
        await writeFile(join(cwd,'report.html'),'Results')
        if (scenario==='changed') await writeFile(join(cwd,'check.py'),'print(2)')
        if (scenario==='deleted') await rm(join(cwd,'check.py'))
      } else if (scenario==='echo') await writeFile(join(cwd,'README.md'),'Edited')
      else await writeFile(join(cwd,'check.py'),'print(1)')
      return 'Done'
    }
    if (scenario==='echo') {
      await onTool('dispatch',{...author('Fix typo'),routineCheck:'README.md'})
      onActivity({id:'echo',kind:'commandExecution',detail:'echo README.md',status:'completed',exitCode:0})
    } else {
      await onTool('dispatch',{...author('Build CLI'),verification:'independent',stage,outputs:scenario==='missing-scope' ? [] : ['check.py','report.html']})
      await onTool('dispatch',{...author('Write report'),verification:'team',outputs:['report.html']})
    }
    return 'Finished'
  }}
  await runTurn({project:{cwd,bots},task:{threads:{}},turn,codex,save(){}})
  return {turn,offered}
}

test('team report preserves the independent CLI checkpoint without claiming full review',async t=>{
  const {turn} = await trial(t,'report')
  assert.deepEqual(turn.jobs.map(j=>j.name),['Writer','Reviewer','Writer'])
  assert.equal(turn.jobs[1].reviewState,'stage')
  assert.ok(!turn.reviewState && !turn.dispatchError)
  assert.equal(turn.quality.state,'completed')
  assert.deepEqual(turn.quality.stages,[{name:'Reviewer',stage,summary}])
})

test('changing previously reviewed code during the report keeps the turn incomplete',async t=>{
  const {turn} = await trial(t,'changed')
  assert.equal(turn.jobs[1].reviewState,'stage')
  assert.equal(turn.reviewState,'incomplete')
  assert.equal(turn.quality.state,'incomplete')
})

for (const scenario of ['deleted','missing-scope']) {
  test('cannot carry a checkpoint forward with '+scenario+' evidence',async t=>{
    const {turn} = await trial(t,scenario)
    assert.equal(turn.reviewState,'incomplete')
    assert.ok(turn.quality.issue)
    assert.equal(turn.quality.stages,undefined)
  })
}

test('an unrelated team edit cannot clear an open material finding',async t=>{
  const {turn} = await trial(t,'blocker')
  assert.equal(turn.jobs[1].openFindings.length,1)
  assert.ok(['incomplete','changes'].includes(turn.reviewState))
  assert.ok(['incomplete','changes'].includes(turn.quality.state))
})

test('echoing the filename cannot certify a routine edit',async t=>{
  const {turn} = await trial(t,'echo')
  assert.equal(turn.jobs[0].status,'done')
  assert.notEqual(turn.reviewState,'pass')
  assert.notEqual(turn.quality?.state,'pass')
  assert.ok(!turn.quality?.checks.some(c=>c.status==='passed' && c.name.includes('README.md')))
})

test('default chief, author and reviewer tools omit verify_totals',async t=>{
  const {offered} = await trial(t,'report')
  assert.equal(offered.length,4)
  assert.ok(offered[0].includes('dispatch'))
  assert.ok(!offered.flat().includes('verify_totals'))
})

async function selectedTurn(reviewRequirement, access='approval') {
  const choice = {model:'local',effort:'low',modelReason:'Small edit',effortReason:'Single file'}
  const prompt = {
    none:'Fix a typo in README.md',
    both:'Independently check the script before using it, then independently check the final report.',
    final:'Update the notes and get independent review of the final result',
    stage:'Get the script independently reviewed before reporting the results',
  }[reviewRequirement]
  const turn = {prompt,jobs:[],access,modelPinned:false,effortPinned:false}
  const calls = []
  const codex = {async run(options) {
    calls.push(options)
    if (options.selectionOnly) {
      return JSON.stringify({...choice,direct:reviewRequirement==='none',reviewRequirement})
    }
    if (options.onTool && reviewRequirement!=='none') {
      await options.onTool('dispatch',{verification:'team',assignments:[
        {...choice,botId:'author',prompt:'Update notes',roleReason:'Owns notes'},
      ]})
    }
    return 'Done'
  }}
  await runTurn({turn,task:{threads:{}},project:{cwd:process.cwd(),bots:[{id:'author',name:'Writer'}]},
    models:[{id:'local',efforts:['low'],defaultEffort:'low'}],codex,save(){}})
  assert.equal(calls[0].selectionOnly,true)
  assert.equal(calls[0].readOnly,true)
  assert.equal(turn.reviewRequirement,reviewRequirement)
  return {turn,calls}
}

for (const access of ['approval','full']) {
  test('solo Chief keeps '+access+' access without concurrent delegation or independent credit',async ()=>{
    const {turn,calls} = await selectedTurn('none',access)
    assert.equal(calls.length,2)
    const chief = calls[1]
    assert.equal(chief.readOnly,false)
    assert.equal(chief.access,access)
    assert.throws(()=>chief.onTool('dispatch',author('Also edit')), /cannot delegate/)
    assert.deepEqual(turn.jobs,[])
    assert.equal(turn.quality.mode,'self')
    assert.notEqual(turn.quality.state,'pass')
    assert.notEqual(turn.reviewState,'pass')
  })
}

for (const requirement of ['final','stage','both']) {
  test('team-only work leaves mandatory '+requirement+' review incomplete',async ()=>{
    const {turn,calls} = await selectedTurn(requirement)
    assert.equal(calls[1].readOnly,true)
    assert.deepEqual(turn.jobs.map(j=>[j.name,j.status]),[['Writer','done']])
    assert.equal(turn.reviewState,'incomplete')
    assert.equal(turn.quality.state,'incomplete')
  })
}
