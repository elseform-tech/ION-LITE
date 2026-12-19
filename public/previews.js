import icons from './icons.js'
// Start at most two near-visible previews. Closed reports and distant turns cost no decodes.
const waiting = new Set()
let active = 0
const observer = new IntersectionObserver(entries => {
  for (const {target, isIntersecting} of entries) {
    if (isIntersecting && target.isConnected && target.loadPreview) waiting.add(target)
    else waiting.delete(target)
  }
  drain()
}, {rootMargin:'160px 0px'})

function drain() {
  while (active < 2 && waiting.size) {
    const [slot] = waiting
    waiting.delete(slot)
    observer.unobserve(slot)
    if (!slot.isConnected || !slot.loadPreview) continue
    active++
    const load = slot.loadPreview
    delete slot.loadPreview
    const timeout = setTimeout(() => slot.finish?.(false),15000)
    slot.finish = success => {
      clearTimeout(timeout)
      delete slot.finish
      const thread = slot.closest('#thread')
      const atEnd = thread && thread.scrollHeight - thread.scrollTop - thread.clientHeight < 4
      slot.removeAttribute('aria-busy')
      if (!success) slot.remove()
      if (atEnd) thread.scrollTop = thread.scrollHeight
      active--
      requestAnimationFrame(drain)
    }
    load(slot)
  }
}

customElements.define('ion-preview', class extends HTMLElement {
  connectedCallback() {
    if (this.loadPreview) observer.observe(this)
  }
  disconnectedCallback() {
    observer.unobserve(this)
    waiting.delete(this)
    this.finish?.(false)
  }
})

export function preview(label, load) {
  const slot = document.createElement('ion-preview')
  slot.setAttribute('aria-busy','true')
  slot.setAttribute('aria-label',label)
  slot.loadPreview = load
  return slot
}

export function expandable(host, element, label, fullHeight) {
  const expand = document.createElement('button')
  expand.className = 'expand'
  expand.innerHTML = icons['arrows-maximize']
  expand.setAttribute('aria-label','Enlarge ' + label)
  host.append(expand)
  expand.onclick = () => {
    const viewer = document.createElement('dialog')
    viewer.className = 'viewer'
    viewer.setAttribute('aria-label',label)
    viewer.innerHTML = `<header><strong></strong>
      <button aria-label="Zoom out">${icons['zoom-out']}</button>
      <button aria-label="Zoom in">${icons['zoom-in']}</button>
      <button aria-label="Close preview">${icons.x}</button></header><div role="region" tabindex="0" aria-label="Preview"></div>`
    viewer.querySelector('strong').textContent = label[0].toUpperCase()+label.slice(1)
    const [out,into,close] = viewer.querySelectorAll('button')
    const canvas = viewer.lastElementChild
    const bounds = element.getBoundingClientRect()
    host.style.height = host.offsetHeight + 'px'
    document.body.append(viewer)
    viewer.showModal()
    const pan = { ArrowRight:[80,0], ArrowLeft:[-80,0], ArrowUp:[0,-80], ArrowDown:[0,80] }
    viewer.onkeydown = event => {
      if (!Object.hasOwn(pan,event.key)) return
      event.preventDefault()
      canvas.scrollBy(...pan[event.key])
    }
    canvas.moveBefore(element,null)
    const w = element.naturalWidth || bounds.width
    const h = element.naturalHeight || fullHeight || bounds.height
    const fit = Math.min((canvas.clientWidth-24)/w,(canvas.clientHeight-24)/h)
    let scale = fit
    function resize(factor) {
      scale = Math.max(fit/2,Math.min(fit*5,scale*factor))
      out.disabled = scale <= fit/2
      into.disabled = scale >= fit*5
      if (fullHeight) {
        element.style.width = w + 'px'
        element.style.height = h + 'px'
        element.style.zoom = scale
      } else element.style.width = w * scale + 'px'
    }
    resize(1)
    out.onclick = () => resize(1/1.35)
    into.onclick = () => resize(1.35)
    close.onclick = () => viewer.close()
    viewer.onclose = () => {
      if (host.isConnected) {
        element.removeAttribute('style')
        host.moveBefore(element,expand)
        host.style.height = ''
      }
      viewer.remove()
    }
  }
  if (!fullHeight) element.onclick = () => expand.click()
}
