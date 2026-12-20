import {writeFileSync} from 'node:fs'
import {join} from 'node:path'

export function seed(project) {
  function csv(name,header,rows) {
    writeFileSync(join(project,name),[header,...rows.map(row=>row.join(','))].join('\n')+'\n',{flag:'wx'})
  }
  const instruction = 'Delegate in a single concurrent batch to exactly Research and QA. Both assignments must be read-only (reviewOnly true), no dependencies. If supported use parallel 2 and team verification. No other agents, edits or network. Chief must not inspect files. Pass these instructions to each worker and wait for both reports. '
  if (process.env.ION_TEAM_CASE==='capacity') {
    const traffic = Array.from({length:64},(_,i)=>[i%7?'prod':'test',i,19+(i*83)%131])
    const nodes = Array.from({length:18},(_,i)=>['zone'+i%4,i%5?'up':'down',22+(i*23)%40])
    csv('traffic.csv','scope,minute,requests',traffic)
    csv('nodes.csv','zone,state,capacity',nodes)
    const counts = traffic.map(([scope,,n])=>scope==='prod'?n:0)
    const peak = Math.max(...counts.slice(4).map((_,i)=>counts.slice(i,i+5).reduce((a,b)=>a+b)))
    const zones = [0,1,2,3].map(id=>nodes.reduce((sum,[zone,state,n])=>sum+(zone==='zone'+id && state==='up'?n:0),0))
    const remaining = zones.reduce((a,b)=>a+b)-Math.max(...zones)
    const teams = [
      {department:'Demand',botId:'research',name:'Research',report:'PEAK '+peak},
      {department:'Resilience',botId:'qa',name:'QA',report:'SURVIVE '+remaining},
    ]
    const expected = 'PEAK '+peak+' SURVIVE '+remaining+' SPARE '+(5*remaining-peak)
    const prompt = '@Demand @Resilience '+instruction+
      'Research reads only traffic.csv. Find the maximum total production requests in any five consecutive clock minutes. Test rows count as zero and minutes must stay in place. Report exactly PEAK <total>. '+
      'QA reads only nodes.csv. Sum capacity per minute of up nodes by zone. Find the minimum remaining total capacity per minute after losing any one entire zone. Report exactly SURVIVE <capacity>. '+
      'Chief computes five-minute spare = 5 times surviving capacity minus peak requests. Answer only PEAK <total> SURVIVE <capacity> SPARE <spare> with plain integer values.'
    return {prompt,expected,teams}
  }
  // Corrections deliberately straddle the originals in file order.
  const ledger = Array.from({length:36},(_,i)=>['T'+i,1,i%7?'posted':'void',1301+i*113])
  for (let i=0;i<36;i+=4) ledger.unshift(['T'+i,2,i%12?'posted':'void',-171-i*13])
  ledger.push(ledger[9])
  csv('ledger.csv','id,revision,state,cents',ledger)
  const latest = new Map(ledger.slice().sort((a,b)=>a[1]-b[1]).map(row=>[row[0],row]))
  const posted = [...latest.values()].filter(row=>row[2]==='posted')
  const net = posted.reduce((sum,row)=>sum+row[3],0)

  const outages = Array.from({length:30},(_,i)=>{
    const start = (i*97)%540-28
    return [i%5?'prod':'test',start,start+7+i%6*5]
  })
  outages.push(['prod',465,505],outages[1])
  csv('outages.csv','environment,start,end',outages)
  const minutes = Array.from({length:480},(_,m)=>outages.some(([env,a,b])=>env==='prod' && a<=m && m<b))
  const down = minutes.filter(Boolean).length
  const runs = minutes.filter((v,i)=>v && !minutes[i-1]).length
  const teams = [
    {department:'Revenue',botId:'research',name:'Research',report:'POSTED '+posted.length+' NET '+net},
    {department:'Reliability',botId:'qa',name:'QA',report:'RUNS '+runs+' DOWN '+down}
  ]
  const expected = teams.map(t=>t.report).join(' ')+' ADJUSTED '+(net-37*down-95*runs)
  const prompt = '@Revenue @Reliability '+instruction+
    'Research reads only ledger.csv. Keep the highest numeric revision per id, ignore identical duplicates, then count posted rows and sum their signed cents. Report exactly POSTED <count> NET <cents>. '+
    'QA reads only outages.csv. For prod only, clip half-open intervals to [0,480), union overlaps and touching intervals, count contiguous runs and total distinct minutes down. Report exactly RUNS <count> DOWN <minutes>. '+
    'Chief computes adjusted cents = net minus 37 per minute down minus 95 per run. Reply only POSTED <count> NET <cents> RUNS <count> DOWN <minutes> ADJUSTED <cents> with plain integer values.'
  return {prompt,expected,teams}
}

export function verify(result,turn,jobs) {
  const teams=turn.departmentMentions
  result.members=jobs.map(j=>({botId:j.botId,model:j.model,effort:j.effort,department:j.department?.name,
    readOnly:j.reviewOnly===true,status:j.status,startMs:j.startedAt-turn.at,endMs:j.endedAt-turn.at}))
  const valid=turn.status==='done' && teams?.length===2 && jobs.length===2 &&
    teams.every(team=>jobs.some(j=>j.department?.id===team.id && j.reviewOnly===true && j.status==='done' &&
      result.jobs.some(row=>row.id===j.id && row.correct && row.report===j.text.trim().replace(/^`(.*)`$/,'$1'))))
  result.overlapMs=Math.min(...jobs.map(j=>j.endedAt))-Math.max(...jobs.map(j=>j.startedAt))
  if (!valid) console.error({status:turn.status,groups:teams?.length,persisted:jobs.map(j=>({matched:teams?.some(team=>team.id===j.department?.id),row:result.jobs.some(row=>row.id===j.id),size:j.text?.length}))})
  if (!valid || !result.members.every(m=>m.model===result.model && m.effort===result.effort) || !result.correct || result.hidden || result.timerSamples || !result.overlapObserved || !(result.overlapMs>0)) {
    console.error('ION_ATTEMPT '+JSON.stringify({...result,answer:undefined,jobs:undefined}))
    throw Error('Check department results, visibility and concurrency')
  }
}
