/** The theme gallery. A colour theme sets the material, the accent and how much of it the sheets
 *  carry. A look sets the interface style, the glass and the print as well. Looks saved by hand
 *  use the same fields, and travel as one line of text. */
import { fromRgb, ramp, type Accent } from './accent'
import { THEMES_MOST, type DitherPattern, type Prefs, type SavedTheme } from './shell'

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
    interface_style: 'Dither', print_pattern: 'Dots', dither_strength: .85, signal_color: 'Pearl', corner_style: 'Subtle', material: 'PitchObsidian', accent_tint: 0, ...glass(.62, .3, .5, .34, .5, .5, .1) }, true),
  make(7, 'Cumulus', { violet: '#5aa9ff', light: '#d3eaff', cold: '#f3fbff', deep: '#1f5cb4', hot: '#a9c8ff' }, 'Clear air, square pixels', {
    interface_style: 'Dither', print_pattern: 'Bayer', dither_strength: .9, signal_color: 'Accent', corner_style: 'Subtle', material: 'DarkLiquidGlass', accent_tint: .3, ...glass(.6, .28, .7, .46, .5, .6, .3) }, true),
  make(8, 'Ember', { violet: '#ff7a45', light: '#ffd2a8', cold: '#ffefc9', deep: '#a02a17', hot: '#ff5f4a' }, 'Low sun through printed lines', {
    interface_style: 'Dither', print_pattern: 'Lines', dither_strength: .8, signal_color: 'Accent', corner_style: 'Rounded', material: 'PitchObsidian', accent_tint: .24, ...glass(.62, .3, .6, .42, .6, .6, .2) }, true),
  make(9, 'Tidewater', { violet: '#3fc4d1', light: '#c9fff4', cold: '#f1fffb', deep: '#0f6379', hot: '#8ec8ff' }, 'Clear glass over open water', {
    interface_style: 'Sable', material: 'LiquidGlass', signal_color: 'Accent', corner_style: 'Capsule', accent_tint: .16, ...glass(.92, .08, .78, .62, .42, .95, .7) }, true),
  make(10, 'Boreal', { violet: '#3fd79b', light: '#cbffe4', cold: '#b8d8ff', deep: '#137a5b', hot: '#8f86ff' }, 'Smoked glass, split light', {
    interface_style: 'Sable', material: 'DarkLiquidGlass', signal_color: 'Spectrum', corner_style: 'Capsule', accent_tint: .3, ...glass(.68, .34, .82, .56, .66, .84, .85) }, true),
  make(11, 'Porcelain', { violet: '#5a6fd6', light: '#dfe5ff', cold: '#ffffff', deep: '#33418e', hot: '#c9b9ff' }, 'Pale, quiet, nothing extra', {
    interface_style: 'Focus', focus_tone: 'Sand', focus_edges: 'Soft', settings_theme: 'Light', material: 'LightLiquidGlass', signal_color: 'Accent', corner_style: 'Rounded', accent_tint: .06, ...glass(.44, .6, .46, .3, .34, .3, .1) }, true),
  make(12, 'Solarium', { violet: '#4b7bec', light: '#dbe6ff', cold: '#ffffff', deep: '#2a4fae', hot: '#ffc9b8' }, 'Pale glass in morning light', {
    interface_style: 'Sable', settings_theme: 'Light', material: 'LightLiquidGlass', signal_color: 'Accent', corner_style: 'Capsule', accent_tint: .1, ...glass(.74, .36, .78, .78, .46, 1, .62) }, true),
  make(13, 'Nocturne', { violet: '#a06bff', light: '#e0d2ff', cold: '#9fc0ff', deep: '#4a2bb0', hot: '#ff9d7a' }, 'Dark glass, lit from inside', {
    interface_style: 'Sable', material: 'DarkLiquidGlass', signal_color: 'Spectrum', corner_style: 'Capsule', accent_tint: .22, ...glass(.8, .24, .86, .7, .72, 1, .78) }, true),
  make(14, 'Lattice', { violet: '#a8e34b', light: '#e9ffc0', cold: '#fbfff0', deep: '#3f6a12', hot: '#ffe27a' }, 'Hollow cells that fill with light', {
    interface_style: 'Dither', print_pattern: 'Cells', dither_strength: .95, signal_color: 'Accent', corner_style: 'Subtle', material: 'PitchObsidian', accent_tint: .06, ...glass(.62, .3, .5, .36, .5, .5, .1) }, true),
  make(15, 'Cipher', { violet: '#ff5d6c', light: '#ffd0cd', cold: '#ffece8', deep: '#8f1c30', hot: '#ff9a7a' }, 'A dark room written in small signs', {
    interface_style: 'Dither', print_pattern: 'Glyphs', dither_strength: .95, signal_color: 'Accent', corner_style: 'Rounded', material: 'PureObsidian', accent_tint: .12, ...glass(.62, .3, .6, .38, .55, .5, .1) }, true),
  make(18, 'Newsprint', { violet: '#3b5bdb', light: '#c9d4ff', cold: '#ffffff', deep: '#22389a', hot: '#ff6a4d' }, 'Two inks on warm paper', {
    interface_style: 'Dither', settings_theme: 'Light', print_pattern: 'Dots', dither_strength: .8, signal_color: 'Accent', corner_style: 'Rounded', material: 'LightLiquidGlass', accent_tint: .12, ...glass(.3, .7, .5, .34, .4, .4, .1) }, true),
  make(16, 'Vesper', { violet: '#d9b26a', light: '#ffeac2', cold: '#fff8e6', deep: '#7a5a22', hot: '#e8916b' }, 'Dark and quiet, with one warm light', {
    interface_style: 'Focus', focus_tone: 'Neutral', focus_edges: 'Balanced', material: 'PureObsidian', signal_color: 'Accent', corner_style: 'Rounded', accent_tint: .04, ...glass(.5, .5, .46, .24, .4, .3, .1) }, true),
  make(17, 'Beacon', { violet: '#ffd60a', light: '#fff6b8', cold: '#ffffff', deep: '#7a6300', hot: '#ffb020' }, 'Solid black, firm edges, easy to read', {
    interface_style: 'Focus', focus_tone: 'Neutral', focus_edges: 'Crisp', material: 'PitchObsidian', signal_color: 'Accent', corner_style: 'Rounded', accent_tint: 0, ...glass(0, 1, .4, .8, .3, 0, 0) }, true),
]
/** The theme whose place has this number. */
export const themeAt = (tone: number) => THEMES.find(t => t.tone === tone)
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
  'glass_dispersion', 'dither_strength', 'signal_color', 'corner_style'] as const
/** The nearest print a build before 0.8 can draw: `DitherPattern::older` in the shell. */
const older = (p: DitherPattern): DitherPattern => p === 'Glyphs' ? 'Dots' : p === 'Cells' ? 'Bayer' : p
/** The print a saved look wears. One saved before 0.8 has only the older setting. */
export const printOf = (t: SavedTheme) => t.print_pattern ?? t.dither_pattern
/** The look on screen now, under a name. */
export const capture = (p: Prefs, name: string): SavedTheme =>
  ({ name, accent: { ...p.accent }, ...Object.fromEntries(FIELDS.map(key => [key, p[key]])), print_pattern: p.print_pattern, dither_pattern: older(p.print_pattern) }) as SavedTheme
export function wear(t: SavedTheme): Partial<Prefs> {
  const { name: _, dither_pattern: __, ...look } = t
  return { ...look, print_pattern: printOf(t), accent: { ...look.accent }, surface_overrides: false }
}
export const worn = (t: SavedTheme, p: Prefs, live: number) => !p.surface_overrides && ramp(t.accent).live === live && printOf(t) === p.print_pattern && FIELDS.every(key => near(t[key], p[key]))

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
export const PRINTS: DitherPattern[] = ['Dots', 'Bayer', 'Lines', 'Weave', 'Glyphs', 'Cells']
const CHOICES = {
  interface_style: ['Sable', 'Focus', 'Dither'],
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
    // A line from 0.7.0 names its print in the older setting only.
    const pattern = printOf(t)
    if (!PRINTS.includes(pattern)) return null
    const [hue, chroma, lightness] = t.accent
    return { ...Object.fromEntries(FIELDS.map(key => [key, t[key]])), print_pattern: pattern, dither_pattern: older(pattern), name: freeName(t.name, []), accent: { hue, chroma, lightness } } as SavedTheme
  } catch { return null }
}
