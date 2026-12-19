import { lstatSync, readFileSync, realpathSync } from 'node:fs'
import { isAbsolute, join, sep } from 'node:path'
import { checkCommand, parseCheckedJson, validExpectation } from './check-command.mjs'

// Only the profile owner registers commands. Neither dispatch nor project content supplies argv.
export function registeredChecks(home, cwd) {
  const file = join(home, 'regressions.json')
  let stat
  try { stat = lstatSync(file) } catch (e) {
    if (e.code === 'ENOENT') return
    throw Error('Cannot read regression configuration.')
  }
  const invalid = () => { throw Error('Check regressions.json in the Ion profile.') }
  if (!stat.isFile() || stat.nlink !== 1 || stat.size > 256000 || realpathSync(file).startsWith(cwd + sep)) invalid()
  let config
  try { config = parseCheckedJson(readFileSync(file, 'utf8'), 40) } catch { invalid() }
  if (!config || Array.isArray(config) || typeof config !== 'object') invalid()
  if (!Object.hasOwn(config,cwd)) return
  const {command,cases,reports = [],dependencies} = config[cwd] ?? {}
  const argv = list => Array.isArray(list) && list.length <= 64 && list.every(v => typeof v === 'string' && !v.includes('\0'))
  if (dependencies !== undefined && (!argv(dependencies) || !dependencies.length || dependencies.length > 16 ||
      new Set(dependencies).size !== dependencies.length || dependencies.some(path =>
        path.length > 384 || /[\\\x00-\x1f\x7f]/.test(path) || path.split('/').some(part => !part || part.startsWith('.'))))) invalid()
  if (!argv(reports) || reports.length > 16 || reports.some(p =>
    p.length > 384 || isAbsolute(p) || p.split('/').includes('..') || !/\.html?$/i.test(p))) invalid()
  if (reports.length && command === undefined && cases === undefined && !dependencies) return {cases:[],reports}
  if (!argv(command) || !command[0] || !isAbsolute(command[0]) || !Array.isArray(cases) ||
      !cases.length || cases.length > 32 || !cases.some(c => c?.expected === 0)) invalid()
  const names = new Set()
  for (const c of cases) {
    if (!c || typeof c.name !== 'string' || !c.name.trim() || c.name.length > 120 || names.has(c.name) ||
        !argv(c.args) || ![0,1,'nonzero'].includes(c.expected)) invalid()
    if (c.expectedJson !== undefined && (c.expected !== 0 || !validExpectation(c.expectedJson))) invalid()
    names.add(c.name)
  }
  return {command,cases,reports,dependencies}
}

// Keep command arguments and snapshot keys out of history and reviewer prompts.
const passes = new WeakMap()
function cacheKey({command,cases,dependencies}, {cwd,executable,snapshot}) {
  if (!dependencies?.length || !snapshot) return
  const {inputs,outputs} = snapshot
  if (![inputs,outputs].every(s => s?.status === 'complete' && !s.issues?.length && Array.isArray(s.files)) ||
      inputs.missing?.length !== 0) return
  const files = dependencies.map(path => outputs.files.find(f => f.path === path))
  if ([...inputs.files,...files].some(f => !f || !/^[0-9a-f]{64}$/.test(f.sha256))) return
  return JSON.stringify([cwd,executable,command,cases,inputs,files])
}

export async function runChecks(suite, options, execute = checkCommand) {
  const {command,cases = [],reports = []} = suite
  const result = {passed:0, total:cases.length + reports.length, failed:[], unverified:[], checks:[]}
  const signal = AbortSignal.any([options.signal,AbortSignal.timeout(60000)])
  function record(check, status, message = check.name) {
    result.checks.push({...check,status})
    if (status === 'passed') result.passed++
    else result[status].push(message)
  }
  signal.throwIfAborted()
  const key = cacheKey(suite,options)
  const prior = passes.get(options.previous)
  const owner = options.turnSignal ?? options.signal
  const reuse = key && prior?.key === key && prior.signal === owner
  for (const [index,{name,args,expected,expectedJson}] of cases.entries()) {
    const json = expectedJson !== undefined
    let actual, matched
    try {
      signal.throwIfAborted()
      if (reuse) {
        actual = prior.codes[index]
        matched = true
      } else {
        const value = await execute({...options,signal,command:[...command,...args],expectedJson})
        const code = json ? value?.exitCode : value
        if (Number.isInteger(code)) actual = code
        if (json) matched = value?.matched
      }
    } catch { options.signal.throwIfAborted() }
    const unavailable = actual === undefined || actual < 0 || actual >= 124 || (json && typeof matched !== 'boolean')
    const passed = (expected === 'nonzero' ? actual !== 0 : actual === expected) && (!json || matched)
    record({name,expected,actual,...(json && {json:true}),...(reuse && {reused:true})},
      unavailable ? 'unverified' : passed ? 'passed' : 'failed')
  }
  if (key && result.passed === cases.length) passes.set(result, {key,signal:owner,codes:result.checks.map(c => c.actual)})
  for (const path of reports) {
    const name = 'Report · ' + path
    try {
      signal.throwIfAborted()
      const {screens} = await options.verifyHtml(options.cwd,path,signal,options.renders)
      const measurements = [320,390,660,1280].map(width => {
        const {crampedRows,overflow,brokenImages,missingAnchors} = screens.find(s => s.width === width) ?? {}
        return {width,crampedRows,overflow,brokenImages,missingAnchors}
      })
      const failures = []
      let missing = false
      for (const [field,label] of Object.entries({crampedRows:'cramped rows',overflow:'page overflow',
        brokenImages:'broken images',missingAnchors:'missing anchors'})) {
        const relevant = field === 'crampedRows' ? measurements.slice(0,2) : measurements
        if (relevant.some(s => !Number.isInteger(s[field]) || s[field] < 0)) missing = true
        const bad = relevant.filter(s => Number.isInteger(s[field]) && s[field] >= (field === 'crampedRows' ? 2 : 1))
        if (bad.length) failures.push(label + ' at ' + bad.map(s => s.width + 'px').join(', '))
      }
      const status = failures.length ? 'failed' : missing ? 'unverified' : 'passed'
      record({name,screens:measurements},status, failures.length ? name + ' · ' + failures.join('; ') : name)
    } catch {
      options.signal.throwIfAborted()
      record({name},'unverified')
    }
  }
  return result
}

// The reviewer can find more problems, but cannot override the recorded exit codes.
export function enforceChecks(job) {
  const r = job.regression
  if (!r || r.passed === r.total) return
  job.reviewState = r.failed.length || job.reviewState === 'changes' ? 'changes' : 'incomplete'
  job.reviewSummary = [r.failed.length && 'Failed checks: ' + r.failed.join(', '),
    r.unverified.length && 'Unverified checks: ' + r.unverified.join(', ')].filter(Boolean).join('. ')
}
