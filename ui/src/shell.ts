/** What the shell sends the page, what the page sends back, and the look arithmetic the two
 *  share (`crates/platform-win/src/preferences.rs`). */
import { hex, on, over, type Accent } from './accent'

export type Look = { inherit: boolean; material: string; glass_intensity: number; border_sheen: number; frost: number }
export type SurfaceKey = 'dock' | 'notch' | 'search' | 'popups'
export type Placement = { id: string; notch: boolean; search: boolean; drawer: boolean }
/** A display as the shell remembers it: by connector, then model, then the name people read. */
export type MonitorKey = { edid: string; path: string; name: string }
/** Which displays a surface is on. `Active` is the display holding the focused window. */
export type Screens = 'All' | 'Primary' | 'Active' | { Monitor: { key: MonitorKey } }
/** One connected display, placed in the unit square of the whole desktop. */
export type Display = {
  name: string; key: MonitorKey; primary: boolean; active: boolean
  x: number; y: number; w: number; h: number; aspect: number
}
/** The connected display a saved key names, by connector, then model, then name. An empty
 *  field never matches. -1 while that display is unplugged. */
export function displayOf(key: MonitorKey, displays: Display[]) {
  for (const field of ['path', 'edid', 'name'] as const) {
    const at = key[field] ? displays.findIndex(d => d.key[field] === key[field]) : -1
    if (at >= 0) return at
  }
  return -1
}
export type HotkeyPrefs = {
  search: string; shelf: string; dictate: string; ask: string
  capture_ocr: string; capture_screen: string; capture_region: string
  record_region: string; record_screen: string
}
export type HotkeyKey = keyof HotkeyPrefs
export const DEFAULT_HOTKEYS: HotkeyPrefs = {
  search: 'Alt+Space',
  shelf: 'Alt+`',
  dictate: 'Ctrl+Win',
  ask: 'Ctrl+Win+Shift',
  capture_ocr: 'Ctrl+Shift+2',
  capture_screen: 'Ctrl+Shift+3',
  capture_region: 'Ctrl+Shift+4',
  record_region: 'Ctrl+Shift+5',
  record_screen: 'Ctrl+Shift+6',
}
export type HotkeyStatus = {
  configured: string; active: string; fallback: boolean; chord: boolean
}
export type HotkeyCapture = {
  action: string; keys: string; done: boolean; cancelled: boolean; error: string | null
}
export const dockTools = ['dictate', 'capture', 'search', 'settings'] as const
export type DockSuite = Record<typeof dockTools[number], boolean>
export type WeatherSky = 'ClearDay' | 'ClearNight' | 'PartlyCloudy' | 'Cloudy' | 'Rain' | 'Storm' | 'Snow' | 'Fog'
export type Weather = { sky: WeatherSky; c: number; city: string }
export const harnesses = ['Claude', 'Codex', 'OpenCode', 'Kiro', 'Cursor'] as const
export const agentHosts = ['T3Code', 'WindowsTerminal', 'Orca', 'DesktopApp'] as const
export type Harness = typeof harnesses[number]
export type Host = typeof agentHosts[number]
export type AgentTools = {
  tools: { name: Harness | Host; cli: string | null; desktop: string | null; config: string | null }[]
  installed: Harness[]
  notice: [boolean, string] | null
  draft: Harness | null
  watching: boolean
}
export type ConnectorConfig = {
  id: string; name: string; preset: string | null; enabled: boolean
  transport: 'StreamableHttp' | 'LocalStdio'
  url: string; command: string; args: string[]
  access: 'DefaultPolicy' | 'ReadOnly' | 'ConfirmWrites' | 'Disabled'
  cached_tools: {name: string; description: string; read_only: boolean}[]
}
export type ConnectorJob = {id: string; message: string; error?: boolean; busy?: boolean}
export type Prefs = {
  connector_write_safety: 'ConfirmInNotch' | 'ReadOnlyOnly'
  connectors: ConnectorConfig[]
  monitor_agents: boolean
  agent_ear_priority: 'AttentionFirst' | 'AlwaysShow' | 'Off'
  agent_attention_style: 'AccentRail' | 'SoftTint' | 'Quiet'
  dock_agent_badges: boolean
  agent_attention_chime: boolean
  default_agent_harness: Harness
  default_agent_host: Host
  now_playing_side_ears: boolean
  notch_trigger: 'HoverAndClick' | 'ClickOnly'
  hover_open_delay: 'Natural' | 'Instant' | 'Deliberate'
  notch_scale: 'Balanced' | 'Compact' | 'Expansive'
  default_expanded_tab: 'Controls' | 'Shelf' | 'Agents' | 'RememberLast'
  icon_micro_animations: boolean
  animation_speed: 'Balanced' | 'Snappy' | 'Fluid'
  launcher_density: 'Comfortable' | 'Compact'
  dock_screens: Screens; notch_screens: Screens; search_screen: Screens; hide_on_fullscreen: boolean
  material: string; glass_intensity: number; border_sheen: number; frost: number
  surface_overrides: boolean; looks: Record<SurfaceKey, Look>; accent: Accent
  hover_tint: string; reduced_motion: boolean; fades: boolean
  dock_shape: string; dock_icon_size: string; dock_spacing: string; icon_style: string; running_indicator: string
  dock_suite: DockSuite; show_open_apps: boolean
  clock_format: 'Hour12' | 'Hour24'; clock_position: 'Right' | 'Left'
  measurement_system: 'Us' | 'Metric'; temperature_unit: 'Fahrenheit' | 'Celsius'
  show_weather: boolean; weather_location: string
  show_clock: boolean; launch_bounce: string; bottom_offset: number; magnification: number
  hover_reach: number; screen_edge: boolean; exit_smoothness: string; return_ms: number
  window_previews: boolean; preview_delay_ms: number; preview_size: string
  notch_style: string; voice_visual: string; animate_avatar: boolean; notch_peek: boolean
  show_recent: boolean; show_suggested: boolean; preview_pane: boolean; search_scope: string
  max_depth: number; everything: boolean; controls: Placement[]
  voice_stt_model: string; voice_ask_model: string; voice_web_search: boolean
  voice_speak_replies: boolean; voice_insert_mode: 'Paste' | 'CopyOnly'
  voice_cleanup_style: 'Raw' | 'Clean' | 'Concise' | 'Email' | 'Code'
  voice_live_preview: boolean
  voice_mode: 'Cloud' | 'Local'
  local_stt_engine: 'Whisper' | 'WindowsOffline' | 'LocalServer'
  local_whisper_model: WhisperModel
  local_stt_url: string
  local_stt_model: string
  local_llm_mode: 'Off' | 'LocalServer'
  local_llm_url: string
  local_llm_model: string
  screen_context_mode: 'Off' | 'AppAndTerms' | 'FullSnippet'
  screen_context_ocr_fallback: boolean
  screen_context_auto_style: boolean
  screen_context_excluded_apps: string[]
  hotkeys: HotkeyPrefs
}
export const motionRate = { Snappy: 1.4, Balanced: 1, Fluid: .72 }
export const notchScale = { Compact: .9, Balanced: 1, Expansive: 1.12 }
export const hoverDelay = { Instant: 60, Natural: 220, Deliberate: 420 }

export type WhisperModel = 'TinyEn' | 'BaseEn' | 'SmallEn' | 'LargeV3Turbo'
export function whisperAvailable(voice: VoiceStatus, model: WhisperModel) {
  return voice.library.some(e => e.asset === 'Runtime' && e.installed) &&
    voice.library.some(e => e.asset !== 'Runtime' && e.asset.Model === model && e.installed)
}
export type Asset = 'Runtime' | { Model: WhisperModel }
export type VoiceJob = {
  asset?: Asset; received?: number; total?: number; done?: boolean; error?: boolean
  stt?: boolean; url?: string; models?: string[]; message?: string
}
export type VoiceStatus = {
  library: {asset: Asset; name: string; bytes: number; installed: boolean}[]
  has_key: boolean; vellum_key_available: boolean
  has_deepgram_key: boolean; vellum_deepgram_key_available: boolean
  dictate_hotkey: string; ask_hotkey: string; writable: boolean
  notice: { ok: boolean; message: string } | null
}
export type SourceProbe = {
  available: boolean; path: string | null; total_entries: number; importable_entries: number
}
export type ImportStatus = {
  screencut: SourceProbe; vellum: SourceProbe; writable: boolean
  notice: { ok: boolean; message: string } | null
}
export type Material = {
  id: string; label: string; top: number; bottom: number; glass: boolean; light: boolean
  tint: [number, number]; floor: number; rim: [number, number]; specular: number; surface: number
}
export type Device = { id: string; name: string; default: boolean }
export type AppSound = { pid: number; name: string; volume: number; muted: boolean; active: boolean; device: string; icon?: string }
export type Monitor = { device: string; name: string; detail: string; primary: boolean; ddc: boolean; brightness: number | null; probe_ms: number }
export type Hardware = {
  outputs: Device[]; inputs: Device[]; volume: number | null; muted: boolean | null; mic_muted: boolean | null
  sessions: AppSound[]; monitors: Monitor[]; dark_apps: boolean; dark_windows: boolean; ipv4: string | null
  has_bluetooth: boolean; has_battery: boolean; has_wifi: boolean
  ethernet: { name: string; connected: boolean; speed: string } | null; armed: boolean
}
export type Control = { id: string; label: string; searchable: boolean; status: string | null }
export type ItemKind = 'App' | 'Folder' | 'Shortcut' | 'Spacer' | 'Widget'
/** One item of the Dock, in order. `style` is a spacer's: an empty gap or a drawn divider. */
export type Pin = { open_only?: boolean; name: string; id: string; windows?: number; kind?: ItemKind; style?: 'Gap' | 'Divider' | null }
/** A built-in the Dock can hold once, and whether it holds it now. */
export type BuiltIn = { id: string; name: string; present: boolean }
/** The items a small picture of the Dock draws: those with an icon of their own. */
export const tiles = (pins: Pin[]) => pins.filter(p => p.kind !== 'Spacer' && p.kind !== 'Widget')
export type Snapshot = {
  catalog: {config: ConnectorConfig; description: string; auth: string}[]
  has_token: Record<string, boolean>
  agents: AgentTools
  dock_shortcuts: BuiltIn[]; dock_widgets: BuiltIn[]; max_pins: number; displays: Display[]
  preferences: Prefs; folders: string[]; fixed_drives: string[]; roots: string[]; custom: string[]
  controls: Control[]; materials: Material[]; hardware: Hardware; voice: VoiceStatus; import?: ImportStatus
  glass: { active: number; available: boolean }
  everything_running: boolean; hotkey: string; hotkey_status?: Record<string, HotkeyStatus>; writable?: boolean
  weather: Weather | null; dock_pins: Pin[]; system_reduced: boolean; clock: string
}
export type Assets = { icons: Record<string, string>; wallpaper?: string | null }
export type Incoming = {
  connector_job?: ConnectorJob
  voice_job?: VoiceJob
  state?: Snapshot; assets?: Assets; meter?: number; hardware_result?: { ok: boolean }
  tab?: number; capture?: boolean; section?: string; exercise?: boolean; hotkey_capture?: HotkeyCapture
}
type Bridge = {
  postMessage: (m: object) => void
  addEventListener: (type: string, cb: (e: MessageEvent<Incoming>) => void) => void
}
export const web = (window as unknown as { chrome: { webview: Bridge } }).chrome.webview
export const send = (cmd: string, data: object = {}) => web.postMessage({ cmd, ...data })

export const SURFACE_NAMES: [SurfaceKey, string][] = [['dock', 'Dock'], ['notch', 'Top Notch'], ['search', 'Search'], ['popups', 'Popups']]

/** What a surface is drawn with: its own look when overrides are on and it has left the shared
 *  one, the shared look otherwise. */
export function lookOf(p: Prefs, surface: SurfaceKey): Look {
  const own = p.looks[surface]
  return p.surface_overrides && !own.inherit
    ? own
    : { inherit: false, material: p.material, glass_intensity: p.glass_intensity, border_sheen: p.border_sheen, frost: p.frost }
}
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
/** Opacity of a glass tint. More intensity shows more of the desktop, more frost shows less. */
export function tintAlpha(m: Material, intensity: number, frost: number) {
  if (!m.glass) return 1
  const base = m.tint[0] + (m.tint[1] - m.tint[0]) * clamp(intensity, 0, 1)
  return clamp(base + (clamp(frost, 0, 1) - 0.3) * 0.22, m.floor, 0.92)
}
/** A look as the CSS variables a sheet is painted from. */
export function sheet(materials: Material[], look: Look, accent: Accent) {
  const m = materials.find((x) => x.id === look.material) ?? materials[0]
  const alpha = tintAlpha(m, look.glass_intensity, look.frost)
  const sheen = 0.35 + look.border_sheen * 1.4444
  const [, line] = on(accent, m.surface)
  return {
    material: m, alpha, light: m.light, glass: m.glass,
    style: [
      `--top:${hex(m.top)}`, `--bottom:${hex(m.bottom)}`, `--alpha:${alpha.toFixed(3)}`,
      `--blur:${m.glass ? (8 + look.frost * 26).toFixed(1) : 0}px`,
      `--rim-top:${Math.min(1, m.rim[0] * sheen).toFixed(3)}`, `--rim-foot:${Math.min(1, m.rim[1] * sheen).toFixed(3)}`,
      `--spec:${(m.specular * sheen).toFixed(3)}`,
      `--ink:${m.light ? '#0a0a0d' : '#f4f4f6'}`, `--ink-2:${m.light ? '#3a3a44' : '#a6a6ae'}`,
      `--ink-rgb:${m.light ? '10 10 13' : '244 244 246'}`,
      `--line:${hex(line)}`,
    ].join(';'),
  }
}
/** The colour the eye sees where a look covers `backdrop`. */
export const seen = (m: Material, look: Look, backdrop: number) => over(m.top, backdrop, tintAlpha(m, look.glass_intensity, look.frost))

/** A device as people call it: `Speakers (Realtek USB Audio)` is `Speakers`. */
export const brief = (name: string) => name.replace(/\s*\([^)]*\)\s*$/, '') || name
/** The adapter a device belongs to: the part `brief` leaves out. */
export const adapter = (name: string) => /\(([^)]*)\)\s*$/.exec(name)?.[1] ?? ''

export function clockText(d = new Date(), format: Prefs['clock_format'] = 'Hour12') {
  const h = d.getHours(), mins = String(d.getMinutes()).padStart(2, '0')
  return format === 'Hour24' ? String(h).padStart(2, '0') + ':' + mins
    : (h % 12 || 12) + ':' + mins + (h < 12 ? ' AM' : ' PM')
}
export function temperature(c: number, unit: Prefs['temperature_unit']) {
  const us = unit === 'Fahrenheit'
  const value = us ? c * 1.8 + 32 : c
  return Math.sign(value) * Math.round(Math.abs(value)) + (us ? '°F' : '°C')
}
/** Call `tick` now and again at the top of every minute. Returns the stop function. */
export function everyMinute(tick: () => void) {
  let id = 0
  const arm = () => {
    tick()
    id = window.setTimeout(arm, 60000 - (Date.now() % 60000) + 20)
  }
  arm()
  return () => clearTimeout(id)
}
