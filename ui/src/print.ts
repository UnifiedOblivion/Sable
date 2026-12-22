/** Prints a scene with ink: a halftone in one of four patterns for Dither, contour lines for Focus.
 *  Settings runs without a GPU, so every picture is made once on the CPU and kept as pixels. */
import { SCENES } from './scenes'
import type { DitherPattern } from './shell'

export type Ink = DitherPattern | 'Contour'
type Plate = { w: number; h: number; rgb: Float32Array; light: Float32Array }
const PW = 400, PH = 130
const plates = new Map<number, Promise<Plate | null>>()

/** The whole scene as a file of its own, for an image or a canvas. */
export const picture = (tone: number, w = 800, h = 260) => 'data:image/svg+xml,' + encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 800 260" preserveAspectRatio="none">${SCENES[tone].body('s')}</svg>`)

/** A scene's colour and light at a coarse size, softened a little so contours run clean. */
function plate(tone: number) {
  let made = plates.get(tone)
  if (!made) {
    made = new Promise<Plate | null>(done => {
      const image = new Image()
      image.onerror = () => done(null)
      image.onload = () => {
        const canvas = document.createElement('canvas')
        canvas.width = PW; canvas.height = PH
        const g = canvas.getContext('2d', { willReadFrequently: true })
        if (!g) return done(null)
        g.drawImage(image, 0, 0, PW, PH)
        const px = g.getImageData(0, 0, PW, PH).data, n = PW * PH
        const rgb = new Float32Array(n * 3), light = new Float32Array(n)
        for (let i = 0; i < n; i++) {
          const r = px[i * 4] / 255, gr = px[i * 4 + 1] / 255, b = px[i * 4 + 2] / 255
          rgb[i * 3] = r; rgb[i * 3 + 1] = gr; rgb[i * 3 + 2] = b
          light[i] = .3 * r + .55 * gr + .15 * b
        }
        done({ w: PW, h: PH, rgb, light: soften(light, PW, PH) })
      }
      image.src = picture(tone, PW, PH)
    })
    plates.set(tone, made)
  }
  return made
}
/** A box blur three cells wide, twice. */
function soften(from: Float32Array, w: number, h: number) {
  let a = from, b = new Float32Array(from.length)
  for (let pass = 0; pass < 2; pass++) {
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      let sum = 0
      for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++)
        sum += a[Math.min(h - 1, Math.max(0, y + j)) * w + Math.min(w - 1, Math.max(0, x + i))]
      b[y * w + x] = sum / 9
    }
    const spare = pass ? new Float32Array(from.length) : new Float32Array(from.length)
    ;[a, b] = [b, spare]
  }
  return a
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

export type Print = {
  tone: number; ink: Ink
  /** Page pixels, and how many device pixels each has. */
  w: number; h: number; scale: number
  /** 0 leaves the scene as it is and 1 prints all of it. */
  strength: number
  /** A light passing over the print: where it stands from 0 to 1, how wide it is and how strong. */
  sweep?: { x: number; y?: number; r: number; power: number }
  /** How far the print has developed, from nothing to all of it. */
  shown?: number
  /** Ink on paper, for a light window. */
  paper?: boolean
}
const clamp = (v: number, lo = 0, hi = 1) => v < lo ? lo : v > hi ? hi : v

/** Draw one print. Resolves to false when the scene could not be read. */
export async function print(canvas: HTMLCanvasElement, order: Print) {
  const source = await plate(order.tone)
  if (!source) return false
  draw(canvas, order, source)
  return true
}
/** Draw again without waiting, once a scene has been read. */
export function redraw(canvas: HTMLCanvasElement, order: Print, source: Plate) { draw(canvas, order, source) }
export const ready = (tone: number) => plate(tone)

function draw(canvas: HTMLCanvasElement, { tone, ink, w, h, scale, strength, sweep, shown = 1, paper }: Print, source: Plate) {
  // Square dots are drawn one pixel to a cell and enlarged by the page. Round ones and lines need the
  // device's own pixels.
  const square = ink === 'Bayer', cell = square ? 3 : ink === 'Dots' ? 4 : ink === 'Lines' ? 4 : 5
  const W = Math.max(1, Math.round(square ? w / cell : w * scale)), H = Math.max(1, Math.round(square ? h / cell : h * scale))
  if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H }
  const g = canvas.getContext('2d')
  if (!g) return
  const out = g.createImageData(W, H), px = out.data
  // The part of the scene in view: all of it stretched, or its middle at its own proportions.
  let left = 0, top = 0, wide = 1, tall = 1
  if (SCENES[tone].fit === 'slice') {
    const shape = (w / h) / (800 / 260)
    if (shape > 1) { tall = 1 / shape; top = (1 - tall) / 2 } else { wide = shape; left = (1 - wide) / 2 }
  }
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

  if (ink === 'Contour') {
    // Lines of equal light, as on a map. Every fourth is heavier.
    const ground = paper ? .955 : .072, line = paper ? .42 : .74, levels = 13
    const row = new Float32Array((W + 1) * (H + 1))
    for (let y = 0; y <= H; y++) for (let x = 0; x <= W; x++) row[y * (W + 1) + x] = smooth(x / W, y / H) * levels
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const k = y * (W + 1) + x, v = row[k]
      const slope = Math.hypot(row[k + 1] - v, row[k + W + 1] - v) || 1e-6
      const near = Math.abs(v - Math.round(v)) / slope, heavy = Math.round(v) % 4 === 0
      const a = clamp((heavy ? 1.15 : .8) * scale * .8 - near + .5) * (heavy ? .62 : .32) * clamp(slope * 90 / scale) * shown
      const c = ground + (line - ground) * a + (paper ? -.03 : .035) * (v / levels - .4)
      put((y * W + x) * 4, c, c, c + (paper ? .006 : .008))
    }
  } else if (square) {
    // Ordered dither. Only the light is cut into steps, so every point keeps the scene's own hue and
    // the dark parts fall to a clean black.
    const steps = pale ? 6 : 4
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const u = (x + .5) / W, v = (y + .5) / H, at0 = at(u, v), k = at0 * 3, t = BAYER[(y & 7) * 8 + (x & 7)], o = (y * W + x) * 4
      const l = light[at0], bright = clamp(l * (1 + lit(u, v)) + lit(u, v) * .05)
      const seen = pale ? clamp((bright - .72) / .28) : clamp((bright - .05) * 1.08)
      const step = Math.min(1, Math.floor(seen * steps + t) / steps) * (shown >= 1 || t < shown ? 1 : 0)
      const to = pale ? .74 + .26 * step : step
      for (let c = 0; c < 3; c++) {
        const s = rgb[k + c], ink = Math.min(1, s / Math.max(l, .04) * to)
        px[o + c] = (s + (ink - s) * strength) * 255
      }
      px[o + 3] = 255
    }
  } else {
    const pitch = cell * scale, half = pitch / 2, soft = .75
    for (let y = 0; y < H; y++) {
      const j = Math.floor(y / pitch), v = (j + .5) * pitch / H, fy = y + .5 - (j + .5) * pitch
      for (let x = 0; x < W; x++) {
        const i = Math.floor(x / pitch), u = (i + .5) * pitch / W, fx = x + .5 - (i + .5) * pitch
        // Dots take one sample each. Threads and lines follow the scene along their length.
        const k = ink === 'Dots' ? at(u, v) : at((x + .5) / W, ink === 'Lines' ? v : (y + .5) / H), n = k * 3, o = (y * W + x) * 4
        const shade = pale ? clamp((1 - light[k]) * 3.4 + .04) : light[k]
        const l = clamp(shade * (1 + lit(u, v)) + lit(u, v) * .06)
        // The dot's edge in device pixels, from its share of the light.
        let edge: number
        if (ink === 'Dots') edge = Math.sqrt(l) * half * 1.24 * shown - Math.hypot(fx, fy)
        else if (ink === 'Lines') {
          const m = smooth((x + .5) / W, v)
          edge = ((pale ? clamp((1 - m) * 3.2) : m) * 1.02 + lit(x / W, v) * .3) * half * shown - Math.abs(fy)
        } else {
          // Two crossed threads. Shade shows one, and light brings the other in over it.
          const a = Math.abs((((x + y) / scale) % cell + cell) % cell - cell / 2) * scale * .72
          const b = Math.abs((((x - y) / scale) % cell + cell) % cell - cell / 2) * scale * .72
          edge = Math.max(clamp(l * 1.5) * half * .8 - a, clamp(l * 1.7 - .52) * half * .8 - b) * shown
        }
        const a = clamp(edge / soft + .5)
        const r = rgb[n], gr = rgb[n + 1], b = rgb[n + 2], most = Math.max(r, gr, b, .02)
        if (pale) {
          const d = a * .42 * strength
          put(o, r * (1 - d * 1.1), gr * (1 - d), b * (1 - d * .72))
          continue
        }
        // Ink takes the scene's own colour, brought up to full strength between the dots' dark ground.
        const gain = (.5 + .5 * l) / most, dim = .2
        const pr = r * dim + (Math.min(1, r * gain * 1.12) - r * dim) * a, pg = gr * dim + (Math.min(1, gr * gain * 1.12) - gr * dim) * a, pb = b * dim + (Math.min(1, b * gain * 1.12) - b * dim) * a
        put(o, r + (pr - r) * strength, gr + (pg - gr) * strength, b + (pb - b) * strength)
      }
    }
  }
  g.putImageData(out, 0, 0)
}
