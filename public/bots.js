import {accessories} from './accessories.js'

// Ion's unit-radius silhouettes, scaled to 100 for SVG.
function polar(radius) {
  return Array.from({ length: 132 }, (_, i) => {
    const angle = i * Math.PI / 66
    const r = radius(angle)
    return [Math.round(r * Math.cos(angle)), Math.round(r * Math.sin(angle))].join(',')
  }).join(' ')
}

export const shapes = {
  Orbit: '<circle r="100"/>',
  Cushion: '<rect x="-96" y="-96" width="192" height="192" rx="56"/>',
  Gem: '<path d="M-13-101Q0-108 13-101L83-61Q96-54 96-39V39Q96 54 83 61L13 101Q0 108-13 101L-83 61Q-96 54-96 39V-39Q-96-54-83-61Z"/>',
  Bloom: `<polygon points="${polar(a => 94 - 12 * Math.cos(6 * a))}"/>`,
  Nova: `<polygon points="${polar(a => 94 - 16 * Math.sin(5 * a))}"/>`,
  Kitty: '<path d="M-91-35Q-108-126-88-113L-40-83Q0-96 40-83L88-113Q108-126 91-35C128 64 59 96 0 96S-128 64-91-35Z"/>'
}
let bodyArt = shapes.Orbit
let gear = ''

export function dressChief(look) {
  bodyArt = shapes[look.shape]
  gear = accessories(look)
  // Keep the eyes, satellites and status bubbles in motion during live preview.
  for (const body of document.querySelectorAll('.ion-bot > .chief-body')) body.innerHTML = bodyArt
  for (const layer of document.querySelectorAll('.ion-bot > .chief-gear')) layer.innerHTML = gear
}

const bodies = new Map([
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

const thoughts = new Map([
  ['sleeping', '<path d="M-39 0h15l-15 17h15M-13 -8h21l-21 25h21M19 -17h23L19 9h23"/>'],
  ['working', '<path d="M0 -13Q-16 -23 -34 -19v37Q-16 14 0 23Q16 14 34 18v-37Q16 -23 0 -13v36"/>'],
  ['waiting', '<path d="M-15 -12c1 -17 31 -17 31 0 0 12 -16 11 -16 21"/><circle cy="25" r="5" fill="currentColor" stroke="none"/>'],
])

function thought(mood, chief) {
  const symbol = thoughts.get(mood)
  if (!symbol) return ''
  return `<g transform="${chief ? 'translate(119 -122) scale(1.25)' : 'translate(102 -99) scale(1.16)'}">
    <g class="thought">
      <circle cx="-42" cy="50" r="11"/>
      <rect x="-60" y="-41" width="120" height="82" rx="40"/>
      <g fill="none" stroke="currentColor" stroke-width="${mood === 'sleeping' ? 8 : 10}" stroke-linecap="round" stroke-linejoin="round">${symbol}</g>
    </g>
  </g>`
}

export function avatar(kind, state = 'idle') {
  const chief = kind === 'chief'
  const box = chief ? '-172 -172 344 344' : '-125 -125 250 250'
  const body = chief ? `<g class="chief-body">${bodyArt}</g>` :
    bodies.get(kind) ?? '<circle r="100" fill="#818594"/>'
  const mood = state === 'partial' ? 'failed' :
    thoughts.has(state) || ['done','failed','stopped'].includes(state) ? state : 'idle'
  return `<svg xmlns="http://www.w3.org/2000/svg" class="ion-bot ${mood}" aria-hidden="true" viewBox="${box}">
    ${chief ? orbit(false) : ''}${body}
    <g class="gaze" fill="white"><g class="glance"><g class="eyes">
      <rect x="-44" y="-28" width="25" height="56" rx="13"/>
      <rect x="19" y="-28" width="25" height="56" rx="13"/>
    </g></g></g>
    ${chief ? orbit(true) + `<g class="chief-gear">${gear}</g>` : ''}
    ${thought(mood,chief)}
  </svg>`
}
