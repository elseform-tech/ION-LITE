// Grandfather each existing metric independently. An improvement lowers its ceiling.
export const limits = {cyclomatic:15,cognitive:20,lines:100}

export function regressions(current,previous) {
  const groups = new Map()
  for (const f of previous) {
    if (!groups.has(f.key)) groups.set(f.key,[])
    groups.get(f.key).push(f)
  }

  // Match unchanged siblings first so inserting a callback cannot inherit the
  // allowance of another anonymous function in the same scope.
  const metrics = Object.keys(limits)
  const unmatched = current.filter(f=>{
    const group = groups.get(f.key)
    const index = group?.findIndex(old=>metrics.every(metric=>old[metric]===f[metric])) ?? -1
    if (index<0) return true
    group.splice(index,1)
    return false
  })
  const failures = []
  for (const f of unmatched) {
    const old = groups.get(f.key)?.shift()
    for (const metric of metrics) {
      const ceiling = Math.max(limits[metric],old?.[metric] ?? 0)
      if (f[metric]>ceiling) failures.push({f,metric,ceiling})
    }
  }
  return failures
}
