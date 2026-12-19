import fs, { constants } from 'node:fs'
import { lstat, mkdir, mkdtemp, open, opendir, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join, sep } from 'node:path'

const sensitive = /(?:^|[._-])(?:node_modules|credentials?|secrets?|tokens?|passwords?|auth|id_rsa|id_ed25519|id_ecdsa|id_dsa|api[_-]?keys?)(?:[._-]|$)|\.(?:pem|key|p12|pfx|jks|kdbx|env|keystore)$/i
function safe(path) {
  return typeof path === 'string' && path.length <= 384 && path.split('/').every(part =>
    /^[a-zA-Z0-9_][a-zA-Z0-9_. -]*$/.test(part) && !/[. ]$/.test(part) && !sensitive.test(part))
}
function requireSafe(ok) {
  if (!ok) throw Error('Unsafe or changed workspace. Isolated edits were not applied.')
}
const identity = s => [s.dev,s.ino,s.mode].join(':')
const version = s => [identity(s),s.size,s.ctimeMs,s.mtimeMs,s.nlink].join(':')
const remove = path => rm(path,{recursive:true,force:true,maxRetries:2})

// Bound the entire tree, not just declared outputs. Never follow links or special files.
async function scan(root, original, signal) {
  const tree = new Map(), names = new Set()
  let bytes = 32 * 1024 ** 2
  async function visit(path,depth) {
    signal?.throwIfAborted()
    const file = path ? join(root,path) : root
    const s = await lstat(file)
    requireSafe(tree.size <= 1024 && depth <= 16 && !names.has(path.toLowerCase()) &&
      (!path || safe(path)) && !s.isSymbolicLink() && await realpath(file) === file)
    names.add(path.toLowerCase())
    const entry = {mode:s.mode & 0o777, id:identity(s), version:version(s)}
    tree.set(path,entry)
    if (s.isDirectory()) {
      for await (const child of await opendir(file)) {
        if (original && !path && child.name === '.git') {
          requireSafe(child.isDirectory() || child.isFile())
          continue
        }
        await visit(path ? path + '/' + child.name : child.name,depth+1)
      }
      requireSafe(version(await lstat(file)) === entry.version)
      return
    }
    requireSafe(s.isFile() && s.nlink === 1 && !(s.mode & 0o7000) && (bytes -= s.size) >= 0)
    const fd = await open(file,constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
    try {
      requireSafe(version(await fd.stat()) === entry.version)
      entry.data = Buffer.alloc(s.size)
      let offset = 0
      while (offset < s.size) {
        const {bytesRead} = await fd.read(entry.data,offset,s.size-offset,offset)
        requireSafe(bytesRead)
        offset += bytesRead
      }
      requireSafe(version(await fd.stat()) === entry.version)
    } finally { await fd.close() }
  }
  await visit('',0)
  return tree
}

function compare(base,tree,allowed,versions) {
  const changes = []
  for (const [path,old] of base) {
    const next = tree.get(path)
    requireSafe(next && next.mode === old.mode && !!next.data === !!old.data)
    if (!allowed) requireSafe(next.version === old.version)
    else if (old.data && !allowed.has(path)) requireSafe(next.version === versions.get(path))
    if (old.data && !old.data.equals(next.data)) {
      if (!allowed?.has(path)) throw Error('Unexpected change outside assigned files or stale baseline.')
      changes.push([path,next])
    }
  }
  for (const [path,next] of tree) if (!base.has(path)) {
    if (!allowed?.has(path) || !next.data) throw Error('Unexpected file outside assigned edits.')
    changes.push([path,next])
  }
  return changes
}

// Keep the final checked installation synchronous and on the destination filesystem.
// Existing files are replaced atomically. New files use a no-clobber hard link.
function install(cwd,base,changes,signal) {
  if (!changes.length) return
  const stage = fs.mkdtempSync(join(cwd,'.ion-edits-'))
  const installed = []
  let retain = false
  try {
    const ready = changes.map(([path,entry],i) => {
      const file = join(cwd,path), temp = join(stage,String(i)), backup = temp + '.bak'
      fs.writeFileSync(temp,entry.data,{flag:'wx',mode:0o600})
      fs.chmodSync(temp,entry.mode)
      return {path,file,temp,backup,id:identity(fs.lstatSync(temp)),data:entry.data}
    })
    for (const item of ready) {
      signal?.throwIfAborted()
      const {path,file,temp,backup} = item
      requireSafe(fs.realpathSync(dirname(file)) === dirname(file))
      const old = base.get(path)
      if (old) {
        requireSafe(version(fs.lstatSync(file)) === old.version)
        fs.linkSync(file,backup)
        requireSafe(identity(fs.lstatSync(backup)) === old.id && fs.readFileSync(backup).equals(old.data))
        fs.renameSync(temp,file)
      } else fs.linkSync(temp,file)
      installed.push(item)
    }
    signal?.throwIfAborted()
  } catch (error) {
    for (const {file,path,backup,id,data} of installed.reverse()) {
      try {
        requireSafe(fs.realpathSync(dirname(file)) === dirname(file) && identity(fs.lstatSync(file)) === id)
        requireSafe(fs.readFileSync(file).equals(data))
        if (base.has(path)) fs.renameSync(backup,file)
        else fs.unlinkSync(file)
      } catch { retain = true }
    }
    if (retain) throw Object.assign(Error('Rollback incomplete. Inspect recovery files in ' + stage),{recovery:true})
    throw error
  } finally {
    if (!retain) fs.rmSync(stage,{recursive:true,force:true})
  }
}

export async function prepareEdits(cwd,groups,signal) {
  let scratch
  try {
    signal?.throwIfAborted()
    requireSafe(Array.isArray(groups) && groups.length >= 2 && groups.length <= 6)
    const seen = new Set()
    const owners = groups.map(paths => {
      requireSafe(Array.isArray(paths) && paths.length && paths.length <= 16)
      for (const path of paths) {
        requireSafe(safe(path) && !seen.has(path.toLowerCase()))
        seen.add(path.toLowerCase())
      }
      return new Set(paths)
    })
    const parent = await realpath(tmpdir())
    requireSafe(cwd !== '/' && parent !== cwd && !parent.startsWith(cwd + sep))
    const base = await scan(cwd,true,signal)
    const names = new Set([...base.keys()].map(path=>path.toLowerCase()))
    for (const paths of owners) for (const path of paths) {
      const dir = base.get(dirname(path) === '.' ? '' : dirname(path))
      requireSafe(dir && !dir.data && (base.get(path)?.data || !names.has(path.toLowerCase())))
    }
    scratch = await mkdtemp(join(parent,'ion-edits-'))
    const folders = [], versions = []
    for (let i=0; i<owners.length; i++) {
      const folder = join(scratch,String(folders.length))
      folders.push(folder)
      const copied = new Map()
      versions.push(copied)
      for (const [path,{data,mode}] of base) {
        signal?.throwIfAborted()
        const dest = join(folder,path)
        if (data) await writeFile(dest,data,{flag:'wx',mode})
        else await mkdir(dest,{mode})
        await fs.promises.chmod(dest,mode)
        if (data) copied.set(path,version(await lstat(dest)))
      }
    }
    compare(base,await scan(cwd,true,signal))
    let used = false
    return {
      folders,
      async integrate() {
        requireSafe(!used)
        used = true
        const changes = []
        for (const [i,folder] of folders.entries()) {
          const tree = await scan(folder,false,signal)
          for (const path of owners[i]) if (!tree.get(path)?.data)
            throw Error('A declared file is missing. No isolated edits were applied.')
          changes.push(...compare(base,tree,owners[i],versions[i]))
        }
        compare(base,await scan(cwd,true,signal))
        signal?.throwIfAborted()
        install(cwd,base,changes,signal)
      },
      cleanup:() => remove(scratch),
    }
  } catch (error) {
    if (scratch) {
      await remove(scratch)
      throw error
    }
    signal?.throwIfAborted()
    return null
  }
}
