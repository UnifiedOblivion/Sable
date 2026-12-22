/** The five voice visualizers, drawn as `render/src/avatar/visualizers.rs` draws them: a lane that
 *  runs from x = 0 to its width about y = 0 and reaches HALF either way. A wider lane holds more
 *  dots, bars or folds and never larger ones. The voice itself is made up here, from the time. */
export const HALF = 16
type Rgb = readonly [number, number, number]
type Stop = readonly [at: number, ink: Rgb, alpha: number]
type Curve = (u: number) => number
const WHITE: Rgb = [255, 255, 255], BLACK: Rgb = [0, 0, 0]
const FOLDS = 24, BANDS = 28, RING_LIFE = 1.25
const clamp = (v: number, a = 0, b = 1) => Math.max(a, Math.min(b, v))
const bell = (x: number, width: number) => Math.exp(-((x / width) ** 2))
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
const css = (c: Rgb, a: number) => `rgb(${c[0] | 0} ${c[1] | 0} ${c[2] | 0} / ${clamp(a).toFixed(3)})`

/** A colour turned about the grey axis, which keeps its weight. */
function turn(c: Rgb, degrees: number): Rgb {
  const r = degrees * Math.PI / 180, s = Math.sin(r), k = Math.cos(r), a = (1 - k) / 3, b = s / Math.sqrt(3)
  const at = (i: number) => clamp(c[i] * (k + a) + c[(i + 1) % 3] * (a - b) + c[(i + 2) % 3] * (a + b), 0, 255)
  return [at(0), at(1), at(2)]
}
/** A made-up voice: three formants that wander, over syllables. */
function loudness(t: number) {
  return clamp((.34 + .66 * Math.abs(Math.sin(t * 2.6)) ** .7) * (.8 + .2 * Math.sin(t * .9 + 1)))
}
function bandsAt(t: number) {
  const e = loudness(t)
  return Float32Array.from({ length: BANDS }, (_, i) => {
    const u = i / (BANDS - 1)
    const tone = bell(u - .22 - .06 * Math.sin(t * 1.3), .15) + .78 * bell(u - .52 - .08 * Math.sin(t * .9 + 1), .14) + .55 * bell(u - .8 - .05 * Math.sin(t * 1.7 + 2), .11)
    return clamp(e * tone * (.84 + .16 * Math.sin(t * 9 + i * 1.7)))
  })
}
function sample(v: Float32Array, u: number) {
  const p = clamp(u) * (BANDS - 1), i = Math.min(p | 0, BANDS - 2)
  return v[i] + (v[i + 1] - v[i]) * (p - i)
}

class Lane {
  constructor(readonly ctx: CanvasRenderingContext2D, readonly width: number, readonly hue: Rgb, readonly pale: boolean, readonly px: number) {}
  hot(t: number): Rgb { return this.pale ? mix(this.hue, [28, 16, 70], t * .55) : mix(this.hue, WHITE, t) }
  paint(gradient: CanvasGradient, stops: readonly Stop[]) {
    for (const [at, ink, a] of stops) gradient.addColorStop(at, css(ink, a))
    return gradient
  }
  linear(from: [number, number], to: [number, number], stops: readonly Stop[]) {
    return this.paint(this.ctx.createLinearGradient(...from, ...to), stops)
  }
  glow(x: number, y: number, rx: number, ry: number, ink: Rgb, a: number) {
    const { ctx } = this
    ctx.save()
    ctx.translate(x, y); ctx.scale(rx, ry)
    ctx.fillStyle = this.paint(ctx.createRadialGradient(0, 0, 0, 0, 0, 1), [[0, ink, a], [.4, ink, a * .48], [.72, ink, a * .12], [1, ink, 0]])
    ctx.fillRect(-1, -1, 2, 2)
    ctx.restore()
  }
  /** A smooth line across the lane through `f`. It goes on from the open path unless `fresh`. */
  across(f: Curve, reverse = false, fresh = true) {
    const { ctx, width } = this
    const at = Array.from({ length: FOLDS + 1 }, (_, i) => clamp(f((reverse ? FOLDS - i : i) / FOLDS), -HALF, HALF))
    const step = (reverse ? -width : width) / FOLDS, start = reverse ? width : 0
    const slope = (i: number) => (at[Math.min(i + 1, FOLDS)] - at[Math.max(i - 1, 0)]) / 6
    if (fresh) { ctx.beginPath(); ctx.moveTo(start, at[0]) } else ctx.lineTo(start, at[0])
    for (let i = 0; i < FOLDS; i++) {
      const x = start + step * i
      ctx.bezierCurveTo(x + step / 3, at[i] + slope(i), x + step * 2 / 3, at[i + 1] - slope(i + 1), x + step, at[i + 1])
    }
  }
  line(f: Curve, width: number, ink: CanvasGradient) {
    this.across(f)
    this.ctx.lineWidth = width; this.ctx.strokeStyle = ink; this.ctx.stroke()
  }

  silk(t: number, level: number, bands: Float32Array) {
    const { ctx, width: w, hue } = this
    const pale = this.hot(.5), hot = this.hot(.92), deep = mix(hue, this.pale ? WHITE : [5, 5, 12], .45)
    this.glow(w / 2, 0, w * .52, 15, hue, .07 + .12 * level)
    const swell = (u: number) => Math.max(0, Math.sin(Math.PI * u)) ** .85 * (1.6 + 13.8 * clamp(sample(bands, u) * .86 + .24 * level))
    const cloth: Stop[][] = [
      [[0, deep, 0], [.18, deep, .62], [.52, turn(hue, 24), .5], [.84, deep, .62], [1, deep, 0]],
      [[0, turn(hue, -26), 0], [.2, turn(hue, -26), .78], [.5, hue, .9], [.8, turn(hue, 26), .78], [1, turn(hue, 26), 0]],
    ]
    const sheen = (a: number, ink = pale) => this.linear([0, 0], [w, 0], [[0, ink, 0], [.22, ink, a * .7], [.5, ink, a], [.78, ink, a * .7], [1, ink, 0]])
    cloth.forEach((stops, n) => {
      const [turns, speed, phase, size] = n ? [2.9, 2.1, 0, 1] : [2.1, -1.5, 2.2, .86]
      const thread = (s: number): Curve => u => {
        const a = u * Math.PI * turns + t * speed + phase, twist = 1.15 + .5 * Math.sin(u * 3.7 - t * .7 + phase)
        return size * swell(u) * (.78 * Math.sin(a + s * twist) + .22 * Math.sin(a * 1.7 - t * 1.3 + s * 2.4))
      }
      this.across(thread(0)); this.across(thread(1), true, false); ctx.closePath()
      ctx.fillStyle = this.linear([0, 0], [w, 0], stops); ctx.fill()
      ctx.fillStyle = this.linear([0, -13], [0, 13], this.pale ? [[0, WHITE, .5], [.45, WHITE, .08], [1, hue, .24]] : [[0, WHITE, .46], [.45, WHITE, .03], [1, BLACK, .34]])
      ctx.fill()
      if (!n) return this.line(thread(0), .7, sheen(.42))
      for (const s of [.2, .4, .6, .8]) this.line(thread(s), .6, sheen(.26))
      this.line(thread(1), .8, sheen(.6))
      this.line(thread(0), 1.3, sheen(.95))
      // The near edge catches the light, and a glint slides along it.
      const x = w * (.5 + .27 * Math.sin(t * .8))
      this.line(thread(0), 1.5, this.linear([x - w * .24, 0], [x + w * .24, 0], [[0, hot, 0], [.5, hot, 1], [1, hot, 0]]))
    })
  }

  /** A grid that never moves. A dot carries its tone by its size first and its brightness second. */
  dots(light: (x: number, y: number) => number) {
    const { ctx, width } = this
    const PITCH = 3.5, ROWS = 9, TIERS = 7, cols = Math.max(1, width / PITCH | 0), left = (width - (cols - 1) * PITCH) / 2
    const tiers = Array.from({ length: TIERS + 1 }, () => new Path2D())
    for (let row = 0; row < ROWS; row++) {
      const y = (row - (ROWS >> 1)) * PITCH
      for (let col = 0; col < cols; col++) {
        const x = left + col * PITCH, tier = Math.round(clamp(light(x, y)) * TIERS)
        if (!tier && y) continue
        const r = PITCH * (.17 + .3 * tier / TIERS)
        tiers[tier].moveTo(x + r, y); tiers[tier].arc(x, y, r, 0, 7)
      }
    }
    tiers.forEach((path, tier) => {
      const p = tier / TIERS
      ctx.fillStyle = tier ? css(this.hot(p * p * .95), .34 + .66 * p) : css(this.pale ? [92, 94, 110] : [160, 162, 178], .5)
      ctx.fill(path)
    })
  }
  halftone(level: number, bands: Float32Array) {
    this.glow(this.width / 2, 0, this.width / 2, 16, this.hue, .1 * level)
    this.dots((x, y) => {
      const band = sample(bands, x / this.width), d = Math.abs(y) / (1.2 + 15.6 * band)
      return Math.max(0, 1 - d * d) * (.3 + .82 * band) * (1 - .14 * y / HALF)
    })
  }
  /** Rings seen from a low angle, drawn by the dots they pass. */
  ripple(t: number, level: number) {
    const mid = this.width / 2, reach = mid + 14, every = .62
    this.glow(mid, 0, 30 + 34 * level, 16, this.hue, .12 + .24 * level)
    const rings = [0, 1, 2].map(k => t % every + k * every).filter(age => age < RING_LIFE).map(age => {
      const q = age / RING_LIFE
      return [reach * (1 - (1 - q) ** 1.7), 4.6 + 6 * q, .82 * (1 - q) ** .8]
    })
    this.dots((x, y) => {
      const r = Math.hypot(x - mid, y * 2.3)
      const core = bell(r, 6 + 13 * level) * (.5 + .55 * level), calm = .34 * Math.exp(-y * y) * Math.max(0, 1 - (r / (mid + 6)) ** 2)
      return Math.max(core, calm) + rings.reduce((n, [at, band, power]) => n + bell(r - at, band) * power, 0)
    })
  }

  /** A mastering meter: a track, a bar that whitens as it loads, and a peak that hangs. */
  bars(t: number, bands: Float32Array) {
    const { ctx, width, hue } = this
    const PITCH = 4, w = Math.max(1, Math.round(2 / this.px)) * this.px, count = Math.max(1, width / PITCH | 0), left = (width - (count - 1) * PITCH - w) / 2
    const past = [1, 2, 3, 4, 5].map(k => bandsAt(t - k * .11)), tracks = new Path2D(), loads = new Path2D(), tips = new Path2D()
    for (let i = 0; i < count; i++) {
      const u = (i + .5) / count, x = Math.round((left + PITCH * i) / this.px) * this.px, taper = Math.min(1, Math.min(u, 1 - u) * 9) ** .6
      const now = sample(bands, u), h = 1.2 + now * 13.4 * taper
      const peak = 1.2 + past.reduce((n, v, k) => Math.max(n, sample(v, u) - .02 * (k + 1) ** 2), now) * 13.8 * taper
      tracks.roundRect(x, -14.6 * taper, w, 29.2 * taper, w / 2)
      loads.roundRect(x, -h, w, 2 * h, w / 2)
      if (peak > h + 1.5) for (const y of [-peak, peak]) tips.rect(x, y - .6, w, 1.2)
    }
    const track = this.pale ? BLACK : WHITE, high = this.hot(.96), mid = this.hot(.42)
    const fill = (path: Path2D, ink: CanvasGradient) => { ctx.fillStyle = ink; ctx.fill(path) }
    fill(tracks, this.linear([0, -HALF], [0, HALF], [[0, track, .02], [.5, track, .1], [1, track, .02]]))
    fill(loads, this.linear([0, -HALF], [0, HALF], [[0, high, 1], [.2, mid, 1], [.42, hue, .96], [.58, hue, .96], [.8, mid, 1], [1, high, 1]]))
    fill(tips, this.linear([0, 0], [width, 0], [[0, high, .35], [.5, high, .95], [1, high, .35]]))
  }

  /** First light over a curve. The crest leans to the voice, and a louder one lifts and heats it. */
  sunrise(t: number, heat: number) {
    const { ctx, width: w, hue } = this
    const x = w * (.46 + .16 * Math.sin(t * .9)), core = this.hot(.97), cool = turn(hue, 38), warm = turn(hue, -46)
    const arc: Curve = u => 8.5 - (9 + 4 * heat) * (1 - (2 * u - 1) ** 2) - 4 * heat * bell(u - x / w, .24)
    const y = arc(x / w)
    ctx.save()
    this.across(arc); ctx.lineTo(w, HALF + 1); ctx.lineTo(0, HALF + 1); ctx.clip()
    const lit = .55 + .75 * heat
    for (const [dx, ink, reach, a] of [[0, hue, .44, .34], [-.17, warm, .27, .3], [.17, cool, .27, .3]] as [number, Rgb, number, number][])
      this.glow(x + w * dx, y, w * (reach + .12 * heat), 17 + 9 * heat, ink, a * lit)
    ctx.restore()
    this.glow(x, y, 26 + 34 * heat, 7 + 5 * heat, hue, .2 + .3 * heat)
    const dim: Rgb = this.pale ? [92, 94, 110] : [160, 162, 178]
    for (let i = 1; i < 16; i++) {
      const u = i / 16, near = bell(w * u - x, w * .16), ends = Math.min(1, Math.min(u, 1 - u) * 6)
      ctx.fillStyle = css(mix(dim, core, near), ends * (.26 + .5 * near))
      ctx.fillRect(Math.round(w * u / this.px) * this.px, arc(u) + 3.6, this.px, i % 4 ? 2.2 : 3.6)
    }
    const from: [number, number] = [x - w * .62, 0], to: [number, number] = [x + w * .62, 0]
    for (const [width, a] of [[5, .16 + .16 * heat], [2.6, .36]])
      this.line(arc, width, this.linear(from, to, [[0, warm, 0], [.32, warm, a], [.68, cool, a], [1, cool, 0]]))
    this.line(arc, 1.15, this.linear(from, to, [[0, warm, 0], [.26, warm, .8], [.44, core, 1], [.56, core, 1], [.74, cool, .8], [1, cool, 0]]))
    this.glow(x, y, 15 + 13 * heat, 4 + 2.6 * heat, core, .85)
    ctx.fillStyle = css(core, 1)
    ctx.beginPath(); ctx.ellipse(x, y, 3.6 + 3.4 * heat, 1.3 + .8 * heat, 0, 0, 7); ctx.fill()
  }
}

/** Draw a visualizer at a moment. `scale` is the device pixels of one unit of the lane. */
export function drawVoice(canvas: HTMLCanvasElement, kind: string, t: number, hue: Rgb, pale: boolean, width: number, height: number, scale: number) {
  const ctx = canvas.getContext('2d')
  if (!ctx || width < 8) return
  const w = Math.round(width * scale), h = Math.round(height * scale)
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h }
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  ctx.clearRect(0, 0, w, h)
  ctx.setTransform(scale, 0, 0, scale, 0, h / 2)
  const lane = new Lane(ctx, width, hue, pale, 1 / scale), level = loudness(t), bands = bandsAt(t)
  if (kind === 'Aurora') lane.silk(t, level, bands)
  else if (kind === 'StudioBars') lane.bars(t, bands)
  else if (kind === 'Horizon') lane.sunrise(t, level)
  else if (kind === 'Ripple') lane.ripple(t, level)
  else lane.halftone(level, bands)
}
/** A CSS colour as numbers, by way of the canvas, which knows every notation. */
export function inkOf(element: Element): Rgb {
  const parts = getComputedStyle(element).color.match(/[\d.]+/g)?.map(Number) ?? []
  const unit = getComputedStyle(element).color.startsWith('color(') ? 255 : 1
  return parts.length >= 3 ? [parts[0] * unit, parts[1] * unit, parts[2] * unit] : [143, 123, 255]
}
