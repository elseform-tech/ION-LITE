import { readFileSync } from 'node:fs'

// Match identical prompts within this invocation without exporting prompt text or project names.
const workloads = new Map()
const files = process.argv.slice(2)
if (!files.length) throw Error('Supply one or more projects.json files in comparison order.')
for (const [profile, file] of files.entries()) {
  for (const project of JSON.parse(readFileSync(file, 'utf8'))) {
    for (const task of project.tasks) for (const turn of task.turns) {
      if (!workloads.has(turn.prompt)) workloads.set(turn.prompt, workloads.size + 1)
      const reviews = turn.jobs.filter(job => job.review)
      const duration = item => item.endedAt >= item.startedAt ? item.endedAt - item.startedAt : null
      const first = reviews[0]?.startedAt
      console.log(JSON.stringify({
        profile:profile + 1, workload:workloads.get(turn.prompt), status:turn.status,
        totalMs:duration(turn), agents:new Set(turn.jobs.map(job => job.botId)).size,
        departments:new Set(turn.jobs.map(job => job.department?.id).filter(Boolean)).size,
        assignments:turn.jobs.length, reviews:reviews.length,
        reviewMs:reviews.every(job => duration(job) !== null) ? reviews.reduce((ms, job) => ms + duration(job),0) : null,
        fromFirstReviewMs:turn.endedAt >= first ? turn.endedAt - first : null,
        verdict:turn.reviewState ?? null,
      }))
    }
  }
}
