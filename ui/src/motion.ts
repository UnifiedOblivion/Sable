/** How the Settings window moves. One event has one place here and three ways of happening: glass
 *  stretches and settles in Sable, cells leave and arrive in threshold order in Dither, and a line
 *  is drawn in Focus. Everything runs once and ends. Reduced motion plays none of it, and Balanced
 *  drops the overshoot and steps cells at half rate. */
import { turn } from './print'

const OUT = 'cubic-bezier(.16,1,.3,1)'
type Frame = { world: 'sable' | 'dither' | 'focus'; ms: number; soft: boolean; root: HTMLElement }
/** The window a node stands in, or nothing when it should hold still. */
function frameOf(node: Element): Frame | undefined {
  const root = node.closest<HTMLElement>('.window')
  if (!root || root.classList.contains('still')) return
  const has = (name: string) => root.classList.contains(name)
  return { root, world: has('dither') ? 'dither' : has('focus') ? 'focus' : 'sable', ms: parseFloat(root.style.getPropertyValue('--tempo')) || 340, soft: has('balanced') }
}

/** Play a change on a coarse grid, one canvas pixel to a cell, and take the canvas away after.
 *  `shade` says how solid a cell is, from 0 to 1, `u` of the way through. */
function cells(canvas: HTMLCanvasElement, cols: number, rows: number, colour: string, ms: number, soft: boolean, shade: (col: number, row: number, u: number) => number) {
  canvas.width = Math.max(1, cols); canvas.height = Math.max(1, rows)
  const g = canvas.getContext('2d')
  if (!g) return canvas.remove()
  g.fillStyle = colour; g.fillRect(0, 0, 1, 1)
  const [r, gr, b] = g.getImageData(0, 0, 1, 1).data
  const image = g.createImageData(canvas.width, canvas.height), px = new Uint32Array(image.data.buffer), ink = r | gr << 8 | b << 16
  const step = (u: number) => {
    for (let y = 0, k = 0; y < canvas.height; y++) for (let x = 0; x < canvas.width; x++, k++) px[k] = ink | Math.round(255 * shade(x, y, u)) << 24
    g.putImageData(image, 0, 0)
  }
  const began = performance.now(), gap = soft ? 62 : 30
  let last = began
  step(0)
  requestAnimationFrame(function tick(now) {
    const u = (now - began) / ms
    if (u >= 1 || !canvas.isConnected) return canvas.remove()
    if (now - last > gap) { last = now; step(u) }
    requestAnimationFrame(tick)
  })
}
/** A canvas over `host`, or right after `under` so what follows it stays on top. */
function overlay(host: Element, css: string, under?: Element) {
  const canvas = document.createElement('canvas')
  canvas.setAttribute('aria-hidden', 'true')
  canvas.style.cssText = 'position:absolute;pointer-events:none;image-rendering:pixelated;' + css
  if (under) under.after(canvas)
  else host.append(canvas)
  return canvas
}

export type Span = [start: number, length: number]
/** Carry a thumb from one place to another along its track. The node already stands at `to`.
 *  `line` marks a thumb that is only a line, which is drawn out and in whatever the style. */
export function travel(node: HTMLElement, axis: 'x' | 'y', from: Span, to: Span, line = false) {
  const frame = frameOf(node)
  if (!frame || !from[1] || (from[0] === to[0] && from[1] === to[1])) return
  const { world, soft } = frame, ms = frame.ms * .8, down = to[0] > from[0]
  const at = ([start, length]: Span) => axis === 'y' ? { transform: `translateY(${start}px)`, height: length + 'px' } : { transform: `translateX(${start}px)`, width: length + 'px' }
  const start = Math.min(from[0], to[0]), whole: Span = [start, Math.max(from[0] + from[1], to[0] + to[1]) - start]
  if (world === 'dither' && !line) {
    // The key goes at once and its light follows: cells leave the old place and gather in the new.
    const host = node.parentElement!, cell = 4, cross = axis === 'y' ? node.offsetWidth : node.offsetHeight
    const canvas = overlay(host, axis === 'y' ? `left:${node.offsetLeft}px;top:${whole[0]}px;width:${cross}px;height:${whole[1]}px`
      : `left:${node.offsetLeft + whole[0]}px;top:${node.offsetTop}px;width:${whole[1]}px;height:${cross}px`, node)
    const along = Math.ceil(whole[1] / cell), over = Math.ceil(cross / cell)
    const colour = getComputedStyle(frame.root).getPropertyValue('--live-2').trim() || '#fff'
    cells(canvas, axis === 'y' ? over : along, axis === 'y' ? along : over, colour, ms * 1.1, soft, (col, row, u) => {
      const p = ((axis === 'y' ? row : col) + .5) / along, way = down ? p : 1 - p
      // One soft band of light runs the way and thins as it arrives. It passes under names, so it
      // stays dim enough to read them through it.
      const band = 1 - Math.abs(way - (-.15 + 1.2 * u)) / .3
      return band > 0 && turn(col, row) < band * (.62 - .3 * u) ? .5 * (1 - u * u) : 0
    })
    node.animate([{ opacity: 0 }, { opacity: 1 }], { duration: ms * .8, easing: soft ? 'steps(3)' : 'steps(5)' })
    return
  }
  if (world === 'focus' && !line) return node.animate([at(from), at(to)], { duration: ms * .6, easing: OUT })
  const settle: Span = [to[0] + (down ? 3 : 0), Math.max(1, to[1] - 3)]
  node.animate([at(from), { ...at(whole), offset: .4 }, ...(soft || world === 'focus' ? [] : [{ ...at(settle), offset: .78 }]), at(to)], { duration: ms, easing: 'cubic-bezier(.3,.1,.2,1)' })
}

/** A new page. `way` is 1 when it lies further down the list, or further along the chapters. */
export function arrive(article: HTMLElement, way: number, turned: boolean) {
  const frame = frameOf(article)
  if (!frame) return
  const { world, ms, soft, root } = frame
  if (world === 'dither') {
    const main = article.closest('main')
    if (!main) return
    const size = 8, room = main.clientHeight - Math.max(0, article.offsetTop - main.scrollTop)
    const w = article.offsetWidth, h = Math.min(article.offsetHeight, room)
    if (h < size) return
    const cols = Math.ceil(w / size), rows = Math.ceil(h / size)
    cells(overlay(article, `inset:0 auto auto 0;width:${cols * size}px;height:${rows * size}px;z-index:3`), cols, rows, getComputedStyle(root).backgroundColor, ms * .95, soft, (col, row, u) => {
      const p = turned ? (col + .5) / cols : (row + .5) / rows, late = way > 0 ? p : 1 - p
      // Some of the page shows from the first frame. At half rate each cell thins before it goes,
      // so the few steps there are run into each other.
      const left = turn(col, row) * .5 + late * .5 - .16 - u * .88
      return soft ? Math.min(1, Math.max(0, left * 3.4 + .5 * (1 - u))) : left > 0 ? 1 : 0
    })
    return
  }
  if (world === 'focus') {
    const rule = document.createElement('i')
    rule.setAttribute('aria-hidden', 'true')
    rule.style.cssText = 'position:absolute;left:0;right:0;top:0;height:1px;background:var(--selection);transform-origin:' + (way > 0 ? '0 0' : '100% 0')
    article.append(rule)
    rule.animate([{ transform: 'scaleX(0)', opacity: 1 }, { transform: 'scaleX(1)', opacity: 1, offset: .6 }, { transform: 'scaleX(1)', opacity: 0 }], { duration: ms * 1.1, easing: OUT }).onfinish = () => rule.remove()
    article.animate([{ opacity: .35 }, { opacity: 1 }], { duration: ms * .5, easing: OUT })
    return
  }
  const shift = turned ? `translateX(${way * 18}px)` : `translateY(${way * 14}px)`
  article.animate([{ opacity: .1, transform: shift + ' scale(.988)' }, ...(soft ? [] : [{ opacity: 1, transform: 'scale(1.002)', offset: .72 }]), { opacity: 1, transform: 'none' }], { duration: ms * .85, easing: OUT })
}

/** A picture gives way to another in the same place: it melts into it in Sable, comes through in
 *  growing points in Dither, and is wiped over in Focus. `gone` is the address of the old one. */
export function change(host: HTMLElement, gone: string) {
  const frame = frameOf(host), now = host.querySelector('img')
  if (!frame || !now) return
  host.querySelector('.gone')?.remove()
  const { world, soft } = frame, ms = frame.ms * 1.1
  const was = document.createElement('img')
  was.className = 'gone'
  was.alt = ''
  was.src = gone
  was.style.cssText = now.style.cssText
  now.before(was)
  let leave: Keyframe[], come: Keyframe[], easing = OUT
  if (world === 'dither') {
    const steps = soft ? 5 : 9
    come = Array.from({ length: steps + 1 }, (_, i) => {
      const r = i === steps ? 9 : .5 + 2.6 * i / (steps - 1), dot = `radial-gradient(circle,#000 ${r}px,transparent ${r + .5}px) 0 0/4px 4px`
      return { mask: dot, easing: 'steps(1)' }
    })
    leave = [{ opacity: 1 }, { opacity: 1, offset: .5 }, { opacity: 0 }]
    easing = 'linear'
  } else if (world === 'focus') {
    come = [{ clipPath: 'inset(0 100% 0 0)' }, { clipPath: 'inset(0 0 0 0)' }]
    leave = [{ clipPath: 'inset(0 0 0 0)' }, { clipPath: 'inset(0 0 0 100%)' }]
  } else {
    const small = soft ? '' : ' scale(.985)'
    come = [{ opacity: 0, filter: 'blur(9px)', transform: small || 'none' }, { opacity: 1, filter: 'blur(0)', transform: 'none' }]
    leave = [{ opacity: 1, filter: 'blur(0)' }, { opacity: 0, filter: 'blur(9px)' }]
  }
  now.animate(come, { duration: ms, easing })
  was.animate(leave, { duration: ms, easing, fill: 'forwards' }).onfinish = () => was.remove()
}

/** A row answers where its setting was changed: one short run of light along its foot. */
export function answer(row: HTMLElement) {
  const frame = frameOf(row)
  if (!frame || !row.classList.contains('row') || row.querySelector(':scope > .answer')) return
  const { world, ms, soft } = frame
  if (world === 'dither') {
    const wide = row.clientWidth - 32, cols = Math.floor(wide / 4)
    const canvas = overlay(row, `left:16px;bottom:1px;width:${cols * 4}px;height:8px`)
    canvas.className = 'answer'
    const colour = getComputedStyle(frame.root).getPropertyValue('--live-2').trim() || '#fff'
    cells(canvas, cols, 2, colour, ms * 1.9, soft, (col, line, u) => {
      const p = 1 - col / cols, band = 1 - Math.abs(p - (-.1 + 1.25 * u)) / .22
      return band > 0 && turn(col, line * 3) < band * (line ? .95 : .5) ? 1 - u : 0
    })
    return
  }
  const mark = document.createElement('i')
  mark.className = 'answer'
  mark.setAttribute('aria-hidden', 'true')
  mark.style.cssText = 'position:absolute;bottom:0;right:var(--row-x);left:var(--row-x);height:1px;pointer-events:none;transform-origin:100% 0;background:'
    + (world === 'focus' ? 'var(--selection)' : 'linear-gradient(270deg,transparent,var(--live-2) 30%,#fff 50%,var(--live-2) 70%,transparent) 0 0 / 46% 100% no-repeat')
  row.append(mark)
  const frames = world === 'focus' ? [{ transform: 'scaleX(0)', opacity: 1 }, { transform: 'scaleX(1)', opacity: 1, offset: .55 }, { transform: 'scaleX(1)', opacity: 0 }]
    : [{ backgroundPosition: '185% 0', opacity: 1 }, { backgroundPosition: '-85% 0', opacity: 1 }]
  mark.animate(frames, { duration: ms * (world === 'focus' ? 1.3 : 1.9), easing: soft ? 'ease-out' : OUT }).onfinish = () => mark.remove()
}
