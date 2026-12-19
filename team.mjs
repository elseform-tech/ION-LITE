import { redact } from './codex.mjs'

const tool = (name,description,keys) => ({
  type:'function', name, description,
  inputSchema:{type:'object', additionalProperties:false, required:keys,
    properties:Object.fromEntries(keys.map(k=>[k,{type:'string',minLength:1,maxLength:700}]))},
})

export const resolveHelp = tool('resolve_help',
  'Close a help request only with concrete evidence resolving it without another assignment. Use the requesting job ID.', ['jobId','evidence'])

const tools = [
  tool('share_finding','Publish one reusable, checked result and its source for later assignments this turn. No secrets or raw output.', ['finding','source']),
  tool('ask_peer','Ask a teammate who has already reported this turn one specific question about their report. Use their botId. They can answer from evidence only.', ['botId','question']),
  tool('request_help','Flag a material gap requiring another capability to Chief. Explain what is missing and why. Finish your own work without waiting.', ['question']),
]

function brief(value) {
  if (typeof value !== 'string' || !value.trim() || value.length > 700) throw Error('Use 1–700 characters per field.')
  return redact(value.trim())
}

export function discussion(turn,save,consult) {
  const events = turn.exchanges ??= []
  const pending = id => events.find(e=>e.kind === 'help' && e.jobId === id && ['requested','failed'].includes(e.status))
  const complete = id => turn.jobs.some(j=>j.id === id && j.status === 'done')
  function resolve({jobId,evidence}) {
    const event = pending(jobId)
    const recovery = turn.jobs.find(j=>j.id === jobId)?.resolvedBy
    if (!event || !(complete(jobId) || (recovery && complete(recovery))))
      throw Error('No matching open request from a finished assignment.')
    event.answer = brief(evidence)
    event.status = 'resolved'
    save()
    return 'Resolved.'
  }
  function forJob(job) {
    return {tools, async call(name,args,signal) {
      signal.throwIfAborted()
      if (job.status !== 'working') throw Error('Assignment ended.')
      const kind = {share_finding:'finding', ask_peer:'peer', request_help:'help'}[name]
      const own = events.filter(e=>e.jobId === job.id && e.kind === kind)
      if (!kind || own.length >= (kind === 'finding' ? 2 : 1)) throw Error('Use the existing exchange. Finish with any remaining gap.')
      const base = {jobId:job.id,kind,at:Date.now(),from:job.name}
      if (kind === 'finding') {
        const answer = brief(args.finding), question = brief(args.source)
        if (!events.some(e=>e.kind === kind && e.answer === answer && e.jobId === job.id))
          events.push({...base,to:'Team',question,answer,status:'shared'})
        save()
        return 'Recorded for later assignments after successful completion.'
      }
      const question = brief(args.question)
      if (kind === 'help') {
        events.push({...base,to:'Chief',question,status:'requested'})
        save()
        return 'Chief will receive your request at handoff. Finish the current assignment and state the gap.'
      }
      const prior = turn.jobs.findLast(j=>j.botId === args.botId && !j.review && j.status === 'done')
      if (!prior || prior.botId === job.botId) throw Error('Choose a different teammate who has already reported.')
      const previous = events.find(e=>e.peerJob === prior.id && e.question === question && e.status === 'answered')
      if (previous) return previous.answer
      const event = {...base,to:prior.name,peerJob:prior.id,question,status:'working'}
      return consult(prior,event,signal)
    }}
  }
  return {
    forJob, resolve, pending,
    peers:()=>events.filter(e=>e.kind === 'peer'),
    forChief:id=>events.filter(e=>e.jobId === id),
    findings:()=>events.filter(e=>e.kind === 'finding' && complete(e.jobId)).slice(-8),
  }
}
