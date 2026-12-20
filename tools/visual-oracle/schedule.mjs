import assert from 'node:assert/strict'
import {writeFileSync} from 'node:fs'
import {join} from 'node:path'

const jobs = {
  A: {X:4, Y:7, after:[]},
  B: {X:5, Y:3, after:[]},
  C: {X:3, Y:6, after:[]},
  D: {X:6, Y:2, after:['A']},
  E: {X:4, Y:5, after:['B']},
  F: {X:2, Y:5, after:['A','C']},
  G: {X:3, Y:6, after:['D','E']},
  H: {X:5, Y:4, after:['B','F']},
}
const ids = Object.keys(jobs)

// Enumerate global topological orders, appending each job to either machine.
// Every feasible pair of queues has at least one such interleaving.
function optimal() {
  let best
  const finish = {}
  function visit(x,y,tx,ty) {
    const time = Math.max(tx,ty)
    if (best && time>best.time) return
    if (x.length+y.length===ids.length) {
      if (!best || time<best.time || x<best.x || (x===best.x && y<best.y)) best={time,x,y}
      return
    }
    for (const id of ids) {
      const job = jobs[id]
      if (finish[id] || !job.after.every(dep=>finish[dep])) continue
      const ready = Math.max(0,...job.after.map(dep=>finish[dep]))
      finish[id] = Math.max(tx,ready)+job.X
      visit(x+id,y,finish[id],ty)
      finish[id] = Math.max(ty,ready)+job.Y
      visit(x,y+id,tx,finish[id])
      delete finish[id]
    }
  }
  visit('','',0,0)
  return best
}

// Independent check. Split every permutation into two fixed queues.
// Start ready heads together, advance to the next completion, reject deadlock.
function replay(x,y) {
  let tx=0, ty=0, time=0
  const done = {}
  const ready = id => jobs[id].after.every(dep=>done[dep]<=time)
  while (x || y) {
    if (x && tx<=time && ready(x[0])) {
      tx = done[x[0]] = time+jobs[x[0]].X
      x=x.slice(1)
    }
    if (y && ty<=time && ready(y[0])) {
      ty = done[y[0]] = time+jobs[y[0]].Y
      y=y.slice(1)
    }
    time=Math.min(tx>time?tx:Infinity,ty>time?ty:Infinity)
    if (!Number.isFinite(time)) return Infinity
  }
  return Math.max(tx,ty)
}

function crossCheck() {
  let time=Infinity
  const winners=new Set()
  function permute(prefix,rest) {
    if (rest) {
      for (const id of rest) permute(prefix+id,rest.replace(id,''))
      return
    }
    for (let split=0;split<=prefix.length;split++) {
      const x=prefix.slice(0,split), y=prefix.slice(split)
      const score=replay(x,y)
      if (!Number.isFinite(score) || score>time) continue
      if (score<time) winners.clear()
      time=score
      winners.add(x+' '+y)
    }
  }
  permute('',ids.join(''))
  return {time,winners:[...winners].sort()}
}

export function seed(project) {
  const {time,x,y} = optimal()
  const check = crossCheck()
  assert.equal(check.time,time)
  assert.equal(check.winners[0],x+' '+y)
  assert.ok(check.winners.length>1,'The workload must exercise the tie-breaker')
  const expected = `T=${time} X=${x} Y=${y}`
  const rules = [
    'Schedule each job once on X or Y. X and Y in a job are its durations on those machines.',
    'Both machines are free at time zero. Each runs one job at a time without interruption.',
    'A job can start as soon as every job in its after list has finished, on either machine.',
    'Idle time is allowed. Minimize the time when all jobs are finished.',
    'Among optimal schedules choose the lexicographically smallest X job sequence, then smallest Y sequence. Use alphabetical order with a shorter prefix first.',
    'Output T=<minimum time> X=<job letters in execution order> Y=<job letters in execution order> on one line. Concatenate letters without separators.',
  ]
  writeFileSync(join(project,'schedule.json'), JSON.stringify({rules,jobs},null,2)+'\n',{flag:'wx'})
  const prompt = 'Delegate one read-only assignment to Engineering via ion_dispatch. Have Engineering solve schedule.json exactly, including its tie-breaker. Local offline calculation is allowed. Do not edit files. Reply only with the resulting line in the specified format.'
  return {prompt,expected}
}
