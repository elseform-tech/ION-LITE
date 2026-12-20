// Linux builds only. Cache upstream archives, never a compiled helper.
import {execFileSync} from 'node:child_process'
import {createHash} from 'node:crypto'
import {copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync} from 'node:fs'
import {homedir} from 'node:os'
import {basename, join} from 'node:path'

const wheels = {
  x64: [
    'https://files.pythonhosted.org/packages/fc/ca/83398cfcd557360a3d7b2d732aee1c5f6999f68618d1645f38d53e14c9ff/vosk-0.3.45-py3-none-manylinux_2_12_x86_64.manylinux2010_x86_64.whl',
    '25e025093c4399d7278f543568ed8cc5460ac3a4bf48c23673ace1e25d26619f'
  ],
  arm64: [
    'https://files.pythonhosted.org/packages/a4/23/3130a69fa0bf4f5566a52e415c18cd854bf561547bb6505666a6eb1bb625/vosk-0.3.45-py3-none-manylinux2014_aarch64.whl',
    '54efb47dd890e544e9e20f0316413acec7f8680d04ec095c6140ab4e70262704'
  ]
}
const model = 'vosk-model-small-en-us-0.15'
const cache = join(process.env.XDG_CACHE_HOME || join(homedir(),'.cache'),'ion-lite','dictation')

function archive(url, expected) {
  const name = basename(url)
  const file = join(cache,name)
  const verify = path => {
    if (createHash('sha256').update(readFileSync(path)).digest('hex') !== expected)
      throw Error('Dictation checksum mismatch for '+name)
  }
  if (existsSync(file)) {
    verify(file)
    return file
  }
  if (process.env.CARGO_NET_OFFLINE === 'true') throw Error('Missing offline dictation archive '+file)
  mkdirSync(cache,{recursive:true})
  const temp = mkdtempSync(join(cache,'.download-'))
  try {
    const part = join(temp,name)
    execFileSync('curl',['-q','--proto','=https','-fsSL','--retry','2','--max-time','300','-o',part,url])
    verify(part)
    renameSync(part,file)
    return file
  } finally { rmSync(temp,{recursive:true,force:true}) }
}

export function prepareDictation(runtime) {
  if (process.platform !== 'linux' || !wheels[process.arch]) throw Error('Expected Linux x64 or arm64')
  const wheel = archive(...wheels[process.arch])
  const english = archive('https://alphacephei.com/vosk/models/'+model+'.zip',
    '30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498')
  const temp = mkdtempSync(join(runtime,'.stage-'))
  const stage = join(temp,'dictation')
  const target = join(runtime,'dictation')
  try {
    mkdirSync(stage)
    execFileSync('unzip',['-qj',wheel,'vosk/libvosk.so','-d',stage])
    execFileSync('unzip',['-q',english,'-d',stage])
    renameSync(join(stage,model),join(stage,'model'))
    copyFileSync('node_modules/@tauri-apps/api/LICENSE-APACHE-2.0',join(stage,'LICENSE-APACHE-2.0'))
    writeFileSync(join(stage,'NOTICE'),notice)
    execFileSync('rustc',['tools/linux-dictation.rs','--edition','2024','-O','-C','strip=symbols',
      '-L','native='+stage,'-C','link-arg=-Wl,-rpath,$ORIGIN','-o',join(stage,'ion-dictation')],{stdio:'inherit'})
    if (existsSync(target)) renameSync(target,join(temp,'previous'))
    try { renameSync(stage,target) }
    catch (error) {
      if (existsSync(join(temp,'previous'))) renameSync(join(temp,'previous'),target)
      throw error
    }
  } finally { rmSync(temp,{recursive:true,force:true}) }
}

const notice = `Vosk API 0.3.45, Alpha Cephei Inc. https://github.com/alphacep/vosk-api
Vosk small US English model 0.15, Copyright 2020 Alpha Cephei Inc.
https://alphacephei.com/vosk/models
Both distributed under the Apache License, Version 2.0. See LICENSE-APACHE-2.0.
Vosk uses Kaldi (https://kaldi-asr.org/) and OpenFst (https://www.openfst.org/).

OpenBLAS (https://github.com/OpenMathLib/OpenBLAS)
Copyright (c) 2011-2014, The OpenBLAS Project
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   1. Redistributions of source code must retain the above copyright
      notice, this list of conditions and the following disclaimer.

   2. Redistributions in binary form must reproduce the above copyright
      notice, this list of conditions and the following disclaimer in
      the documentation and/or other materials provided with the
      distribution.
   3. Neither the name of the OpenBLAS project nor the names of
      its contributors may be used to endorse or promote products
      derived from this software without specific prior written
      permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE
USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
`
