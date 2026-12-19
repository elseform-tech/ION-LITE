// Ion's unit-radius silhouettes, scaled to 100 for SVG.
function polar(radius) {
  return Array.from({ length: 132 }, (_, i) => {
    const angle = i * Math.PI / 66
    const r = radius(angle)
    return [Math.round(r * Math.cos(angle)), Math.round(r * Math.sin(angle))].join(',')
  }).join(' ')
}

const bodies = new Map([
  ['chief', '<circle r="100" fill="#202127"/>'],
  ['engineering', '<path fill="#4285F4" d="M0 -100 89 -51V51L0 100 -89 51V-51Z"/><path fill="white" opacity=".16" d="M0 -100 89 -51 0 0 -89 -51Z"/>'],
  ['design', `<polygon fill="#D97757" points="${polar(a => 72 + 30 * (.5 + .5 * Math.cos(11 * a + .4)) ** 3)}"/>`],
  ['research', '<path fill="#9266BF" d="M0 -112Q50 -50 112 0Q50 50 0 112Q-50 50 -112 0Q-50 -50 0 -112Z"/>'],
  ['qa', `<polygon fill="#32986A" points="${polar(a => 90 + 7 * Math.cos(6 * a))}"/>`],
])

// The same satellites pass behind and in front of the body on opposite half-orbits.
function orbit(front) {
  return `<g class="ring ${front ? 'near' : 'far'}" transform="rotate(-24)">
    <path d="M-160 0A160 52 0 0 ${front ? 0 : 1} 160 0" fill="none" stroke="#647DF5" stroke-width="9" opacity="${front ? 1 : .35}"/>
    <circle class="ember" transform="translate(132 29)" opacity="${+front}" r="17" fill="#D97757"/>
    <circle class="blue" transform="translate(-144 22)" opacity="${+front}" r="17" fill="#4285F4"/>
    <circle class="green" transform="translate(12 -52)" opacity="${+!front}" r="17" fill="#5BC67A"/>
  </g>`
}

const smiles = '<path d="M-46 6q15 -23 30 0M16 6q15 -23 30 0" stroke="white" stroke-width="19" stroke-linecap="round" fill="none"/>'
const expressions = new Map([
  ['done', smiles],
  ['sleeping', '<path d="M-50 2q17 22 34 0M16 2q17 22 34 0" fill="none" stroke="white" stroke-width="15" stroke-linecap="round"/>'],
  ['waiting', '<ellipse cx="-33" cy="-12" rx="14" ry="24"/><ellipse cx="27" cy="-16" rx="14" ry="27"/><circle cy="30" r="13"/>'],
  ['working', '<rect x="-45" y="-35" width="27" height="45" rx="13"/><rect x="18" y="-35" width="27" height="45" rx="13"/>'],
  ['failed', '<path d="M-46 -15l23 -12M46 -15L23 -27" stroke="white" stroke-width="10" stroke-linecap="round"/><circle cx="-31" cy="8" r="13"/><circle cx="31" cy="8" r="13"/>'],
  ['stopped', '<path d="M-46 0h28M18 0h28" stroke="white" stroke-width="16" stroke-linecap="round"/>'],
])

const marks = {
  sleeping: '<path d="M53 -90h31L53 -54h31M87 -143h43L87 -96h43" stroke="#45587b" stroke-width="13" stroke-linecap="round" stroke-linejoin="round" fill="none"/>',
  waiting: '<path d="M65 -115c0 -32 51 -32 51 -3 0 21 -26 18 -26 39" stroke="#9c5007" stroke-width="17" stroke-linecap="round" fill="none"/><circle cx="90" cy="-51" r="10" fill="#9c5007"/>',
}

export function avatar(kind, state = 'idle') {
  const chief = kind === 'chief'
  const box = chief ? '-172 -172 344 344' : '-125 -125 250 250'
  const body = bodies.get(kind) ?? '<circle r="100" fill="#818594"/>'
  const mood = state === 'partial' ? 'failed' :
    expressions.has(state) ? state : 'idle'
  const pose = mood === 'working' ? 'translate(-10 13) scale(1 .85)' :
    mood === 'waiting' ? 'translate(10 -5)' : 'translate(0 0)'
  const eyes = expressions.get(mood) ??
    '<rect x="-44" y="-28" width="25" height="56" rx="13"/><rect x="19" y="-28" width="25" height="56" rx="13"/>'
  return `<svg xmlns="http://www.w3.org/2000/svg" class="ion-bot ${mood}" aria-hidden="true" viewBox="${box}">
    ${chief ? orbit(false) : ''}${body}
    <g class="gaze" fill="white"><g class="glance" transform="${pose}">
      <g class="eyes">${eyes}</g>
      ${mood === 'idle' ? `<g class="grin" opacity="0">${smiles}</g>` : ''}
    </g></g>
    ${mood === 'working' && !chief ? '<g class="typing" fill="white"><circle cx="-24" cy="45" r="7"/><circle cy="45" r="7"/><circle cx="24" cy="45" r="7"/></g>' : ''}
    ${chief ? orbit(true) : ''}
    ${marks[mood] ? `<g transform="${chief ? 'translate(7 -27) scale(1.13)' : 'translate(0 0)'}"><g class="mood-mark">${marks[mood]}</g></g>` : ''}
  </svg>`
}
