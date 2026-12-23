/** The theme gallery. A colour theme sets the material, the accent and how much of it the sheets
 *  carry. A look sets the interface style, the glass and the print as well. Looks saved by hand
 *  use the same fields, and travel as one line of text. */
import { fromRgb, ramp, type Accent } from './accent'
import { THEMES_MOST, type Prefs, type SavedTheme } from './shell'

type Cut = { violet: string; light: string; cold: string; deep: string; hot: string }
export type Theme = Cut & {
  name: string; tone: number; accent: Accent; live: number; note: string
  /** Everything this theme changes. */
  set: Partial<Prefs>
  look: boolean
}
const make = (tone: number, name: string, cut: Cut, note: string, set: Partial<Prefs>, look = false): Theme => {
  const accent = fromRgb(parseInt(cut.violet.slice(1), 16))
  // Per-surface choices stay intact. Turning overrides back on restores them.
  return { ...cut, name, tone, note, accent, live: ramp(accent).live, look, set: { ...set, accent, surface_overrides: false } }
}
const glass = (glass_intensity: number, frost: number, vibrancy: number, border_sheen: number, shadow_depth: number, glass_lens: number, glass_dispersion: number) =>
  ({ glass_intensity, frost, vibrancy, border_sheen, shadow_depth, glass_lens, glass_dispersion })

export const THEMES: Theme[] = [
  make(0, 'Obsidian Violet', { violet: '#997bff', light: '#d7cdff', cold: '#aaeeff', deep: '#5334b8', hot: '#ffc8db' }, 'Black, with violet light', { material: 'PitchObsidian', accent_tint: 0 }),
  make(1, 'Midnight Frost', { violet: '#649ee8', light: '#caf2ff', cold: '#e4ffff', deep: '#254992', hot: '#a2b1ff' }, 'Dark glass and ice', { material: 'DarkLiquidGlass', accent_tint: .4 }),
  make(2, 'Graphite Amber', { violet: '#e19a51', light: '#ffe5b2', cold: '#fffded', deep: '#964521', hot: '#ec8870' }, 'Black, warmed by a lamp', { material: 'PitchObsidian', accent_tint: .3 }),
  make(3, 'Daylight Glass', { violet: '#7862e3', light: '#ded8ff', cold: '#b8faff', deep: '#373286', hot: '#fdb2cf' }, 'Pale glass, dark ink', { material: 'LightLiquidGlass', accent_tint: .25 }),
  make(4, 'Aurora Rose', { violet: '#ed85b5', light: '#ffd6e6', cold: '#adf3ff', deep: '#903773', hot: '#d099ff' }, 'Dark glass at dusk', { material: 'DarkLiquidGlass', accent_tint: .45 }),
  make(5, 'Eclipse', { violet: '#7884eb', light: '#c8ceff', cold: '#dfedff', deep: '#394274', hot: '#e0d7ff' }, 'A thin edge of light', { material: 'DarkLiquidGlass', accent_tint: .12 }),
  make(6, 'Halide', { violet: '#cfcfd6', light: '#f2f2f7', cold: '#ffffff', deep: '#6b6b76', hot: '#d9d9e2' }, 'Silver on black, in round dots', {
    interface_style: 'Dither', dither_pattern: 'Dots', dither_strength: .85, signal_color: 'Pearl', corner_style: 'Subtle', material: 'PitchObsidian', accent_tint: 0, ...glass(.62, .3, .5, .34, .5, .5, .1) }, true),
  make(7, 'Cumulus', { violet: '#5aa9ff', light: '#d3eaff', cold: '#f3fbff', deep: '#1f5cb4', hot: '#a9c8ff' }, 'Clear air, square pixels', {
    interface_style: 'Dither', dither_pattern: 'Bayer', dither_strength: .9, signal_color: 'Accent', corner_style: 'Subtle', material: 'DarkLiquidGlass', accent_tint: .3, ...glass(.6, .28, .7, .46, .5, .6, .3) }, true),
  make(8, 'Ember', { violet: '#ff7a45', light: '#ffd2a8', cold: '#ffefc9', deep: '#a02a17', hot: '#ff5f4a' }, 'Low sun through printed lines', {
    interface_style: 'Dither', dither_pattern: 'Lines', dither_strength: .8, signal_color: 'Accent', corner_style: 'Rounded', material: 'PitchObsidian', accent_tint: .24, ...glass(.62, .3, .6, .42, .6, .6, .2) }, true),
  make(9, 'Tidewater', { violet: '#3fc4d1', light: '#c9fff4', cold: '#f1fffb', deep: '#0f6379', hot: '#8ec8ff' }, 'Clear glass over open water', {
    interface_style: 'Sable', material: 'LiquidGlass', signal_color: 'Accent', corner_style: 'Capsule', accent_tint: .16, ...glass(.92, .08, .78, .62, .42, .95, .7) }, true),
  make(10, 'Boreal', { violet: '#3fd79b', light: '#cbffe4', cold: '#b8d8ff', deep: '#137a5b', hot: '#8f86ff' }, 'Smoked glass, split light', {
    interface_style: 'Sable', material: 'DarkLiquidGlass', signal_color: 'Spectrum', corner_style: 'Capsule', accent_tint: .3, ...glass(.68, .34, .82, .56, .66, .84, .85) }, true),
  make(11, 'Porcelain', { violet: '#5a6fd6', light: '#dfe5ff', cold: '#ffffff', deep: '#33418e', hot: '#c9b9ff' }, 'Pale, quiet, nothing extra', {
    interface_style: 'Focus', focus_tone: 'Sand', focus_edges: 'Soft', settings_theme: 'Light', material: 'LightLiquidGlass', signal_color: 'Accent', corner_style: 'Rounded', accent_tint: .06, ...glass(.44, .6, .46, .3, .34, .3, .1) }, true),
]
/** A look also sets the light of this window, unless it follows Windows. */
export function patchOf(theme: Theme, prefs: Prefs): Partial<Prefs> {
  if (!theme.look) return theme.set
  const { settings_theme = 'Dark', ...rest } = theme.set
  return prefs.settings_theme === 'System' ? rest : { ...rest, settings_theme }
}

const near = (a: unknown, b: unknown) => typeof a === 'number' && typeof b === 'number' ? Math.abs(a - b) < .006 : a === b
/** The theme in use: a look when every part of it matches, else the colour theme that does. */
export function themeOf(p: Prefs, live: number): Theme | undefined {
  const matches = (t: Theme) => t.live === live && Object.entries(t.set).every(([key, v]) =>
    ['accent', 'surface_overrides', 'settings_theme'].includes(key) || (key === 'accent_tint' && !t.look) || near(v, p[key as keyof Prefs]))
  return THEMES.find(t => t.look && matches(t)) ?? THEMES.find(t => !t.look && matches(t))
}
/** The scene whose own light is closest to an accent. */
export function sceneFor(a: Accent, style?: Prefs['interface_style']) {
  if (a.chroma < .03) return 6
  const apart = (t: Theme) => { const d = Math.abs(t.accent.hue - a.hue) % 360; return Math.min(d, 360 - d) + (t.accent.chroma < .03 ? 400 : 0) + (t.look && t.set.interface_style !== style ? 6 : 0) }
  return THEMES.reduce((best, t) => apart(t) < apart(best) ? t : best).tone
}

const FIELDS = ['interface_style', 'material', 'accent_tint', 'glass_intensity', 'frost', 'vibrancy', 'border_sheen', 'shadow_depth', 'glass_lens',
  'glass_dispersion', 'dither_strength', 'dither_pattern', 'signal_color', 'corner_style'] as const
/** The look on screen now, under a name. */
export const capture = (p: Prefs, name: string): SavedTheme =>
  ({ name, accent: { ...p.accent }, ...Object.fromEntries(FIELDS.map(key => [key, p[key]])) }) as SavedTheme
export function wear({ name: _, print_pattern, dither_pattern, ...look }: SavedTheme): Partial<Prefs> {
  return { ...look, print_pattern: print_pattern ?? dither_pattern, accent: { ...look.accent }, surface_overrides: false }
}
export const worn = (t: SavedTheme, p: Prefs, live: number) => !p.surface_overrides && ramp(t.accent).live === live && FIELDS.every(key => near(t[key], p[key]))

/** A name no other saved look has: `Studio`, `Studio 2`, `Studio 3`. The number comes out of the 32
 *  characters a name may have. The shell cuts a longer one, and then two looks would share it. */
export function freeName(name: string, taken: SavedTheme[]) {
  const letters = [...name.replace(/\s+/g, ' ').replace(/\p{Cc}/gu, '').trim()]
  const fit = (end: string) => letters.slice(0, 32 - end.length).join('').trimEnd() + end
  if (!letters.length) letters.push(...'My look')
  const used = new Set(taken.map(t => t.name.toLowerCase()))
  let out = fit('')
  for (let n = 2; used.has(out.toLowerCase()) && n <= THEMES_MOST + 1; n++) out = fit(' ' + n)
  return out
}

const CODE = 'sable-look:'
export function share(t: SavedTheme) {
  const short = { ...t, accent: [t.accent.hue, t.accent.chroma, t.accent.lightness].map(v => +v.toFixed(3)) }
  const bytes = new TextEncoder().encode(JSON.stringify(short, (_, v) => typeof v === 'number' ? +v.toFixed(3) : v))
  return CODE + btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}
const CHOICES = {
  interface_style: ['Sable', 'Focus', 'Dither'], dither_pattern: ['Dots', 'Bayer', 'Lines', 'Weave'],
  signal_color: ['Spectrum', 'Accent', 'Pearl'], corner_style: ['Rounded', 'Subtle', 'Capsule'],
  material: ['PitchObsidian', 'PureObsidian', 'Graphite', 'LiquidGlass', 'LightLiquidGlass', 'DarkLiquidGlass'],
} as const
/** Read a shared look. Anything missing or out of range makes it no look at all. */
export function unshare(text: string): SavedTheme | null {
  const found = /sable-look:([\w-]{40,2000})/.exec(text.trim())
  if (!found) return null
  try {
    const bytes = Uint8Array.from(atob(found[1].replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0))
    const t = JSON.parse(new TextDecoder().decode(bytes))
    const unit = (v: unknown) => typeof v === 'number' && v >= 0 && v <= 1
    if (typeof t.name !== 'string' || !Array.isArray(t.accent) || t.accent.length !== 3 || !t.accent.every((v: unknown) => typeof v === 'number' && Number.isFinite(v))) return null
    for (const key of FIELDS) {
      const list = CHOICES[key as keyof typeof CHOICES] as readonly string[] | undefined
      if (list ? !list.includes(t[key]) : !unit(t[key])) return null
    }
    const [hue, chroma, lightness] = t.accent
    return { ...Object.fromEntries(FIELDS.map(key => [key, t[key]])), name: freeName(t.name, []), accent: { hue, chroma, lightness } } as SavedTheme
  } catch { return null }
}
