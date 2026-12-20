// Run with node tests/oracle.mjs from the workspace root.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {isAbsolute, join, sep} from 'node:path'
import {pathToFileURL} from 'node:url'

async function loadOracle() {
  const root = process.env.ION_ELECTRON_ROOT
  try {
    if (!root || !isAbsolute(root)) throw Error('Missing or relative source directory')
    const server = realpathSync(join(root,'server.mjs'))
    if (server.startsWith(realpathSync(join(import.meta.dirname,'..')) + sep))
      throw Error('The active checkout cannot serve as its own oracle')
    const pkg = JSON.parse(readFileSync(join(root,'package.json'),'utf8'))
    if (pkg.name !== 'ion-lite' || pkg.version !== '0.1.0') throw Error('Expected Ion Lite 0.1.0')
    const oracle = await import(pathToFileURL(server))
    if (typeof oracle.update !== 'function' || typeof oracle.state !== 'function')
      throw Error('Missing server exports')
    return oracle
  } catch (error) {
    throw Error(`${error.message}. Set ION_ELECTRON_ROOT to an absolute path to the separate Electron 0.1.0 source directory. See docs/desktop-development.md.`, {cause:error})
  }
}

const home = realpathSync(mkdtempSync(join(tmpdir(),'ion-oracle-')))
process.env.ION_HOME = home
try {
  const project = 'p'
  const task = 'history'
  writeFileSync(join(home,'projects.json'), JSON.stringify([{
    id:project, cwd:home, bots:[], departments:[], tasks:[{id:task,title:'Draft',turns:[]}],
  }]))
  const {update,state} = await loadOracle()
  const read = () => JSON.parse(state().body)
  const cases = [], expected = []
  function check(action, fields, reject=false) {
    const route = '/api/'+action
    const data = {project,...fields}
    const projects = read()
    cases.push({projects,route,data})
    let result
    try { result = {Ok:update(route,data) ?? null} }
    catch (error) { result = {Err:error.message} }
    assert.equal('Err' in result,reject,JSON.stringify({data,result}))
    if (reject) assert.deepEqual(read(),projects)
    expected.push({projects:read(),result})
    return result.Ok
  }
  check('project',{cwd:home})
  const bot = {name:'Writer',role:'Write notes',kind:'design'}
  check('bot',bot)
  const id = read()[0].bots[0].id
  check('bot',{...bot,name:'writer'},true)
  check('bot',{...bot,id,reviewer:true})
  const group = check('department',{name:'Editorial',memberIds:[id]})
  check('department',{name:'Missing',memberIds:['unknown']},true)
  check('department',{id:group,name:'Publishing',memberIds:[]})
  check('bot',{...bot,id,departmentId:group})
  check('resources',{resources:{mode:'lean'}})
  check('resources',{resources:{mode:'custom',maxAgents:4,parallel:3}})
  check('resources',{resources:{mode:'custom',maxAgents:2,parallel:3}},true)
  check('chat',{task,title:'  Release  ',pinned:true})
  check('chat',{task,archived:true})
  check('chat',{task,pinned:true},true)
  check('chat',{task,archived:false,pinned:true})
  check('chat',{task:'unknown',title:'Missing'},true)

  const output = execFileSync('cargo',['run','--quiet','--offline','-p','ion-core','--example','oracle'],
    {input:JSON.stringify(cases),encoding:'utf8'})
  const actual = output.trim().split('\n').map(line=>JSON.parse(line))
  assert.equal(actual.length,cases.length)
  // Each command starts from the same snapshot. Only freshly allocated IDs differ.
  function normalize(value, before) {
    const ids = new Map()
    return JSON.parse(JSON.stringify(value,(_,v)=>{
      if (typeof v!=='string' || !/^[a-f0-9]{8}-[a-f0-9-]{27}$/.test(v)) return v
      if (before.includes(v)) return v
      if (!ids.has(v)) ids.set(v,'uuid-'+ids.size)
      return ids.get(v)
    }))
  }
  actual.forEach((value,i)=>{
    // The JS bot endpoint returns void. Rust additionally returns the affected ID.
    if (cases[i].route==='/api/bot' && 'Ok' in value.result) {
      assert.equal(value.result.Ok,value.projects[0].bots[0].id)
      value.result.Ok = null
    }
    const before = JSON.stringify(cases[i].projects)
    assert.deepEqual(normalize(value,before),normalize(expected[i],before))
  })
  console.log('Matched',cases.length,'project commands and resulting states')
} finally {
  rmSync(home,{recursive:true,force:true})
}
