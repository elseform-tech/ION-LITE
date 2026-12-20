// Called only by the synthetic post-write oracle. Never open an installed profile.
const {app} = require('electron')
const {join,dirname} = require('node:path')
const {pathToFileURL} = require('node:url')
const {setTimeout:pause} = require('node:timers/promises')
const assert = require('node:assert/strict')
const {ION_HOME:home,ION_ELECTRON_ROOT:root,HOME} = process.env
assert.ok(/\/reader-[a-zA-Z0-9]{6}$/.test(home) && dirname(home)===HOME && HOME.includes('/ion-reverse-'))
app.getAppPath=()=>root
function fail(error) {
  console.error(error.message)
  app.exit(1)
}
async function inspect(win) {
  const before=process.env.ION_BEFORE_WRITE==='1'
  const js=script=>win.webContents.executeJavaScript(script)
  for(let i=0;i<100;i++){
    if(await js("!!document.querySelector('[data-task=archive]')")) {
      if (process.env.ION_COMPARE_RECOVERY==='1') {
        await js("document.querySelector('#tasks [data-task=archive]').click()")
        for (let n=0;n<80;n++) {
          const view = await js(`(() => {
            const q = selector => document.querySelector(selector)
            const row = q('#tasks .task.selected')
            const title = row?.querySelector('span')
            const prompt = q('article .prompt-text')
            const answer = q('article > .reply .answer')
            const activity = q('article details.collaboration')
            const draft = q('#prompt')
            // Electron hides the collapsed Activity panel on a plain reply.
            if (!activity || document.querySelectorAll('article').length!==1 ||
                ![title,prompt,answer,draft].every(el=>el?.getClientRects().length) ||
                !answer.innerText.trim()) return null
            return {id:row.dataset.task,title:title.innerText,prompt:prompt.innerText,
              answer:answer.innerText.trim(),activityOpen:activity.open,draft:draft.value}
          })()`)
          if (view) {
            assert.ok(view.id==='archive' && view.title==='Original history' &&
              view.prompt==='Original history' && view.answer==='Archived answer' &&
              view.activityOpen===false && view.draft==='', 'Unexpected archived recovery view')
            console.log('ION_RECOVERY_VIEW '+JSON.stringify(view))
            app.quit()
            return
          }
          await pause(50)
        }
        throw Error('Archived recovery view did not render')
      }
      assert.equal(await js("document.querySelector('#tasks [data-task=archive] span')?.innerText"),before?'Original history':'Release history')
      assert.equal(await js("document.querySelector('#tasks [data-task=archive]').closest('.chat').previousElementSibling?.innerText"),before?'Recent':'Pinned')
      await js("document.querySelector('#tasks [data-task=archive]').click()")
      assert.equal(await js("document.querySelector('article .prompt-text')?.innerText"),'Original history')
      assert.equal(await js("document.querySelector('article .reply .answer')?.innerText.trim()"),'Archived answer')
      assert.equal(await js("document.querySelector('article details.collaboration')?.open"),false)
      assert.equal(await js("document.querySelectorAll('.activity-group details[open]').length"),0)
      assert.equal(await js("document.querySelector('#jjob-qa')?.open"),false)
      await js("document.querySelector('article details.collaboration > summary').click(); document.querySelector('#jjob-qa > summary').click()")
      for (let n=0;n<40 && !await js("!!document.querySelector('#jjob-qa .answer')");n++) await pause(50)
      assert.equal(await js("document.querySelector('#jjob-qa .answer')?.innerText.trim()"),'Three checks passed')
      assert.equal(await js("document.querySelector('#jjob-qa .assignment').innerText.includes('Check the release list')"),true)
      assert.equal(await js("document.querySelector('#prompt')?.value"),'')
      assert.equal(await js("document.querySelector('#tasks [data-task=retired]')===null"),!before)
      if (!before) await js("document.querySelector('#archive').click()")
      assert.equal(await js("document.querySelector('#tasks [data-task=retired] span')?.innerText"),'Prior release')
      assert.equal(await js("document.querySelector('#tasks [data-task=retired]').closest('.chat').previousElementSibling?.innerText"),before?'Pinned':'Archived')
      await js("document.querySelector('#tasks [data-task=retired]').click()")
      assert.equal(await js("document.querySelector('#composer').hidden"),!before)
      assert.equal(await js("document.querySelector('#restore').hidden"),before)
      assert.equal(await js("document.querySelector('article .prompt-text')?.innerText"),'@QA @Delivery Prior checklist')
      assert.equal(await js("document.querySelector('article .reply .answer')?.innerText.trim()"),'Checks complete')
      assert.equal(await js("document.querySelector('article details.collaboration')?.open"),false)
      assert.equal(await js("document.querySelectorAll('article').length"),2)
      assert.equal(await js("document.querySelectorAll('article')[1].querySelector('.prompt-text')?.innerText"),'Stop this read')
      assert.equal(await js("document.querySelectorAll('article')[1].querySelector('.reply .answer')?.innerText.trim()"),'Partial response')
      assert.equal(await js("document.querySelectorAll('article')[1].querySelector('.reply .error')?.innerText"),'Stopped')
      console.log('ION_ARCHIVE_VERIFIED')
      app.quit()
      return
    }
    await pause(100)
  }
  throw Error('Restored chat unavailable in the archived Electron desktop')
}
app.once('browser-window-created',(_,win)=>{
  // Run the archived renderer without bringing a disposable profile to the front.
  win.show=()=>win.showInactive()
  win.webContents.once('did-finish-load',()=>inspect(win).catch(fail))
})
setTimeout(()=>fail(Error('Archived startup timed out')),20000).unref()
import(pathToFileURL(join(root,'desktop.mjs'))).catch(fail)
