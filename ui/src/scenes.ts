/** The twelve landscapes behind the themes, as plain SVG text. The glass style shows them as they
 *  are. `print.ts` samples the same text for the halftone and the contour drawing, so one theme
 *  has one place in every style. The box is 800 by 260. */
export type Scene = {
  /** `none` stretches the horizon across any width. `slice` keeps a disc round. */
  fit: 'none' | 'slice'
  /** The dark, middle and light of the scene, for a surface that only needs its colour. */
  mood: [string, string, string]
  /** A pale scene prints as ink on paper instead of light on black. */
  paper?: boolean
  body: (id: string) => string
}

type Stop = [at: number, colour: string, opacity?: number]
const stops = (list: Stop[]) => list.map(([at, colour, o = 1]) => `<stop offset="${at}" stop-color="${colour}"${o < 1 ? ` stop-opacity="${o}"` : ''}/>`).join('')
const linear = (id: string, list: Stop[], box = 'x2="0" y2="1"') => `<linearGradient id="${id}" ${box}>${stops(list)}</linearGradient>`
const radial = (id: string, list: Stop[], box = '') => `<radialGradient id="${id}" ${box}>${stops(list)}</radialGradient>`
const defs = (...parts: string[]) => `<defs>${parts.join('')}</defs>`
const path = (d: string, attrs: string) => `<path d="${d}" ${attrs}/>`
const many = (n: number, draw: (i: number) => string) => Array.from({ length: n }, (_, i) => draw(i)).join('')

const stars = many(64, i => `<circle cx="${i * 277 % 800}" cy="${i * i * 23 % 152}" r="${i % 7 === 0 ? .94 : .48}" opacity="${(.18 + i % 6 * .09).toFixed(2)}"/>`)

/** A lake between hills: Obsidian Violet at dusk, Daylight Glass at noon. */
function lake(p: string[], sun: number, day: boolean) {
  const ripples = many(32, i => `<path d="M${sun + (i % 2 ? 1 : -1) * (i * 17 % 37) - 30} ${(141 + i * 2.7).toFixed(1)}h${12 + i * 73 % 36}" stroke="${p[6]}" stroke-width="${i % 3 === 1 ? 1.1 : .5}" opacity="${(.48 - i * .012).toFixed(3)}"/>`)
  const night = many(38, i => `<circle cx="${i * 597 % 800}" cy="${7 + i * 39 % 77}" r="${i % 4 === 1 ? .85 : .52}" opacity="${.55 - i % 4 * .1}"/>`)
  return (id: string) => defs(
    linear(id + 'sky', [[0, p[0]], [.62, p[1]], [1, p[2]]]),
    linear(id + 'sea', [[0, p[2]], [.14, p[1]], [.7, p[3]], [1, p[0]]], 'x2=".05" y2="1"'),
    radial(id + 'haze', [[0, p[6], .74], [1, p[2], 0]]),
    linear(id + 'land', [[0, p[3]], [1, p[5]]], 'x1=".3" y1="0" x2=".74" y2="1"'))
    + `<rect width="800" height="142" fill="url(#${id}sky)"/><ellipse cx="${sun}" cy="130" rx="380" ry="117" fill="url(#${id}haze)"/>`
    + path('M10 84Q205 43 433 81Q338 59 10 84M362 87Q616 43 782 42Q692 53 362 87', `fill="${p[6]}" opacity=".17"`)
    + `<g fill="${p[6]}">${day ? '' : night}<path class="sun" d="M${sun} ${day ? 69 : 101}h.01" stroke="${p[6]}" stroke-width="22" stroke-linecap="round" vector-effect="non-scaling-stroke"/></g>`
    + `<rect y="140" width="800" height="121" fill="url(#${id}sea)"/><ellipse cx="${sun}" cy="141" rx="126" ry="130" fill="url(#${id}haze)" opacity=".62"/>${ripples}`
    + path('M0 140V82L84 96 162 73 229 96 260 91 286 103 352 86 400 108 432 117 500 130 574 140Z', `fill="${p[3]}" opacity=".42"`)
    + path('M800 140V55L752 76 694 81 651 110 614 113 563 127 508 140Z', `fill="${p[3]}" opacity=".7"`)
    + path('M800 165V86Q740 88 692 119C660 139 622 129 581 146L531 150Q653 151 800 165', `fill="${p[4]}"`)
    + path('M0 150V56L87 62 134 49Q174 47 221 77L280 107 358 123 406 139 464 145 315 151Z', `fill="url(#${id}land)"`)
    + path('M0 64Q54 69 134 49L89 74 23 127 0 134ZM133 50Q186 65 216 98L136 66 70 95Z', `fill="${p[2]}" opacity=".13"`)
    + path('M0 171V86Q81 59 164 115C217 151 290 126 344 157L386 166Z', `fill="${p[4]}"`)
    + path('M800 126C751 123 719 163 664 162L576 172Q509 189 453 198L800 221Z', `fill="url(#${id}land)"`)
    + path('M800 142C738 181 711 171 634 187L548 213 459 242 411 260H800Z', `fill="${p[5]}"`)
    + path('M0 116C112 177 146 128 226 170S313 198 398 216L543 260H0Z', `fill="url(#${id}land)"`)
    + path('M0 128Q88 202 185 196T408 260H0Z', `fill="${p[5]}"`)
}

/** Three scenes share one light: peaks, dunes and a rose sky. */
function range(p: string[], draw: (id: string) => string) {
  return (id: string) => defs(
    linear(id + 'sky', [[0, p[5]], [.55, p[0]], [1, p[1]]], 'x2=".15" y2="1"'),
    radial(id + 'haze', [[0, '#fff'], [.1, p[6]], [.45, p[2], .58], [1, p[1], 0]]),
    linear(id + 'land', [[0, p[2]], [.32, p[1]], [.69, p[4]], [1, p[5]]], 'x1=".1" y1=".1" x2=".56" y2="1"'),
    linear(id + 'rim', [[0, p[6], .05], [.45, p[6]], [.62, p[2]], [1, p[1], 0]], ''))
    + `<rect width="800" height="260" fill="url(#${id}sky)"/><g fill="${p[6]}">${stars}</g>` + draw(id)
}
const FROST = ['#102952', '#3976ad', '#a9dbf0', '#234e81', '#0b315e', '#071a39', '#baf3ff']
const AMBER = ['#39253f', '#b05651', '#ffcb87', '#9b4c39', '#542735', '#261626', '#ffe1a1']
const ROSE = ['#562358', '#c45e8d', '#ffdbba', '#833d73', '#482563', '#231840', '#ffe6de']

/** Heaped cloud: shaded billows first, then lit ones that climb toward the sun at the upper right.
 *  They shrink with height, and each fades into the next. */
const heap = (id: string, x: number, y: number, k: number, seed: number) => {
  const roll = (i: number, s: number) => { const v = Math.sin(i * 12.9898 + s * 78.233 + seed) * 43758.5453; return v - Math.floor(v) }
  // From the top down, so each billow stands in front of the one above it and shades it.
  const n = 64
  const ball = (cx: number, cy: number, r: number, fill: string) => `<circle cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" r="${r.toFixed(1)}" fill="url(#${id}${fill})"/>`
  return `<ellipse cx="${x}" cy="${y + 40 * k}" rx="${186 * k}" ry="${44 * k}" fill="url(#${id}shade)"/>` + many(n, i => {
    const rise = 1 - i / n, side = (roll(i, 1) - .5) * 2, r = (40 - 19 * rise) * (.6 + .62 * roll(i, 2)) * k
    const cx = x + side * (172 - 138 * rise ** .72) * k, cy = y + (48 - 136 * rise * (1 - Math.abs(side) * .34) + (roll(i, 3) - .5) * 16) * k
    return ball(cx - r * .16, cy + r * .2, r * 1.06, 'shade') + ball(cx + r * .1, cy - r * .1, r * .92, 'lit')
  })
}

/** One curtain of the northern lights: narrow strips hung from a wavering line. */
const curtain = (id: string, y: number, sway: number, tall: number, phase: number, strength: number) => many(100, i => {
  const x = i * 8, u = i / 100
  const top = y + Math.sin(u * 7.4 + phase) * sway + Math.sin(u * 15 + phase * 2) * sway * .36
  const h = tall * (.62 + .38 * Math.sin(u * 23 + phase * 3))
  const o = strength * (.34 + .66 * Math.sin(u * 11 + phase * 1.7) ** 2) * Math.min(1, u * 6, (1 - u) * 6)
  return `<rect x="${x}" y="${(top - h).toFixed(1)}" width="8.6" height="${(h * 1.12).toFixed(1)}" fill="url(#${id}veil)" opacity="${o.toFixed(3)}"/>`
})

/** A swell seen from the side: its crest catches the light and its face darkens downward. */
const swell = (id: string, i: number, y: number, lean: number, deep: string, face: string, crest: string) => {
  const line = `M-20 ${y + 26}C90 ${y + 40 - lean} 150 ${y - 26 - lean} 262 ${y - 8}S${430 + lean} ${y + 46} 548 ${y + 12 - lean * .4}S${700 + lean} ${y - 34} 820 ${y + 8}`
  return defs(linear(id + 'f' + i, [[0, face], [.42, deep], [1, deep]]), linear(id + 'c' + i, [[0, crest, 0], [.24, crest, .9], [.46, face, .2], [.78, '#fff', .92], [1, crest, .1]], ''))
    + path(line + 'V262H-20Z', `fill="url(#${id}f${i})"`) + path(line, `fill="none" stroke="url(#${id}c${i})" stroke-width="${2.4 - i * .12}"`)
}

/** A fold of paper: its lit face, and the shade it drops on the sheet under it. */
const fold = (id: string, i: number, d: string, top: string, foot: string) =>
  defs(linear(id + 's' + i, [[0, top], [1, foot]], 'x1=".2" x2=".72" y2="1"'))
  + path(d, 'fill="#4b5268" opacity=".1" transform="translate(0 -9)"') + path(d, 'fill="#4b5268" opacity=".12" transform="translate(0 -4)"')
  + path(d, `fill="url(#${id}s${i})"`)

export const SCENES: Scene[] = [
  { fit: 'none', mood: ['#101630', '#6a5aa6', '#ffc3a7'], body: lake(['#23245f', '#8470c0', '#ffc3a7', '#423775', '#27204d', '#101630', '#f0cee8'], 561, false) },
  { fit: 'none', mood: ['#071a39', '#3976ad', '#baf3ff'], body: range(FROST, id => `<ellipse cx="280" cy="134" rx="362" ry="165" fill="url(#${id}haze)"/>`
    + path('M0 46 196 151 354 101 584 190 800 63V260H0Z', `fill="url(#${id}land)" opacity=".63"`)
    + path('M800 66 630 144 514 60 353 168 282 149 0 230V260H800Z', `fill="url(#${id}land)"`)
    + path('M514 60 584 195 352 168Z', `fill="${FROST[6]}" opacity=".33"`) + path('M514 60 455 175 352 168Z', `fill="${FROST[6]}" opacity=".63"`)
    + path('M0 105 124 156 201 133 471 260H0ZM800 101 642 198 591 167 393 260H800Z', `fill="${FROST[4]}"`)
    + path('M0 188 165 181 397 260H0ZM800 144 653 227 540 218 414 260H800Z', `fill="${FROST[5]}"`)) },
  { fit: 'none', mood: ['#261626', '#b05651', '#ffcb87'], body: range(AMBER, id => `<ellipse cx="390" cy="130" rx="465" ry="165" fill="url(#${id}haze)"/>`
    + path('M0 153Q300 40 553 145T800 106V260H0Z', `fill="url(#${id}land)"`)
    + path('M0 201C200 225 514 51 800 154V260H0Z', `fill="url(#${id}land)"`)
    + path('M0 201C200 225 514 51 800 154', `fill="none" stroke="url(#${id}rim)" stroke-width="2"`)
    + path('M0 135C222 110 486 294 800 186V260H0Z', `fill="url(#${id}land)"`)
    + path('M0 135C222 110 486 294 800 186', `fill="none" stroke="${AMBER[6]}" opacity=".53"`)
    + path('M0 207Q223 157 487 260H0ZM800 190Q493 207 417 260H800Z', `fill="${AMBER[5]}"`)) },
  { fit: 'none', mood: ['#465490', '#7f9fd8', '#fff2df'], body: lake(['#598ccc', '#c2d7fb', '#fff2df', '#7f98c1', '#465490', '#1e2c5a', '#fffdee'], 595, true) },
  { fit: 'none', mood: ['#231840', '#c45e8d', '#ffdbba'], body: range(ROSE, id => `<ellipse cx="580" cy="136" rx="286" ry="156" fill="url(#${id}haze)"/>`
    + `<g fill="none" stroke="url(#${id}rim)">${many(32, i => `<path d="M-30 ${76 + i * 4}C204 ${64 + i * 6} 159 ${208 - i * 4} 420 ${86 + i * 2} S662 ${26 + i * 3} 858 ${98 - i * 4}" stroke-width="${i === 31 ? 2 : 5}" opacity="${(.05 + .42 * (i / 31) ** 6).toFixed(3)}"/>`)}</g>`
    + path('M0 123Q318 260 800 111V260H0Z', `fill="url(#${id}land)" opacity=".7"`)
    + path('M0 181Q100 139 354 206T800 168V260H0Z', `fill="${ROSE[5]}"`)) },
  { fit: 'none', mood: ['#080a11', '#40476c', '#d7e1ff'], body: id => defs(
      radial(id + 'night', [[0, '#979ed2'], [.25, '#40476c'], [.56, '#181d30'], [1, '#080a11']], 'cx=".68" cy=".53" r=".65" gradientTransform="translate(.68 .53) scale(1 1.38) translate(-.68 -.53)"'),
      linear(id + 'rim', [[0, '#626b94', 0], [.46, '#9faadc'], [.65, '#ffffff'], [.71, '#e0e6ff'], [1, '#6571a5', .12]], 'x1="0" y1=".1" x2="1" y2=".3"'),
      radial(id + 'disc', [[.67, '#070810'], [.93, '#151932'], [.984, '#383f65'], [1, '#b7c5ff']]),
      radial(id + 'flare', [[0, '#fff'], [.12, '#d7e1ff', .95], [.47, '#a7b7ff', .26], [1, '#a7b7ff', 0]]))
    + `<rect width="800" height="260" fill="url(#${id}night)"/>`
    + many(94, i => `<circle cx="${i * 331 % 800}" cy="${(i * i * 31 + i * 77) % 231}" r="${i % 8 === 2 ? .85 : .43}" fill="#ced9ff" opacity="${(.2 + (i * 7 % 11) / 18).toFixed(2)}"/>`)
    + `<g transform="rotate(-11 490 100)">` + [42, 24, 12, 6].map(gap => `<ellipse cx="456" cy="529" rx="${540 + gap}" ry="${425 + gap}" fill="none" stroke="url(#${id}rim)" stroke-width=".65" opacity=".24"/>`).join('')
    + `<ellipse cx="456" cy="529" rx="540" ry="425" fill="url(#${id}disc)" stroke="url(#${id}rim)" stroke-width="1.6"/>`
    + `<ellipse cx="548" cy="110" rx="154" ry="36" fill="url(#${id}flare)"/><ellipse cx="548" cy="110" rx="31" ry="8" fill="url(#${id}flare)"/></g>` },
  // Halide: a full moon over a tide of thin light.
  { fit: 'slice', mood: ['#0b0b0e', '#6c6d76', '#f6f6fa'], body: id => defs(
      linear(id + 'sky', [[0, '#060608'], [.55, '#15161b'], [.76, '#3a3b44'], [1, '#0a0a0d']]),
      radial(id + 'halo', [[.3, '#e8e9f2', .5], [.5, '#aeb0bf', .16], [1, '#aeb0bf', 0]]),
      radial(id + 'moon', [[0, '#ffffff'], [.3, '#e9e9ee'], [.58, '#a3a4ae'], [.82, '#42434d'], [1, '#141419']], 'cx=".67" cy=".29" r=".86"'),
      radial(id + 'mare', [[0, '#3a3b46', .42], [.55, '#3a3b46', .24], [1, '#3a3b46', 0]]),
      linear(id + 'sea', [[0, '#4d4f59'], [.22, '#1c1d23'], [1, '#08080a']]))
    + `<rect width="800" height="260" fill="url(#${id}sky)"/><g fill="#fff">${stars}</g>`
    + `<circle cx="446" cy="114" r="196" fill="url(#${id}halo)"/><circle cx="446" cy="114" r="82" fill="url(#${id}moon)"/>`
    + `<g fill="url(#${id}mare)"><ellipse cx="462" cy="82" rx="34" ry="22"/><ellipse cx="428" cy="104" rx="40" ry="30"/><ellipse cx="456" cy="128" rx="38" ry="20"/><ellipse cx="404" cy="142" rx="26" ry="16"/></g>`
    + `<rect y="186" width="800" height="74" fill="url(#${id}sea)"/>`
    + many(26, i => `<path d="M${446 - (96 - i * 2) * (.5 + i * 37 % 50 / 100)} ${(187.5 + i * 2.8).toFixed(1)}h${((192 - i * 4) * (.5 + i * 53 % 50 / 100)).toFixed(0)}" stroke="#fff" stroke-width="${i % 3 ? 1 : 1.7}" opacity="${(.74 - i * .024).toFixed(2)}"/>`)
    + path('M0 200C120 168 214 190 300 216S420 246 470 260H0Z', 'fill="#0b0b0e"') + path('M800 190C700 178 640 206 560 226S480 250 460 260H800Z', 'fill="#121217"')
    + path('M0 200C120 168 214 190 300 216M800 190C700 178 640 206 560 226', 'fill="none" stroke="#c6c7d2" opacity=".3"') },
  // Cumulus: heaped cloud in clear air.
  { fit: 'slice', mood: ['#0a3a86', '#4d9ae8', '#ffffff'], body: id => defs(
      linear(id + 'sky', [[0, '#0b3f94'], [.5, '#2f7fd8'], [1, '#9ed3fb']]),
      radial(id + 'shade', [[0, '#8db3e0'], [.6, '#7ea6d8', .95], [1, '#6f9bd2', 0]]),
      radial(id + 'lit', [[0, '#ffffff'], [.5, '#fbfdff', .96], [.78, '#dbe9f8', .55], [1, '#c4daf3', 0]], 'cx=".54" cy=".42" r=".56"'),
      linear(id + 'floor', [[0, '#5f92d2', 0], [1, '#3f78c2', .62]]))
    + `<rect width="800" height="260" fill="url(#${id}sky)"/>`
    + `<g opacity=".66">${heap(id, 118, 150, .56, 3)}${heap(id, 706, 124, .5, 9)}</g>`
    + heap(id, 440, 136, 1.12, 5) + heap(id, 214, 216, .86, 21) + heap(id, 640, 220, .9, 14)
    + `<rect y="170" width="800" height="90" fill="url(#${id}floor)"/>` },
  // Ember: the sun going down behind a line of mesas.
  { fit: 'slice', mood: ['#17060a', '#b4311d', '#ffb45e'], body: id => defs(
      linear(id + 'sky', [[0, '#12040a'], [.3, '#4a0d16'], [.56, '#b52f1c'], [.72, '#ff7a35'], [1, '#ffb45e']]),
      radial(id + 'burn', [[0, '#ffe9b0', .9], [.36, '#ff9a48', .46], [1, '#ff5a2a', 0]]),
      linear(id + 'sun', [[0, '#fff3c4'], [.5, '#ffc163'], [1, '#ff6a2e']]),
      linear(id + 'far', [[0, '#a5301f'], [1, '#5e1620']]), linear(id + 'mid', [[0, '#5c1520'], [1, '#2b0a13']]), linear(id + 'near', [[0, '#25080f'], [1, '#0d0307']]))
    + `<rect width="800" height="260" fill="url(#${id}sky)"/><circle cx="410" cy="142" r="190" fill="url(#${id}burn)"/><circle cx="410" cy="132" r="72" fill="url(#${id}sun)"/>`
    + [[92, 300, 210, 3.4], [106, 338, 190, 2.6], [123, 262, 250, 4], [139, 356, 220, 3], [74, 210, 120, 2], [66, 520, 150, 2.6]].map(([y, x, w, h]) => `<path d="M${x} ${y}q${w / 2} ${-h * 1.6} ${w} 0q${-w / 2} ${h * 1.6} ${-w} 0" fill="#6b1a1c" opacity=".62"/>`).join('')
    + path('M0 172L70 170 78 146 168 144 178 168 262 172 272 156 326 155 334 173 470 174 478 150 566 148 576 172 660 170 668 138 768 136 778 168 800 170V260H0Z', `fill="url(#${id}far)"`)
    + path('M0 196L42 194 54 168 132 166 146 192 236 198 330 200 560 200 640 196 652 164 720 162 734 190 800 194V260H0Z', `fill="url(#${id}mid)"`)
    + path('M54 168 132 166M652 164 720 162M478 150 566 148M272 156 326 155', 'fill="none" stroke="#ffb067" stroke-width="1.3" opacity=".7"')
    + path('M0 218C140 204 250 226 400 214S660 204 800 220V260H0Z', `fill="url(#${id}near)"`) },
  // Tidewater: clear swells, one behind another.
  { fit: 'none', mood: ['#03202c', '#17849a', '#c9fff4'], body: id => defs(
      linear(id + 'sky', [[0, '#04202e'], [.44, '#0d5f74'], [.72, '#6fd6d6'], [1, '#e4fff5']]),
      radial(id + 'glow', [[0, '#f2fff6'], [.3, '#a5f3e4', .7], [1, '#3fb9c4', 0]]))
    + `<rect width="800" height="260" fill="url(#${id}sky)"/><ellipse cx="560" cy="92" rx="300" ry="104" fill="url(#${id}glow)"/><g fill="#dffcff" opacity=".7">${stars}</g>`
    + swell(id, 0, 92, 12, '#1a7f95', '#66d2d3', '#e9fff8') + swell(id, 1, 118, 44, '#106a82', '#43bcc6', '#d2fff4')
    + swell(id, 2, 146, 4, '#0b546c', '#2ba0b2', '#b2f8ee') + swell(id, 3, 176, 62, '#083f55', '#1c7f95', '#8deae4')
    + swell(id, 4, 208, 22, '#052a3c', '#125d73', '#64cfd3') },
  // Boreal: the northern lights over a frozen range.
  { fit: 'none', mood: ['#040d18', '#1c8f74', '#c8ffe2'], body: id => defs(
      linear(id + 'sky', [[0, '#030814'], [.6, '#08222f'], [1, '#135049']]),
      linear(id + 'veil', [[0, '#7a6bff', 0], [.26, '#5f8cff', .28], [.6, '#2fe3a4', .74], [.9, '#c8ffdc'], [1, '#6dffb8', 0]]),
      radial(id + 'pool', [[0, '#58f5b4', .5], [1, '#1c8f74', 0]]),
      linear(id + 'snow', [[0, '#e6fff4'], [.3, '#6fb5ac'], [.7, '#16404a'], [1, '#07141f']], 'x1=".3" x2=".62" y2="1"'))
    + `<rect width="800" height="260" fill="url(#${id}sky)"/><g fill="#e2fff4">${stars}</g>`
    + `<ellipse cx="400" cy="150" rx="440" ry="96" fill="url(#${id}pool)"/>` + curtain(id, 104, 15, 112, 1.1, .5) + curtain(id, 142, 13, 150, 2.4, .9)
    + path('M0 176 78 132 122 158 196 112 268 168 330 148 402 188 474 142 560 178 640 118 716 166 800 126V260H0Z', `fill="url(#${id}snow)" opacity=".74"`)
    + path('M0 208 92 170 168 206 252 182 352 226 452 196 560 222 666 176 744 208 800 186V260H0Z', 'fill="#0a2530"')
    + path('M92 170 168 206 120 200ZM666 176 744 208 690 200ZM196 112 268 168 214 152ZM640 118 716 166 656 154Z', 'fill="#d3fff0" opacity=".34"')
    + path('M0 236C160 214 300 244 420 236S660 216 800 234V260H0Z', 'fill="#040c14"') },
  // Porcelain: folded paper in a bright room.
  { fit: 'none', paper: true, mood: ['#c9cfdc', '#eceef3', '#ffffff'], body: id => defs(
      linear(id + 'wall', [[0, '#fbfaf8'], [1, '#e9e8ea']], 'x2=".3" y2="1"'), radial(id + 'lamp', [[0, '#ffffff'], [1, '#ffffff', 0]]))
    + `<rect width="800" height="260" fill="url(#${id}wall)"/><ellipse cx="250" cy="40" rx="330" ry="150" fill="url(#${id}lamp)"/>`
    + fold(id, 0, 'M800 24C640 34 560 118 410 128S160 78 0 132V260H800Z', '#ffffff', '#dfe3ec')
    + fold(id, 1, 'M0 116C150 86 236 168 372 176S640 84 800 96V260H0Z', '#fffefb', '#d5dbe8')
    + fold(id, 2, 'M800 138C690 118 590 196 452 204S150 142 0 184V260H800Z', '#ffffff', '#ccd4e4')
    + fold(id, 3, 'M0 204C130 176 262 236 412 238S690 190 800 196V260H0Z', '#fdfdfd', '#c3ccdf') },
]
