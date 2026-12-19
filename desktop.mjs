import { app, nativeTheme, BrowserWindow, dialog, Menu, net, protocol, session, shell } from 'electron'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { homedir } from 'node:os'
import { projectFile, preview } from './artifacts.mjs'
import { verifyHtml } from './browser.mjs'
import { serverSettings } from './settings.mjs'

const root = app.getAppPath()
const mac = process.platform === 'darwin'
const origin = 'ion://desktop'
const home = process.env.ION_HOME || join(homedir(), '.ion-lite')
app.setPath('userData', join(home, 'desktop'))
process.env.PATH = [process.env.PATH, join(homedir(), '.local/bin'), '/opt/homebrew/bin', '/usr/local/bin', '/usr/bin', '/bin'].filter(Boolean).join(':')
protocol.registerSchemesAsPrivileged([{ scheme: 'ion', privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } }])

if (!app.requestSingleInstanceLock()) app.quit()
else start().catch(error => {
  dialog.showErrorBox('Unable to start Ion', error.message)
  app.exit(1)
})

async function start() {
  let win, selected, closing
  await app.whenReady()
  const { state, update, busy, shutdown, projectCwd } = await import('./server.mjs')
  const settings = serverSettings(home)
  app.once('quit', () => settings.close())
  function selectFolder(args) {
    const arg = args.find(arg => arg.startsWith('--project='))
    if (!arg) return
    try { selected = update('/api/project', { cwd: arg.slice(10) }) }
    catch (e) { dialog.showErrorBox('Unable to open project', e.message) }
  }
  selectFolder(process.argv)
  app.on('second-instance', (_event, argv) => {
    selectFolder(argv)
    if (win.isMinimized()) win.restore()
    win.focus()
  })
  const read = path => readFileSync(join(root, path), 'utf8')
  const icons = 'layout-sidebar folder folder-plus chevron-down edit search plus x arrow-up check lock-open trash circle-check circle-x player-stop at shield-check settings download refresh login folder-open copy cpu text-wrap arrows-maximize zoom-in zoom-out archive archive-off dots pin pin-off file-description'.split(' ')
  const svg = Object.fromEntries(icons.map(name => [name,
    read(`node_modules/@tabler/icons/icons/outline/${name}.svg`).replace('stroke-width="2"', 'stroke-width="1.75"')]))
  const assets = new Map([
    ['/', read('public/index.html').replace('<html ', `<html class="${process.platform}" `)],
    ['/icons.js', 'export default ' + JSON.stringify(svg)],
    ['/marked.js', read('node_modules/marked/lib/marked.esm.js')],
    ['/purify.js', read('node_modules/dompurify/dist/purify.es.mjs')],
    ...['theme.js','app.js','mentions.js','bots.js','style.css','detail.css','motion.css','approval.js','requests.js','requests.css','activity.js','activity.css','controls.js','controls.css','resources.js','settings.css','response.js','previews.js','response.css','diagram.js','diagram.html','diagram.css','diagram-frame.js'].map(name => ['/' + name, read('public/' + name)])
  ])
  const permissions = session.defaultSession
  permissions.setPermissionRequestHandler((_contents, _permission, callback) => callback(false))
  permissions.setPermissionCheckHandler(() => false)
  protocol.handle('ion', async request => {
    const { pathname, host } = new URL(request.url)
    if (host !== 'desktop') return new Response(null, {status:403})
    const headers = new Headers({
      'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff',
      'Content-Security-Policy': "default-src 'self'; img-src 'self' data:; frame-src 'self'; base-uri 'none'; form-action 'none'; object-src 'none'"
    })
    if (request.method === 'GET' && ['/mermaid.min.js','/highlight.js'].includes(pathname)) {
      headers.set('Content-Type','text/javascript')
      headers.set('Cache-Control','private, max-age=3600')
      return new Response(readFileSync(join(root,pathname === '/highlight.js' ? 'node_modules/@highlightjs/cdn-assets/es/highlight.min.js' : 'node_modules/mermaid/dist/mermaid.min.js')), {headers})
    }
    if (request.method === 'GET' && assets.has(pathname)) {
      if (pathname === '/diagram.html') headers.set('Content-Security-Policy',
        "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'; sandbox allow-scripts")

      const type = pathname === '/' || pathname === '/diagram.html' ? 'text/html' : pathname.endsWith('.css') ? 'text/css' : 'text/javascript'
      headers.set('Content-Type', type + '; charset=utf-8')
      return new Response(assets.get(pathname), {headers})
    }
    const artifact = /^\/artifact\/([^/]+)\/([^/]+)$/.exec(pathname)
    if (request.method === 'GET' && artifact) {
      try {
        const file = await projectFile(projectCwd(artifact[1]), decodeURIComponent(artifact[2]))
        return await preview(file, request.headers.get('range'), net.fetch.bind(net))
      } catch { return new Response(null, {status:404}) }
    }
    if (request.headers.get('x-ion') !== '1') return new Response(null, {status:403})
    headers.set('Content-Type', 'application/json')
    if (pathname === '/api/state' && request.method === 'GET') {
      const { body, etag, saveError } = state(selected ? null : request.headers.get('if-none-match'))
      if (selected) {
        headers.set('X-Ion-Project', selected)
        selected = undefined
      }
      headers.set('ETag', etag)
      if (saveError) headers.set('X-Ion-Save-Error', saveError)
      return new Response(body ?? null, {status:body ? 200 : 304, headers})
    }
    if (request.method !== 'POST') return new Response(null, {status:405})
    try {
      let data
      if (pathname === '/api/project') {
        const { canceled, filePaths } = await dialog.showOpenDialog(win, {title:'Open project', properties:['openDirectory','createDirectory']})
        if (canceled) return Response.json({})
        data = {cwd:filePaths[0]}
      } else {
        const raw = await request.text()
        if (raw.length > 200000) throw Error('Request too large.')
        data = JSON.parse(raw)
      }
      if (pathname === '/api/reveal') {
        shell.showItemInFolder(await projectFile(projectCwd(data.project), data.path))
        return Response.json({})
      }
      if (pathname === '/api/server') {
        let path
        if (data.action === 'choose') {
          const result = await dialog.showOpenDialog(win, {
            title:'Choose a trusted Codex executable', buttonLabel:'Use executable',
            properties:['openFile','showHiddenFiles']
          })
          if (result.canceled) return Response.json({})
          path = result.filePaths[0]
        }
        return Response.json({ id:await settings.configure(data.action, path) })
      }
      const runtime = pathname === '/api/turn' ? { ...settings.runtime(data), verifyHtml } : { models: settings.models }
      return Response.json({id:update(pathname, data, runtime)})
    } catch (e) { return Response.json({error:e.message}, {status:400}) }
  })

  Menu.setApplicationMenu(Menu.buildFromTemplate([
    ...(mac ? [{role:'appMenu'}] : []),
    {role:'fileMenu'}, {role:'editMenu'}, {role:'viewMenu'}, {role:'windowMenu'}
  ]))
  win = new BrowserWindow({
    title: 'Ion', width: 1180, height: 800, minWidth: 660, minHeight: 480,
    show: false, backgroundColor: nativeTheme.shouldUseDarkColors ? '#191a1e' : '#fdfdfc', autoHideMenuBar: true,
    icon: join(root,'assets/ion.png'),
    ...(mac ? {titleBarStyle:'hiddenInset', trafficLightPosition:{x:18,y:23}} : {}),
    webPreferences: { sandbox:true, contextIsolation:true, nodeIntegration:false, webviewTag:false }
  })
  win.webContents.on('will-navigate', e => e.preventDefault())
  win.webContents.setWindowOpenHandler(({url}) => {
    if (/^https?:\/\//i.test(url)) void shell.openExternal(url)
    return {action:'deny'}
  })
  win.once('ready-to-show', () => win.show())
  win.on('close', event => {
    if (busy() && dialog.showMessageBoxSync(win, {
      type:'question', message:'Stop running tasks and quit Ion?', buttons:['Keep working','Stop and quit'], defaultId:0, cancelId:0
    }) !== 1) event.preventDefault()
  })
  app.on('window-all-closed', () => app.quit())
  app.on('will-quit', event => {
    if (!busy()) return
    event.preventDefault()
    closing ??= shutdown().then(() => app.quit())
  })
  await win.loadURL(origin + '/')
}
