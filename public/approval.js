// Describe only a small literal command grammar. Never evaluate shell text.
export function summarizeCommand(command, cwd) {
  const unknown = (caution, action = 'Run a command', target = '') => ({action,target,caution})
  if (typeof command !== 'string' || !command.trim()) return unknown('The command is unavailable.')
  // eslint-disable-next-line no-control-regex -- reject hidden control characters
  if (/[\x00-\x1f\x7f-\x9f\u200b-\u200f\u202a-\u202e\u2066-\u2069]/.test(command))
    return unknown('Multiple lines or hidden characters. Check the exact command.')
  const wrapper = command.trim().match(/^\/bin\/(?:zsh|bash|sh) -l?c (['"])(.*)\1$/)
  let line = command.trim()
  if (wrapper) {
    if (wrapper[2].includes(wrapper[1])) return unknown('Shell quoting can change what runs.')
    line = wrapper[2].trim()
  }
  if (/[;&|<>$\x60\\*?{}()[\]!~#]/.test(line))
    return unknown('Shell operators or substitutions may run extra steps or redirect data.')
  const words = line.match(/"[^"]+"|'[^']+'|[^ "'\s]+/g)
  if (!words || words.join(' ') !== line)
    return unknown('The command could not be separated into literal arguments.')
  const [binary,...args] = words.map(w => /^["']/.test(w) ? w.slice(1,-1) : w)
  const name = binary.replace(/^\/(?:usr\/)?bin\//,'')
  if (['curl','wget'].includes(name)) {
    const urls = args.filter(a => /^https?:\/\//.test(a))
    let host
    try { if (urls.length === 1) host = new URL(urls[0]).host } catch { /* Leave the destination unverified. */ }
    return unknown('Data may be sent or downloaded. Check the options and destination.',
      'Make a network request', host ? 'Requested host · '+host : '')
  }
  if (['node','python','python3','ruby','bash','sh','zsh'].includes(name))
    return unknown('A script can read or change files and contact other systems.', 'Run a script with '+name)
  if (['npm','pnpm','yarn'].includes(name) && ['install','i','add','ci'].includes(args[0]))
    return unknown('Packages can run installation scripts and change files.', 'Install packages with '+name)
  const [first] = args
  const keep = first === '-n'
  const files = keep ? args.slice(1) : args
  if (files.some(f => !f.trim() || f.startsWith('-') || /[=:%]/.test(f) || f.length>160))
    return unknown('Check the options and affected paths.')
  const plain = (action,target='') => ({action,target,caution:''})
  if (['cp','mv'].includes(name) && files.length === 2) {
    const action = name === 'cp' ? 'Copy a file' : 'Move a file'
    const target = files.join(' → ')
    if (keep && name === 'cp') return plain('Copy without overwriting',target)
    return unknown(keep ? 'The source will move if the destination is free.' : 'An existing file may be replaced.',action,target)
  }
  if (!keep && args.length === 1) {
    if (name === 'rm') return unknown('Deletion skips the Trash.', 'Delete a file',first)
    if (name === 'mkdir') return plain('Create a folder',first)
    if (name === 'touch') return plain('Create a file or update its timestamp',first)
    if (name === 'cat') return plain('Read a file',first)
    if (name === 'ls') return plain('List files',first)
  }
  if (name === 'ls' && !args.length) return plain('List files',cwd)
  if (name === 'pwd' && !args.length) return plain('Show working directory',cwd)
  return unknown('Ion could not determine the full effect. Review the command before allowing it.')
}
