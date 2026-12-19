const presets = new Map([['lean',[3,2]], ['balanced',[6,3]], ['swarm',[12,6]]])

export function resolveResources(value = {mode:'auto'}) {
  const {mode} = value ?? {}
  if (mode !== 'auto' && mode !== 'custom' && !presets.has(mode))
    throw Error('Choose a resource mode.')
  const [agents, reads] = presets.get(mode) ?? []
  const {maxAgents = mode === 'auto' ? 12 : agents} = value
  if (!Number.isInteger(maxAgents) || maxAgents < 1 || maxAgents > 12 || (agents && maxAgents !== agents))
    throw Error(agents ? 'This mode limits the team to ' + agents + ' teammates.' : 'Set the team size limit to a whole number from 1 to 12.')
  const limit = Math.min(6,maxAgents)
  const {parallel = mode === 'auto' ? limit : reads} = value
  if (!Number.isInteger(parallel) || parallel < 1 || parallel > limit || (reads && parallel !== reads))
    throw Error(reads ? 'This mode limits work to ' + reads + ' teammates at once.' :
      'Set the limit for teammates working at once to ' + (limit === 1 ? '1.' : 'a whole number from 1 to ' + limit + '.'))
  return {mode,maxAgents,parallel}
}
