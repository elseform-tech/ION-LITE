import { execFile } from 'node:child_process'
import { readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { findServer, inspectServer, installServer } from './setup.mjs'

export function serverSettings(home) {
  const file = join(home, 'server.json')
  let custom, current, running, login
  try { custom = JSON.parse(readFileSync(file, 'utf8')).executable }
  catch (error) { if (error.code !== 'ENOENT') throw error }

  async function load(action, path) {
    const next = action === 'install' ? await installServer(home)
      : action === 'choose' ? path : action === 'auto' ? null : custom
    const executable = await findServer(home, next)
    let info = executable ? await inspectServer(executable) : { models:[] }
    if (custom !== next) {
      writeFileSync(file + '.tmp', JSON.stringify({executable:next}), {mode:0o600})
      renameSync(file + '.tmp', file)
      custom = next
    }
    current = { ...info, executable, custom:!!custom }
    if (['login','install'].includes(action) && executable && info.requiresOpenaiAuth && !info.signedIn) {
      await new Promise((resolve, reject) => {
        login = execFile(executable, ['login'], {cwd:home, timeout:180000}, error => {
          login = null
          if (error) reject(Error('Sign-in did not finish. Try again.'))
          else resolve()
        })
      })
      info = await inspectServer(executable)
      current = { ...info, executable, custom:!!custom }
    }
    return current
  }

  return {
    async configure(action, path) {
      if (running) {
        if (action === 'status') return running
        throw Error('A setup operation is already running.')
      }
      if (!['status','auto','choose','install','login'].includes(action)) throw Error('Unknown setup action.')
      running = load(action, path)
      try { return await running }
      catch (error) {
        if (action === 'status') current = null
        throw error
      } finally { running = null }
    },
    get models() { return running ? [] : current?.models ?? [] },
    runtime({model = '', effort = ''}) {
      if (running || !current?.executable) throw Error('Check the Codex connection in Settings.')
      if (current.requiresOpenaiAuth && !current.signedIn) throw Error('Sign in to Codex in Settings.')
      if (typeof model !== 'string' || typeof effort !== 'string' ||
          !current.models.some(m => (!model || m.id === model) && (!effort || m.efforts.includes(effort))))
        throw Error('Select an available model and reasoning effort.')
      return { executable:current.executable, models:current.models, model, effort }
    },
    close() { login?.kill() },
  }
}
