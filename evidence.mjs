import { createHash } from 'node:crypto'
import { constants } from 'node:fs'
import { lstat, open, opendir, realpath } from 'node:fs/promises'
import { join } from 'node:path'

const sensitive = /^\.|^node_modules$|(?:^|[._-])(?:credentials?|secrets?|tokens?|passwords?|auth|id_rsa|id_ed25519|id_ecdsa|id_dsa|api[_-]?keys?)(?:[._-]|$)|\.(?:pem|key|p12|pfx|jks|kdbx|env|keystore)$/i
function safe(path) {
  return typeof path === 'string' && path.length <= 384 && !/[\\\x00-\x1f\x7f]/.test(path) &&
    path.split('/').every(part => part && !sensitive.test(part))
}

// Stream only explicitly scoped paths. Never publish file contents or filesystem errors.
export async function snapshot(cwd, { protectedPaths = [], outputs = [], signal } = {}) {
  let remaining = 1024 ** 3, entries = 512, files = 128
  const rootOK = await realpath(cwd).catch(() => null) === cwd

  async function scan(paths, inputs) {
    const issues = new Set(), scope = new Set(inputs ? ['inputs'] : [])
    if (!Array.isArray(paths) || paths.length > 16) issues.add('Invalid scope or too many paths')
    else for (const raw of paths) {
      const path = typeof raw === 'string' ? raw.replace(/\/$/, '') : null
      if (safe(path)) scope.add(path)
      else issues.add('Unsafe or sensitive path omitted')
    }
    const seen = new Set(), records = [], missing = []
    async function visit(path, depth = 0) {
      signal?.throwIfAborted()
      if (seen.has(path)) return
      if (--entries < 0 || depth > 12) return issues.add('Directory scan limit reached')
      if (!safe(path)) return issues.add('Unsafe or sensitive path omitted')
      seen.add(path)
      const file = join(cwd, path)
      try {
        // Check each declared ancestor before looking up a descendant, even a missing one.
        if (!depth) {
          let dir = cwd
          for (const part of path.split('/').slice(0, -1)) {
            dir = join(dir, part)
            if (!(await lstat(dir)).isDirectory()) return issues.add('Unsafe ancestor omitted')
          }
        }
        const info = await lstat(file)
        if (info.isSymbolicLink() || await realpath(file) !== file) return issues.add('Link or alias omitted')
        if (info.isDirectory()) {
          for await (const entry of await opendir(file)) {
            await visit(path + '/' + entry.name, depth + 1)
            if (entries < 0) break
          }
          return
        }
        if (!info.isFile() || info.nlink !== 1) return issues.add('Non-regular or linked file omitted')
        if (files <= 0 || info.size > remaining) return issues.add('File count or size limit reached')
        files--
        remaining -= info.size
        const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
        try {
          const start = await handle.stat()
          if (start.dev !== info.dev || start.ino !== info.ino || start.size !== info.size || start.nlink !== 1)
            return issues.add('File changed during scan')
          const hash = createHash('sha256')
          let bytes = 0
          if (start.size) for await (const chunk of handle.createReadStream({autoClose:false, end:start.size-1, signal})) {
            hash.update(chunk)
            bytes += chunk.length
          }
          const end = await handle.stat()
          if (bytes !== start.size || start.ctimeMs !== end.ctimeMs) return issues.add('File changed during scan')
          records.push({ path, bytes, sha256: hash.digest('hex') })
        } finally { await handle.close() }
      } catch (error) {
        signal?.throwIfAborted()
        if (!depth && error.code === 'ENOENT') missing.push(path)
        else issues.add('Path unavailable during scan')
      }
    }
    if (!rootOK) issues.add('Project folder unavailable')
    else for (const path of scope) await visit(path)
    return {
      scope:[...scope].sort(), status:issues.size ? records.length ? 'partial' : 'unavailable' : 'complete',
      files:records.sort((a,b) => a.path.localeCompare(b.path)), missing:missing.sort(), issues:[...issues],
    }
  }
  signal?.throwIfAborted()
  return { inputs:await scan(protectedPaths, true), outputs:await scan(outputs, false) }
}

export function compare(before, after) {
  function changes(a, b) {
    const prev = new Map(a.files.map(f => [f.path, f.sha256]))
    const next = new Map(b.files.map(f => [f.path, f.sha256]))
    const unavailable = a.status === 'unavailable' || b.status === 'unavailable' ||
      JSON.stringify(a.scope) !== JSON.stringify(b.scope) || (!prev.size && !next.size)
    const status = unavailable ? 'unavailable' : a.status === 'complete' && b.status === 'complete' ? 'complete' : 'partial'
    return {
      status,
      added: status === 'complete' ? [...next.keys()].filter(path => !prev.has(path)) : [],
      changed: [...next.keys()].filter(path => prev.has(path) && prev.get(path) !== next.get(path)),
      deleted: status === 'complete' ? [...prev.keys()].filter(path => !next.has(path)) : [],
    }
  }
  return { inputs:changes(before.inputs, after.inputs), outputs:changes(before.outputs, after.outputs) }
}
