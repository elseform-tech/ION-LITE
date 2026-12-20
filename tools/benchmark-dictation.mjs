// Linux only. Run as an unprivileged user with pulseaudio, pulseaudio-utils and espeak-ng.
import { spawn, execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, isAbsolute, join } from 'node:path'
import { createInterface } from 'node:readline'
import { setTimeout as sleep } from 'node:timers/promises'
import { parseArgs } from 'node:util'
import assert from 'node:assert/strict'

const { positionals, values } = parseArgs({
  allowPositionals: true, options: { runs: { type: 'string', default: '3' }, long: { type: 'boolean' } }
})
const [helper] = positionals
const runs = Number(values.runs)
assert(process.platform === 'linux' && process.getuid() !== 0, 'Use an unprivileged Linux user')
assert(positionals.length === 1 && isAbsolute(helper) && Number.isSafeInteger(runs) && runs > 0,
  'node tools/benchmark-dictation.mjs /absolute/helper [--runs 3] [--long]')
const model = join(dirname(helper), 'model')
assert(statSync(model).isDirectory(), 'Expected model/ beside the installed helper')

const root = mkdtempSync('/tmp/ion-voice-')
const sink = 'ion_test'
const source = sink + '.monitor'
const socket = join(root, 'native')
const env = {
  ...process.env, HOME: root, XDG_RUNTIME_DIR: root, XDG_CONFIG_HOME: root,
  PULSE_RUNTIME_PATH: root, PULSE_SERVER: 'unix:' + socket, PULSE_SOURCE: source,
  PULSE_SINK: sink, ALSA_CONFIG_PATH: join(root, 'asound.conf'), LC_ALL: 'C'
}
const command = (name, ...args) => execFileSync(name, args, { env, encoding: 'utf8', timeout: 5000 })
function checkMonitor() {
  const sources = command('pactl', 'list', 'short', 'sources').trim().split('\n')
  assert.equal(sources.length, 1)
  const [, name, driver] = sources[0].split('\t')
  assert(name === source && driver === 'module-null-sink.c', 'Refusing non-virtual audio input')
}

const children = new Set()
function start(name, args, stdio = 'inherit') {
  const child = spawn(name, args, { env, stdio })
  children.add(child)
  child.done = new Promise(resolve => {
    child.once('error', error => { child.failure = error })
    child.once('close', code => {
      children.delete(child)
      if (code !== 0) child.failure ??= new Error(name + ' exited with ' + code)
      resolve()
    })
  })
  return child
}
const now = () => performance.now()
async function trial(duration) {
  checkMonitor()
  const begin = now()
  const proc = start(helper, [model], ['pipe', 'pipe', 'inherit'])
  let listening, partial, final, failure, stopped, exited
  proc.once('exit', () => { exited = now() })
  let peakKiB = 0
  const phrases = []
  proc.stdin.on('error', error => { failure = error })
  createInterface({ input: proc.stdout }).on('line', line => {
    try {
      const [state, text] = JSON.parse(line)
      if (state === 'error') throw new Error(text)
      if (state === 'listening') listening ??= now()
      if (state === 'partial' && text.trim()) partial ??= now()
      if (state === 'segment' && text.trim()) phrases.push(text)
      if (state === 'final') {
        assert(stopped && !final, 'Expected one final after manual stop')
        if (text.trim()) phrases.push(text)
        final = now()
      }
    } catch (error) { failure = error }
  })
  async function until(condition, label, timeout = 20000) {
    const deadline = now() + timeout
    while (true) {
      if (failure || proc.failure || server.failure) throw failure || proc.failure || server.failure
      if (condition()) return
      assert(children.has(proc) && now() < deadline, 'Failed waiting for ' + label)
      if (proc.pid) {
        try {
          const status = readFileSync('/proc/' + proc.pid + '/status', 'utf8')
          peakKiB = Math.max(peakKiB, Number(status.match(/^VmHWM:\s+(\d+)/m)?.[1] || 0))
        } catch (error) { if (error.code !== 'ENOENT') throw error }
      }
      await sleep(20)
    }
  }
  async function play(file) {
    const audio = start('paplay', ['--device=' + sink, join(root, file)])
    await until(() => !children.has(audio), 'playback')
    if (audio.failure) throw audio.failure
  }
  await until(() => listening, 'listening')
  const playback = now()
  do {
    const before = phrases.length
    await play('first.wav')
    await until(() => phrases.length > before, 'recognized segment')
  } while (now() - playback < duration)
  assert(partial, 'Expected a nonempty partial')
  assert.match(phrases.join(' '), /weather|tomorrow|morning/)
  const segments = phrases.length
  await play('last.wav')
  const committedBeforeStop = phrases.length > segments
  stopped = now()
  proc.stdin.end('stop\n')
  await until(() => !children.has(proc), 'helper shutdown', 5000)
  assert(final && peakKiB, 'Missing final or peak RSS')
  assert.match(phrases.slice(segments).join(' '), /\bteam\b/)
  console.log(JSON.stringify({
    listeningMs: Math.round(listening - begin), firstPartialFromPlaybackMs: Math.round(partial - playback),
    peakKiB, segments, recordingMs: Math.round(stopped - listening), committedBeforeStop,
    stopToFinalMs: Math.round(final - stopped), stopToExitMs: Math.round(exited - stopped)
  }))
}

let server
try {
  writeFileSync(env.ALSA_CONFIG_PATH, `pcm.!default { type pulse server "${env.PULSE_SERVER}" device "${source}" }\nctl.!default { type pulse server "${env.PULSE_SERVER}" }\n`)
  command('espeak-ng', '-v', 'en-us', '-s', '145', '-w', join(root, 'first.wav'), 'Please check the weather tomorrow morning.')
  command('espeak-ng', '-v', 'en-us', '-s', '145', '-w', join(root, 'last.wav'), 'Send a message to the engineering team')
  server = start('pulseaudio', ['-n', '--daemonize=no', '--exit-idle-time=-1', '--use-pid-file=no',
    '--load=module-null-sink sink_name=' + sink, '--load=module-native-protocol-unix socket=' + socket])
  for (let i = 0; !statSync(socket, { throwIfNoEntry: false }); i++) {
    if (server.failure) throw server.failure
    assert(i < 100, 'Private PulseAudio server unavailable')
    await sleep(50)
  }
  for (let i = 0; i < runs; i++) await trial(0)
  if (values.long) await trial(65000)
} finally {
  for (const child of children) child.kill()
  await Promise.all([...children].map(child => child.done))
  rmSync(root, { recursive: true, force: true })
}
