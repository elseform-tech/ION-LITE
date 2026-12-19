import { isDeepStrictEqual } from 'node:util'
import { spawn } from 'node:child_process'
import { realpath } from 'node:fs/promises'
import { isAbsolute } from 'node:path'
import { createInterface } from 'node:readline'
import { serverArgs } from './codex.mjs'

const jsonLimit = 64 * 1024

// JSON.parse alone silently collapses duplicate keys and rounds high-precision numbers.
function decimal(token) {
  const [mantissa,exponent = '0'] = token.toLowerCase().split('e')
  const [whole,fraction = ''] = mantissa.split('.')
  const digits = (whole + fraction).replace(/^-?0*/,'')
  const significant = digits.match(/^.*[1-9]/)?.[0] ?? ''
  return significant ? significant + 'e' + (Number(exponent) - fraction.length + digits.length - significant.length) : '0'
}

export function parseCheckedJson(text,depth = 32) {
  let value
  try { value = JSON.parse(text) } catch { throw Error('Invalid JSON.') }
  const stack = []
  for (const [token] of text.matchAll(/"(?:[^"\\]|\\.)*"\s*:?|[{}[\]]|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g)) {
    if (token === '{' || token === '[') {
      if (stack.length >= depth) throw Error('JSON nesting limit exceeded.')
      stack.push(new Set())
    } else if (token === '}' || token === ']') stack.pop()
    else if (token.endsWith(':')) {
      const key = JSON.parse(token.slice(0,-1))
      if (stack.at(-1).has(key)) throw Error('Duplicate JSON key.')
      stack.at(-1).add(key)
    } else if (!token.startsWith('"')) {
      const number = Number(token)
      if (!Number.isFinite(number) || Math.abs(number) > Number.MAX_SAFE_INTEGER ||
          decimal(token) !== decimal(String(number))) throw Error('Unsafe JSON number.')
    }
  }
  return value
}

export function validExpectation(value) {
  if (!value || Array.isArray(value) || typeof value !== 'object') return false
  try {
    const text = JSON.stringify(value)
    return Buffer.byteLength(text) <= jsonLimit && isDeepStrictEqual(value,parseCheckedJson(text))
  } catch { return false }
}

function structuredResult(result,expectedJson) {
  const {exitCode,stdout} = result
  if (typeof stdout !== 'string' || Buffer.byteLength(stdout) > jsonLimit ||
      result.truncated || result.stdoutTruncated || result.outputTruncated || stdout.includes('\uFFFD'))
    throw Error('Incomplete output.')
  let matched = false
  try { matched = isDeepStrictEqual(expectedJson,parseCheckedJson(stdout)) } catch { /* Invalid output fails. */ }
  return {exitCode,matched}
}

export async function checkCommand({ cwd, executable = 'codex', command, signal, expectedJson }) {
  signal?.throwIfAborted()
  if (expectedJson !== undefined && !validExpectation(expectedJson)) throw Error('Invalid JSON expectation.')
  if (!Array.isArray(command) || !command.length || !command.every(s => typeof s === 'string' && !s.includes('\0')) || !isAbsolute(command[0]))
    throw Error('A check requires an absolute executable and string arguments.')
  if (await realpath(cwd) !== cwd) throw Error('Project folder changed.')
  signal?.throwIfAborted()
  const child = spawn(executable, serverArgs, { cwd, stdio: ['pipe', 'pipe', 'ignore'] })
  const lines = createInterface({ input: child.stdout })
  return new Promise((resolve, reject) => {
    let running = false, done = false, failure, code, kill
    const processId = 'ion-check'
    const send = message => child.stdin.write(JSON.stringify(message) + '\n')
    const protocolError = () => finish(Error('Codex could not complete the read-only check.'))
    const abort = () => finish(signal.reason)
    const timeout = setTimeout(() => finish(Error('Read-only check timed out.')), 29000)
    function finish(error) {
      if (done) return
      done = true
      failure = error
      clearTimeout(timeout)
      if (running && error && child.stdin.writable) send({ id: 3, method: 'command/exec/terminate', params: { processId } })
      child.stdin.end()
      kill = setTimeout(() => child.kill('SIGKILL'), 750)
    }
    child.on('error', protocolError)
    child.stdin.on('error', protocolError)
    lines.on('error', protocolError)
    signal?.addEventListener('abort', abort, { once: true })
    child.once('close', () => {
      clearTimeout(kill)
      clearTimeout(timeout)
      signal?.removeEventListener('abort', abort)
      if (signal?.aborted) reject(signal.reason)
      else if (failure || !done) reject(failure ?? Error('Codex stopped before returning a check result.'))
      else resolve(code)
    })
    lines.on('line', line => {
      if (done) return
      try {
        const { id, method, result, error } = JSON.parse(line)
        if (method && id == null) return
        if (method || error || !result || id !== (running ? 2 : 1)) return protocolError()
        if (!running) {
          running = true
          send({ method: 'initialized', params: {} })
          send({ id: 2, method: 'command/exec', params: {
            cwd, command, processId, timeoutMs: 30000, outputBytesCap: expectedJson === undefined ? 4096 : jsonLimit + 1,
            sandboxPolicy: { type: 'readOnly', networkAccess: false },
          } })
        } else {
          if (!Number.isInteger(result.exitCode) || /^Traceback \(most recent call last\):/m.test(result.stderr ?? ''))
            return protocolError()
          code = expectedJson === undefined ? result.exitCode : structuredResult(result,expectedJson)
          finish()
        }
      } catch { protocolError() }
    })
    send({ id: 1, method: 'initialize', params: {
      clientInfo: { name: 'ion_lite', version: '1.0.0' }, capabilities: { experimentalApi: true },
    } })
  })
}
