// Sign only the three tested installers in a private staging directory.
// The signing key stays on the release host. Only the public key ships.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { lstatSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const {version} = JSON.parse(readFileSync('src-tauri/tauri.conf.json'))
assert.match(version,/^\d+\.\d+\.\d+$/)
assert.equal(JSON.parse(readFileSync('package.json')).version,version)
assert.equal(readFileSync('src-tauri/Cargo.toml','utf8').match(/^version = "(.+)"$/m)?.[1],version)
const dir = resolve(process.argv[2] || 'target/release-assets')
const key = process.env.TAURI_SIGNING_PRIVATE_KEY_PATH
assert(key,'Set TAURI_SIGNING_PRIVATE_KEY_PATH outside the checkout')
assert.equal(readFileSync(key+'.pub','utf8').trim(),JSON.parse(readFileSync('src-tauri/tauri.conf.json')).plugins.updater.pubkey)
const targets = ['darwin-aarch64','darwin-aarch64-slim','linux-x86_64']
const name = target => `ion-lite-${version}-${target}.${target.startsWith('darwin')?'app.tar.gz':'deb'}`
assert.deepEqual(readdirSync(dir).sort(),targets.map(name).sort())
const platforms = {}
const sums = []
for(const target of targets){
  const file = name(target)
  const path = join(dir,file)
  assert(lstatSync(path).isFile() && lstatSync(path).size>0)
  execFileSync('node_modules/.bin/tauri',['signer','sign','--app-version',version,path])
  const signature = readFileSync(path+'.sig','utf8').trim()
  assert(Buffer.from(signature,'base64').toString().includes('\tversion:'+version))
  const url = `https://github.com/elseform-tech/ION-LITE/releases/download/v${version}/${file}`
  platforms[target] = {url,signature}
  sums.push(createHash('sha256').update(readFileSync(path)).digest('hex')+'  '+file)
}
writeFileSync(join(dir,'latest.json'),JSON.stringify({version,platforms},null,2)+'\n')
writeFileSync(join(dir,'SHA256SUMS'),sums.join('\n')+'\n')
execFileSync('node_modules/.bin/tauri',['signer','sign',join(dir,'SHA256SUMS')])
