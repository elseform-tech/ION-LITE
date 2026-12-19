import { open, realpath, stat } from 'node:fs/promises'
import { extname, relative, resolve, sep } from 'node:path'
import { pathToFileURL } from 'node:url'

const sensitive = /^\.|(?:^|[._-])(?:credentials?|secrets?|tokens?|passwords?|auth|id_rsa|id_ed25519|id_ecdsa|id_dsa|api[_-]?keys?)(?:[._-]|$)|\.(?:pem|key|p12|pfx|jks|kdbx|env|keystore)$/i
const denied = () => Error('Choose a regular, non-sensitive file inside this project.')

export async function projectFile(cwd, path) {
  if (!cwd || typeof path !== 'string' || !path || path.includes('\0') || path.split(sep).includes('..')) throw denied()
  const file = resolve(cwd, path)
  const parts = relative(cwd, file).split(sep)
  if (parts.some(part => sensitive.test(part))) throw denied()
  try {
    if (await realpath(file) !== file) throw denied()
    const info = await stat(file)
    if (!info.isFile() || info.nlink !== 1) throw denied()
    return file
  } catch { throw denied() }
}

function mediaType(extension, bytes) {
  const starts = (text, offset = 0) => bytes.toString('latin1', offset, offset + text.length) === text
  switch (extension) {
    case '.png': return starts('\x89PNG\r\n\x1a\n') && 'image/png'
    case '.jpeg': case '.jpg': return starts('\xff\xd8\xff') && 'image/jpeg'
    case '.gif': return (starts('GIF87a') || starts('GIF89a')) && 'image/gif'
    case '.webp': return starts('RIFF') && starts('WEBP', 8) && 'image/webp'
    case '.avif': return (starts('ftypavif', 4) || starts('ftypavis', 4)) && 'image/avif'
    case '.wav': return starts('RIFF') && starts('WAVE', 8) && 'audio/wav'
    case '.mp3': return (starts('ID3') || (bytes[0] === 255 && (bytes[1] & 224) === 224)) && 'audio/mpeg'
    case '.flac': return starts('fLaC') && 'audio/flac'
    case '.ogg': case '.opus': return starts('OggS') && 'audio/ogg'
    case '.webm': return starts('\x1a\x45\xdf\xa3') && 'video/webm'
    case '.m4a': return starts('ftyp', 4) && 'audio/mp4'
    case '.mp4': case '.m4v': return starts('ftyp', 4) && 'video/mp4'
    case '.mov': return starts('ftyp', 4) && 'video/quicktime'
  }
}

export async function preview(file, range, fetchFile) {
  const handle = await open(file, 'r')
  const bytes = Buffer.alloc(16)
  let size
  try {
    await handle.read(bytes)
    if (range) size = (await handle.stat()).size
  } finally { await handle.close() }
  const type = mediaType(extname(file).toLowerCase(), bytes)
  if (!type) throw denied()
  const headers = new Headers({
    'Content-Type': type, 'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'no-store',
    'Content-Security-Policy': "default-src 'none'; sandbox", 'Accept-Ranges': 'bytes',
  })
  // Electron file: fetch slices the body but returns 200 without Content-Range.
  if (range) {
    const [, first, last] = /^bytes=(\d*)-(\d*)$/i.exec(range) || []
    const start = first ? Number(first) : Math.max(0, size - Number(last))
    const end = first && last ? Math.min(Number(last), size - 1) : size - 1
    if ((!first && !last) || start > end) {
      headers.set('Content-Range', 'bytes */' + size)
      return new Response(null, { status:416, headers })
    }
    range = `bytes=${start}-${end}`
    headers.set('Content-Range', `bytes ${start}-${end}/${size}`)
    headers.set('Content-Length', end - start + 1)
  }
  const response = await fetchFile(pathToFileURL(file).href, { headers: range ? { Range: range } : {} })
  if (!response.ok) throw denied()
  if (!range && response.headers.has('content-length')) headers.set('Content-Length', response.headers.get('content-length'))
  return new Response(response.body, { status:range ? 206 : response.status, headers })
}
