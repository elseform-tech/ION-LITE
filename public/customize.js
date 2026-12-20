import {avatar, dressChief, shapes} from './bots.js'
import {accessoryOptions, accessoryIcon} from './accessories.js'

const palette = [
  ['Slate Blue', '#588bf4'], ['Nebula Purple', '#995ecb'], ['Mint', '#65dca9'],
  ['Coral', '#ff816c'], ['Rose', '#f668ae']
]
const tones = ['Friendly', 'Professional', 'Concise', 'Curious']
const groups = {shape:'Shape', head:'Headwear', eyes:'Eyewear', face:'Face', scene:'Season'}
const options = {shape:Object.fromEntries(Object.keys(shapes).map(key=>[key,key])), ...accessoryOptions}
const defaults = {name:'Ion', personality:'', instructions:'', color:palette[0][1], match:true,
  look:{shape:'Orbit', head:'', eyes:'', face:'', scene:''}}
const storageKey = 'ionPersonalization'

function choices([slot,label]) {
  const items = slot === 'shape' ? options.shape : {'':'None', ...options[slot]}
  return `<fieldset data-slot="${slot}"><legend>${label}</legend><span></span><div class="choices">
    ${Object.entries(items).map(([id,name])=>{
      const icon = slot === 'shape' ? `<svg aria-hidden="true" viewBox="-125 -125 250 250" fill="currentColor">${shapes[id]}</svg>` :
        accessoryIcon(slot,id) || '<svg aria-hidden="true" viewBox="0 0 32 32" fill="none" stroke="currentColor" stroke-width="1.7"><circle cx="16" cy="16" r="10"/><path d="M9 23 23 9"/></svg>'
      return `<label title="${name}"><input type="radio" name="${slot}" value="${id}" aria-label="${name}">${icon}</label>`
    }).join('')}
  </div></fieldset>`
}

function preferences(value) {
  const clean = (field, max) => typeof field === 'string' ? field.trim().slice(0,max) : ''
  const look = {...defaults.look}
  for (const key of Object.keys(look)) {
    const id = value?.look?.[key]
    if (typeof id === 'string' && Object.hasOwn(options[key],id)) look[key] = id
  }
  return {
    look,
    name:clean(value?.name,48).replace(/[\p{Cc}\p{Cf}]/gu,'').trim() || defaults.name,
    personality:tones.includes(value?.personality) ? value.personality : '',
    instructions:clean(value?.instructions,2000),
    color:typeof value?.color === 'string' && /^#[a-f0-9]{6}$/i.test(value.color) ? value.color.toLowerCase() : defaults.color,
    match:value?.match !== false
  }
}

export function customize(onClose) {
  const form = document.getElementById('personalize')
  const root = document.documentElement
  let saved = defaults
  try { saved = preferences(JSON.parse(localStorage.getItem(storageKey))) }
  catch { /* Device storage may be unavailable. Keep usable defaults. */ }

  form.innerHTML = `
    <div class="chief-preview">${avatar('chief')}</div>
    <div class="custom-tabs">
      <button type="button" aria-pressed="true" data-page="style">Style</button>
      <button type="button" aria-pressed="false" data-page="profile">Profile</button>
    </div>
    <div class="custom-fields" data-fields="style">
      <fieldset>
        <legend>Accent color</legend>
        <output for="custom-color"></output>
        <div class="custom-colors">
          ${palette.map(([label,hex])=>`<input type="radio" name="accent" value="${hex}" aria-label="${label}" title="${label}" style="--swatch:${hex}">`).join('')}
          <label class="custom-wheel" title="Custom color"><input id="custom-color" type="color" name="customColor" aria-label="Custom color"></label>
        </div>
      </fieldset>
      ${Object.entries(groups).map(choices).join('')}
    </div>
    <div class="custom-fields" data-fields="profile" hidden>
      <label>Name<input name="displayName" maxlength="48" autocomplete="off" placeholder="Ion"></label>
      <label>Personality<select name="personality"><option value="">Default</option>${tones.map(t=>`<option>${t}</option>`).join('')}</select></label>
      <label>Custom instructions<textarea name="instructions" maxlength="2000" rows="3" placeholder="Keep replies short and clear."></textarea></label>
      <label class="custom-toggle">Animate Ion<input type="checkbox" role="switch" name="motion"></label>
      <label class="custom-toggle">Match my chat bubbles<input type="checkbox" role="switch" name="match"></label>
    </div>
    <div class="custom-actions">
      <span role="alert"></span>
      <button type="button" data-reset>Reset</button>
      <button type="submit">Save changes</button>
    </div>`

  const fields = form.elements
  const error = form.querySelector('[role=alert]')
  let motion = !root.hasAttribute('data-static')
  let editing = false
  // Settings can open over this preview. Its animation toggle saves immediately.
  document.addEventListener('change', event => {
    if (editing && event.target.id === 'animate') motion = fields.motion.checked = event.target.checked
  })
  function showPage(page) {
    for (const button of form.querySelectorAll('[data-page]')) button.setAttribute('aria-pressed',String(button.dataset.page === page))
    for (const section of form.querySelectorAll('[data-fields]')) section.hidden = section.dataset.fields !== page
  }
  for (const button of form.querySelectorAll('[data-page]')) button.onclick = () => showPage(button.dataset.page)
  function look() {
    return Object.fromEntries(Object.keys(groups).map(key=>[key,fields[key].value]))
  }
  function previewLook() {
    const selection = look()
    dressChief(selection)
    for (const row of form.querySelectorAll('[data-slot]')) {
      const slot = row.dataset.slot
      row.querySelector('span').textContent = options[slot][selection[slot]] || 'None'
    }
  }
  function preview() {
    const color = fields.customColor.value
    const preset = palette.find(([,hex])=>hex === color)
    for (const radio of fields.accent) radio.checked = radio.value === color
    form.querySelector('output').value = preset?.[0] || color.toUpperCase()
    root.style.setProperty('--ion-accent',color)
    root.toggleAttribute('data-custom-accent',color !== defaults.color)
    root.toggleAttribute('data-unmatched',!fields.match.checked)
    root.toggleAttribute('data-static',!fields.motion.checked)
  }
  function fill(settings, animate) {
    fields.displayName.value = settings.name
    fields.personality.value = settings.personality
    fields.instructions.value = settings.instructions
    fields.customColor.value = settings.color
    fields.match.checked = settings.match
    fields.motion.checked = animate
    for (const input of form.querySelectorAll('.choices input')) input.checked = settings.look[input.name] === input.value
    error.textContent = ''
    preview()
    previewLook()
  }
  form.oninput = event => {
    if (Object.hasOwn(groups,event.target.name)) previewLook()
    if (event.target.name === 'accent') fields.customColor.value = event.target.value
    if (['accent','customColor','match','motion'].includes(event.target.name)) preview()
  }
  form.querySelector('[data-reset]').onclick = () => fill(defaults,true)
  form.onsubmit = event => {
    event.preventDefault()
    const next = preferences({look:look(), name:fields.displayName.value, personality:fields.personality.value,
      instructions:fields.instructions.value, color:fields.customColor.value, match:fields.match.checked})
    try {
      localStorage.setItem(storageKey,JSON.stringify(next))
      localStorage.setItem('ionMotion',fields.motion.checked ? 'on' : 'off')
    } catch {
      error.textContent = 'Could not save preferences on this device.'
      return
    }
    saved = next
    editing = false
    motion = fields.motion.checked
    onClose()
  }
  fill(saved,motion)
  return {
    open() {
      if (editing) return
      editing = true
      motion = !root.hasAttribute('data-static')
      fill(saved,motion)
      showPage('style')
      for (const section of form.querySelectorAll('[data-fields]')) section.scrollTop = 0
    },
    cancel() {
      if (editing) fill(saved,motion)
      editing = false
    },
    current() {
      const {name, personality, instructions} = saved
      return {name, personality, instructions}
    }
  }
}
