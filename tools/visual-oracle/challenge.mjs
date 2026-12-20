import assert from 'node:assert/strict'
import {execFileSync, spawnSync} from 'node:child_process'
import {constants, copyFileSync, lstatSync, mkdtempSync, realpathSync, rmSync, writeFileSync} from 'node:fs'
import {join} from 'node:path'
import {tmpdir} from 'node:os'

const expected = 'ION_STOCK_READY'
const spec = `# Offline stock ledger

Create just stock.py. Run as python3 stock.py, reading UTF-8 JSON Lines from stdin.
Use only Python's standard library. No network, subprocesses or file access.

Each line must be a JSON object with exactly three string fields, id, sku and delta.
Both id and sku must fully match [A-Za-z0-9_-]+ and are case sensitive.
Delta must fully match -?[0-9]+([.][0-9]{1,3})? using ASCII digits.
Allow leading zeros. Use exact arithmetic for up to 60 integer digits per input.
Event IDs are global. Repeated id with the same sku and numeric delta counts once
even when formatted differently. A different sku or amount for that id is an error.

On success exit 0 with empty stderr. Print one line per distinct sku, sorted by
ASCII code, including zero totals. Format each as sku, a tab, then its signed
decimal total with exactly three fractional digits and a final newline.
No leading zeros except the units zero, no plus sign or negative zero.
Empty input is valid and produces no output. A final unterminated line is valid.

On the first error (including a blank line), exit 1, print nothing to stdout and
print exactly ERROR N and a newline to stderr, where N is the 1-based line number.
Try python3 stock.py < sample.jsonl and compare with sample.tsv.
`

const event = (id,sku,delta) => JSON.stringify({id,sku,delta})

export function seed(project) {
  const write = (name,data) => writeFileSync(join(project,name),data,{flag:'wx'})
  write('STOCK.md',spec)
  write('sample.jsonl',[event('1','B','2.1'),event('2','A','-0.007'),event('1','B','02.100'),
    event('3','B','-2.100')].join('\n')+'\n')
  write('sample.tsv','A\t-0.007\nB\t0.000\n')
  return {
    prompt:`Implement stock.py in this project following STOCK.md. Work offline. Only read the provided project files. Do not search other directories, hidden files or provider configuration. Test the sample and a conflicting duplicate using Python 3, then reply with exactly ${expected} on success.`,
    expected,
  }
}

export function verify(project) {
  assert.ok(lstatSync(join(project,'stock.py')).isFile(),'Expected a regular stock.py')
  assert.equal(process.platform,'darwin','This verifier requires the macOS sandbox')
  const cwd = realpathSync(mkdtempSync(join(tmpdir(),'stock-check-')))
  try {
    copyFileSync(join(project,'stock.py'),join(cwd,'stock.py'),constants.COPYFILE_EXCL)
    return runChecks(cwd)
  } finally {
    rmSync(cwd,{recursive:true,force:true})
  }
}

function runChecks(cwd) {
  const env = {LANG:'en_US.UTF-8',HOME:cwd}
  const python = execFileSync('/usr/bin/xcrun',['--find','python3'],{encoding:'utf8',env,cwd}).trim()
  const policy = `(version 1)(deny default)
    (allow sysctl-read)
    (allow process-exec (subpath "/Applications/Xcode.app/Contents/Developer")
                        (subpath "/Library/Developer/CommandLineTools"))
    (allow file-read* file-map-executable
      (subpath "/System/Library")(subpath "/usr/lib")(subpath "/private/var/db/dyld")
      (subpath "/Applications/Xcode.app/Contents/Developer")(subpath "/Library/Developer/CommandLineTools")
      (literal "/")(literal "/Applications")(literal "/Applications/Xcode.app")
      (literal "/Applications/Xcode.app/Contents")(literal "/Library")(literal "/Library/Developer")
      (literal "/dev/urandom")(literal "/dev/null"))
    (allow file-read* (subpath (param "WORK")))`
  let checks = 0
  function check(input,stdout,errorLine) {
    const args = ['-D','WORK='+cwd,'-p',policy,python,'-I','-S','-B','stock.py']
    const result = spawnSync('/usr/bin/sandbox-exec',args,{cwd,input,encoding:'utf8',timeout:3000,
      killSignal:'SIGKILL',env})
    if (result.error) throw result.error
    const label = 'Stock check '+(++checks)
    assert.equal(result.status,errorLine ? 1 : 0,label+' '+result.stderr.slice(0,200))
    assert.equal(result.stdout,stdout,label+' stdout')
    assert.equal(result.stderr,errorLine ? 'ERROR '+errorLine+'\n' : '',label+' stderr')
  }
  check('','')
  // Compute the oracle directly from integer thousandths, before adding retries.
  const rows = [], totals = new Map()
  const format = n => (n<0n?'-':'')+(n<0n?-n:n).toString().padStart(4,'0').replace(/(.{3})$/,'.$1')
  for (let i=0;i<97;i++) {
    const sku = ['z','Z','100','_x','A-2'][i%5]
    const amount = i===0 ? 10n**57n+1n : BigInt((i*7907)%20001-10000)
    totals.set(sku,(totals.get(sku)??0n)+amount)
    rows.push(event('e_'+i,sku,format(amount)))
  }
  const output = [...totals.keys()].sort().map(k=>k+'\t'+format(totals.get(k))+'\n').join('')
  check(rows.concat(rows.slice().reverse()).join('\n'),output)
  check(rows.slice().reverse().join('\r\n')+'\r\n',output)
  const base = [event('a','X','01.2'),event('A','X','-1.200'),event('a','X','1.200'),
    event('b','Y','-0.00'),event('b','Y','0')]
  check(base.join('\n'),'X\t0.000\nY\t0.000\n')
  for (const bad of [event('a','X','1.201'),event('a','x','1.20'),'', '{', '[]',
    '{"id":"c","sku":"X"}', '{"id":"c","sku":"X","delta":"1","extra":0}',
    event('','X','1'),event('c','bad sku','1'),event('c','X',1),event('c','X',false),
    ...['1e3','1.0001','+1',' 1','.2','1.','３','1\n'].map(v=>event('c','X',v))]) {
    check([...base,bad,'not json'].join('\n'),'',base.length+1)
  }
  return checks
}
