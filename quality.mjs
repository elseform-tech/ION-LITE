import { redact } from './codex.mjs'

export function acceptance(request, args) {
  const criteria = args.criteria ?? []
  if (!Array.isArray(criteria) || criteria.length > 12 ||
      criteria.some(s => typeof s !== 'string' || !s.trim() || s.length > 1200))
    throw Error('Provide up to twelve observable criteria, each within 1200 characters.')
  return [...new Set(criteria.map(c => redact(c.trim())))]
}

// The final batch must account for declared deliverables, even if a model says it passed.
export function fileChecks(baseline, latest, changes, stage) {
  if (!baseline || !latest) return []
  const rows = []
  const {inputs,outputs} = latest
  if (baseline.inputs.files.length || baseline.inputs.scope.length > 1 || inputs.files.length ||
      baseline.inputs.status !== 'complete' || inputs.status !== 'complete') {
    const changed = [...changes.inputs.changed,...changes.inputs.added,...changes.inputs.deleted]
    const status = changed.length ? 'failed' : changes.inputs.status !== 'complete' ||
      baseline.inputs.missing.some(p => p !== 'inputs') ? 'unverified' : 'passed'
    rows.push({name:'Protected inputs unchanged',status})
  }
  if (!stage && (outputs.scope.length || outputs.status !== 'complete')) {
    const status = outputs.missing.length ? 'failed' : outputs.status === 'complete' ? 'passed' : 'unverified'
    rows.push({name:'Declared outputs present',status})
  }
  return rows
}

export function qualitySummary(turn, last, stages, measured, issue) {
  const reviews = turn.jobs.filter(j => j.review && j.startedAt).length
  if (!last && !turn.direct && !stages.length && !measured.length && !issue && !turn.reviewState) return
  const checks = last?.superseded ? [] : [...(last?.fileChecks || [])]
  for (const c of last?.superseded ? [] : last?.calculations || [])
    checks.push({name:'Arithmetic · ' + c.name, status:c.status})
  for (const c of measured)
    checks.push({name:c.json ? 'Exact result · ' + c.name : c.name,status:c.status,...(c.reused && {reused:true})})
  const interrupted = turn.dispatchError || turn.jobs.some(j => j.status !== 'done' && !j.resolvedBy && !j.review)
  const state = interrupted ? 'incomplete' : turn.reviewState || 'completed'
  return {mode:last && !last.superseded ? 'independent' : turn.direct ? 'self' : 'team', state, checks, reviews,
    ...(issue && {issue}),
    ...(stages.length && {stages:stages.map(j=>({name:j.name,stage:j.stage,summary:j.reviewSummary}))}),
    criteria:last?.criteria ?? [], notes:last?.notes ?? []}
}
