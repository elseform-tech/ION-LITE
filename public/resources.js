const presets = {
  auto: [12, 6],
  lean: [3, 2],
  balanced: [6, 3],
  swarm: [12, 6],
  custom: null,
}

export function resourcesPanel(project, api) {
  const panel = document.createElement('section')
  panel.className = 'resources'
  if (!project) {
    panel.textContent = 'Open a project to set team limits.'
    return panel
  }
  panel.innerHTML = `<header><h3>Team limits</h3><span></span></header>
    <form id="resourcesForm">
      <fieldset><legend>Team size</legend>
        <div class="resource-modes">${Object.keys(presets).map(key =>
          `<label><input type="radio" name="mode" value="${key}"><span>${key[0].toUpperCase()+key.slice(1)}</span></label>`
        ).join('')}</div>
        <div class="team-capacity" aria-hidden="true">${'<svg viewBox="0 0 24 24"><path d="M12 2 21 7v10l-9 5-9-5V7Z"/><path class="eyes" d="M9 10v3m6-3v3"/></svg>'.repeat(12)}</div>
        <label class="resource-limit" for="maxAgents">Teammates per request<output aria-hidden="true" for="maxAgents"></output>
          <input type="range" name="maxAgents" id="maxAgents" min="1" max="12" step="1" aria-describedby="resourceScope">
        </label>
        <label class="resource-limit" for="parallel">Teammates working at once<output aria-hidden="true" for="parallel"></output>
          <input type="range" name="parallel" id="parallel" min="1" max="6" step="1" aria-describedby="resourceScope">
        </label>
        <div class="editing-limit" id="resourceScope"><span>File editing</span><strong>Automatic</strong></div>
        <footer><small role="status"></small><button class="primary">Save</button></footer>
      </fieldset>
    </form>`
  const projectName = panel.querySelector('header span')
  projectName.textContent = projectName.title = project.name
  const form = panel.querySelector('form')
  const {mode, maxAgents, parallel} = form.elements
  const feedback = form.querySelector('small')
  const read = () => ({mode:mode.value, maxAgents:maxAgents.valueAsNumber, parallel:parallel.valueAsNumber})
  let saved = project.resources || {mode:'auto', maxAgents:presets.auto[0], parallel:presets.auto[1]}
  const limits = {auto:presets.auto, custom:[saved.maxAgents,saved.parallel]}
  if (saved.mode === 'auto') limits.auto = [saved.maxAgents,saved.parallel]
  function paint() {
    parallel.max = Math.min(6,maxAgents.valueAsNumber)
    for (const slider of [maxAgents,parallel]) {
      const percent = slider.max === '1' ? 100 : (slider.valueAsNumber - 1) / (slider.max - 1) * 100
      slider.style.setProperty('--level',percent + '%')
      slider.previousElementSibling.value = 'Up to ' + slider.value
      slider.setAttribute('aria-valuetext','Up to ' + slider.value + (slider.value === '1' ? ' teammate' : ' teammates'))
    }
    const current = read()
    form.querySelectorAll('.team-capacity svg').forEach((ion,index) => {
      ion.classList.toggle('available',index < current.maxAgents)
      ion.classList.toggle('parallel',index < current.parallel)
    })
    form.querySelector('button').disabled = Object.keys(current).every(key => current[key] === saved[key])
    feedback.textContent = current.maxAgents === 1 ? 'Independent review requires two teammates.' : 'Team size includes reviewers.'
    feedback.classList.remove('error')
  }
  function applyMode() {
    const [max,width] = limits[mode.value] || presets[mode.value]
    maxAgents.value = max
    parallel.max = Math.min(6,max)
    parallel.value = width
    paint()
  }
  mode.value = saved.mode
  applyMode()
  form.oninput = event => {
    if (event.target.name === 'mode') return applyMode()
    if (mode.value !== 'auto') mode.value = 'custom'
    paint()
    limits[mode.value] = [maxAgents.valueAsNumber,parallel.valueAsNumber]
  }
  form.onsubmit = async event => {
    event.preventDefault()
    event.stopPropagation()
    const resources = read()
    const fields = form.querySelector('fieldset')
    fields.disabled = true
    try {
      await api('resources',{project:project.id,resources})
      saved = resources
      paint()
      feedback.textContent = 'Saved for the next request.'
    } catch (error) {
      feedback.textContent = error.message
      feedback.classList.add('error')
    } finally {
      fields.disabled = false
      if (panel.isConnected && document.activeElement === document.body) form.querySelector('input:checked').focus()
    }
  }
  return panel
}
