/** Prints a scene with ink: a halftone in one of six patterns for Dither, contour lines for Focus,
 *  and the scene as it is for Sable. Settings runs without a GPU, so every picture is made once on
 *  the CPU and kept as pixels. */
import { SCENES } from './scenes'
import type { DitherPattern } from './shell'

export type Ink = DitherPattern | 'Contour' | 'Plain'
type Plate = { w: number; h: number; rgb: Float32Array; light: Float32Array }
const PW = 400, PH = 130
const plates = new Map<number, Promise<Plate | null>>()

/** The part of a scene that shows in a place of this shape, in shares of the scene. A scene that
 *  keeps its proportions shows its middle. The others stretch to any width, but in a tall place
 *  they give only a little before their sides go, so the sun stays round. */
function crop(tone: number, w: number, h: number) {
  const shape = (w / h) / (800 / 260), keeps = SCENES[tone].fit === 'slice'
  const wide = Math.min(1, shape * (keeps ? 1 : 1.25)), tall = keeps ? Math.min(1, 1 / shape) : 1
  return { left: (1 - wide) / 2, top: (1 - tall) / 2, wide, tall }
}
/** The whole scene as a file of its own, for an image or a canvas. `fit` shows the part that suits
 *  the size given, instead of stretching all of it. */
export const picture = (tone: number, w = 800, h = 260, fit = false) => {
  const { left, top, wide, tall } = fit ? crop(tone, w, h) : { left: 0, top: 0, wide: 1, tall: 1 }
  return 'data:image/svg+xml,' + encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="${left * 800} ${top * 260} ${wide * 800} ${tall * 260}" preserveAspectRatio="none">${SCENES[tone].body('s')}</svg>`)
}

/** The scene drawn once at a size, or null when it cannot be read. */
export function raster(tone: number, w: number, h: number, fit = false) {
  return new Promise<ImageData | null>(done => {
    const image = new Image()
    image.onerror = () => done(null)
    image.onload = () => {
      const canvas = document.createElement('canvas')
      canvas.width = w; canvas.height = h
      const g = canvas.getContext('2d', { willReadFrequently: true })
      if (!g) return done(null)
      g.drawImage(image, 0, 0, w, h)
      done(g.getImageData(0, 0, w, h))
    }
    image.src = picture(tone, w, h, fit)
  })
}

/** A scene's colour and light at a coarse size, softened a little so contours run clean. */
function plate(tone: number) {
  let made = plates.get(tone)
  if (!made) {
    made = raster(tone, PW, PH).then(image => {
      if (!image) return null
      const px = image.data, n = PW * PH, rgb = new Float32Array(n * 3), light = new Float32Array(n)
      for (let i = 0; i < n; i++) {
        const r = px[i * 4] / 255, gr = px[i * 4 + 1] / 255, b = px[i * 4 + 2] / 255
        rgb[i * 3] = r; rgb[i * 3 + 1] = gr; rgb[i * 3 + 2] = b
        light[i] = .3 * r + .55 * gr + .15 * b
      }
      soften(light, PW, PH)
      return { w: PW, h: PH, rgb, light }
    })
    plates.set(tone, made)
  }
  return made
}
/** A box blur `r` cells to each side, three times each way. Edges repeat. */
function ease(a: Float32Array, w: number, h: number, r: number) {
  if (r < 1) return
  const line = new Float32Array(Math.max(w, h)), size = r * 2 + 1
  const across = (from: number, n: number, step: number) => {
    for (let pass = 0; pass < 3; pass++) {
      for (let i = 0, k = from; i < n; i++, k += step) line[i] = a[k]
      let sum = line[0] * (r + 1)
      for (let i = 1; i <= r; i++) sum += line[Math.min(n - 1, i)]
      for (let i = 0, k = from; i < n; i++, k += step) {
        a[k] = sum / size
        sum += line[Math.min(n - 1, i + r + 1)] - line[Math.max(0, i - r)]
      }
    }
  }
  for (let y = 0; y < h; y++) across(y * w, w, 1)
  for (let x = 0; x < w; x++) across(x, h, w)
}
/** A box blur three cells wide, twice each way. Edges repeat. */
function soften(a: Float32Array, w: number, h: number) {
  const across = (from: number, n: number, step: number) => {
    let before = a[from]
    for (let i = 0, k = from; i < n; i++, k += step) {
      const here = a[k]
      a[k] = (before + here + (i + 1 < n ? a[k + step] : here)) / 3
      before = here
    }
  }
  for (let pass = 0; pass < 2; pass++) {
    for (let y = 0; y < h; y++) across(y * w, w, 1)
    for (let x = 0; x < w; x++) across(x, h, w)
  }
}

const BAYER = (() => {
  let m = [[0]]
  for (let k = 0; k < 3; k++) {
    const n = m.length
    m = Array.from({ length: n * 2 }, (_, y) => Array.from({ length: n * 2 }, (_, x) =>
      4 * m[y % n][x % n] + (y < n ? (x < n ? 0 : 2) : x < n ? 3 : 1)))
  }
  return Float32Array.from(m.flat(), v => (v + .5) / 64)
})()
/** When the cell at a column and row changes hands, from 0 to 1. Neighbours are far apart in it, so
 *  a change arrives evenly and never as a wipe. */
export const turn = (col: number, row: number) => BAYER[(row & 7) * 8 + (col & 7)]

/** The small characters of the Glyphs print, faintest first: five rows of three bits. They run by
 *  how much of their cell they light, so a page of them reads as tone. */
const SIGNS = [
  [0, 0, 0, 0, 0], [0, 0, 2, 0, 0], [0, 0, 0, 2, 2], [0, 2, 0, 2, 0], [0, 0, 7, 0, 0], [1, 0, 2, 0, 4], [0, 2, 7, 2, 0], [1, 1, 2, 4, 4],
  [0, 7, 0, 7, 0], [7, 1, 2, 2, 2], [5, 5, 2, 5, 5], [7, 1, 7, 4, 7], [7, 5, 5, 5, 7], [7, 5, 7, 1, 7], [5, 7, 5, 7, 5], [7, 5, 7, 5, 7],
]
/** The page pixels one mark takes up. */
export const pitchOf = (ink: Ink) => ({ Dots: 4, Bayer: 3, Lines: 4, Weave: 5, Glyphs: 5, Cells: 6, Contour: 4, Plain: 4 })[ink]

export type Print = {
  tone: number; ink: Ink
  /** Page pixels, and how many device pixels each has. */
  w: number; h: number; scale: number
  /** 0 leaves the scene as it is and 1 prints all of it. */
  strength: number
  /** A light passing over the print: where it stands from 0 to 1, how wide it is and how strong. */
  sweep?: { x: number; y?: number; r: number; power: number }
  /** Ink on paper, for a light window. */
  paper?: boolean
}
const clamp = (v: number, lo = 0, hi = 1) => v < lo ? lo : v > hi ? hi : v

/** Finished prints, the one used last at the end. A page that is opened again has its pictures at once. */
const finished = new Map<string, ImageData>()
const ROOM = 12 << 20, LARGEST = 4 << 20
let held = 0
function keep(key: string, made: ImageData) {
  if (made.data.length > LARGEST || finished.has(key)) return
  finished.set(key, made)
  held += made.data.length
  for (const [old, image] of finished) {
    if (held <= ROOM) break
    finished.delete(old)
    held -= image.data.length
  }
}
/** Make one print. Resolves to null when the scene could not be read. `passing` marks a size that
 *  is only on its way to another, which is not worth keeping. */
export async function print(order: Print, passing = false): Promise<ImageData | null> {
  const { tone, ink, w, h, scale, strength, sweep, paper } = order
  const key = sweep ? '' : [tone, ink, w, h, scale, strength, !!paper].join(), known = finished.get(key)
  if (known) { finished.delete(key); finished.set(key, known); return known }
  const source = ink === 'Plain' ? null : await plate(tone)
  const made = ink === 'Plain' ? await raster(tone, Math.max(1, Math.round(w * scale)), Math.max(1, Math.round(h * scale)), true) : source && compose(order, source)
  if (made && key && !passing) keep(key, made)
  return made
}
/** Put a print on its canvas. */
export function lay(canvas: HTMLCanvasElement, image: ImageData) {
  if (canvas.width !== image.width || canvas.height !== image.height) { canvas.width = image.width; canvas.height = image.height }
  canvas.getContext('2d')?.putImageData(image, 0, 0)
}
/** One picture giving way to another of the same size, `u` of the way through. In a print each mark
 *  changes at its own moment, and `cell` is its size in the canvas's own pixels. A picture without
 *  marks has no cell, and melts. */
export function between(from: ImageData, to: ImageData, u: number, cell: number) {
  const out = new ImageData(to.width, to.height), W = to.width
  if (!cell) {
    const a = from.data, b = to.data, o = out.data, k = Math.round(u * 256)
    for (let i = 0; i < o.length; i++) o[i] = a[i] + ((b[i] - a[i]) * k >> 8)
    return out
  }
  const a = new Uint32Array(from.data.buffer), b = new Uint32Array(to.data.buffer), o = new Uint32Array(out.data.buffer)
  for (let y = 0, k = 0; y < to.height; y++) {
    const row = (Math.floor(y / cell) & 7) * 8
    for (let x = 0; x < W; x++, k++) o[k] = BAYER[row + (Math.floor(x / cell) & 7)] < u ? b[k] : a[k]
  }
  return out
}

function compose({ tone, ink, w, h, scale, strength, sweep, paper }: Print, source: Plate) {
  // Square dots are drawn one pixel to a cell and enlarged by the page. The others need the
  // device's own pixels.
  const square = ink === 'Bayer', cell = pitchOf(ink)
  const W = Math.max(1, Math.round(square ? w / cell : w * scale)), H = Math.max(1, Math.round(square ? h / cell : h * scale))
  const out = new ImageData(W, H), px = out.data
  const { left, top, wide, tall } = crop(tone, w, h)
  const { rgb, light, w: sw, h: sh } = source, pale = !!SCENES[tone].paper
  const at = (u: number, v: number) => {
    const x = clamp((left + u * wide) * sw - .5, 0, sw - 1), y = clamp((top + v * tall) * sh - .5, 0, sh - 1)
    return Math.round(y) * sw + Math.round(x)
  }
  const smooth = (u: number, v: number) => {
    const x = clamp((left + u * wide) * sw - .5, 0, sw - 1.001), y = clamp((top + v * tall) * sh - .5, 0, sh - 1.001)
    const i = x | 0, j = y | 0, fx = x - i, fy = y - j, k = j * sw + i
    return (light[k] * (1 - fx) + light[k + 1] * fx) * (1 - fy) + (light[k + sw] * (1 - fx) + light[k + sw + 1] * fx) * fy
  }
  const lit = (u: number, v: number) => {
    if (!sweep) return 0
    const dx = (u - sweep.x) * w / sweep.r, dy = sweep.y === undefined ? (v - .5) * .5 : (v - sweep.y) * h / sweep.r
    return sweep.power * Math.exp(-(dx * dx + dy * dy))
  }
  const put = (o: number, r: number, gr: number, b: number) => { px[o] = r * 255; px[o + 1] = gr * 255; px[o + 2] = b * 255; px[o + 3] = 255 }
  /** One pixel of ink over a scene's colour. Ink takes the scene's own colour, brought up to full
   *  strength against the dark ground between the marks. On paper it darkens instead. */
  const mark = (o: number, n: number, l: number, a: number, dim = .2) => {
    const r = rgb[n], gr = rgb[n + 1], b = rgb[n + 2]
    if (pale) {
      // Paper shows between the marks, and a mark is the scene's own colour, deepened.
      // A colour is only deepened as far as it is pale, so a red stays red.
      const bare = .62 * strength * (1 - a), d = a * .46 * strength * (.3 + .7 * Math.min(r, gr, b))
      return put(o, (r + (.985 - r) * bare) * (1 - d * 1.06), (gr + (.98 - gr) * bare) * (1 - d), (b + (.965 - b) * bare) * (1 - d * .8))
    }
    const gain = (.5 + .5 * l) / Math.max(r, gr, b, .02) * 1.12
    const pr = r * dim + (Math.min(1, r * gain) - r * dim) * a, pg = gr * dim + (Math.min(1, gr * gain) - gr * dim) * a, pb = b * dim + (Math.min(1, b * gain) - b * dim) * a
    put(o, r + (pr - r) * strength, gr + (pg - gr) * strength, b + (pb - b) * strength)
  }

  /** The same for a cell that is all one colour: worked out once, at a pixel the cell then covers. */
  const whole = new Uint32Array(px.buffer)
  const flat = (o: number, n: number, l: number, a: number, dim?: number) => { mark(o * 4, n, l, a, dim); return whole[o] }

  if (ink === 'Contour') {
    // Lines of equal light, as on a map. Every fourth is heavier.
    const ground = paper ? .955 : .072, line = paper ? .42 : .74, levels = 13
    const row = new Float32Array((W + 1) * (H + 1))
    for (let y = 0; y <= H; y++) for (let x = 0; x <= W; x++) row[y * (W + 1) + x] = smooth(x / W, y / H) * levels
    // A hard edge in the picture would stack every line in one place. Eased first, it is a slope.
    ease(row, W + 1, H + 1, Math.round(2.2 * scale))
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const k = y * (W + 1) + x, v = row[k]
      const slope = Math.hypot(row[k + 1] - v, row[k + W + 1] - v) || 1e-6
      const near = Math.abs(v - Math.round(v)) / slope, heavy = Math.round(v) % 4 === 0
      // On a steep slope the light lines give way, so the heavy ones stay apart.
      const room = 1 / (slope * scale), open = heavy ? .3 + .7 * clamp(room - .5) : clamp((room - 2.2) / 2)
      const a = clamp((heavy ? 1.15 : .8) * scale * .8 - near + .5) * (heavy ? .62 : .36) * open * clamp(slope * 90 / scale)
      const c = ground + (line - ground) * a + (paper ? -.03 : .035) * (v / levels - .4)
      put((y * W + x) * 4, c, c, c + (paper ? .006 : .008))
    }
  } else if (square) {
    // Ordered dither. Only the light is cut into steps, so every point keeps the scene's own hue and
    // the dark parts fall to a clean black.
    const steps = pale ? 6 : 4
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const u = (x + .5) / W, v = (y + .5) / H, at0 = at(u, v), k = at0 * 3, t = turn(x, y), o = (y * W + x) * 4
      const l = light[at0], glow = lit(u, v), bright = clamp(l * (1 + glow) + glow * .05)
      const seen = pale ? clamp((bright - .72) / .28) : clamp((bright - .05) * 1.08)
      const step = Math.min(1, Math.floor(seen * steps + t) / steps)
      const to = pale ? .74 + .26 * step : step
      for (let c = 0; c < 3; c++) {
        const s = rgb[k + c], ink = Math.min(1, s / Math.max(l, .04) * to)
        px[o + c] = (s + (ink - s) * strength) * 255
      }
      px[o + 3] = 255
    }
  } else if (ink === 'Cells' || ink === 'Glyphs') {
    // One sample to a cell, and every edge on a whole pixel. A cell is hollow while it waits and
    // filled once it is lit. A character is chosen by how much light its cell holds.
    const signs = ink === 'Glyphs', wideCell = Math.round(cell * scale), tallCell = signs ? Math.round(7 * scale) : wideCell
    const dot = Math.max(1, Math.round(scale)), side = Math.round((signs ? 3 : 4) * scale), edge = dot
    for (let j = 0; j * tallCell < H; j++) for (let i = 0; i * wideCell < W; i++) {
      const u = (i + .5) * wideCell / W, v = (j + .5) * tallCell / H, k = at(Math.min(1, u), Math.min(1, v)), n = k * 3
      const shade = pale ? clamp((1 - light[k]) * 3.4 + .04) : light[k], glow = lit(u, v)
      const l = clamp(shade * (1 + glow) + glow * .06), t = turn(i, j)
      const sign = signs ? SIGNS[Math.min(SIGNS.length - 1, Math.floor(clamp((l - .03) * 1.12) * (SIGNS.length - 1) + t * .9))] : SIGNS[0]
      const full = l * 1.06 > .1 + t * .74, waits = l > .035 + t * .09
      const o = j * tallCell * W + i * wideCell, bare = flat(o, n, l, 0, .13), rimmed = signs || full ? bare : flat(o, n, l, .3, .13)
      const inked = signs || full ? flat(o, n, l, signs ? .42 + .58 * l : .5 + .5 * l, .13) : bare
      for (let y = 0; y < tallCell; y++) for (let x = 0; x < wideCell; x++) {
        const X = i * wideCell + x, Y = j * tallCell + y
        if (X >= W || Y >= H) continue
        let to = bare
        if (signs) {
          const col = Math.floor((x - dot) / dot), line = Math.floor((y - dot) / dot)
          if (col >= 0 && col < 3 && line >= 0 && line < 5 && sign[line] >> (2 - col) & 1) to = inked
        } else if (x < side && y < side) {
          const rim = x < edge || y < edge || x >= side - edge || y >= side - edge
          to = full ? inked : waits && rim ? rimmed : bare
        }
        whole[Y * W + X] = to
      }
    }
  } else if (ink === 'Dots') {
    // Each dot takes one sample. Most of a cell is all ink or all ground, so only the pixels on a
    // dot's edge are mixed one by one.
    const pitch = cell * scale, half = pitch / 2, soft = .75, cells = Math.floor((W - 1) / pitch) + 1
    const col = new Uint16Array(W), across = new Float64Array(W), starts = new Uint32Array(cells)
    for (let x = W - 1; x >= 0; x--) { const i = col[x] = Math.floor(x / pitch); across[x] = (x + .5 - (i + .5) * pitch) ** 2; starts[i] = x }
    const ground = new Uint32Array(cells), dot = new Uint32Array(cells), size = new Float64Array(cells), from = new Uint32Array(cells), shine = new Float64Array(cells)
    for (let y = 0, row = -1; y < H; y++) {
      const j = Math.floor(y / pitch), fy = y + .5 - (j + .5) * pitch, down = fy * fy
      if (j !== row) {
        row = j
        const v = (j + .5) * pitch / H
        for (let i = 0; i < cells; i++) {
          const u = (i + .5) * pitch / W, k = at(u, v), o = y * W + starts[i]
          const shade = pale ? clamp((1 - light[k]) * 3.4 + .04) : light[k], glow = lit(u, v), l = clamp(shade * (1 + glow) + glow * .06)
          from[i] = k * 3; shine[i] = l; size[i] = Math.sqrt(l) * half * 1.24
          ground[i] = flat(o, k * 3, l, 0); dot[i] = flat(o, k * 3, l, 1)
        }
      }
      for (let x = 0, o = y * W; x < W; x++, o++) {
        const i = col[x], a = (size[i] - Math.sqrt(across[x] + down)) / soft + .5
        if (a <= 0) whole[o] = ground[i]
        else if (a >= 1) whole[o] = dot[i]
        else mark(o * 4, from[i], shine[i], a)
      }
    }
  } else {
    const pitch = cell * scale, half = pitch / 2, soft = .75
    for (let y = 0; y < H; y++) {
      const j = Math.floor(y / pitch), v = (j + .5) * pitch / H, fy = y + .5 - (j + .5) * pitch
      for (let x = 0; x < W; x++) {
        const u = (Math.floor(x / pitch) + .5) * pitch / W
        // Threads and lines follow the scene along their length.
        const k = at((x + .5) / W, ink === 'Lines' ? v : (y + .5) / H)
        const shade = pale ? clamp((1 - light[k]) * 3.4 + .04) : light[k], glow = lit(u, v)
        const l = clamp(shade * (1 + glow) + glow * .06)
        // The edge of the mark in device pixels, from its share of the light.
        let edge: number
        if (ink === 'Lines') {
          const m = smooth((x + .5) / W, v)
          edge = ((pale ? clamp((1 - m) * 3.2) : m) * 1.02 + lit(x / W, v) * .3) * half - Math.abs(fy)
        } else {
          // Two crossed threads. Shade shows one, and light brings the other in over it.
          const a = Math.abs((((x + y) / scale) % cell + cell) % cell - cell / 2) * scale * .72
          const b = Math.abs((((x - y) / scale) % cell + cell) % cell - cell / 2) * scale * .72
          edge = Math.max(clamp(l * 1.5) * half * .8 - a, clamp(l * 1.7 - .52) * half * .8 - b)
        }
        mark((y * W + x) * 4, k * 3, l, clamp(edge / soft + .5))
      }
    }
  }
  return out
}
