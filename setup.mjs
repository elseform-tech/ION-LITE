import { serverArgs } from './codex.mjs'
import { spawn, execFile } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createWriteStream } from 'node:fs'
import { access, constants, mkdir, mkdtemp, rename, rm, stat, symlink } from 'node:fs/promises'
import { homedir } from 'node:os'
import { dirname, isAbsolute, join } from 'node:path'
import { createInterface } from 'node:readline'
import { pipeline } from 'node:stream/promises'
import { promisify } from 'node:util'
import { once } from 'node:events'

const execute = promisify(execFile)

export async function findServer(home, customPath) {
  const user = homedir()
  const candidates = customPath ? [customPath] : [
    ...(process.env.PATH || '').split(':').filter(isAbsolute).map(dir => join(dir, 'codex')),
    join(user, '.local/bin/codex'), join(user, '.codex/packages/standalone/current/bin/codex'),
    '/opt/homebrew/bin/codex', '/usr/local/bin/codex', '/usr/bin/codex',
    '/Applications/Codex.app/Contents/Resources/codex', join(user, 'Applications/Codex.app/Contents/Resources/codex'),
    join(home, 'codex-current/bin/codex'),
  ]
  for (const path of candidates) {
    if (!isAbsolute(path)) continue
    try {
      await access(path, constants.X_OK)
      if ((await stat(path)).isFile()) return path
    } catch { /* Continue discovery. */ }
  }
  if (customPath) throw Error('Choose an absolute path to an executable Codex CLI.')
  return null
}

async function versionOf(path) {
  const { stdout } = await execute(path, ['--version'], { timeout: 30000, maxBuffer: 4096 })
  const version = /^codex(?:-cli)? (\S+)/i.exec(stdout.trim())?.[1]
  if (!version) throw Error('The selected executable did not report a Codex version.')
  return version
}

export async function inspectServer(executable) {
  const version = await versionOf(executable)
  const child = spawn(executable, serverArgs, { stdio: ['pipe', 'pipe', 'ignore'] })
  const lines = createInterface({ input: child.stdout })
  const timeout = setTimeout(() => child.kill('SIGKILL'), 25000)
  child.once('close', () => clearTimeout(timeout))
  child.on('error', () => lines.close())
  child.stdin.on('error', () => lines.close())
  const replies = lines[Symbol.asyncIterator]()
  let id = 0
  async function ask(method, params) {
    child.stdin.write(JSON.stringify({ id: ++id, method, params }) + '\n')
    while (true) {
      const line = await replies.next()
      if (line.done) throw Error('Codex stopped or timed out during setup.')
      const message = JSON.parse(line.value)
      if (message.id !== id || message.method) continue
      if (message.error) throw Error('Codex could not complete ' + method + '.')
      return message.result
    }
  }
  try {
    await ask('initialize', { clientInfo: { name: 'ion_lite', version: '1' } })
    child.stdin.write('{"method":"initialized","params":{}}\n')
    const { account, requiresOpenaiAuth } = await ask('account/read', { refreshToken: false })
    const models = []
    let cursor = null
    do {
      const page = await ask('model/list', { cursor, includeHidden: false })
      for (const model of page.data) {
        if (!model.hidden) models.push({
          id: model.model || model.id, name: model.displayName || model.id,
          ...(model.description && { description: model.description }),
          efforts: model.supportedReasoningEfforts.map(option => option.reasoningEffort),
          defaultEffort: model.defaultReasoningEffort, isDefault: model.isDefault,
        })
      }
      cursor = page.nextCursor
    } while (cursor)
    return { version, signedIn: !!account, requiresOpenaiAuth, accountType: account?.type ?? null, models }
  } finally {
    lines.close()
    child.stdin.end()
    timeout.unref()
  }
}

async function registry(path) {
  const response = await fetch('https://registry.npmjs.org/@openai/' + path, {
    redirect: 'error', signal: AbortSignal.timeout(180000),
  })
  if (!response.ok) throw Error('Codex download failed (HTTP ' + response.status + ').')
  return response
}

export async function installServer(home) {
  const arch = { arm64: 'aarch64', x64: 'x86_64' }[process.arch]
  const os = { darwin: 'apple-darwin', linux: 'unknown-linux-musl' }[process.platform]
  if (!arch || !os) throw Error('Codex requires macOS or Linux on arm64 or x64.')
  const platform = process.platform + '-' + process.arch
  const latest = await (await registry('codex/latest')).json()
  const version = latest.version
  const variant = version + '-' + platform
  if (!/^\d+\.\d+\.\d+$/.test(version) ||
      latest.optionalDependencies?.['@openai/codex-' + platform] !== 'npm:@openai/codex@' + variant) {
    throw Error('Unsupported Codex package version.')
  }
  const { dist } = await (await registry('codex/' + variant)).json()
  const archive = 'codex/-/codex-' + variant + '.tgz'
  if (dist.tarball !== 'https://registry.npmjs.org/@openai/' + archive) throw Error('Unexpected Codex download URL.')
  await mkdir(home, { recursive: true, mode: 0o700 })
  const stage = await mkdtemp(join(home, '.codex-'))
  try {
    const file = join(stage, 'package.tgz')
    const hash = createHash('sha512')
    const response = await registry(archive)
    await pipeline(response.body, async function* (chunks) {
      for await (const chunk of chunks) { hash.update(chunk); yield chunk }
    }, createWriteStream(file, { flags: 'wx', mode: 0o600 }))
    if (dist.integrity !== 'sha512-' + hash.digest('base64')) throw Error('Codex download failed integrity verification.')
    const files = ['bin/codex', 'bin/codex-code-mode-host', 'codex-path/rg', 'codex-package.json']
    if (process.platform === 'linux') files.push('codex-resources/bwrap')
    // Only copy fixed members through stdout. Archive paths and links never control output destinations.
    for (const member of files) {
      const dest = join(stage, member)
      await mkdir(dirname(dest), { recursive: true })
      const tar = spawn('tar', ['-xOzf', file, `package/vendor/${arch}-${os}/${member}`],
        { stdio: ['ignore', 'pipe', 'ignore'], env: { PATH: '/usr/bin:/bin' } })
      const [[code]] = await Promise.all([once(tar, 'close'),
        pipeline(tar.stdout, createWriteStream(dest, { flags: 'wx', mode: 0o700 }))])
      if (code !== 0 || !(await stat(dest)).size) throw Error('Missing Codex component: ' + member)
    }
    await rm(file)
    if (await versionOf(join(stage, 'bin/codex')) !== version) throw Error('Unexpected Codex binary version.')
    await symlink(stage, join(stage, 'activate'))
    await rename(join(stage, 'activate'), join(home, 'codex-current'))
    return join(home, 'codex-current/bin/codex')
  } catch (error) {
    await rm(stage, { recursive: true, force: true })
    throw error
  }
}
