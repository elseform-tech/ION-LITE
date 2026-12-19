import { preview, expandable } from './previews.js'

const dark = () => document.documentElement.style.colorScheme === 'dark'
window.addEventListener('ion-theme', () => {
  for (const frame of document.querySelectorAll('.ion-diagram iframe, .viewer iframe')) {
    frame.themePort?.postMessage(dark())
  }
})

export function diagram(pre, source) {
  if (!source.trim() || source.length > 20000) return
  const figure = document.createElement('figure')
  figure.className = 'ion-diagram'
  const code = document.createElement('details')
  const summary = document.createElement('summary')
  summary.textContent = 'Diagram source'
  code.append(summary)
  const slot = preview('Mermaid diagram', host => {
    const frame = document.createElement('iframe')
    frame.title = 'Mermaid diagram'
    frame.setAttribute('sandbox', 'allow-scripts')
    frame.src = '/diagram.html'
    frame.onload = () => {
      // Only this opaque-origin frame receives the private reply port.
      const {port1,port2} = new MessageChannel()
      port1.onmessage = ({data:height}) => {
        port1.onmessage = null
        if (!Number.isFinite(height) || height <= 0) {
          port1.close()
          code.open = true
          summary.textContent = 'Diagram unavailable · Source'
          host.finish?.(false)
          return
        }
        frame.height = String(Math.min(520, Math.ceil(height)))
        if (host.isConnected) expandable(host,frame,'diagram',Math.ceil(height))
        host.finish?.(true)
      }
      frame.themePort = port1
      frame.contentWindow.postMessage({ source, dark: dark() }, '*', [port2])
    }
    host.append(frame)
  })
  pre.replaceWith(figure)
  code.append(pre)
  figure.append(slot,code)
}
