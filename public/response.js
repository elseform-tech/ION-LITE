import { preview, expandable } from './previews.js'
import { marked } from './marked.js'
import DOMPurify from './purify.js'
import icons from './icons.js'
import { diagram } from './diagram.js'

const languages = new Map([['ts','TypeScript'],['typescript','TypeScript'],['js','JavaScript'],['javascript','JavaScript'],['sh','Shell'],['bash','Bash'],['py','Python'],['json','JSON'],['sql','SQL'],['css','CSS'],['html','HTML']])

// Keep URLs inert until they have been classified. Raw model HTML never becomes UI.
marked.use({renderer:{
  html: () => '',
  image({href,text}) {
    return '<a class="media" href="' + encodeURIComponent(href) + '">' + text.replaceAll('&','&amp;').replaceAll('<','&lt;') + '</a>'
  },
}})
function link(anchor, pid, reveal, streaming) {
  const media = anchor.className === 'media'
  let path = anchor.getAttribute('href') || ''
  try { if (media) path = decodeURIComponent(path) }
  catch { path = '' }
  if (/^https?:\/\//i.test(path)) {
    anchor.href = path
    anchor.target = '_blank'
    anchor.rel = 'noopener noreferrer'
    return
  }
  anchor.removeAttribute('href')
  try { path = decodeURIComponent(path).replace(/#L\d+.*$/, '') }
  catch { return }
  // eslint-disable-next-line no-control-regex -- reject hidden control characters
  if (!path || /^(?:[\w+.-]+:|[/\\]{2}|#)|[\u0000-\u001f]/.test(path)) return
  const label = anchor.textContent || path.split('/').pop()
  if (path.split('/').includes('..')) {
    anchor.replaceWith(document.createTextNode(label === path ? path : label + ' (' + path + ')'))
    return
  }
  const file = document.createElement('button')
  file.className = 'artifact'
  file.innerHTML = icons['file-description']
  file.append(label)
  file.setAttribute('aria-label','Show in folder · ' + path)
  file.onclick = () => reveal(path)
  anchor.replaceWith(file)
  if (streaming) return
  const type = /\.(wav|mp3|flac|ogg|opus|m4a)$/i.test(path) ? 'audio'
    : /\.(mp4|mov|webm|m4v)$/i.test(path) ? 'video'
    : media && /\.(png|jpe?g|gif|webp|avif)$/i.test(path) ? 'img' : null
  if (!type) return
  file.classList.add('caption')
  file.before(preview(label, host => {
    const player = document.createElement(type)
    player.setAttribute('aria-label',label)
    if (type === 'img') {
      player.alt = label
      player.decoding = 'async'
      player.onload = () => {
        if (host.isConnected) expandable(host,player,label)
        host.finish?.(true)
      }
    } else {
      player.preload = 'metadata'
      player.controls = true
      player.onloadedmetadata = () => host.finish?.(true)
    }
    player.onerror = () => {
      file.classList.add('unavailable')
      file.append(' · Preview unavailable')
      host.finish?.(false)
    }
    player.src = window.ionDesktop?.media(pid, path) ?? '/artifact/' + pid + '/' + encodeURIComponent(path)
    host.append(player)
  }))
}

export function renderResponse(container,text,streaming,pid,reveal) {
  const fragment = DOMPurify.sanitize(marked.parse(text),{
    ALLOWED_TAGS:['p','strong','em','del','h1','h2','h3','h4','blockquote','ul','ol','li','pre','code','a','br','hr','table','thead','tbody','tr','th','td'],
    ALLOWED_ATTR:['href','class'], ALLOW_DATA_ATTR:false, RETURN_DOM_FRAGMENT:true,
  })
  for (const a of fragment.querySelectorAll('a')) link(a,pid,reveal,streaming)
  for (const pre of fragment.querySelectorAll('pre')) {
    const code = pre.querySelector('code')
    if (!code) continue
    const language = code.className.replace(/^language-/, '').toLowerCase()
    if (streaming) continue
    const header = document.createElement('div')
    header.textContent = languages.get(language) || (language ? language[0].toUpperCase()+language.slice(1) : 'Code')
    if (language && language !== 'mermaid' && code.textContent.length <= 24000) {
      import('./highlight.js').then(({default:hl}) => {
        if (code.isConnected && hl.getLanguage(language)) code.innerHTML = hl.highlight(code.textContent,{language,ignoreIllegals:true}).value
      }).catch(() => {}) // Keep readable plain code for unsupported grammars.
    }
    if (code.textContent.split('\n').some(line => line.length > 58)) {
      const wrap = document.createElement('button')
      wrap.setAttribute('aria-label','Wrap lines')
      wrap.setAttribute('aria-pressed','false')
      wrap.innerHTML = icons['text-wrap']
      wrap.onclick = () => wrap.setAttribute('aria-pressed',String(code.classList.toggle('wrapped')))
      header.append(wrap)
    }
    const copy = document.createElement('button')
    copy.setAttribute('aria-label','Copy code')
    copy.innerHTML = icons.copy
    copy.onclick = () => {
      const selection = getSelection()
      selection.selectAllChildren(code)
      if (document.execCommand('copy')) {
        selection.removeAllRanges()
        copy.setAttribute('aria-label','Copied')
        copy.innerHTML = icons.check
        setTimeout(() => { copy.innerHTML = icons.copy; copy.setAttribute('aria-label','Copy code') },1500)
      }
    }
    header.append(copy)
    pre.prepend(header)
    if (language.toLowerCase() === 'mermaid') diagram(pre,code.textContent)
  }
  container.append(fragment)
}
