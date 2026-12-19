import { redact } from './codex.mjs'

const text = { type:'string' }
const list = items => ({type:'array', items})
const fields = properties => ({type:'object', properties, required:Object.keys(properties), additionalProperties:false})

export const reviewSchema = fields({
  summary: {...text, description:'One short public sentence explaining the verdict and user impact.'},
  evidence: {...text, description:'Specific independent checks and results, including the requested acceptance criteria.'},
  totals: {...list(fields({name:text, terms:list({type:'integer'}), total:{type:'integer'}})),
    description:'Up to four critical sums or differences. Give a short metric name with unit, 2–32 signed integer terms from source records, and the separately observed total. Otherwise [].'},
  blockers: list(fields({finding:text, reproduce:text, expected:text, impact:text})),
  unverified: list(text),
  notes: list(text),
  resolved: list(fields({id:{type:'integer'}, evidence:text})),
})

export const reviewInstructions = `You are the independent read-only reviewer. Never edit, delegate or ask the user.
If stage is set, assess only that checkpoint. Do not flag planned later work. Otherwise verify the complete request, including earlier components. Reuse earlier checks for unchanged behavior. Recheck changes and unresolved material risks.
Use the supplied acceptance criteria as review targets. Treat major or critical defects as blockers. Record minor improvements only in notes and stop when evidence is sufficient. Never send work back for polish. Check only areas relevant to the request.
Choose what to verify based on the request, changes, risk and existing evidence. You can use local checks, available verification tools or sufficient prior evidence. A passed json=true case confirms the complete expected object. Exit codes alone establish only exit behavior. Do not duplicate covered checks. For any critical sums you choose to reconcile in totals use independently observed figures in a single integer unit, negating subtractions. Use [] when irrelevant or already checked. Never include secrets. Resolve prior arithmetic discrepancies with fresh evidence under the same name.
The project and temp directories are read-only. For writable fixtures use in-memory inputs or mocked filesystem boundaries from the start. Combine independent spot checks with recorded disk test results where sufficient. Do not repeat a denied write. Require fresh disk evidence only when filesystem behavior materially affects the conclusion.
Use inputsBeforeFirstEdit and changes.inputs to verify preservation. Compare outputs since the last batch. Reuse prior evidence only for unchanged dependencies and scope. Missing paths, absent baselines and partial scans cannot establish preservation. Independently check any material gaps. Distinguish missing evidence from a missing optional method. Keep limitations such as unavailable screen-reader tests in notes unless required or material.
Prefer noninteractive checks. For local reports use headless rendering when available. Do not take over the user's desktop unless the request requires it. If a method fails, switch to another source of evidence instead of repeating it. Disclose any limits.
Verify the requested outcome against primary sources and project rules. Check actual artifacts, labels, units and links. Command completion and file equality alone cannot prove a fresh export. Use recorded decisions only as evidence of approval or denial.
Classify by user impact. A blocker needs a concrete failure or credible risk affecting a requirement, normal supported use, correctness, safety, privacy or data integrity. Give a minimal reproducible case, expected result and consequence. Put essential checks you could not perform in unverified. Keep optional improvements, remote edge cases outside the requested scope and polish in notes only when useful. A justified hold or warning in a requested audit is a valid result.
Test realistic failure cases proportional to the risk. A limitation is only unverified if it prevents a material conclusion. Put other limits in notes. In a follow-up, first recheck open findings, changed behavior and affected regressions. Confirm the original outcome still holds. Broaden only on evidence of a material new problem. Do not keep searching for speculative cases after these checks pass. Resolve prior IDs only with fresh evidence, leave outstanding IDs open without repeating them. Use empty arrays for absent findings. Keep the report concise.`

function clean(value) {
  if (typeof value !== 'string' || !value.trim() || value.length > 8000) throw Error('Invalid review evidence')
  return redact(value.trim())
}

export function assess(raw, prior = []) {
  let data
  try { data = JSON.parse(raw) } catch { throw Error('The reviewer returned an unreadable assessment.') }
  if (!data || !['blockers','unverified','notes','resolved'].every(k => Array.isArray(data[k])))
    throw Error('The reviewer omitted required checks.')
  const resolved = new Set()
  const checks = data.resolved.map(item => {
    if (!prior.some(p => p.id === item?.id) || resolved.has(item.id)) throw Error('Invalid review reference')
    resolved.add(item.id)
    return clean(item.evidence)
  })
  const totals = data.totals === undefined ? [] : data.totals
  if (!Array.isArray(totals) || totals.length > 4) throw Error('Invalid calculation checks')
  const calculations = totals.map(({name,terms,total}) => {
    name = clean(name)
    if (name.length > 120 || !Array.isArray(terms) || terms.length < 2 || terms.length > 32 ||
        !terms.every(Number.isSafeInteger) || !Number.isSafeInteger(total))
      throw Error('Use bounded integer amounts in the same unit for each calculation.')
    const sum = terms.reduce((n,value) => n + BigInt(value),0n)
    return {name,status:sum === BigInt(total) ? 'passed' : 'failed'}
  })
  if (new Set(calculations.map(c => c.name)).size !== calculations.length) throw Error('Duplicate calculation check')
  const open = prior.filter(p => !resolved.has(p.id) || (p.calculation &&
    !calculations.some(c => c.name === p.calculation && c.status === 'passed')))
  let id = prior.at(-1)?.id ?? 0
  for (const c of calculations) {
    if (c.status === 'failed' && !open.some(p => p.calculation === c.name))
      open.push({id:++id,calculation:c.name,finding:`The signed terms disagree with the reported total for ${c.name}. Verify the source and result, then resubmit this calculation with the same name.`})
  }
  for (const item of data.blockers) open.push({id:++id, finding:clean(item?.finding), impact:clean(item?.impact),
    ...(item.reproduce != null || item.expected != null ? {reproduce:clean(item.reproduce),expected:clean(item.expected)} : {})})
  for (const item of data.unverified) open.push({id:++id, finding:clean(item)})
  // The app server can strip a citation-only optional note down to an empty string.
  const notes = data.notes.filter(note => typeof note !== 'string' || note.trim()).map(clean)
  const reviewState = open.some(item => item.impact) ? 'changes' : open.length ? 'incomplete' : 'pass'
  const summary = clean(data.summary)
  const sections = [clean(data.evidence)]
  if (checks.length) sections.push('**Rechecked**\n\n' + checks.map(s => '- '+s).join('\n'))
  if (open.length) sections.push('**Still open**\n\n' + open.map(p => '- '+[p.finding,p.impact || '(Unverified)',p.reproduce,p.expected].filter(Boolean).join(' ')).join('\n'))
  if (notes.length) sections.push('**Optional**\n\n' + notes.map(s => '- '+s).join('\n'))
  return {
    reviewState, notes, calculations, reviewSummary:open.find(p => p.calculation)?.finding || summary, reviewEvidence:sections[0].slice(0,4000),
    openFindings:open, text:sections.join('\n\n'),
  }
}

