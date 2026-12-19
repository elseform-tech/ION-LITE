import test from 'node:test'
import assert from 'node:assert/strict'
import {mkdtemp, mkdir, writeFile, realpath, rm} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {runTurn} from './run.mjs'
import {acceptance} from './quality.mjs'
import {assess} from './review.mjs'

const pass = JSON.stringify({summary:'Ready',evidence:'Inspected the result',notes:['Optional refinement'],resolved:[],blockers:[],unverified:[]})
const edit = {assignments:[{botId:'author',prompt:'Update notes'}]}
test('arithmetic is exact across intermediate overflow, bounded and omitted from history',()=>{
  const amounts = (terms,total)=>assess(JSON.stringify({...JSON.parse(pass),totals:[{name:'Balance',terms,total}]}))
  const max = Number.MAX_SAFE_INTEGER
  const verified=amounts([max,2,-max],2)
  assert.equal(verified.reviewState,'pass')
  assert.ok(!JSON.stringify(verified).includes(String(max)))
  assert.equal(amounts([max,2,-max],1).reviewState,'incomplete')
  assert.throws(()=>amounts([max+1,1],1),/integer/)
  assert.throws(()=>amounts([0.1,0.2],0.3),/integer/)
  assert.throws(()=>amounts(Array(33).fill(1),33),/integer/)
})
async function execute(t,prompt,run,threads={}) {
  const cwd = await realpath(await mkdtemp(join(tmpdir(),'ion-quality-')))
  t.after(()=>rm(cwd,{force:true,recursive:true}))
  const turn={prompt,jobs:[]}
  await runTurn({turn,task:{threads},project:{cwd,bots:[{id:'author'},{id:'auditor',reviewer:true}]},save(){},codex:{run}})
  return turn
}

test('direct replies have no helper or review, routine edits require only a single author', async t=>{
  const direct = await execute(t,'What does this mean?', async ()=>'A direct answer')
  assert.equal(direct.jobs.length,0)
  assert.equal(direct.quality,undefined)
  const turn = await execute(t,'Fix a typo', async ({onTool,onActivity,cwd})=>{
    if (!onTool) { await writeFile(join(cwd,'README.md'),'Title'); return 'Corrected the title' }
    await onTool('dispatch',{...edit,routineCheck:'README.md'})
    onActivity({id:'after',kind:'commandExecution',status:'completed',detail:'cat README.md',exitCode:0})
    return 'Checked the spelling'
  })
  assert.equal(turn.jobs.length,1)
  assert.equal(turn.quality.mode,'team')
  assert.equal(turn.quality.reviews,0)
  assert.equal(turn.quality.checks[0].status,'passed')
})

test('Chief requests independent review with chosen criteria and optional notes need no additional reviewers', async t=>{
  const turn=await execute(t,'Review payment permissions independently',async({onTool,outputSchema,prompt})=>{
    if(outputSchema) {
      assert.match(prompt,/Reject unauthorized changes/)
      return pass
    }
    if(!onTool) return 'Changed'
    await onTool('dispatch',{...edit,verification:'independent',criteria:['Reject unauthorized changes']})
    return 'Finished'
  })
  assert.equal(turn.jobs.length,2)
  assert.equal(turn.quality.state,'pass')
  assert.equal(turn.quality.reviews,1)
  assert.deepEqual(turn.quality.notes,['Optional refinement'])
  assert.ok(turn.quality.criteria.includes('Reject unauthorized changes'))
  assert.ok(!turn.quality.criteria.some(s=>s.includes('chart')))
  assert.throws(()=>acceptance('test',{criteria:['']}),/observable/)
  const detailed = 'Verify the boundary cases in the source inventory. '.repeat(8).trim()
  assert.equal(acceptance('test',{criteria:[detailed]})[0],detailed)
})

test('model approval cannot override changed inputs or missing outputs, repaired files are rechecked',async t=>{
  let round=0
  const turn=await execute(t,'Preserve inputs and write a summary',async ({onTool,outputSchema,cwd})=>{
    if (outputSchema) return pass
    if (!onTool) {
      await writeFile(join(cwd,'inputs/data'),++round===1 ? 'incorrect' : 'frozen')
      if (round===2) await writeFile(join(cwd,'output.md'),'Summary')
      return 'Done'
    }
    await mkdir(join(cwd,'inputs'))
    await writeFile(join(cwd,'inputs/data'),'frozen')
    const batch={...edit,outputs:['output.md']}
    const first=JSON.parse(await onTool('dispatch',batch)).at(-1)
    assert.equal(first.reviewState,'changes')
    assert.deepEqual(first.fileChecks.map(c=>c.status),['failed','failed'])
    await onTool('dispatch',batch)
    return 'Repaired'
  })
  assert.equal(turn.quality.state,'pass')
  assert.deepEqual(turn.quality.checks.map(c=>c.status),['passed','passed'])
  assert.equal(turn.quality.reviews,2)
})

test('an entirely omitted unsafe output leaves verification incomplete',async t=>{
  const turn=await execute(t,'Update private settings',async ({onTool,outputSchema})=>{
    if(outputSchema) return pass
    if(onTool) await onTool('dispatch',{...edit,outputs:['.env']})
    return 'Finished'
  })
  assert.equal(turn.quality.state,'incomplete')
  assert.equal(turn.quality.checks[0].status,'unverified')
})

test('an intermediate decision covers only the checkpoint and the final pass stops redundant review',async t=>{
  const turn=await execute(t,'Test Python and prepare an accessible chart',async ({onTool,outputSchema,cwd,prompt})=>{
    if (outputSchema) return pass
    if (!onTool) {
      if(prompt.includes('Finish chart')) await writeFile(join(cwd,'report.html'),'Result')
      return 'Done'
    }
    const first=JSON.parse(await onTool('dispatch',{...edit,stage:'Test the CLI',outputs:['report.html'],criteria:['Check chart labels']})).at(-1)
    assert.equal(first.reviewState,'stage')
    assert.deepEqual(first.fileChecks,[])
    const last=JSON.parse(await onTool('dispatch',{assignments:[{botId:'author',prompt:'Finish chart'}]})).at(-1)
    assert.equal(last.reviewState,'pass')
    const [reused]=JSON.parse(await onTool('dispatch',{assignments:[{botId:'auditor',reviewOnly:true,prompt:'Repeat'}]}))
    assert.equal(reused.id,last.id)
    return 'Done'
  })
  assert.equal(turn.jobs.length,4)
  assert.equal(turn.quality.reviews,2)
  assert.equal(turn.quality.state,'pass')
  assert.match(turn.quality.criteria.join(' '),/chart labels/)
})

test('inconsistent signed amounts prevent a pass until a matching recalculation',async t=>{
  let round=0
  const turn = await execute(t,'Calculate remaining bytes',async ({onTool,outputSchema})=>{
    if (outputSchema) {
      round++
      const totals = round===2 ? [] : [{name:'Remaining bytes',terms:[8192,-6930],total:round===1 ? 1263 : 1262}]
      return JSON.stringify({...JSON.parse(pass),totals,resolved:round===1 ? [] : [{id:1,evidence:'Checked again'}]})
    }
    if (!onTool) return 'Calculated'
    let result=JSON.parse(await onTool('dispatch',edit)).at(-1)
    assert.equal(result.reviewState,'incomplete')
    assert.match(result.reviewSummary,/Remaining bytes/)
    for (const evidence of ['Read original records again','Use the signed byte difference']) {
      result=JSON.parse(await onTool('dispatch',{assignments:[{botId:'auditor',prompt:'Reconcile',reviewOnly:true}],evidence})).at(-1)
      assert.equal(result.reviewState,round===2?'incomplete':'pass')
    }
    return 'Verified'
  })
  assert.equal(turn.quality.state,'pass')
  assert.deepEqual(turn.quality.checks,[{name:'Arithmetic · Remaining bytes',status:'passed'}])
})

test('team verification can omit registered checks or request a subset without a reviewer',async t=>{
  const cwd = await realpath(await mkdtemp(join(tmpdir(),'ion-team-only-')))
  t.after(()=>rm(cwd,{force:true,recursive:true}))
  const calls=[]
  const project={cwd,bots:[{id:'owner'},{id:'auditor',reviewer:true}]}
  const checks={cases:[],reports:['first.html','second.html']}
  const verifyHtml=async(_,file)=>{
    calls.push(file)
    return {screens:[320,390,660,1280].map(width=>({width,crampedRows:0,missingAnchors:0,overflow:0,brokenImages:0}))}
  }
  for(const mode of ['direct','no checks','owner','chief']){
    const turn={prompt:'Explain a financial chart',jobs:[]}
    const codex={run:async({onTool,extensions,outputSchema})=>{
      assert.equal(outputSchema,undefined)
      if(onTool && mode!=='direct') await onTool('dispatch',{verification:'team',assignments:[{botId:'owner',prompt:'Update notes'}]})
      if(mode===(onTool?'chief':'owner')) await extensions.call('verify_cases',{names:['Report · second.html']})
      return 'Done'
    }}
    await runTurn({turn,task:{threads:{}},project,checks,verifyHtml,codex,save(){}})
    assert.equal(turn.jobs.length,mode==='direct'?0:1)
    if (mode==='direct'||mode==='no checks') assert.equal(turn.quality,undefined)
    else {
      assert.equal(turn.quality.state,'completed')
      assert.equal(turn.quality.reviews,0)
      assert.deepEqual(turn.quality.checks,[{name:'Report · second.html',status:'passed'}])
    }
  }
  assert.deepEqual(calls,['second.html','second.html'])
})

test('legacy arithmetic calls on resumed threads retain failures across other successes and can be rechecked',async t=>{
  for (const fix of [false,true]) {
    const turn=await execute(t,'Calculate balance',async({extensions,onTool})=>{
      const check=(name,total)=>extensions.call('verify_totals',{totals:[{name,terms:[10,-3],total}]})
      if (onTool) {
        await onTool('dispatch',{...edit,verification:'team'})
        await check('Other',7)
        if(fix) await check('Balance',7)
      } else await check('Balance',8)
      return 'Done'
    },{chief:'old-chief',author:'old-author'})
    assert.equal(turn.quality.state,fix?'completed':'incomplete')
    assert.equal(turn.quality.checks.length,2)
    assert.equal(turn.quality.checks[0].status,fix?'passed':'failed')
  }
})

test('a later team edit invalidates independent approval and preserves input protection',async t=>{
  const turn=await execute(t,'Edit notes',async({onTool,cwd,outputSchema,prompt})=>{
    if (outputSchema) return pass
    if (onTool) {
      await mkdir(join(cwd,'inputs'))
      await writeFile(join(cwd,'inputs/data'),'original')
      await onTool('dispatch',{...edit,verification:'independent'})
      await onTool('dispatch',{verification:'team',assignments:[{botId:'author',prompt:'Follow-up'}],
        reopen:{evidence:'New requirement',impact:'Missing result'}})
    } else if (prompt.endsWith('Follow-up')) await writeFile(join(cwd,'inputs/data'),'changed')
    else await writeFile(join(cwd,'notes'),'Title')
    return 'Done'
  })
  assert.equal(turn.quality.mode,'team')
  assert.equal(turn.quality.state,'incomplete')
  assert.equal(turn.jobs[1].superseded,true)
  assert.equal(turn.quality.checks[0].status,'failed')
})
