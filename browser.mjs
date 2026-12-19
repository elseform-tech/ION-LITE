import { session, WebContentsView } from 'electron'
import { open, stat } from 'node:fs/promises'
import { constants } from 'node:fs'
import { randomUUID, createHash } from 'node:crypto'
import { projectFile } from './artifacts.mjs'

// A separate, nonpersistent session has no desktop API or access to project URLs.
const pages = new Map()
let offline
function reviewSession() {
  if (offline) return offline
  offline = session.fromPartition('ion-review')
  offline.setPermissionCheckHandler(() => false)
  offline.setPermissionRequestHandler((_wc, _permission, reply) => reply(false))
  offline.on('will-download', e => e.preventDefault())
  offline.webRequest.onBeforeRequest((request, reply) => reply({
    cancel: request.resourceType !== 'mainFrame' || !pages.has(request.url)
  }))
  offline.protocol.handle('ion', request => {
    const bytes = pages.get(request.url)
    if (!bytes) return new Response(null, {status:404})
    return new Response(bytes, {headers:{
      'Content-Type':'text/html; charset=utf-8', 'Cache-Control':'no-store',
      'X-DNS-Prefetch-Control':'off',
      'Content-Security-Policy':"sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"
    }})
  })
  return offline
}

async function readHtml(cwd, path) {
  const file = await projectFile(cwd, path)
  if (!/\.html?$/i.test(file)) throw Error('Choose a local HTML report.')
  const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const info = await handle.stat()
    if (!info.isFile() || info.nlink !== 1 || info.size > 2_000_000) throw Error('Expected regular HTML up to 2 MB.')
    const bytes = Buffer.alloc(info.size)
    const {bytesRead} = await handle.read(bytes)
    const current = await stat(await projectFile(cwd, path))
    if (bytesRead !== info.size || current.dev !== info.dev || current.ino !== info.ino || current.mtimeMs !== info.mtimeMs)
      throw Error('Report changed while reading.')
    return bytes
  } finally { await handle.close() }
}

// Only these fixed measurements run in Chromium. Page scripts are disabled by CSP.
async function layout() {
  const body = document.body
  // An unattached view has no animation frames. Flush the new media rules.
  body.getBoundingClientRect()
  await Promise.allSettled(Array.from(document.images, image => image.decode()))
  await document.fonts.ready
  // Only count narrow labels wrapping within one text run beside numeric cells.
  // A full-width label above the metrics, explicit line breaks and row height alone don't qualify.
  function cramped(row) {
    if (row.cells.length < 4) return false
    const label = row.cells[0]
    const box = label.getBoundingClientRect()
    const em = parseFloat(getComputedStyle(label).fontSize)
    if (!box.width || box.width > 6 * em || !label.checkVisibility()) return false
    let metrics = 0
    for (const cell of row.cells) {
      if (cell === label || !/\p{N}/u.test(cell.textContent)) continue
      const rect = cell.getBoundingClientRect()
      if (rect.width && rect.bottom > box.top && rect.top < box.bottom &&
          (rect.left >= box.right - 1 || rect.right <= box.left + 1) && cell.checkVisibility()) metrics++
    }
    if (metrics < 3) return false
    const walker = document.createTreeWalker(label, NodeFilter.SHOW_TEXT)
    const range = document.createRange()
    while (walker.nextNode()) {
      if (!/\p{L}/u.test(walker.currentNode.data)) continue
      range.selectNodeContents(walker.currentNode)
      let lines = 0, top = -Infinity
      for (const rect of range.getClientRects()) {
        if (rect.width && rect.top >= top + em * .7) {
          top = rect.top
          if (++lines >= 3) return true
        }
      }
    }
    return false
  }
  const missing = link => {
    if (!link.hash || link.href.split('#')[0] !== location.href) return false
    let id = link.hash.slice(1)
    try { id = decodeURIComponent(id) } catch { /* Literal fragment */ }
    return id.toLowerCase() !== 'top' && !document.getElementById(id) && !document.anchors.namedItem(id)
  }
  return {
    width:innerWidth, height:body.scrollHeight, overflow:Math.max(0,document.documentElement.scrollWidth-innerWidth),
    crampedRows:innerWidth <= 480 ? Array.from(document.querySelectorAll('tbody > tr')).filter(cramped).length : 0,
    textLength:body.innerText.trim().length, tables:document.querySelectorAll('table').length,
    missingAnchors:Array.from(document.links).filter(missing).length,
    brokenImages:Array.from(document.images).filter(img => !img.naturalWidth).length,
    scripts:document.scripts.length,
  }
}

export async function verifyHtml(cwd, path, signal, renders) {
  const bytes = await readHtml(cwd, path)
  const stop = AbortSignal.any([signal, AbortSignal.timeout(15000)])
  stop.throwIfAborted()
  const digest = createHash('sha256').update(bytes).digest('hex')
  if (renders?.has(digest)) return renders.get(digest)
  const url = 'ion://review/'+randomUUID()
  const view = new WebContentsView({webPreferences:{
    session:reviewSession(), sandbox:true, contextIsolation:true, nodeIntegration:false, backgroundThrottling:false,
  }})
  const wc = view.webContents
  const close = () => { if (!wc.isDestroyed()) wc.close() }
  stop.addEventListener('abort',close,{once:true})
  pages.set(url,bytes)
  try {
    let blocked = 0
    wc.setWindowOpenHandler(() => ({action:'deny'}))
    wc.on('will-navigate',e => e.preventDefault())
    wc.on('console-message',(details) => { if (/content security policy|blocked script execution/i.test(details.message)) blocked++ })
    await wc.loadURL(url)
    wc.debugger.attach()
    const command = (method,params) => wc.debugger.sendCommand(method,params)
    const inspect = code => wc.executeJavaScriptInIsolatedWorld(1,[{code}])
    const measure = () => inspect('('+layout.toString()+')()')
    const screens = []
    for (const width of [1280,660,390,320]) {
      await command('Emulation.setDeviceMetricsOverride',{width,height:800,deviceScaleFactor:1,mobile:false})
      screens.push(await measure())
    }
    await command('Emulation.setFocusEmulationEnabled',{enabled:true})
    for (const type of ['keyDown','keyUp']) await command('Input.dispatchKeyEvent',{type,key:'Tab',code:'Tab',windowsVirtualKeyCode:9})
    const firstTab = await inspect('document.activeElement?.tagName')
    const {nodes} = await command('Accessibility.getFullAXTree')
    const roles = {}
    for (const role of ['heading','link','table','main','region','button','img'])
      roles[role] = nodes.filter(n => !n.ignored && n.role?.value === role).length
    await command('Emulation.setEmulatedMedia',{media:'print'})
    await command('Emulation.setDeviceMetricsOverride',{width:794,height:1123,deviceScaleFactor:1,mobile:false})
    const print = await measure()
    const pdf = await wc.printToPDF({pageSize:'A4',printBackground:true})
    stop.throwIfAborted()
    const result = {screens,firstTab,roles,print,pdfBytes:pdf.length,blocked,
      scope:'Offline Chromium static layout, first Tab, accessibility tree and in-memory PDF. Scripts and external resources disabled. No screen-reader or visual inspection.'}
    renders?.set(digest,result)
    return result
  } finally {
    pages.delete(url)
    stop.removeEventListener('abort',close)
    close()
  }
}
