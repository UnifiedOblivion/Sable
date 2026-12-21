/** The accent: one pick in OKLCH and the five tokens built from it. This is the arithmetic of
 *  `crates/platform-win/src/accent.rs`, line for line, so the colours shown while dragging are
 *  the ones the shell draws with once the pick is saved. */
export type Accent = { hue: number; chroma: number; lightness: number }
export type Ramp = { deep: number; live: number; live2: number; pale: number; ink: number }

export const L_MIN = 0.58
export const L_MAX = 0.86
export const C_CAP = 0.19
export const DEFAULT: Accent = { hue: 287, chroma: 0.171, lightness: 0.65 }

/** Surfaces the accent is checked against as text or a thin line. */
export const SURFACES: [string, number][] = [
  ['Pitch Obsidian', 0x000000],
  ['Pure Obsidian', 0x0a0a0a],
  ['Graphite', 0x101010],
  ['Light Liquid Glass', 0xeeeef3],
]

/** Starting points round the whole wheel. The pad and the hue track reach everything between. */
export const PRESETS: { name: string; pick: Accent }[] = [
  { name: 'Violet', pick: DEFAULT },
  { name: 'Indigo', pick: { hue: 270, chroma: 0.16, lightness: 0.66 } },
  { name: 'Azure', pick: { hue: 250, chroma: 0.14, lightness: 0.72 } },
  { name: 'Cyan', pick: { hue: 210, chroma: 0.12, lightness: 0.78 } },
  { name: 'Teal', pick: { hue: 185, chroma: 0.12, lightness: 0.78 } },
  { name: 'Emerald', pick: { hue: 158, chroma: 0.15, lightness: 0.78 } },
  { name: 'Lime', pick: { hue: 128, chroma: 0.17, lightness: 0.82 } },
  { name: 'Amber', pick: { hue: 78, chroma: 0.15, lightness: 0.82 } },
  { name: 'Coral', pick: { hue: 38, chroma: 0.15, lightness: 0.73 } },
  { name: 'Rose', pick: { hue: 5, chroma: 0.15, lightness: 0.72 } },
  { name: 'Orchid', pick: { hue: 325, chroma: 0.16, lightness: 0.7 } },
  { name: 'Pearl', pick: { hue: 287, chroma: 0.006, lightness: 0.86 } },
]

function encode(c: number) {
  c = Math.min(1, Math.max(0, c))
  return Math.round((c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055) * 255)
}
function cmaxCosSin(l: number, cosH: number, sinH: number) {
  let lo = 0, hi = 0.34
  for (let i = 0; i < 14; i++) {
    const mid = (lo + hi) / 2
    const a = mid * cosH, b = mid * sinH
    const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3
    const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3
    const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3
    const r = 4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_
    const g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_
    const bl = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_
    if (r >= -0.0005 && r <= 1.0005 && g >= -0.0005 && g <= 1.0005 && bl >= -0.0005 && bl <= 1.0005) lo = mid
    else hi = mid
  }
  return Math.min(lo, C_CAP)
}
function rgbCosSin(l: number, c: number, cosH: number, sinH: number) {
  let r = 0, g = 0, bl = 0
  for (let i = 0; ; i++) {
    const a = c * cosH, b = c * sinH
    const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3
    const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3
    const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3
    r = 4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_
    g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_
    bl = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_
    if (i === 40 || (r >= -0.0005 && r <= 1.0005 && g >= -0.0005 && g <= 1.0005 && bl >= -0.0005 && bl <= 1.0005)) break
    c *= 0.94
  }
  return (encode(r) << 16) | (encode(g) << 8) | encode(bl)
}
/** Richest chroma a screen can show at this lightness and hue, up to the cap. */
export function cmax(l: number, h: number) {
  const rad = (h * Math.PI) / 180
  return cmaxCosSin(l, Math.cos(rad), Math.sin(rad))
}
/** OKLCH to 0xRRGGBB, giving up chroma until the colour is displayable. */
export function rgb(l: number, c: number, h: number) {
  const rad = (h * Math.PI) / 180
  return rgbCosSin(l, c, Math.cos(rad), Math.sin(rad))
}
/** Paint the accent tone pad for one hue directly into an RGBA ImageData buffer. */
export function fillTonePad(data: Uint8ClampedArray, w: number, h: number, hue: number) {
  const rad = (hue * Math.PI) / 180
  const cosH = Math.cos(rad), sinH = Math.sin(rad)
  for (let y = 0; y < h; y++) {
    const l = L_MAX - (L_MAX - L_MIN) * y / (h - 1), top = cmaxCosSin(l, cosH, sinH)
    for (let x = 0; x < w; x++) {
      const n = rgbCosSin(l, top * x / (w - 1), cosH, sinH), i = (y * w + x) * 4
      data[i] = n >> 16; data[i + 1] = (n >> 8) & 255; data[i + 2] = n & 255; data[i + 3] = 255
    }
  }
}
/** WCAG relative luminance of 0xRRGGBB. */
export function luminance(n: number) {
  const ch = (s: number) => {
    const v = ((n >> s) & 255) / 255
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}
/** WCAG contrast ratio of two colours, from 1 to 21. */
export function contrast(a: number, b: number) {
  const x = luminance(a), y = luminance(b)
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}
/** `top` painted over `under` at `alpha`. */
export function over(top: number, under: number, alpha: number) {
  const k = Math.min(1, Math.max(0, alpha))
  const ch = (s: number) => {
    const t = (top >> s) & 255, u = (under >> s) & 255
    return Math.round(u + (t - u) * k) << s
  }
  return ch(16) | ch(8) | ch(0)
}
/** The text colour that reads on a fill. */
export function ink(fill: number) {
  if (luminance(fill) <= 0.18) return 0xffffff
  return contrast(0x09090b, fill) >= 4.5 ? 0x09090b : 0
}
const f32 = Math.fround
/** The same pick, inside the pad's window and the screen's gamut. */
export function normalized(a: Accent): Accent {
  const pick = (v: number, or: number) => (Number.isFinite(v) ? v : or)
  const hue = f32((((pick(a.hue, DEFAULT.hue) % 360) + 360) % 360))
  const lightness = f32(Math.min(L_MAX, Math.max(L_MIN, pick(a.lightness, DEFAULT.lightness))))
  const most = f32(cmax(lightness, hue))
  return { hue, lightness, chroma: f32(Math.min(most, Math.max(0, pick(a.chroma, DEFAULT.chroma)))) }
}
export function ramp(a: Accent): Ramp {
  const { lightness: l, chroma: c, hue: h } = normalized(a)
  const live = rgb(l, c, h)
  return {
    deep: rgb(Math.max(l - 0.144, 0.38), c * 1.07, h),
    live,
    live2: rgb(Math.min(l + 0.123, 0.93), c * 0.725, h),
    pale: rgb(Math.max(l + 0.06, 0.895), c * 0.33, h),
    ink: ink(live),
  }
}
/** The step to use as text or a thin line on `surface`: the first that clears 4.5:1. */
export function on(a: Accent, surface: number): [step: string, colour: number] {
  const p = normalized(a), r = ramp(p)
  if (luminance(surface) < 0.2) {
    if (contrast(r.live, surface) >= 4.5) return ['Live', r.live]
    if (contrast(r.live2, surface) >= 4.5) return ['Live 2', r.live2]
    return ['Pale', r.pale]
  }
  const c = p.chroma * 1.07, h = p.hue
  let l = Math.max(p.lightness - 0.144, 0.38), pick = rgb(l, c, h)
  while (contrast(pick, surface) < 4.5 && l > 0.2) {
    l -= 0.01
    pick = rgb(l, c, h)
  }
  return ['Deep', pick]
}
/** The nearest pick to a plain sRGB colour, for a typed hex. */
export function fromRgb(n: number): Accent {
  const lin = (s: number) => {
    const v = ((n >> s) & 255) / 255
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
  }
  const r = lin(16), g = lin(8), b = lin(0)
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  const lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  const chroma = Math.hypot(a, bb)
  // A grey has no hue of its own. Keep the violet's.
  const hue = chroma < 0.004 ? DEFAULT.hue : (((Math.atan2(bb, a) * 180) / Math.PI) % 360 + 360) % 360
  return normalized({ hue, chroma, lightness })
}
export const hex = (n: number) => '#' + (n & 0xffffff).toString(16).padStart(6, '0')
export const triple = (n: number) => `${(n >> 16) & 255} ${(n >> 8) & 255} ${n & 255}`
/** `#rgb` or `#rrggbb`, with or without the hash. */
export function parseHex(text: string): number | null {
  const t = text.trim().replace(/^#/, '')
  if (/^[0-9a-f]{3}$/i.test(t)) return parseInt(t.split('').map((c) => c + c).join(''), 16)
  return /^[0-9a-f]{6}$/i.test(t) ? parseInt(t, 16) : null
}
/** A selection with small text needs a matched pair. Keep white on deeper
 *  accents and a stable label through hover and press. Adjust only the
 *  control face, leaving the original accent on switches and sliders. */
function actionColors(selection: number) {
  const white = 0xffffff
  const text = contrast(selection, white) >= 4 ? white : 0x09090b
  const away = text === white ? 0 : white
  const readable = (color: number, minimum: number) => {
    while (contrast(color, text) < minimum) color = over(away, color, .02)
    return color
  }
  const face = readable(selection, 5.1)
  return { text, face, hover: readable(over(white, face, .08), 4.5), pressed: readable(over(0, face, .10), 4.5) }
}
/** Point the `--live*` tokens at a pick. */
export function apply(a: Accent, root: HTMLElement = document.documentElement) {
  const r = ramp(a)
  const set = (k: string, v: string) => root.style.setProperty(k, v)
  set('--live', hex(r.live)); set('--live-2', hex(r.live2)); set('--live-pale', hex(r.pale)); set('--live-deep', hex(r.deep))
  set('--live-ink', hex(r.ink)); set('--live-rgb', triple(r.live)); set('--live-2-rgb', triple(r.live2)); set('--live-deep-rgb', triple(r.deep))
  // Keep links and checkmarks legible even with a pale pick such as Pearl.
  const link = over(r.deep, 0x11121e, .82), lightRail = 0xe7e9ef
  set('--light-link', hex(contrast(link, lightRail) >= 4.5 ? link : on(a, lightRail)[1]))
  const controls = (theme: string, selection: number) => {
    set(`--selection-${theme}`, hex(selection))
    for (const [state, value] of Object.entries(actionColors(selection))) {
      set(`--action-${theme}-${state}`, hex(value))
    }
  }
  controls('dark', over(r.live, 0x494949, .76))
  controls('light', over(r.live, r.deep, .38))
}
