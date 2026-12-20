// Chief coordinates, centred on the two eyes at (±31.5, 0). No document-wide SVG ids.
export const accessoryOptions = {
  head: { santa:'Santa hat', knit:'Winter knit', crown:'Crown', wizard:'Wizard hat' },
  eyes: { round:'Round glasses', shades:'Sunglasses', monocle:'Monocle' },
  face: { moustache:'Moustache', beard:'Santa beard', freckles:'Freckles' },
  scene: { snow:'Christmas snow', blossom:'Spring blossom', leaves:'Autumn leaves', stars:'Cosmic stars' },
}

function pair(left) {
  return left + `<g transform="scale(-1 1)">${left}</g>`
}

const star = '<path fill="#ffda71" stroke="#dc9236" stroke-width="2" d="M0-20Q3-3 17 0Q3 3 0 20Q-3 3-17 0Q-3-3 0-20Z"/>'
const pom = `<circle r="19" fill="#dbe6f5" stroke="#99aec9" stroke-width="2"/>
  <circle cx="-3" cy="-4" r="15" fill="#fffdf7"/>`
const head = {
  santa: `<g transform="rotate(-9 0 -70)">
    <path fill="#d52f49" d="M-83-70Q-75-146 4-148Q58-151 92-91L62-99 76-61Z"/>
    <path fill="#fc5361" d="M-77-80Q-65-139 6-142Q-31-132-33-83Z"/>
    <path fill="#ab1e40" d="M39-121Q61-106 82-102L89-91 61-98 72-76 22-81Q55-94 39-121"/>
    <path fill="#d9e3f1" stroke="#a9b9cf" stroke-width="2" d="M-89-74Q-88-85-77-88Q-3-107 69-87Q81-84 81-71V-63Q80-49 64-52Q-3-70-74-52Q-90-49-90-66Z"/>
    <path fill="#fffdf8" d="M-88-73Q-87-84-75-87Q-1-105 68-86Q80-82 78-71Q77-59 65-61Q0-78-76-60Q-89-58-88-73"/>
    <g transform="translate(91 -85)">${pom}</g></g>`,
  knit: `<path fill="#108689" d="M-78-69Q-76-135 0-139Q76-135 78-69Z"/>
    <path fill="#29b9b0" d="M-73-79Q-62-132 0-138Q29-128 36-79Z"/>
    <path fill="none" stroke="#c3f6e5" stroke-width="6" d="M-64-103L-49-98-37-112-20-103 0-116 20-103 37-112 49-98 64-103"/>
    <g transform="translate(0 -144)">${pom}</g>
    <rect x="-87" y="-89" width="174" height="36" rx="14" fill="#126c79"/>
    <rect x="-86" y="-89" width="172" height="30" rx="13" fill="#50d4bf"/>
    <path stroke="#1b9f9e" stroke-width="5" d="M-66-80v13M-50-80v13M-34-80v13M-18-80v13M-2-80v13M14-80v13M30-80v13M46-80v13M62-80v13"/>`,
  crown: `<g transform="rotate(7 0 -79)">
    <path fill="#f3a32f" stroke="#c87d23" stroke-width="3" d="M-63-55L-81-125-34-96 0-145 34-96 81-125 63-55Z"/>
    <path fill="#ffe17a" d="M-61-73L-80-123-34-96 0-144 34-96 80-123 58-73Z"/>
    <path fill="#fff0a5" d="M-34-96L0-144-12-73H-45Z"/>
    <path fill="#ef6176" stroke="#c36039" stroke-width="3" d="M0-115L13-97 0-80-13-97Z"/>
    <path stroke="#ffdb6d" stroke-width="10" d="M-58-62H58"/>
    <g fill="#ffc549">${pair('<circle cx="-80" cy="-125" r="9"/>')}<circle cy="-145" r="10"/></g></g>`,
  wizard: `<path fill="#6744b9" d="M-69-66Q-43-166 26-161L65-134 29-134 71-66Z"/>
    <path fill="#9273e6" d="M-58-81Q-34-155 22-160Q-9-132-11-81Z"/>
    <path fill="#fcb646" d="M-60-89Q-7-101 57-89L63-77H-65Z"/>
    <ellipse cy="-67" rx="94" ry="17" fill="#4a3294"/>
    <ellipse cy="-72" rx="94" ry="13" fill="#8969dc"/>
    <g transform="translate(5 -120) scale(.8)">${star}</g><circle cx="-26" cy="-109" r="5" fill="#fff7cc"/>`,
}

const lens = '<circle cx="-37" r="33" fill="#b5ecff" fill-opacity=".12" stroke="#ffe2a1" stroke-width="6"/>'
const shine = '<path fill="none" stroke="#fff" stroke-width="4" d="M-60-8Q-57-18-48-21"/>'
const eyes = {
  round: `<path d="M-82-9h12M-5-3Q0-9 5-3M70-9h12" fill="none" stroke="#ffe2a1" stroke-width="7"/>${pair(lens + shine)}`,
  shades: `<path d="M-85-23H85M-7-15H7" stroke="#121828" stroke-width="10"/>
    ${pair(`<path fill="#10182d" fill-opacity=".82" stroke="#101624" stroke-width="6" d="M-76-23H-7Q-5 30-42 30Q-77 30-76-23Z"/>
      <path fill="#7998bd" opacity=".8" d="M-65 6L-44-18H-31L-59 14ZM-53 18L-21-18H-15L-49 20Z"/>`)}
    <path stroke="#8193ab" stroke-width="3" d="M-81-26H81"/>`,
  monocle: `<path fill="none" stroke="#efac49" stroke-width="5" stroke-dasharray="3 7" d="M63 21Q93 40 95 3"/>
    <g transform="translate(74)">${lens}${shine}</g><circle cx="64" cy="21" r="6" fill="#ffc65a"/>`,
}

const face = {
  moustache: pair(`<path fill="#402630" stroke="#bd8463" stroke-width="3" d="M2 49C-7 25-26 35-39 49Q-54 64-68 47C-66 77-12 79 2 49Z"/>
    <path fill="#865040" d="M-8 43Q-18 30-40 54Q-20 45-8 43"/>`),
  beard: `<path fill="#dae4f1" stroke="#a0b4cd" stroke-width="2" d="M-85 20Q-64 45-33 42Q0 37 33 42Q64 45 85 20Q96 51 77 63Q81 85 55 90Q48 113 24 110Q0 137-24 110Q-48 113-55 90Q-81 85-77 63Q-96 51-85 20Z"/>
    <path fill="#fffdf8" d="M-84 23Q-50 60 0 44Q50 60 84 23Q93 52 68 56Q72 81 49 80Q42 102 20 99Q0 119-20 99Q-42 102-49 80Q-72 81-68 56Q-93 52-84 23Z"/>
    <ellipse cy="59" rx="14" ry="9" fill="#643948"/>
    ${pair('<path fill="#fff" stroke="#cbd9ed" stroke-width="3" d="M0 46Q-9 28-29 41Q-43 50-54 44Q-44 71-9 56Z"/>')}
    <ellipse cy="42" rx="14" ry="9" fill="#f7a187"/>`,
  freckles: pair(`<ellipse cx="-63" cy="29" rx="21" ry="12" fill="#ff8f85" opacity=".58"/>
    <g fill="#ffceb2"><circle cx="-73" cy="27" r="4"/><circle cx="-60" cy="33" r="4"/><circle cx="-54" cy="23" r="4"/></g>`),
}

const motifs = {
  snow: `<g stroke="#75c7ee" stroke-width="4" fill="none">${[0,60,120].map(a =>
    `<path transform="rotate(${a})" d="M0-19V19M-6-15L0-10 6-15M-6 15L0 10 6 15"/>`).join('')}</g><circle r="5" fill="white"/>`,
  blossom: `${[0,72,144,216,288].map(a =>
    `<path transform="rotate(${a})" fill="#ffb5ce" stroke="#e5749d" stroke-width="1.5" d="M0 2Q-15-9-5-20L0-17 5-20Q15-9 0 2Z"/>`).join('')}<circle r="5" fill="#ffce55"/>`,
  leaves: `<path fill="#ef7839" d="M0 15Q-22 8-16-5L-9-3-11-14-4-10 0-22 7-9 15-12 12 0 20-2Q15 11 0 15Z"/>
    <path fill="none" stroke="#973e31" stroke-width="3" d="M0 21V-10M-8-2L0 5 9-2"/>`,
  stars: star,
}

// Keep the centre clear and reserve the upper right for the status bubble.
const positions = [[-122,-87,1,-14],[130,36,.87,22],[-86,115,.72,30],[75,125,.52,-20],[-141,-27,.46,15]]
const scene = Object.fromEntries(Object.entries(motifs).map(([id,motif]) =>
  [id, positions.map(([x,y,size,angle]) =>
    `<g transform="translate(${x} ${y}) rotate(${angle}) scale(${size})">${motif}</g>`).join('')]))

const layers = {scene, head, face, eyes}
function artwork(items, id) {
  return typeof id === 'string' && Object.hasOwn(items,id) ? items[id] : ''
}

export function accessories(selection = {}) {
  const body = Object.entries(layers).map(([key,items]) => artwork(items, selection?.[key])).join('')
  return body ? `<g stroke-linecap="round" stroke-linejoin="round">${body}</g>` : ''
}

export function accessoryIcon(category, id) {
  const items = category === 'scene' ? motifs : Object.hasOwn(layers, category) && layers[category]
  if (!items || !artwork(items,id)) return ''
  let box = {head:'-106 -172 212 144',eyes:'-94 -54 188 108',face:'-90 1 180 128',scene:'-26 -26 52 52'}[category]
  if (category === 'eyes' && id === 'monocle') box = '-8 -49 112 98'
  if (category === 'face' && id !== 'beard') box = '-89 -6 178 98'
  return `<svg xmlns="http://www.w3.org/2000/svg" aria-hidden="true" viewBox="${box}" stroke-linecap="round" stroke-linejoin="round">${items[id]}</svg>`
}
