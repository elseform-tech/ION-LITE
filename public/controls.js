import { avatar } from './bots.js'
import { resourcesPanel } from './resources.js'
import icons from './icons.js'

const model = document.querySelector('#model')
const effort = document.querySelector('#effort')
const setup = document.querySelector('#setup')
const labels = { status:'Checking Codex…', choose:'Choosing executable…', login:'Signing in…', auto:'Detecting Codex…' }
export const effortLabel = value => value === 'xhigh' ? 'Extra high' : value[0].toUpperCase() + value.slice(1)
let info, busy, error, projectKey, last
export const ready = () => !busy && !!info?.models.length && !!info.executable && (!info.requiresOpenaiAuth || info.signedIn)

function populate(select, options, value, auto = 'Auto') {
  select.replaceChildren(new Option(auto, ''), ...options)
  if (value && !options.some(o => o.value === value)) select.add(new Option(value, value))
  select.value = value || ''
}

function availableEfforts(id) {
  const models = info?.models || []
  return models.find(m => m.id === id)?.efforts ?? [...new Set(models.flatMap(m => m.efforts))]
}

function fillEfforts(select, id, saved) {
  const values = availableEfforts(id)
  if (select === effort && !values.includes(saved)) saved = ''
  populate(select, values.map(v => new Option(effortLabel(v), v)), saved, select === effort ? 'Auto effort' : 'Auto')
  return values
}

export function botSettings(form, bot = {}, defaults = form.defaults) {
  form.defaults = defaults
  const { model, effort } = form.elements
  const models = info?.models || []
  const warning = form.querySelector('#botWarning')
  populate(model, models.map(m => new Option(m.name, m.id)), bot.model)
  function levels(saved) {
    const group = defaults?.()
    const effectiveModel = model.value || group?.model
    const values = fillEfforts(effort, effectiveModel, saved)
    effort.onchange = () => {
      const inherited = [
        !model.value && group?.model && (models.find(m => m.id === group.model)?.name || group.model),
        !effort.value && group?.effort && effortLabel(group.effort) + ' effort',
      ].filter(Boolean)
      form.querySelector('#inherited').textContent = inherited.length ? 'From ' + group.name + ' · ' + inherited.join(' · ') : ''
      const effectiveEffort = effort.value || group?.effort
      warning.textContent = !models.length ? 'Model list unavailable. Saved choices are kept.'
        : effectiveModel && !models.some(m => m.id === effectiveModel) ? 'Model unavailable. Choose another model.'
        : effectiveEffort && !values.includes(effectiveEffort) ? 'Effort unavailable. Choose another effort or model.' : ''
    }
    effort.onchange()
  }
  model.onchange = () => levels(effort.value)
  if (form.elements.departmentId?.tagName === 'SELECT') form.elements.departmentId.onchange = model.onchange
  levels(bot.effort)
}

export function selectModel(project, selection) {
  projectKey = project
  last = selection
  if (!info?.models.length) return
  const [id, level] = (localStorage.getItem('ionChiefPins.' + projectKey) || '').split('\n')
  const selected = selection?.model ?? id
  const saved = selection?.effort ?? level
  model.value = info.models.some(m => m.id === selected) ? selected : ''
  fillEfforts(effort, model.value, saved)
}
effort.onchange = () => {
  last = {model:model.value, effort:effort.value}
  localStorage.setItem('ionChiefPins.' + projectKey, model.value + '\n' + effort.value)
}
model.onchange = () => {
  fillEfforts(effort, model.value, effort.value)
  effort.onchange()
}

const glyph = path => `<svg class="icon" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round">${path}</svg>`
const sun = glyph('<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>')
const moon = glyph('<path d="M21 13A9 9 0 0 1 11 3a7.5 7.5 0 0 0 10 10Z"/>')
const display = glyph('<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M12 17v3m-4 0h8"/>')
const teamIcon = glyph('<circle cx="8" cy="8" r="3.5"/><path d="M2 20v-1a6 5 0 0 1 12 0v1M16 5a3.5 3.5 0 0 1 0 7m2 3q4 1 4 5"/>')

// Color the same landscape with the active system or manual palette.
const landscape = () => `<div class="vista" aria-hidden="true">
  <svg viewBox="0 0 480 166" preserveAspectRatio="xMidYMid slice">
    <defs><linearGradient id="sky" x2="0" y2="1"><stop stop-color="var(--zenith)"/><stop offset="1" stop-color="var(--dusk)"/></linearGradient></defs>
    <rect width="480" height="166" fill="url(#sky)"/>
    <g fill="#fff">${Array.from({length:42},(_,i)=>`<circle cx="${(i*137)%480}" cy="${(i*i*29)%109}" r="${i%5 ? .75 : 1.5}" opacity=".72"/>`).join('')}
      <path d="M93 50l2 7 6 2-6 2-2 7-2-7-6-2 6-2ZM318 18l1 5 5 1-5 2-1 5-2-5-5-2 5-1Z"/></g>
    <circle cx="384" cy="72" r="47" fill="#fff4b8" opacity=".14"/>
    <circle cx="384" cy="72" r="34" fill="var(--sun)"/>
    <path d="M0 111L88 81l44 16 24-7 58 26 44-16 32 8 74-22 31 11 45-28 40 14v83H0Z" fill="var(--far)"/>
    <path d="M0 96l63-24 98 43 54 3 35 14 107-21 75-17 48 11v61H0Z" fill="var(--ridge)"/>
    <path d="M0 111Q93 100 200 138Q342 147 480 101V166H0Z" fill="var(--lake)"/>
    <path d="M0 94q36 5 101 29t148 43H0Zm480 10q-58 6-101 32t-113 30h214Z" fill="var(--near)"/>
    <g fill="var(--near)">${[14,50,59,101,132,415,428,464,478].map((x,i)=>`<path transform="translate(${x} ${115+Math.min(x,480-x)*.28}) scale(${[1,.9,.55,.72,.56][i%5]})" d="M0 -47l-8 22h4l-10 18h6L-18 9h36L8-7h6L4-25h4Z"/>`).join('')}</g>
  </svg>${avatar('chief')}</div>`

export function connect(post, modal, refresh, currentProject, sync, reveal, esc) {
  function show(initial = 'look') {
    const owner = currentProject()
    const sections = [['look','Appearance',sun],['team','Team limits',teamIcon],['server','Codex',icons.cpu]]
    if (owner?.departmentMemory?.v5) sections.splice(2,0,['memory','Memory',icons['file-description']])
    if (window.ionDesktop.release) sections.push(['updates','Updates',icons.download])
    if (owner?.recovery) sections.splice(1)
    modal('Settings', `<div id="preferences">
      <nav aria-label="Settings">${sections.map(([key,label,icon])=>`<button data-settings="${key}" aria-controls="prefs-${key}">${icon}${label}</button>`).join('')}</nav>
      <section id="prefs-look" aria-label="Appearance">
        <h3>Appearance</h3>${landscape()}
        <select hidden id="appearance" aria-label="Theme"><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select>
        <div class="schemes" role="group" aria-label="Theme">${[['system','System',display],['light','Light',sun],['dark','Dark',moon]].map(([key,title,icon])=>`<button data-scheme="${key}">${icon}${title}</button>`).join('')}</div>
        <label class="motion-switch">Animate avatars<input type="checkbox" role="switch" id="animate"></label>
      </section>
      <section id="prefs-team" aria-label="Team limits" hidden></section>
      <section id="prefs-memory" aria-label="Memory" hidden></section>
      <section id="prefs-server" aria-label="Codex" hidden><h3>Codex connection</h3><div id="server"></div></section>
      <section id="prefs-updates" aria-label="Updates" hidden></section>
    </div>`)
    const prefs = document.getElementById('preferences')
    settingsTabs(prefs,initial,owner,post,esc)
    teamSettings(prefs,owner,post,sync)
    appearanceSettings(prefs)
    paint()
  }

  function paint() {
    const installed = !!info?.executable
    const login = installed && info.requiresOpenaiAuth && !info.signedIn
    const state = labels[busy] || (ready() ? (info.signedIn ? 'Signed in' : 'Connected')
      : !info ? 'Connection failed' : !installed ? 'Not installed' : login ? 'Signed out' : 'No models available')
    setup.hidden = ready()
    setup.disabled = !!busy
    setup.textContent = labels[busy] || (login && !error ? 'Sign in to Codex' : 'Check server settings')
    setup.onclick = login && !error ? () => run('login') : () => show('server')
    model.parentElement.hidden = !ready()
    refresh()
    const editor = document.querySelector('#dialog[open] :is(#botForm,#routingForm)')
    if (editor) botSettings(editor, { model:editor.elements.model.value, effort:editor.elements.effort.value })
    const panel = document.querySelector('#dialog[open] #server')
    if (!panel) return
    panel.innerHTML = '<div class="server-info"><strong>Codex</strong><span></span><small></small></div>'
    panel.querySelector('strong').textContent += installed ? ' ' + info.version : ''
    panel.querySelector('span').textContent = state
    panel.querySelector('span').classList.toggle('connected',ready())
    panel.querySelector('small').textContent = info?.executable || ''
    function add(action, label, icon) {
      const button = document.createElement('button')
      button.className = 'option'
      button.innerHTML = icons[icon] + label
      button.disabled = !!busy
      button.onclick = () => run(action)
      panel.append(button)
    }
    if (login) add('login','Sign in to Codex','login')
    add('choose','Choose Codex executable…','folder-open')
    if (info?.custom || error) add('auto','Use automatic detection','cpu')
    add('status','Check connection','refresh')
    if (!currentProject()) add('import','Import Electron history…','archive')
    const warning = document.createElement('div')
    warning.className = 'error'
    warning.role = 'alert'
    warning.textContent = error || ''
    panel.append(warning)
    panel.querySelector('.server-info').role = 'status'
    if (installed && ready()) {
      const count = document.createElement('p')
      count.textContent = info.models.length + (info.models.length === 1 ? ' model' : ' models') + ' available'
      panel.querySelector('.server-info').append(count)
    }
  }
  async function run(action) {
    if (busy) return
    busy = action
    error = ''
    paint()
    try {
      if (action === 'import') {
        const selected = await post('import')
        if (selected) { document.querySelector('#dialog').close(); await sync([selected]) }
        return
      }
      const next = await post('server',{action})
      if (next) {
        info = next
        populate(model, info.models.map(m => new Option(m.name,m.id)), '', 'Auto model')
        selectModel(projectKey,last)
      }
    } catch (e) {
      error = e.message
      if (action === 'status') info = null
      if (!document.querySelector('dialog[open]') && action !== 'status') show('server')
    } finally { busy = null; paint() }
  }
  run('status').finally(reveal)
  return show
}

function settingsTabs(prefs,initial,owner,post,esc) {
  const tabs = prefs.querySelectorAll('[data-settings]')
  const memory = prefs.querySelector('#prefs-memory')
  function activate(tab) {
    for (const button of tabs) {
      button.setAttribute('aria-pressed',button === tab)
      document.getElementById(button.getAttribute('aria-controls')).hidden = button !== tab
    }
    if (!memory.hidden && !memory.childElementCount) loadMemory(memory,owner,post,esc)
    if (tab.dataset.settings==='updates') showUpdates(prefs.querySelector('#prefs-updates'))
  }
  for (const tab of tabs) tab.onclick = () => activate(tab)
  activate([...tabs].find(tab=>tab.dataset.settings === initial) || tabs[0])
}

let checking, availableUpdate, installing, progressText
const updateBadge = document.getElementById('update-available')
function updateNotice(release) {
  const installed = release.installed
  availableUpdate = release.enabled && (release.available || installed) ? release : null
  const message = installed ? 'Restart to use ION-Lite v'+installed
    : availableUpdate ? 'Update available · ION-Lite v'+release.available : ''
  updateBadge.hidden = !availableUpdate
  updateBadge.title = message
  updateBadge.dataset.action = installed ? 'restart' : 'settings'
  updateBadge.querySelector('i').innerHTML = installed ? icons.refresh : icons.download
  updateBadge.querySelector('span').textContent = installed ? 'Restart' : 'Update'
  document.getElementById('update-status').textContent = message
  return release
}

// Only the explicit Install action may pass a version to the native updater.
export function checkForUpdates() {
  if (!window.ionDesktop.release) return
  checking = window.ionDesktop.release(true).then(updateNotice).catch(()=>null)
    .finally(()=>{ checking = null })
}

function updateProgress(text) {
  if (!installing) return
  progressText = text.endsWith('%') ? 'Downloading '+text : text
  updateBadge.querySelector('span').textContent = text.endsWith('%') ? text : 'Updating…'
  const label = document.querySelector('#prefs-updates button span')
  if (label) label.textContent = progressText
}

async function releaseInfo(check,version) {
  if (installing) return installing
  if (!check) return availableUpdate || await checking || window.ionDesktop.release(false)
  if (!version) return updateNotice(await window.ionDesktop.release(true))
  installing = window.ionDesktop.release(true,version,updateProgress)
  try {
    return updateNotice(await installing)
  } catch (error) {
    updateBadge.querySelector('span').textContent = 'Update'
    throw error
  } finally {
    installing = progressText = null
  }
}

function showUpdates(panel) {
  if (panel.childElementCount) return
  panel.innerHTML = `<h3>ION-Lite <small></small></h3>${landscape()}
    <button class="option" disabled>${icons.refresh}<span>Check for updates</span></button>
    <p role="status"></p>`
  const action = panel.querySelector('button')
  const status = panel.querySelector('[role=status]')
  let version
  async function refresh(check) {
    action.disabled = true
    status.textContent = check || checking ? 'Checking GitHub…' : ''
    if (version || installing) {
      status.textContent = ''
      action.querySelector('span').textContent = progressText || 'Preparing…'
    }
    try {
      const release = await releaseInfo(check,version)
      panel.querySelector('small').textContent = 'v'+release.version
      version = release.available
      if (release.installed) {
        action.querySelector('span').textContent = 'Restart'
        action.onclick = null
        action.dataset.action = 'restart'
        action.disabled = false
        status.textContent = 'v'+release.installed+' installed.'
        return
      }
      if (!release.enabled) {
        action.hidden = true
        status.textContent = 'Updates are unavailable for this build.'
        return
      }
      status.textContent = check && !version ? 'You’re up to date.' : ''
    } catch (error) {
      version = undefined
      status.textContent = error.message
    }
    action.querySelector('span').textContent = version ? 'Install v'+version : 'Check for updates'
    action.disabled = false
  }
  action.onclick = () => refresh(true)
  refresh(false)
}

export function loadMemory(memory,owner,post,esc,department='') {
  memory.innerHTML = '<p role="status">Loading…</p>'
  import('./hybrid-memory.js').then(({memoryPanel})=>{
    if (memory.isConnected) return memoryPanel(memory,owner,department,post,esc)
  })
    .catch(error=>{ memory.textContent = error.message })
}

function appearanceSettings(prefs) {
  const animate = prefs.querySelector('#animate')
  animate.checked = !document.documentElement.hasAttribute('data-static')
  animate.onchange = () => {
    document.documentElement.toggleAttribute('data-static',!animate.checked)
    localStorage.setItem('ionMotion',animate.checked ? 'on' : 'off')
  }
  const appearance = prefs.querySelector('#appearance')
  appearance.value = localStorage.getItem('ionTheme') || 'system'
  const choices = prefs.querySelectorAll('[data-scheme]')
  appearance.onchange = () => {
    for (const button of choices) button.setAttribute('aria-pressed',button.dataset.scheme === appearance.value)
  }
  appearance.onchange()
  for (const button of choices) button.onclick = () => {
    appearance.value = button.dataset.scheme
    appearance.dispatchEvent(new Event('change',{bubbles:true}))
  }
}

function teamSettings(prefs,owner,post,sync) {
  prefs.querySelector('#prefs-team').append(resourcesPanel(owner,async (action,data)=>{
    await post(action,data)
    await sync()
  }))
  if (owner?.departmentMemory && !owner.departmentMemory.v5 && !owner.recovery) {
    prefs.querySelector('#prefs-team').insertAdjacentHTML('beforeend','<button class="option" data-memory-department="">Department memory</button>')
  }
}
