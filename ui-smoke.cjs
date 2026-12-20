// Run with npm run test:ui. All history, tools and server configuration are isolated.
const { app } = require('electron')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const { tmpdir } = require('node:os')
const { join } = require('node:path')
const home = fs.realpathSync(fs.mkdtempSync(join(tmpdir(), 'ion-ui-')))
process.env.ION_HOME = home
const executable = join(home,'codex')
const data = ['astra','sol'].map(name => ({
  id:'gpt-6.3-' + name, displayName:'GPT-6.3-' + name, isDefault:name === 'astra',
  supportedReasoningEfforts:[{reasoningEffort:'low'},{reasoningEffort:'high'}], defaultReasoningEffort:'low',
}))
fs.writeFileSync(executable, `#!/bin/sh
if [ "$1" = "--version" ]; then echo "codex-cli 1.2.3"; exit; fi
read line
echo '{"id":1,"result":{}}'
read line
read line
echo '{"id":2,"result":{"requiresOpenaiAuth":false}}'
read line
echo '{"id":3,"result":${JSON.stringify({data})}}'
`,{mode:0o700})
fs.writeFileSync(join(home,'server.json'),JSON.stringify({ executable }))
fs.copyFileSync(join(__dirname,'assets/ion.png'),join(home,'sample.png'))
fs.writeFileSync(join(home,'review.html'), `<!doctype html><main><a href="#missing">Jump</a>
  <script>document.body.remove()</script><img src="https://invalid.invalid/pixel">
  <a href="https://invalid.invalid/#elsewhere">External</a><a href="#caf%C3%A9">Section</a>
  <h1 id="café" style="width:800px">Private title</h1>
  <style>
    table { table-layout:fixed; width:100%; font:14px/1.4 Arial }
    th { width:21% }
    @media(max-width:480px) {
      .stack tr { display:grid; grid-template-columns:repeat(3,1fr) }
      .stack th { width:auto; grid-column:1/-1 }
    }
  </style>
  <table><tbody>
    <tr><th>Market Street and Fourth Avenue</th><td>12 → 8</td><td>8 → 12</td><td>435 m</td></tr>
    <tr><th>East Pier</th><td>5 → 9</td><td>9 → 5</td><td>211 m</td></tr>
  </tbody></table>
  <table class="stack"><tbody>
    <tr><th>Market Street and Fourth Avenue</th><td>12 → 8</td><td>8 → 12</td><td>435 m</td></tr>
  </tbody></table></main>`)
app.on('quit', () => fs.rmSync(home,{ recursive:true, force:true }))

let finishStage, finishTypography, finishGroup
const releaseCalls = []
const groupChecked = new Promise(resolve => { finishGroup = resolve })
const typographyChecked = new Promise(resolve => { finishTypography = resolve })
const stageChecked = new Promise(resolve => { finishStage = resolve })

async function check(win) {
  // Keep IntersectionObserver and animation frames running when another app covers the test window.
  win.webContents.setBackgroundThrottling(false)
  const js = code => win.webContents.executeJavaScript(code)
  async function until(code, timeout = 7500) {
    for (let n=0; n<timeout; n+=30) {
      if (await js(code)) return
      await new Promise(resolve => setTimeout(resolve,30))
    }
    throw Error('Timed out waiting for ' + code + '\n' + await js('document.body.innerText.slice(-450)'))
  }
  const checkStatusIcons = () => js(`[...document.querySelectorAll('#team .bot, #team [data-group]')].every(row => {
    const icon = row.querySelector('svg[data-status][role=img]')
    return icon?.getAttribute('aria-label') === icon?.dataset.status && !!icon?.querySelector('path') &&
      !row.textContent.includes(icon.dataset.status)
  })`)
  const turns = () => JSON.parse(fs.readFileSync(join(home,'projects.json')))[0].tasks[0].turns
  const select = (selector,value) => js(`{
    const field = document.querySelector('${selector}')
    field.value = '${value}'
    field.dispatchEvent(new Event('change',{bubbles:true}))
  }`)
  const send = prompt => js(`{
    const input = document.querySelector('#prompt')
    input.value = '${prompt}'
    input.dispatchEvent(new Event('input',{bubbles:true}))
    document.querySelector('#send').click()
  }`)
  await until("document.querySelector('#model').options.length === 3")
  await js("document.querySelector('#prompt').value='Keep this draft'; document.querySelector('.settings').click()")
  async function checkSettingsNav() {
    for (const key of ['server','team','look']) {
      const hit = await js(`(() => {
        const button = document.querySelector('[data-settings="${key}"]')
        const r = button.getBoundingClientRect()
        const target = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)?.closest('button')
        if (target !== button) return 'missed ' + (target?.outerHTML || 'button')
        target.click()
        return document.getElementById(target.getAttribute('aria-controls')).hidden ? 'hidden' : target.dataset.settings
      })()`)
      assert.equal(hit,key)
    }
  }
  await checkSettingsNav()
  assert.equal(await js("document.querySelector('#appearance').value"),'system')
  for (const scheme of ['dark','light','system']) {
    await js(`document.querySelector('[data-scheme="${scheme}"]').click()`)
    const expected = scheme === 'system' ? await js("matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'") : scheme
    assert.equal(await js("getComputedStyle(document.documentElement).colorScheme"),expected)
    assert.equal(await js("localStorage.ionTheme"),scheme)
    assert.ok(await js("document.querySelector('#dialog').scrollWidth <= document.querySelector('#dialog').clientWidth + 1"))
  }
  await js("document.querySelector('#animate').click()")
  assert.ok(await js("localStorage.ionMotion === 'off' && document.documentElement.hasAttribute('data-static')"))
  const reloaded = new Promise(resolve=>win.webContents.once('did-finish-load',resolve))
  win.webContents.reload()
  await reloaded
  await until("document.querySelector('#model').options.length === 3")
  await js("document.querySelector('.settings').click()")
  assert.ok(await js("!document.querySelector('#animate').checked && document.documentElement.hasAttribute('data-static')"))
  await js("document.querySelector('#animate').click(); document.querySelector('#prompt').value='Keep this draft'")
  assert.ok(await js("localStorage.ionMotion === 'on' && !document.documentElement.hasAttribute('data-static')"))
  console.log('Passed settings center hit tests, theme switching and animation preference across reload.')
  const teamTab = () => js("document.querySelector('[data-settings=team]').click()")
  const limits = () => js("['mode','maxAgents','parallel'].map(k=>document.querySelector('#resourcesForm').elements[k].value)")
  const setLimit = (id,n) => js(`{
    const slider = document.getElementById('${id}')
    slider.focus()
    slider.value = '${n}'
    slider.dispatchEvent(new Event('input',{bubbles:true}))
  }`)
  await teamTab()
  assert.deepEqual(await limits(),['auto','12','6'])
  assert.deepEqual(await js(`[...document.querySelectorAll('.resource-limit, .editing-limit')].map(e=>e.textContent.trim())`),
    ['Teammates per requestUp to 12','Teammates working at onceUp to 6','File editingAutomatic'])
  assert.ok(await js(`['maxAgents','parallel'].every(id => {
    const input = document.getElementById(id)
    return input.offsetWidth >= 280 && input.offsetHeight === 24 && getComputedStyle(input).appearance === 'none'
  }) && getComputedStyle(document.querySelector('#resourcesForm fieldset')).borderTopWidth === '0px'`))
  await setLimit('maxAgents',4)
  assert.deepEqual(await limits(),['auto','4','4'])
  assert.ok(await js("document.activeElement.id === 'maxAgents'"))
  for (const [mode,max,width] of [['lean',3,2],['balanced',6,3],['swarm',12,6]]) {
    await js(`document.querySelector('#resourcesForm [value=${mode}]').click()`)
    assert.deepEqual(await limits(),[mode,String(max),String(width)])
  }
  await setLimit('maxAgents',5)
  await setLimit('parallel',3)
  assert.deepEqual(await limits(),['custom','5','3'])
  await js("document.querySelector('#resourcesForm .primary').click()")
  await until("document.querySelector('#resourcesForm [role=status]')?.textContent.includes('Saved')")
  await js("document.querySelector('#dialog').close(); document.querySelector('.settings').click()")
  await teamTab()
  assert.deepEqual(await limits(),['custom','5','3'])
  assert.equal(await js("document.querySelector('#prompt').value"),'Keep this draft')
  await js("document.querySelector('#dialog').close(); document.querySelector('#prompt').value=''")
  console.log('Passed team presets, adjustable Auto, custom limits, persistence and draft preservation.')
  assert.deepEqual(await js("['#model','#effort'].map(s=>document.querySelector(s).value)"),['',''])
  const editBot = (name, role) => js(`{
    const form = document.querySelector('#botForm')
    form.elements.name.value = '${name}'
    form.elements.role.value = '${role}'
    form.querySelector('.primary').click()
  }`)
  await js("document.querySelector('[data-action=add]').click()")
  await editBot('Copy editor','Proofread release notes')
  await until("document.querySelector('.more-bots')?.textContent === '+1'")
  await js("document.querySelector('.more-bots').click()")
  await until("!document.querySelector('#mentions').hidden && document.querySelector('#mentions').children.length === 5")
  await js(`{
    const input = document.querySelector('#prompt')
    document.execCommand('insertText',false,'proofread')
    input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}))
    input.setRangeText('Ask ',0,0,'end')
    input.dispatchEvent(new Event('input',{bubbles:true}))
  }`)
  assert.equal(await js("document.querySelector('#prompt').value"),'Ask @Copy editor ')
  const lastBot = "document.querySelector('#team button:last-child')"
  await js(lastBot + '.click()')
  await editBot('Writer','Proofread release notes')
  await until("document.querySelector('#prompt').value === 'Ask @Writer '")
  await js(lastBot + '.click()')
  await js("document.querySelector('[data-action=remove]').click(); document.querySelector('[data-action=remove]').click()")
  await until("!document.querySelector('.more-bots')")
  await js("document.querySelector('#send').click()")
  await until("document.querySelector('#notice').textContent.includes('@Writer is no longer')")
  assert.equal(await js("document.querySelector('#prompt').value"),'Ask @Writer ')
  console.log('Passed role search, renamed mention and removed recipient draft protection.')
  for (const [bot,key,value] of [['engineering','model',data[1].id],['qa','effort','high']]) {
    await js(`document.querySelector('[data-bot="${bot}"]').click()`)
    await select('#botForm [name='+key+']',value)
    await js("document.querySelector('#botForm .primary').click()")
    await until("!document.querySelector('#dialog').open")
  }
  const click = selector => js(`document.querySelector('${selector}').click()`)
  const removeDepartment = async () => {
    await click('[data-department]')
    await click('[data-action=remove]')
    await click('[data-action=remove]')
    await until("!document.querySelector('[data-department]')")
  }
  const groupName = name => js(`{
    const form = document.querySelector('#departmentForm')
    form.elements.name.value = '${name}'
    form.elements.description.value = 'Typesetting'
    form.querySelector('.primary').click()
  }`)
  const pickGroup = () => js(`{
    const input = document.querySelector('#prompt')
    input.focus()
    input.value = '@typesetting'
    input.setSelectionRange(input.value.length,input.value.length)
    input.dispatchEvent(new Event('input',{bubbles:true}))
    input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}))
  }`)
  await click('[data-action=add-department]')
  await groupName('Print')
  await until("document.querySelector('[data-group]')")
  assert.ok(await js("document.querySelector('[data-group]').getAttribute('aria-expanded') === 'false'"))
  await click('[data-group]')
  await pickGroup()
  await until("document.querySelector('#notice').textContent.includes('@Print has no members')")
  await click('[data-department]')
  await click('#departmentForm [value=engineering]')
  await groupName('Print')
  await until("document.querySelector('.department [data-bot=engineering]')")
  await pickGroup()
  assert.equal(await js("document.querySelector('#prompt').value"),'@Print ')
  await click('[data-department]')
  await groupName('Publishing')
  await until("document.querySelector('#prompt').value === '@Publishing '")
  await click('[data-group]')
  assert.ok(await js("document.querySelector('[data-group]').getAttribute('aria-expanded') === 'false'"))
  win.setSize(660,480)
  win.webContents.setZoomFactor(1.25)
  await click('.settings')
  await checkSettingsNav()
  await teamTab()
  assert.deepEqual(await limits(),['custom','5','3'])
  assert.ok(await js(`['maxAgents','parallel'].every(id => {
    const input = document.getElementById(id)
    const r = input.getBoundingClientRect()
    return document.elementFromPoint(r.left+r.width/2,r.top+r.height/2) === input
  })`))
  assert.ok(await js(`document.querySelector('#resourcesForm button.primary').getBoundingClientRect().bottom <= document.querySelector('#dialog').getBoundingClientRect().bottom - 4`))
  console.log('Passed settings navigation and team range hit tests at 660×480 with 125% zoom.')
  assert.ok(await js("document.querySelector('#dialog').scrollWidth <= document.querySelector('#dialog').clientWidth + 1"))
  await js("document.querySelector('#dialog').close()")
  await send('Review the rollout')
  await until("document.querySelector('.request-question')")
  await until("document.querySelector('.ion-activity > summary small')?.textContent === '1 running · 1 failed'")
  assert.equal(await js("document.querySelector('.ion-activity > summary span').textContent"),'dispatch')
  assert.equal(await js("document.querySelector('.collaboration > summary').innerText"),'Activity · 2 actions · Needs input')
  assert.equal(await js("document.querySelector('.collaboration').open"),false)
  assert.equal(await js("document.querySelector('article .collaboration > .quality')"),null)
  await js("document.querySelectorAll('.request-question label')[2].click()")
  assert.equal(await js("document.querySelector('.request-body').scrollHeight <= document.querySelector('.request-body').clientHeight + 1"), true)
  await js("document.querySelector('.request-actions .primary').click()")
  const toggle = "document.querySelector('.request-command')"
  const allow = "document.querySelector('.request-actions .primary')"
  await until(`${toggle}?.textContent === 'Show command'`)
  assert.ok(await js("document.querySelector('[data-group] [data-status=Waiting]') && document.querySelector('[data-bot=engineering] [data-status=Waiting]') && document.querySelector('[data-bot=chief] [data-status=Waiting]') !== null"))
  assert.ok(await checkStatusIcons())
  assert.equal(await js("document.activeElement.textContent"),'Deny')
  assert.equal(await js("document.querySelector('.request-target').textContent"),'badge.txt → ../Drop/approved.txt')
  assert.match(await js("document.querySelector('.request-body').innerText"),/Copy without overwriting/)
  assert.match(await js("document.querySelector('.request-reason bdi').textContent"),/^Share <badge> for review\..*…$/)
  assert.equal(await js(`${allow}.hidden`),false)
  await js(`${toggle}.click()`)
  assert.ok(await js("document.querySelector('.request-reason bdi').textContent.length > 800"))
  assert.equal(await js("document.querySelector('.request-exact').innerText"),"/bin/zsh -lc '/bin/cp -n badge.txt ../Drop/approved.txt'")
  await js(`${toggle}.click()`)
  await js(`${allow}.click()`)
  await until(`${toggle}?.textContent === 'Review command'`)
  assert.equal(await js("document.activeElement.textContent"),'Deny')
  assert.ok(await js("document.querySelector('.request-warning').innerText"))
  assert.match(await js("document.querySelector('.request-permissions').innerText"),/Network: https example.test/)
  assert.equal(await js(`${allow}.hidden`),true)
  await js(`${toggle}.click()`)
  assert.equal(await js(`${toggle}.getAttribute('aria-expanded')`),'true')
  assert.equal(await js(`${allow}.hidden`),false)
  assert.ok(await js(`${toggle}.getBoundingClientRect().right < ${allow}.getBoundingClientRect().left`))
  assert.ok(await js("document.querySelector('.request-body').scrollWidth > document.querySelector('.request-body').clientWidth"))
  assert.ok(await js("document.querySelector('.request-body').scrollHeight <= document.querySelector('.request-body').clientHeight + 1"))
  await js(`${toggle}.click()`)
  assert.equal(await js(`${allow}.hidden`),true)
  await js("document.querySelector('.request-deny').click()")
  await until("document.querySelector('.ion-diagram')")
  assert.equal(await js("document.querySelector('.ion-activity > summary small').textContent"),'1 completed · 1 failed')
  const [first] = turns()
  const [engineer,reviewer] = first.jobs
  assert.deepEqual([first.model,first.effort],[data[0].id,'low'])
  assert.equal(engineer.model,data[1].id)
  assert.equal(reviewer.effort,'high')
  assert.deepEqual([first,engineer,reviewer].map(t=>[t.modelPinned,t.effortPinned]),[[false,false],[true,false],[false,true]])
  assert.equal(await js("document.querySelectorAll('.collaboration > details[id]').length"),2)
  assert.equal(await js("document.querySelectorAll('.collaboration > .progress > details.update').length"),1)
  assert.equal(await js("document.querySelectorAll('article .ion-diagram').length"),1)
  assert.deepEqual(await js("Array.from(document.querySelectorAll('article .artifact:not(.caption)'),e=>e.textContent.trim())"),['Inside'])
  await js("document.querySelector('.ion-diagram').scrollIntoView()")
  // Allow the lazy preview its full 15 s load budget after it enters the viewport.
  await until("document.querySelector('.ion-diagram .expand')", 18000)
  await js("document.querySelector('.answer ion-preview:not(.ion-diagram *)')?.scrollIntoView()")
  await until("document.querySelector('.answer img')?.naturalWidth")
  await until("document.querySelector('.hljs-keyword')")
  assert.deepEqual(await js("Array.from(document.querySelectorAll('.answer pre code'),e=>e.textContent.trim())"),
    ['const ready = true','graph LR\nA --> B'])
  await js("document.querySelector('.ion-diagram .expand').click()")
  await until("document.querySelector('dialog.viewer[open] iframe')")
  await js("document.querySelector('.viewer').close()")
  await until("document.querySelector('.ion-diagram iframe')")
  assert.equal(await js("document.querySelectorAll('ion-preview[aria-busy]').length"),0)
  assert.deepEqual(await js("['#model','#effort'].map(s=>document.querySelector(s).value)"),['',''])
  await select('#model',data[1].id)
  await send('Model only')
  await until("document.querySelectorAll('article').length === 2 && !document.querySelector('#send.running')")
  await select('#model','')
  await select('#effort','high')
  await send('Effort only')
  await until("document.querySelectorAll('article').length === 3 && !document.querySelector('#send.running')")
  const [,second,third] = turns()
  assert.equal(second.model,data[1].id)
  assert.equal(third.effort,'high')
  assert.deepEqual([second,third].map(t=>[t.modelPinned,t.effortPinned]),[[true,false],[false,true]])
  assert.equal(second.effortReason,'Simple rollout.')
  assert.equal(third.modelReason,'General planning task.')
  assert.equal(engineer.effortReason,'Small change.')
  assert.equal(reviewer.modelReason,'Independent review.')
  await js("document.querySelector('nav [data-action=new]').click()")
  assert.ok(await js("document.querySelector('#people').hidden && !document.querySelector('#recent').hidden"))
  await click('[data-manage]')
  await js("document.querySelector('#chatForm [name=title]').value='Launch planning'")
  await click('#chatForm .primary')
  await until("document.querySelector('#tasks .task').textContent.includes('Launch planning')")
  await click('[data-manage]')
  await click('#chatForm [name=pin]')
  await until("document.querySelector('#tasks h2')?.textContent === 'Pinned'")
  await click('[data-manage]')
  await click('#chatForm [name=archive]')
  await until("!document.querySelector('#archive').hidden && !document.querySelector('#tasks .task')")
  await click('[data-action=search]')
  await js("document.querySelector('#query').value='launch planning'; document.querySelector('#query').oninput()")
  await click('#results [data-task]')
  await until("!document.querySelector('#restore').hidden && document.querySelector('#composer').hidden")
  await click('#restore')
  await until("document.querySelector('#archive').hidden && !document.querySelector('#composer').hidden")
  console.log('Passed chat rename, pin, archive, archived title search and restore.')
  await js("document.querySelector('#tasks button').click()")
  assert.deepEqual(await js("['#model','#effort'].map(s=>document.querySelector(s).value)"),['','high'])
  // Exercise the completed-turn renderer with evidence independent of the mock model.
  await js(`{
    for (const article of document.querySelectorAll('article')) article.complete = false
    document.querySelector('#tasks button').click()
    const [first,second,third] = document.querySelectorAll('article')
    const fixture = (article,quality) => {
      article.complete = false
      article.turn.quality = quality
      article.querySelector(':scope .collaboration > .quality')?.remove()
    }
    fixture(first, {mode:'routine',state:'pass',reviews:0,criteria:['Report exists'],checks:[{name:'Report readable',status:'passed'}]})
    fixture(second, {mode:'independent',state:'changes',reviews:2,criteria:['Publish all archives'],
      checks:[{name:'Manifest',status:'passed',reused:true},{name:'Linux <archive>',status:'failed'},{name:'Signature',status:'unverified'}],
      notes:['One package missing.']})
    Object.assign(second.turn.jobs[0],{integration:'discarded',editFiles:['report <draft>.md']})
    second.turn.exchanges = [
      {kind:'peer',from:'Engineering',to:'QA',question:'Which archive?',answer:'Linux <archive>',status:'answered',at:Date.now()},
      {kind:'help',from:'QA',to:'Ion',question:'Where is the manifest?',answer:'In the release folder.',status:'answered',at:Date.now()},
      {kind:'finding',from:'QA',to:'Team',question:'release.csv',answer:'Missing package.',status:'shared',at:Date.now()},
    ]
    fixture(third, undefined)
    document.querySelector('#tasks button').click()
  }`)
  const quality = "document.querySelector('article:nth-of-type(2) .collaboration > .quality')"
  assert.equal(await js("document.querySelectorAll('article:nth-of-type(2) .collaboration > .quality').length"),1)
  assert.ok(await js(`${quality}.closest('article').querySelector('.reply .answer').innerText.includes('Count mismatch.')`))
  await js(`${quality}.parentElement.firstElementChild.click()`)
  assert.equal(await js(`${quality}.innerText.trim()`),'1 of 3 checks passed · 2 independent reviews')
  await js(`${quality}.firstElementChild.focus(); ${quality}.firstElementChild.click()`)
  assert.ok(await js(`${quality}.open && document.activeElement === ${quality}.firstElementChild && ${quality}.scrollWidth <= ${quality}.clientWidth + 1`))
  const evidenceText = await js(`${quality}.innerText`)
  for (const text of ['Needs changes','Criteria','Publish all archives','Passed (reused) · Manifest','Failed · Linux <archive>','Unverified · Signature','One package missing.'])
    assert.ok(evidenceText.includes(text),text)
  assert.ok(!await js("document.querySelector('article .collaboration > .quality').textContent.toLowerCase().includes('independent')"))
  assert.equal(await js("document.querySelector('article:nth-of-type(3) .collaboration > .quality')"),null)
  await js(`${quality}.firstElementChild.click(); ${quality}.parentElement.firstElementChild.click()`)
  console.log('Passed single final quality disclosure, preserved answer, focus, evidence and legacy history.')
  for (const [job,state,label,summary,evidence] of [
    [reviewer,'pass','Verified','Archive counts verified.','All four counts match.'],
    [second.jobs.at(-1),'changes','Needs changes','One package missing.','Cannot test Linux.'],
    [third.jobs.at(-1),'incomplete','Unverified','Missing manifest.','(Unverified)'],
  ]) {
    assert.equal(job.reviewState,state)
    if (state === 'pass') assert.equal(job.reviewSummary,summary)
    const report = `document.getElementById('j${job.id}')`
    const panel = `${report}.closest('.collaboration')`
    assert.equal(await js(`${panel}.open`),false)
    const headline = await js(`${panel}.firstElementChild.innerText`)
    assert.ok(headline.includes(state === 'pass' ? label : 'Incomplete'),headline)
    if (state !== 'pass') assert.ok(headline.includes(summary),headline)
    await js(`${panel}.firstElementChild.click()`)
    if (state === 'changes') {
      assert.equal(await js(`${panel}.querySelector('.integration').textContent`),'Parallel edit discarded · report <draft>.md')
      const record = `${panel}.querySelector('.team-conversations')`
      assert.ok(await js(`${panel}.firstElementChild.innerText.includes('Activity · 2 teammates · 2 actions') && !${panel}.querySelector('.team-record')`))
      assert.equal(await js(`${record}.firstElementChild.innerText`),'Team conversations · 3')
      await js(`${record}.firstElementChild.focus(); ${record}.firstElementChild.click()`)
      assert.ok(await js(`${panel}.open && ${record}.open && document.activeElement === ${record}.firstElementChild`))
      assert.ok(await js(`!${record}.innerText.includes('Linux <archive>')`))
      await js(`${record}.querySelectorAll('details > summary').forEach(s=>{if(s.parentElement !== ${record})s.click()})`)
      const history = await js(`${record}.innerText`)
      for (const text of ['Engineering → QA','Linux <archive>','Help request','Source · release.csv','Finding · Missing package.']) assert.ok(history.includes(text),text)
      assert.ok(await js(`${record}.scrollWidth <= ${record}.clientWidth + 1`))
      await js(`{
        const summary = ${record}.querySelector('.exchange > summary')
        summary.focus()
        summary.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}))
      }`)
      assert.ok(await js(`${record}.open && !${record}.querySelector('.exchange').open && document.activeElement === ${record}.querySelector('.exchange summary')`))
      await js(`${record}.firstElementChild.click()`)
      console.log('Passed independent conversations, per-message toggles, escaped evidence and Escape focus.')
    }
    assert.equal(await js(`${report}.querySelector('summary .review-state').innerText`),label)
    assert.ok((await js(`${report}.querySelector('summary').innerText`)).includes(summary))
    if (state === 'changes') await js(`{
      ${report}.job.regression = {passed:2,total:5,failed:['Missing <main>', 'Duplicate link'],unverified:['Linux check'],reused:true,output:'private output'}
    }`)
    await js(`${report}.querySelector('summary').click()`)
    await until(`${report}.open && ${report}.innerText.includes('${evidence}')`)
    if (state === 'changes') {
      const checks = `${report}.querySelector('[aria-label="Regression checks"]')`
      assert.deepEqual(await js(`Array.from(${checks}.children,e=>e.textContent)`),
        ['2 of 5 regression checks passed','Failed · Missing <main>','Failed · Duplicate link','Unverified · Linux check'])
      assert.match(await js(`${checks}.innerText`),/Reused results/)
      assert.ok(!await js(`${report}.innerText.includes('private output')`))
      assert.equal(await js(`${panel}.firstElementChild.innerText`),headline)
    } else assert.equal(await js(`${report}.querySelector('.regression')`),null)
    await js(`${report}.querySelector('summary').click()`)
  }
  assert.deepEqual([first,second,third].map(t=>t.status),['done','partial','partial'])
  const items = [first,engineer,reviewer,second,...second.jobs,third,...third.jobs]
  for (const [i,item] of items.entries()) {
    const selector = `document.querySelectorAll('article .meta')[${i}]`
    const label = item.model === data[0].id ? 'GPT-6.3-Astra' : 'GPT-6.3-Sol'
    assert.equal(await js(`${selector}.textContent`),label + ' · ' + (item.effort === 'high' ? 'High' : 'Low'))
    assert.ok(await js(`${selector}.offsetWidth > 0 && ${selector}.getBoundingClientRect().right <= innerWidth`))
    await js(`${selector}.click()`)
    await until("document.querySelector('#dialog').open")
    const text = await js("document.querySelector('#dialog').innerText")
    assert.ok(text.includes('Model · ' + (item.modelPinned ? 'Manual' : 'Auto')),text)
    assert.ok(text.includes('Reasoning effort · ' + (item.effortPinned ? 'Manual' : 'Auto')),text)
    for (const reason of [item.modelReason,item.effortReason]) assert.ok(reason && text.includes(reason),text)
    assert.ok(await js("document.querySelector('#dialog').scrollWidth <= document.querySelector('#dialog').clientWidth + 1"))
    assert.ok(await js("document.querySelector('#dialog').scrollHeight <= document.querySelector('#dialog').clientHeight + 1"))
    await js("document.querySelector('#dialog').close()")
  }
  assert.equal(await js("document.querySelectorAll('article .prompt-fold').length"),0)
  // A checkpoint is evidence about its named scope, never a final verdict.
  await js(`{
    const [stage,solo,missing] = document.querySelectorAll('article')
    for (const article of [stage,solo,missing]) {
      article.complete = false
      article.querySelector('.quality')?.remove()
      article.querySelector('.collaboration').open = false
    }
    stage.turn.quality = {mode:'team',state:'completed',stages:[{name:'QA',stage:'Manifest only',summary:'Four archives.'}]}
    delete stage.turn.reviewState
    stage.turn.jobs[0].activity = [{title:'Command',status:'completed',detail:'wc -l manifest.txt'}]
    solo.turn.quality = {mode:'self',state:'completed',checks:[{name:'Read file',status:'passed'}]}
    missing.turn.quality = {mode:'team',state:'incomplete',issue:'Final independent review outstanding.'}
    document.querySelector('#tasks button').click()
  }`)
  const stage = "document.querySelector('article .collaboration')"
  assert.match(await js(`${stage}.firstElementChild.innerText`),/2 teammates · 3 actions/)
  assert.doesNotMatch(await js(`${stage}.firstElementChild.innerText`),/Verified/i)
  assert.ok(await js("document.querySelector('article:nth-of-type(3) .collaboration > summary').innerText.includes('Final independent review outstanding.')"))
  assert.ok(await js(`${quality}.textContent.includes('Ion checks') && !${quality}.textContent.includes('Independent review')`))
  await js(`${stage}.firstElementChild.click(); ${stage}.querySelector('.quality summary').click()`)
  assert.match(await js(`${stage}.querySelector('.quality').innerText`),/1 stage reviewed[\s\S]*QA · Manifest only · Four archives./)
  await js(`${stage}.firstElementChild.click()`)
  console.log('Passed combined action count, scoped stage evidence, Chief checks and collapsed review requirement.')
  const longPrompt = 'Inspect the release artifacts and verify all archived variants before publishing. '.repeat(11) + 'Staged rollout'
  await send(longPrompt)
  const panel = "document.querySelector('article:last-child > .activity-group > .collaboration')"
  await until(`${panel}?.firstElementChild.innerText.includes('Stage verified')`)
  const promptFold = "document.querySelector('article:last-child .prompt-fold')"
  assert.equal(await js(`${promptFold}.textContent.trim()`),longPrompt)
  assert.ok(await js(`!${promptFold}.open && ${promptFold}.offsetHeight <= 4 * parseFloat(getComputedStyle(${promptFold}).lineHeight) + 1`))
  await js(`${promptFold}.firstElementChild.focus()`)
  win.webContents.debugger.attach()
  try {
    await win.webContents.debugger.sendCommand('Emulation.setFocusEmulationEnabled',{enabled:true})
    for (const type of ['keyDown','keyUp']) await win.webContents.debugger.sendCommand('Input.dispatchKeyEvent',{type,key:'Enter',code:'Enter',windowsVirtualKeyCode:13,text:type==='keyDown'?'\r':''})
  } finally { win.webContents.debugger.detach() }
  await until(`${promptFold}.open && ${promptFold}.offsetHeight > 120 && getComputedStyle(${promptFold}.querySelector('.prompt-text')).visibility === 'visible'`)
  await js(`${promptFold}.firstElementChild.click()`)
  await until(`!${promptFold}.open`)
  await js("document.querySelector('#handoffs button:last-child').click()")
  assert.ok(await js(`${panel}.open && ${panel}.querySelector(':scope > details[open] > summary') === document.activeElement`))
  await js(`${panel}.querySelector('.team-conversations').firstElementChild.click(); ${panel}.querySelector('.team-conversations').querySelector('.exchange summary').click()`)
  assert.ok(await js(`${panel}.querySelector('.team-conversations').querySelector('.exchange').open`))
  finishStage()
  await until(`${panel}.firstElementChild.innerText.includes('Verified') && !document.querySelector('#send.running')`)
  assert.ok(await js(`${panel}.open && ${panel}.querySelector('details[open]') !== null`))
  assert.equal(await js(`${panel}.firstElementChild.innerText.includes('Stage')`),false)
  assert.equal(await js(`${panel}.querySelectorAll('summary .review-state.pass').length`),2)
  assert.ok(await js(`${panel}.firstElementChild.innerText.includes('Activity · 2 teammates · 2 actions') && !${panel}.querySelector('.team-record')`))
  assert.equal(await js(`${panel}.scrollWidth <= ${panel}.clientWidth + 1`),true)
  assert.equal(await js(`${panel}.querySelector('.team-conversations').firstElementChild.innerText`),'Team conversations · 2')
  assert.equal(turns().at(-1).exchanges[0].answer,'Four archives found.')
  assert.ok(await js(`${panel}.querySelector('.team-conversations').querySelector('.exchange').open`))
  await js(`{
    const panel = ${panel}
    panel.querySelector('.progress > details > summary').click()
    panel.querySelector('.ion-activity > summary').click()
    panel.querySelector('.ion-activity details > summary').click()
  }`)
  // Disclosure clicks schedule their own scroll adjustments on the next frame.
  await js('new Promise(resolve => requestAnimationFrame(() => resolve()))')
  await js(`{
    const panel = ${panel}
    document.querySelector('#thread').scrollTop += panel.parentElement.getBoundingClientRect().top - document.querySelector('#thread').getBoundingClientRect().top + 30
  }`)
  await until(`Math.abs(${panel}.firstElementChild.getBoundingClientRect().top - document.querySelector('#thread').getBoundingClientRect().top) < 2`)
  const scroll = await js("document.querySelector('#thread').scrollTop")
  await click('nav [data-action=new]')
  await click('#tasks [data-task]')
  await until(`${panel}.open && ${panel}.querySelector('.team-conversations').querySelector('.exchange').open && ${panel}.querySelector('.progress > details').open && ${panel}.querySelector('.ion-activity details').open`)
  assert.ok(await js(`Math.abs(document.querySelector('#thread').scrollTop - ${scroll}) <= 2`))
  assert.ok(await js(`!${promptFold}.open`))
  await js(`${panel}.firstElementChild.click()`)
  await until(`!${panel}.open && ${panel}.querySelector('.team-conversations').open && ${panel}.firstElementChild.getBoundingClientRect().top >= document.querySelector('#thread').getBoundingClientRect().top - 1`)
  await js(`{
    const panel = ${panel}, thread = document.querySelector('#thread')
    thread.scrollTop += panel.firstElementChild.getBoundingClientRect().bottom - thread.getBoundingClientRect().bottom + 6
    panel.firstElementChild.click()
  }`)
  await until(`${panel}.open && ${panel}.firstElementChild.getBoundingClientRect().bottom <= document.querySelector('#thread').getBoundingClientRect().bottom - 55`)
  await js(`${promptFold}.firstElementChild.click()`)
  await click('nav [data-action=new]')
  await click('#tasks [data-task]')
  await until(`${promptFold}.open && ${panel}.open`)
  console.log('Passed four-line prompt, keyboard opening, sticky close, near-bottom reveal and chat return.')
  console.log('Passed Auto, independent overrides and saved model and effort explanations.')
  console.log('Passed reopened QA verdicts, compact questions, paged approvals, syntax highlighting, chart zoom and local media.')
  await click('[data-view=people]')
  await click('[data-action=search]')
  await js("document.querySelector('#query').value='typesetting'; document.querySelector('#query').oninput()")
  await click('#results [data-find]')
  assert.ok(await js("document.querySelector('[data-group]').getAttribute('aria-expanded') === 'true'"))
  await pickGroup()
  await click('#send')
  await until(`${panel}?.firstElementChild.innerText.includes('Verified') && !document.querySelector('#send.running')`)
  assert.equal(turns().at(-1).departmentMentions[0].name,'Publishing')
  assert.ok(await js("document.querySelector('[data-group] [data-status=Idle]') !== null"))
  await removeDepartment()
  assert.ok(await js("document.querySelector('#team > [data-bot=engineering]') !== null"))
  console.log('Passed department editing, picker identity, collapsed waiting status, dispatch and ungrouping.')
  await send('Check release output')
  const teamQuality = "document.querySelector('article:last-child .collaboration > .quality')"
  await until(`${teamQuality}?.textContent.includes('Declared outputs present') && !document.querySelector('#send.running')`)
  const teamTurn = turns().at(-1)
  assert.deepEqual(teamTurn.jobs.map(j=>[j.botId,!!j.review]),[['engineering',false]])
  assert.deepEqual([teamTurn.quality.mode,teamTurn.quality.reviews],['team',0])
  // Wait for each native disclosure to lay out before activating its child.
  await until(`${panel}.closest('article').turnId === '${teamTurn.id}' && ${panel}.firstElementChild.getClientRects().length`)
  assert.ok(await js(`!${panel}.open && !${teamQuality}.open`))
  await js(`${panel}.firstElementChild.click()`)
  await until(`${panel}.open && ${teamQuality}.firstElementChild.getClientRects().length`)
  await js(`${teamQuality}.firstElementChild.click()`)
  await until(`${teamQuality}.open && ${teamQuality}.lastElementChild.getClientRects().length && ${teamQuality}.lastElementChild.innerText.trim().length`)
  assert.match(await js(`${teamQuality}.innerText`),/Team checks · Completed[\s\S]*Passed · Declared outputs present/)
  assert.doesNotMatch(await js(`${panel}.firstElementChild.innerText + ${teamQuality}.innerText`),/Verified|independent review/i)
  console.log('Passed team-only dispatch and saved team evidence without an independent review badge.')
  await send('Audit typography')
  await until(`${panel}?.querySelector('[data-action=save-bot]') && ${panel}.firstElementChild.innerText.includes('teammates')`)
  assert.equal(await js(`${panel}.firstElementChild.innerText`),'Activity · 2 teammates · 2 actions · Typographer · Audit typography')
  assert.ok(await js(`${panel}.querySelector('[data-action=save-bot]').hidden`))
  finishTypography()
  await until(`${panel}?.querySelector('[data-action=save-bot]:not([hidden])')`)
  await js(`${panel}.open = true; ${panel}.querySelector('[data-action=save-bot]').closest('details').open = true`)
  assert.ok(await js(`${panel}.innerText.includes('Typographer · Temporary') && ${panel}.innerText.includes('Needs type expertise.')`))
  await js(`${panel}.querySelector('[data-action=save-bot]').click()`)
  assert.deepEqual(await js("['name','role','id'].map(key=>document.querySelector('#botForm').elements[key].value)"),['Typographer','Audit typography',''])
  await js("document.querySelector('#botForm .primary').click()")
  await until(`${panel}.querySelector('[data-action=save-bot]').hidden`)
  console.log('Passed temporary specialist explanation and opt-in roster save.')
  await send('Unavailable agent')
  await until(`${panel}?.firstElementChild.innerText.includes('Incomplete') && ${panel}.firstElementChild.innerText.includes('current roster IDs')`)
  assert.equal(turns().at(-1).status,'partial')
  console.log('Passed queued status and rejected dispatch visibility.')
  await send('Coordinate the release')
  await until("document.querySelector('[data-group] [data-status=Working]') && document.querySelector('.department [data-status=Queued]')")
  assert.equal(await js("document.querySelectorAll('.department [data-live-report]').length"),2)
  assert.ok(await js("document.querySelector('article:last-child .collaboration').textContent.includes('Waiting for Planner')"))
  await click('[data-view=recent]')
  await click('#live-team')
  assert.ok(await js("!document.querySelector('#people').hidden && document.querySelector('[data-group]').getAttribute('aria-expanded') === 'true'"))
  assert.ok(await js("document.querySelector('[data-group] [data-status=Working]') !== null"))
  assert.ok(await checkStatusIcons())
  assert.ok(await js("document.querySelector('[data-group] [data-status=Working]').getBoundingClientRect().width > 0"))
  async function route(selector, model, effort) {
    await click(selector)
    await until("!!document.querySelector('#dialog[open] #routingForm')")
    await select('#routingForm [name=model]',model)
    await select('#routingForm [name=effort]',effort)
    assert.deepEqual(await js("['model','effort'].map(k=>document.querySelector('#routingForm').elements[k].value)"),[model,effort])
    await click('#routingForm .primary')
    await until("!document.querySelector('#dialog').open")
  }
  const releaseJobs = () => turns().at(-1).jobs.slice(0,2).map(j=>[j.status,j.model,j.effort])
  const active = ['working',data[1].id,'low']
  await route('[data-live-report]:has([data-status=Working])',data[0].id,'')
  assert.deepEqual(releaseJobs(),[active,['queued',data[1].id,'low']])
  await route('[data-department="temp:launch"]','','high')
  assert.deepEqual(releaseJobs(),[active,['queued',data[1].id,'high']])
  await route('[data-live-report]:has([data-status=Queued])',data[0].id,'')
  assert.deepEqual(releaseJobs(),[active,['queued',data[0].id,'high']])
  finishGroup()
  const promotion = `${panel}.querySelector('[data-action=save-department]')`
  await until(`${promotion}?.hidden === false`)
  assert.deepEqual(releaseCalls,[[data[1].id,'low'],[data[0].id,'high']])
  console.log('Passed live department defaults and queued overrides without changing the active worker.')
  await js(`${panel}.open = true; ${promotion}.closest('details').open = true; ${promotion}.click()`)
  assert.equal(await js("document.querySelectorAll('#departmentForm [name=member]:checked').length"),2)
  await click('#departmentForm .primary')
  await until(`${promotion}.hidden && document.querySelectorAll('.department [data-bot]').length === 2`)
  assert.ok(await js("document.querySelectorAll('#team [data-status=Idle]').length === 9"))
  await click('[data-group]')
  await removeDepartment()
  console.log('Passed temporary department status, promotion and duplicate save suppression.')
  for (let count=7; count>0; count--) {
    await js(lastBot + '.click()')
    await js("document.querySelector('[data-action=remove]').click(); document.querySelector('[data-action=remove]').click()")
    await until(`document.querySelector('#team').children.length === ${count}`)
  }
  assert.ok(await js("document.querySelector('#composer [data-action=mention]').disabled"))
  await js("document.querySelector('#access').click(); document.querySelector('[data-access=full]').click()")
  await send('Check empty team')
  await until("document.querySelector('#requests .primary')?.textContent === 'Allow full access'")
  await js("document.querySelector('#requests .request-deny').click()")
  await until("!document.querySelector('#send.running') && !document.querySelector('#requests .request-deny')")
  console.log('Passed empty team full access confirmation and denial.')
  app.quit()
}

function fail(error) { console.error(error); app.exit(1) }
app.once('browser-window-created',(_,win) => win.webContents.once('did-finish-load',()=>check(win).catch(fail)))
setTimeout(()=>fail(Error('UI check timed out')),45000).unref()
async function start() {
  const { Codex } = await import('./codex.mjs')
  Codex.prototype.run = async ({approve,onTool,readOnly,onMessage,onActivity,prompt,outputSchema,tools,model,effort,extensions,signal}) => {
    if (outputSchema?.properties.evidence) {
      assert.equal(readOnly,true)
      assert.ok(extensions.tools.some(t=>t.name==='verify_html'))
      if (prompt.includes('Review the rollout')) {
        await assert.rejects(extensions.call('verify_html',{path:'../report.html'}))
        await assert.rejects(extensions.call('verify_html',{path:'server.json'}))
        const raw=await extensions.call('verify_html',{path:'review.html'})
        assert.equal(await extensions.call('verify_html',{path:'review.html'}),raw)
        fs.writeFileSync(join(home,'review.html'),'<main><h1>Updated</h1><h2>Section</h2></main>')
        assert.equal(JSON.parse(await extensions.call('verify_html',{path:'review.html'})).roles.heading,2)
        const check=JSON.parse(raw)
        assert.ok(!raw.includes('Private title'))
        assert.equal(check.firstTab,'A')
        assert.equal(check.roles.heading,1)
        assert.equal(check.screens[0].overflow,0)
        assert.ok(check.screens.at(-1).overflow>0)
        assert.deepEqual(check.screens.map(s => [s.width,s.crampedRows]), [[1280,0],[660,0],[390,1],[320,1]])
        assert.equal(check.screens[0].missingAnchors,1)
        assert.equal(check.screens[0].brokenImages,1)
        assert.ok(check.blocked && check.pdfBytes>0)
        console.log('Passed offline HTML verification, isolation, keyboard, accessibility and print checks.')
      }
      if (prompt.includes('Model only')) return JSON.stringify({
        summary:'Count mismatch.', evidence:'Expected four, found three.',
        blockers:[{finding:'One package missing.',impact:'Cannot test Linux.'}], unverified:[], notes:[], resolved:[],
      })
      const missing = prompt.includes('Effort only')
      return JSON.stringify({
        summary:missing ? 'Manifest unavailable.' : 'Archive counts verified.',
        evidence:'All four counts match.', resolved:[], blockers:[], unverified:missing ? ['Missing manifest.'] : [], notes:['Minor spacing.'],
      })
    }
    assert.ok(!tools?.some(t=>t.name==='verify_html'))
    if (!outputSchema) {
      assert.ok(extensions.tools.some(t=>t.name==='verify_html'))
      if (!readOnly && prompt.includes('Review the rollout')) {
        await assert.rejects(extensions.call('verify_html',{path:'../report.html'}))
        const layout = JSON.parse(await extensions.call('verify_html',{path:'review.html'}))
        assert.equal(layout.screens.at(-1).width,320)
        assert.ok(layout.screens.at(-1).overflow>0)
      }
    }
    if (outputSchema) return JSON.stringify({
      model:outputSchema.properties.model.enum[0], effort:outputSchema.properties.effort.enum[0],
      modelReason:'General planning task.', effortReason:'Simple rollout.',
    })
    if (!readOnly && prompt.includes('Staged rollout')) {
      await extensions.call('share_finding',{finding:'Four archives found.',source:'Manifest'},signal)
    }
    if (!readOnly && prompt.includes('Coordinate the release')) releaseCalls.push([model,effort])
    if (!readOnly && prompt.includes('Plan schedule')) await groupChecked
    if (!readOnly && prompt.includes('Audit typography')) await typographyChecked
    if (!readOnly && !prompt.includes('Review the rollout')) return 'Counted archives'
    if (!readOnly) {
      assert.equal(await approve({kind:'command',command:"/bin/zsh -lc '/bin/cp -n badge.txt ../Drop/approved.txt'",
        detail:'Run this command once with elevated access.\nReason: Share <badge> for review.' + ' More context.'.repeat(60)}),true)
      const allowed = await approve({kind:'command',command:'echo sample\n'.repeat(30),
        detail:'Run this command once with elevated access.\nNetwork: https example.test\nReason: Read the release notes.'})
      assert.equal(allowed,false)
      return 'Declined'
    }
    if (!onTool) return 'Review complete'
    onActivity({id:'lead',title:'dispatch',status:'inProgress'})
    onActivity({id:'probe',title:'Command',status:'failed'})
    if (prompt.endsWith('Review the rollout')) {
      const result = await approve({kind:'question', questions:[{
        id:'audience', question:'Who receives the update?', isOther:true,
        options:['Team','Pilot','Everyone'].map(label=>({label,description:'Choose this audience.'})),
      }]})
      assert.equal(result.answers.audience.answers[0],'Everyone')
    }
    const batch = {
      assignments:[{botId:'engineering',prompt:'Check',model:data[1].id,effort:'low',
        modelReason:'Engineering task.',effortReason:'Small change.'}],
      review:{model:data[0].id,effort:'high',modelReason:'Independent review.',effortReason:'Detailed checks.'},
    }
    if (prompt.endsWith('Check release output')) {
      await onTool('dispatch',{assignments:batch.assignments,verification:'team',outputs:['review.html']})
      return 'Release report present.'
    }
    if (prompt.endsWith('Unavailable agent')) {
      assert.throws(() => onTool('dispatch',{assignments:[{botId:'missing',prompt:'Check'}]}))
      return 'Assignment unavailable.'
    }
    if (prompt.endsWith('Audit typography')) {
      Object.assign(batch.assignments[0], {
        botId:'temp:type', prompt:'Audit typography', name:'Typographer', role:'Audit typography', roleReason:'Needs type expertise.',
      })
      batch.assignments.push({...batch.review,botId:'qa',prompt:'Verify',reviewOnly:true,dependsOn:['temp:type']})
    }
    if (prompt.endsWith('Coordinate the release')) {
      batch.temporaryDepartment = {id:'temp:launch',name:'Launch',description:'Plan the release'}
      batch.assignments = [
        {...batch.assignments[0],botId:'temp:planner',departmentId:'temp:launch',name:'Planner',role:'Plan schedule',roleReason:'Scheduling.',prompt:'Plan schedule'},
        {...batch.assignments[0],botId:'temp:editor',departmentId:'temp:launch',name:'Editor',role:'Proofread',roleReason:'Check wording.',prompt:'Check schedule',dependsOn:['temp:planner']},
      ]
    }
    if (prompt.endsWith('Staged rollout')) {
      await onTool('dispatch',{...batch, stage:'Check fixture counts'})
      await stageChecked
    }
    await onTool('dispatch',batch)
    if (prompt.endsWith('Model only')) return 'Count mismatch.'
    if (prompt.endsWith('Effort only')) return 'Manifest unavailable.'
    onActivity({id:'lead',status:'completed'})
    onMessage({phase:'commentary',text:'Checking'})
    onMessage({phase:'commentary',text:'::browser-complete{title="Checked offline preview availability"}'})
    onMessage({phase:'commentary',text:' Checking '})
    onMessage({phase:'final_answer',text:'Stale result'})
    return '[Inside](brief.md) [Outside](../Handoff/brief.md)\n\n~~~js\nconst ready = true\n~~~\n\n~~~mermaid\ngraph LR\nA --> B\n~~~\n\n![Sample](sample.png)'
  }
  const { update } = await import('./server.mjs')
  update('/api/project',{cwd:home})
  await import('./desktop.mjs')
}
start().catch(fail)
