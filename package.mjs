import { packager } from '@electron/packager'
import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'

const targets = process.argv.slice(2)
for (const target of targets.length ? targets : [process.platform + '-' + process.arch]) {
  const [platform, arch] = target.split('-')
  if (!['darwin','linux'].includes(platform) || !['x64','arm64'].includes(arch)) throw Error('Unsupported target ' + target)
  const [folder] = await packager({
    dir: '.', out:'dist', name:'Ion', platform, arch, overwrite:true, asar:true,
    appBundleId:'local.ionlite.desktop', icon:resolve('assets/ion.icns'),
    prune:false,
    ignore: path => {
      if (!path || path === '/node_modules' || path === '/node_modules/@tabler') return false
      if (path.startsWith('/node_modules/')) {
        if (/^\/node_modules\/@highlightjs(\/cdn-assets(\/(LICENSE|es(\/highlight.min.js)?))?)?$/.test(path)) return false
        if (['/node_modules/mermaid','/node_modules/mermaid/dist','/node_modules/mermaid/dist/mermaid.min.js','/node_modules/mermaid/LICENSE'].includes(path)) return false
        if (/^\/node_modules\/dompurify\/dist\/purify\.cov\.cjs\.js(?:\.map)?$/.test(path)) return true
        if (/^\/node_modules\/(marked|dompurify)(\/|$)/.test(path)) return false
        if (/^\/node_modules\/@tabler\/icons(\/icons(\/outline)?)?$/.test(path)) return false
        return !path.endsWith('/@tabler/icons/LICENSE') && !/^\/node_modules\/@tabler\/icons\/icons\/outline\/(layout-sidebar|folder|folder-plus|chevron-down|edit|search|plus|x|arrow-up|check|lock-open|trash|circle-check|circle-x|player-stop|at|shield-check|settings|download|refresh|login|folder-open|copy|cpu|text-wrap|arrows-maximize|zoom-in|zoom-out|archive|archive-off|dots|pin|pin-off|file-description)\.svg$/.test(path)
      }
      return !/^\/(package\.json|desktop\.mjs|artifacts\.mjs|browser\.mjs|server\.mjs|setup\.mjs|settings\.mjs|codex\.mjs|run\.mjs|isolation\.mjs|resources\.mjs|team\.mjs|check-command\.mjs|quality\.mjs|verification\.mjs|regression\.mjs|evidence\.mjs|review\.mjs|assets|assets\/ion\.png|public(\/.*)?)$/.test(path)
    }
  })
  if (platform === 'darwin') {
    execFileSync('codesign', ['--force','--deep','--sign','-',folder + '/Ion.app'])
    execFileSync('codesign', ['--verify','--deep','--strict',folder + '/Ion.app'])
    execFileSync('ditto', ['-c','-k','--keepParent',folder + '/Ion.app',folder + '.zip'])
  } else {
    execFileSync('tar', ['-czf',folder + '.tar.gz','-C','dist','Ion-' + target], {env:{...process.env, COPYFILE_DISABLE:'1'}})
  }
  console.log('Packaged ' + folder)
}
