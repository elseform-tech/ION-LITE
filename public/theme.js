// Apply the saved choice before the first stylesheet paints.
{
  document.documentElement.toggleAttribute('data-static',localStorage.getItem('ionMotion') === 'off')
  const system = matchMedia('(prefers-color-scheme: dark)')
  function apply() {
    const saved = localStorage.getItem('ionTheme')
    const scheme = saved === 'light' || saved === 'dark' ? saved : system.matches ? 'dark' : 'light'
    if (document.documentElement.style.colorScheme === scheme) return
    document.documentElement.style.colorScheme = scheme
    window.dispatchEvent(new Event('ion-theme'))
  }
  system.addEventListener('change', apply)
  document.addEventListener('change', event => {
    if (event.target.id !== 'appearance') return
    localStorage.setItem('ionTheme', event.target.value)
    apply()
  })
  apply()
}
