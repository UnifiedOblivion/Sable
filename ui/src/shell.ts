/** What the shell sends the page, what the page sends back, and the look arithmetic the two
 *  share (`crates/platform-win/src/preferences.rs`). */
import { contrast, hex, on, over, ramp, type Accent } from './accent'
import type { Drawn } from './drawn.svelte'

export type Look = {
  inherit: boolean; material: string; glass_intensity: number; border_sheen: number; frost: number
  /** Accent carried by the sheet, colour of what shows through a glass, and depth of the shadow. */
  accent_tint: number; vibrancy: number; shadow_depth: number
}
export type CornerStyle = 'Rounded' | 'Subtle' | 'Capsule'
/** Corner radius of a control `h` tall: `CornerStyle::radius` in the shell, line for line. */
export function cornerRadius(style: CornerStyle, h: number) {
  const fit = (v: number, lo: number, hi: number) => Math.min(h / 2, Math.min(hi, Math.max(lo, v)))
  return style === 'Capsule' ? h / 2 : style === 'Subtle' ? fit(h * 0.17, 2.5, 6) : fit(h * 0.3, 4, 11)
}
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
  /** In the display's own units: all of it, its work area, and where that begins. */
  size: [number, number]; room: [number, number]; at: [number, number]
  /** Whether it carries the Dock and the Notch now. */
  dock?: boolean; notch?: boolean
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
  search: string; shelf: string; dictate: string; ask: string; edit: string
  capture_ocr: string; capture_screen: string; capture_region: string
  record_region: string; record_screen: string; circle: string; reach: string
}
export type HotkeyKey = keyof HotkeyPrefs
export const DEFAULT_HOTKEYS: HotkeyPrefs = {
  search: 'Alt+Space',
  shelf: 'Alt+`',
  dictate: 'Ctrl+Win',
  ask: 'Ctrl+Win+Shift',
  edit: 'Ctrl+Alt+E',
  capture_ocr: 'Ctrl+Shift+2',
  capture_screen: 'Ctrl+Shift+3',
  capture_region: 'Ctrl+Shift+4',
  record_region: 'Ctrl+Shift+5',
  record_screen: 'Ctrl+Shift+6',
  circle: 'Ctrl+Shift+1',
  reach: 'Alt+Shift+`',
}
export type HotkeyStatus = {
  configured: string; active: string; fallback: boolean; chord: boolean
}
export type HotkeyCapture = {
  action: string; keys: string; done: boolean; cancelled: boolean; error: string | null
}
export const dockTools = ['dictate', 'capture', 'search', 'settings'] as const
export type DockSuite = Record<typeof dockTools[number], boolean>
export type WeatherSky = 'ClearDay' | 'ClearNight' | 'PartlyCloudy' | 'PartlyCloudyNight' | 'Cloudy' | 'Rain' | 'Storm' | 'Snow' | 'Fog'
export type Weather = { sky: WeatherSky; c: number; city: string; metrics?: [string,string][] }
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
  t3_status?: string
  /** A live session was reported by another copy of Sable, so its hooks need setting up again. */
  outdated?: boolean
  /** A null state leaves the main light off while sub-agents continue. */
  sessions?: {id:string;harness:Harness;host:string;project:string;state:AgentState|null;title:string;model:string;provider:string;observed:boolean
    /** The worktree folder, when the session is not in the project folder itself. */
    worktree?:string
    /** The thread that delegated this one, when that thread is not listed. */
    parent?:string
    /** The step a working session is on, in a few words. Empty when unknown or switched off. */
    activity?:string
    children?:{id?:string;title:string;model:string;state:AgentState;activity?:string}[]}[]
}
export type AgentState = "Waiting"|"Working"|"Error"|"Completed"
export type ConnectorConfig = {
  id: string; name: string; preset: string | null; enabled: boolean
  transport: 'StreamableHttp' | 'LocalStdio'
  url: string; command: string; args: string[]
  access: 'DefaultPolicy' | 'ReadOnly' | 'ConfirmWrites' | 'Disabled'
  cached_tools: {name: string; description: string; read_only: boolean}[]
}
export type ConnectorJob = {id: string; message: string; error?: boolean; busy?: boolean}
export type Phrase = { spoken: string; written: string }
export type WordGroup = [category: string, terms: [written: string, forms: string[]][]]
export type CatalogModel = { id: string; name: string; pricing?: { prompt?: string; completion?: string }; voices?: string[] }
export const HUB_TOOLS = {
  Search: ['Search','suite2'], Dictate: ['Dictate','suite0'], Capture: ['Capture','suite1'],
  Ask: ['Ask','ask'], Circle: ['Circle','lasso'], ReadText: ['Copy text','textScan'],
  Settings: ['Settings','suite3'], Tray: ['Tray','tray'], Agents: ['Agents','agents']
} as const
/** The parts of the resting Notch line: name, its switch and its glyph. `notch_order` is the line from left to right. */
export const NOTCH_PARTS = {
  Date: ['Day and date','notch_date','calendar'], Clock: ['Clock','notch_clock','clock'],
  Sky: ['Weather icon','notch_sky','sun'], Temp: ['Temperature','notch_temp','thermometer']
} as const
export type NotchPart = keyof typeof NOTCH_PARTS
export const NOTCH_ORDER: NotchPart[] = ['Date','Clock','Sky','Temp']
export type HubAction = keyof typeof HUB_TOOLS
export const HUB_DEFAULTS: HubAction[] = ['Search','Dictate','Capture','Ask']
/** One favourite in the Notch Hub: a Sable tool, a Dock item by its id, a quick control or a countdown in minutes. */
export type HubItem = {Action: HubAction} | {Pin: string} | {Control: string} | {Timer: number}
/** The most favourites the Hub holds: two rows of four. */
export const HUB_MOST = 8
export const HUB_TIMERS = [5, 10, 15, 25, 45, 60]
export const hubKey = (item: HubItem) => JSON.stringify(item)
export const timerName = (minutes: number) => minutes % 60 ? minutes + ' min' : minutes / 60 + ' h timer'
/** A favourite's name as the Notch writes it under the tile. */
export const hubName = (item: HubItem, from?: {dock_pins: Pin[]; controls: Control[]}) => 'Action' in item ? HUB_TOOLS[item.Action][0]
  : 'Pin' in item ? from?.dock_pins.find(p => p.id === item.Pin)?.name ?? 'Unavailable'
  : 'Control' in item ? from?.controls.find(c => c.id === item.Control)?.label ?? item.Control
  : timerName(item.Timer)
export const SEARCH_GROUPS = [
  ['All','search'], ['Apps','tray'], ['Files','folder'], ['Actions','command'],
  ['Settings','controls'], ['Shelf','copy']
] as const
export type DitherPattern = 'Dots'|'Bayer'|'Lines'|'Weave'|'Glyphs'|'Cells'
/** The widget kinds and the faces each can wear, in the shell's order: `WidgetKind::faces`. */
export const WIDGET_FACES = {
  Clock: ['Digits', 'Dial', 'Flip', 'Points'], Weather: ['Scene', 'Hours', 'Gauge'], Calendar: ['Month', 'Week', 'Agenda'],
  Timer: ['Ring', 'Ticks', 'Points'], Media: ['Cover', 'Wave', 'Record'], System: ['Rings', 'Bars', 'Trace'],
  Battery: ['Cell', 'Ring', 'Ticks'], Storage: ['Bars', 'Rings', 'Map'], Agents: ['List', 'Grid'], Notes: ['List', 'Card']
} as const
export type WidgetKind = keyof typeof WIDGET_FACES
export const WIDGET_NAMES: Record<WidgetKind, string> = {
  Clock: 'Clock', Weather: 'Weather', Calendar: 'Calendar', Timer: 'Focus timer', Media: 'Now playing',
  System: 'System', Battery: 'Battery', Storage: 'Storage', Agents: 'Agents', Notes: 'Notes'
}
/** The kinds the Dock and the Hub have room for: `WidgetKind::on_dock` and `on_hub`. */
export const DOCK_WIDGETS: WidgetKind[] = ['Clock', 'Weather', 'Timer', 'Media', 'System', 'Battery']
export const HUB_WIDGETS: WidgetKind[] = ['Clock', 'Weather', 'Calendar', 'Timer', 'System', 'Battery', 'Storage', 'Notes']
export const HUB_WIDGETS_MOST = 3
export const DESK_WIDGETS_MOST = 16
/** How wide a card above the Dock is. */
export const CARD_WIDTH = 304
/** A widget on the desktop. `x` and `y` are shares of the room it can move in. A null face is the one its kind wears. */
export type DeskWidget = { id:number; kind:WidgetKind; size:'Small'|'Medium'|'Large'; face:number|null; screen:MonitorKey; x:number; y:number }
/** A whole look under a name: `SavedTheme` in the shell. */
export type SavedTheme = {
  name:string; interface_style:'Sable'|'Focus'|'Dither'; material:string; accent:Accent; accent_tint:number
  glass_intensity:number; frost:number; vibrancy:number; border_sheen:number; shadow_depth:number
  glass_lens:number; glass_dispersion:number; dither_strength:number; dither_pattern:DitherPattern
  /** The print it was saved with. `dither_pattern` holds the nearest one an older build knows. */
  print_pattern?:DitherPattern|null
  signal_color:'Spectrum'|'Accent'|'Pearl'; corner_style:CornerStyle
}
export const THEMES_MOST = 24
export type Prefs = {
  check_updates:boolean; settings_density:'Compact'|'Regular'|'Spacious'
  preview_layout:'Automatic'|'Expanded'|'Hidden';settings_theme:'System'|'Light'|'Dark'
  interface_style:'Sable'|'Focus'|'Dither'; focus_tone:'Neutral'|'Slate'|'Sand'
  dither_strength:number; glass_lens:number
  /** How far a glass rim splits its light into colour, and whether the highlight follows the pointer. */
  glass_dispersion:number; glass_follow_light:boolean
  dither_pattern:DitherPattern
  /** The print to read and to set. The shell keeps `dither_pattern` in step for older builds. */
  print_pattern:DitherPattern
  /** How one view gives way to the next on the desktop surfaces. */
  view_change:'Theme'|'Morph'|'Points'|'Fade'
  /** Settings text size as a percentage, 90 to 140, and whether changes are announced to a screen reader. */
  settings_text:number; announce:boolean
  /** Dock instruments in order, Hub widgets, and the widgets standing on the desktop. */
  dock_widgets:WidgetKind[]; hub_widgets:WidgetKind[]; desk_widgets:DeskWidget[]
  desk_widgets_locked:boolean; desk_widgets_hidden:boolean
  widget_faces:Partial<Record<WidgetKind,number>>; focus_goal_hours:number
  icon_motion:'Lively'|'Subtle'; companion:'Marten'|'Sphere'|'Sign'; notch_shoulder:'Natural'|'Tight'|'Broad'
  /** Large figures as lit points: as the interface style has them, never, or always. */
  numerals:'Theme'|'Standard'|'Matrix'
  saved_themes:SavedTheme[]
  signal_mode:'Matrix'|'Still'|'Classic'; signal_color:'Spectrum'|'Accent'|'Pearl'; signal_glow:number
  /** How far a voice light moves for the same speech. */
  signal_response:'Calm'|'Balanced'|'Lively'
  focus_edges:'Soft'|'Balanced'|'Crisp'; focus_icons:'Outline'|'Accent'|'Color'; focus_desktop:boolean
  widget_icons:'Theme'|'Color'|'Accent'|'Outline'
  inset_sidebar:boolean;settings_icons:boolean;tint_settings_icons:boolean;show_shortcut_hints:boolean;reduce_transparency:boolean
  follow_windows_motion:boolean;follow_windows_transparency:boolean
  increase_contrast: boolean; corner_style: CornerStyle; window_tinting: boolean
  accent_tint: number; vibrancy: number; shadow_depth: number
  dock_visibility: 'Always' | 'Smart' | 'Edge'
  notch_visibility: 'Always' | 'Edge' | 'Activity'
  dock_tracking_ms:number; dock_reveal_ms:number; dock_hide_ms:number
  notch_width: number; hover_ms: number; hover_lift: number; edge_ms: number; bounce_count: number
  speech_provider: 'Windows' | 'ElevenLabs' | 'OpenRouter'
  cue_palette:'Soft'|'Glass'|'Wood'|'Pulse'|'Studio'
  cue_agent_done:boolean; cue_agent_failed:boolean; cue_answer:boolean; cue_report:boolean; cue_timer:boolean; cue_acts:boolean
  cue_capture:boolean; cue_success:boolean; dictation_gesture:'DoubleTap'|'SingleTap'|'Hold'
  follow_focus:boolean; reply_seconds:number; deepgram_terms:boolean; smooth_pauses:boolean
  edge_band:number; edge_hide_ms:number; notch_response:number; notch_elasticity:number
  avatar_tempo:number; hover_close_ms:number; transcript_lines:number
  waveform_gain:number; show_word_count:boolean
  speech_speed: number; speech_volume: number; sound_volume: number
  eleven_voice: string; eleven_model: string; windows_voice: string
  router_voice: string; router_speech_model: string; voice_cleanup_model: string
  dictionary: Phrase[]; snippets: Phrase[]; built_in_words: Phrase[]
  review_edits: boolean
  cleanup_strength:'Light'|'Balanced'|'Thorough';spoken_lists:boolean
  automatic_styles:boolean;concise_coding:boolean;voice_polish:boolean;circle_while_dictating:boolean;desktop_actions:boolean
  indicator_intensity:number;default_style_apps:string[];style_instructions:Record<string,string>
  app_writing_styles: {app:string;style:Prefs['voice_cleanup_style']}[]
  connector_write_safety: 'ConfirmInNotch' | 'ReadOnlyOnly'
  connectors: ConnectorConfig[]
  monitor_agents: boolean
  monitor_t3: boolean
  agent_approvals: boolean
  agent_ear_priority: 'AttentionFirst' | 'AlwaysShow' | 'Off'
  agent_attention_style: 'SoftTint' | 'Quiet'
  dock_agent_badges: boolean
  agent_activity: boolean
  agent_rows: 'Comfortable' | 'Compact'
  agent_attention_chime: boolean
  default_agent_harness: Harness
  default_agent_host: Host
  now_playing_side_ears: boolean
  notch_trigger: 'HoverAndClick' | 'ClickOnly'
  hover_open_delay: 'Natural' | 'Instant' | 'Quick' | 'Patient' | 'Deliberate'
  notch_scale: keyof typeof notchScale
  side_notch_scale: keyof typeof sideScale
  side_notch_view: 'Live'|'Ask'|'Notes'|'Tools'
  side_notch_width: number; side_notch_rows: number
  side_notch_hover: boolean; side_notch_agents: boolean; side_notch_excerpts: boolean
  default_expanded_tab: 'Controls' | 'Shelf' | 'Agents' | 'Tray' | 'Hub' | 'RememberLast'
  hub_shortcuts: HubAction[]; hub_prefer_shortcuts: boolean
  /** The Hub's favourites in order, and whether the player sits above them while something plays. */
  hub_items: HubItem[]; hub_player_beside: boolean
  /** The Side Notch: on or off, its edge, when it shows, and where along the edge (0 top, 1 bottom). */
  side_notch: boolean; side_notch_edge: 'Left'|'Right'; side_notch_show: 'Always'|'Active'
  side_notch_place: number; side_notch_timers: boolean
  icon_micro_animations: boolean
  animation_speed: 'Balanced' | 'Snappy' | 'Fluid' | 'Swift' | 'Brisk' | 'Gentle' | 'Relaxed'
  launcher_density: 'Comfortable' | 'Compact'
  search_layout: 'Streamlined' | 'Classic'; search_compact: boolean
  preview_width:number; preview_icon_size:number; preview_intensity:number
  preview_light:'Icon'|'Accent'|'Neutral'|'Off'
  preview_rows:'Tinted'|'Rules'|'Plain'
  preview_paths:boolean; preview_pictures:boolean; keep_answers:boolean; answer_text_size:number; answer_excerpts:boolean
  /** Dictation history: whether text is kept, which takes keep a recording, and for how long. */
  keep_dictations:boolean; dictation_audio:'Off'|'Failed'|'All'; dictation_audio_keep:'Week'|'TwoWeeks'|'Month'|'Forever'
  search_type_labels: boolean
  search_file_details: boolean
  search_category: typeof SEARCH_GROUPS[number][0]; search_filters: boolean
  dock_screens: Screens; notch_screens: Screens; search_screen: Screens; hide_on_fullscreen: boolean; hide_windows_taskbar: boolean
  /** Folders that still reach File Explorer go to `Snapshot.file_manager`. */
  replace_explorer: boolean
  /** The recording controls stay out of sight until the pointer is at the top edge. */
  record_hover: boolean
  material: string; glass_intensity: number; border_sheen: number; frost: number
  surface_overrides: boolean; looks: Record<SurfaceKey, Look>; accent: Accent
  hover_tint: string; reduced_motion: boolean; balanced_motion: boolean; fades: boolean
  dock_shape: string; dock_icon_size: string; dock_spacing: string; icon_style: string; running_indicator: string
  /** The light an icon throws on the Dock under the pointer. */
  dock_hover_light: 'Glow' | 'Line' | 'Off'
  /** The Dither style's marks on the Dock: under a lit icon and at the foot of each instrument. */
  dither_accent: 'Fade' | 'Dots' | 'Off'
  dock_suite: DockSuite; show_open_apps: boolean
  clock_format: 'Hour12' | 'Hour24'; clock_position: 'Right' | 'Left'
  measurement_system: 'Us' | 'Metric'; temperature_unit: 'Fahrenheit' | 'Celsius'
  show_weather: boolean; weather_location: string
  weather_art: 'Theme'|'Halftone'|'Optical'; weather_hours: boolean; dock_press: boolean
  show_clock: boolean; dock_details: boolean; launch_bounce: string; bottom_offset: number; magnification: number
  dock_widget_style: 'Integrated' | 'Separate' | 'Compact' | 'Dial'
  dock_widget_hover: 'Off' | 'Highlight' | 'Detail'
  dock_widget_delay_ms: number
  notch_clock: boolean; notch_date: boolean; notch_timer: boolean
  notch_weather: 'Off' | 'Symbol' | 'Temperature'
  notch_sky: boolean; notch_temp: boolean; notch_order: NotchPart[]
  hover_curve: 'Dock' | 'Linear' | 'Smooth' | 'Steep'
  hover_reach: number; screen_edge: boolean; exit_smoothness: string; return_ms: number
  window_previews: boolean; preview_delay_ms: number; preview_private:boolean; preview_switch:'Brief'|'Instant'|'Full'; preview_size: string
  /** The window switcher that answers Alt+Tab. It shows no titles or pictures while `preview_private` is on, either. */
  switcher_enabled: boolean; switcher_layout: 'Grid'|'Strip'|'List'; switcher_size: 'Compact'|'Standard'|'Large'
  switcher_scope: 'All'|'Display'; switcher_minimized: boolean; switcher_private: boolean; switcher_delay_ms: number
  switcher_grouped: boolean
  tray_favorites: string[]; tray_hidden: string[]
  files_filters: string[]
  edge_light: 'Off'|'Subtle'|'Vivid'
  notch_style: string; visualizer: string; animate_avatar: boolean; notch_peek: boolean
  show_recent: boolean; show_suggested: boolean; preview_pane: boolean; search_scope: string
  max_depth: number; everything: boolean; controls: Placement[]
  voice_stt_model: string; voice_ask_model: string; voice_vision_model: string
  voice_web_access: 'Automatic' | 'WhenAsked' | 'Off'; voice_research_model: string
  ask_model_acts: Consent; ask_inside_apps: Consent
  ask_private_hosts: boolean; ask_acts: boolean; ask_song_search: boolean
  voice_speak_replies: boolean; voice_insert_mode: 'Paste' | 'CopyOnly'
  voice_cleanup_style: 'Raw' | 'Clean' | 'Concise' | 'Email' | 'Code' | 'ConciseCode' | 'Notes' | 'Formal' | 'Casual'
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
  voice_send_names: boolean; voice_live_router: boolean
  hotkeys: HotkeyPrefs
}
export const motionRate = { Swift:1.7,Snappy: 1.4, Brisk:1.18,Balanced: 1,Gentle:.86, Fluid: .72,Relaxed:.58 }
export const tempo = { Swift:175, Snappy:215, Brisk:275, Balanced:340, Gentle:410, Fluid:505, Relaxed:590 }
export const notchScale = { Small:.82,Compact: .9, Balanced: 1, Expansive: 1.12,Large:1.24,Wide:1.36 }
export const sideScale = {...notchScale,ExtraLarge:1.6,Max:1.9}
export const hoverDelay = { Instant: 60, Quick:130,Natural: 220, Deliberate: 420,Patient:700 }

export type WhisperModel = 'TinyEn' | 'BaseEn' | 'SmallEn' | 'LargeV3Turbo' | 'ParakeetV3'
export function whisperAvailable(voice: VoiceStatus, model: WhisperModel) {
  // Parakeet counts as installed only with its program beside it.
  return (model === 'ParakeetV3' || voice.library.some(e => e.asset === 'Runtime' && e.installed)) &&
    voice.library.some(e => e.asset !== 'Runtime' && e.asset.Model === model && e.installed)
}
export type Asset = 'Runtime' | { Model: WhisperModel }
export type VoiceJob = {
  kind?: 'text' | 'transcription' | 'vision' | 'speech'; catalog?: CatalogModel[]
  asset?: Asset; received?: number; total?: number; done?: boolean; error?: boolean
  stt?: boolean; url?: string; models?: string[]; message?: string
}
export type VoiceStatus = {
  writing_apps?: Record<string,string>
  suggestions?: Record<string,Prefs['voice_cleanup_style']>
  word_groups: WordGroup[]
  library: {asset: Asset; name: string; bytes: number; installed: boolean}[]
  has_key: boolean; vellum_key_available: boolean; has_eleven_key: boolean; windows_voices: string[]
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
  tint: [number, number]; curve: number; floor: number; rim: [number, number]; specular: number; surface: number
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
export type UpdateInfo = {current:string;checked:number|null;busy:boolean;error:string|null;ready:boolean;progress:number;waits:boolean;available:{tag:string;notes:string;size:number}|null}
export type NotebookEntry={id:number;body:string;due:number;alarm:boolean;done:boolean;timer_ms?:number}
export type Turn={id:number;at:number;question:string;answer:string;starred:boolean;parent:number|null;partial:boolean}
/** One dictation in Dictation history: what was heard, what was written, and where it went. */
export type Take={
  id:number;at:number;dur_ms:number;status:'Inserted'|'Copied'|'Failed'|'Recovered'|'Saved'
  /** Why it was copied and not inserted, or what went wrong. */
  note:string;raw:string;text:string;style:string;engine:string;app:string;words:number
  /** Bytes of its recording on disk. Zero when there is none. */
  audio:number
}
/** What a delete would take, for each age the Delete sheet offers. */
export type TakeCounts=Record<'All'|'Week'|'TwoWeeks'|'Month',{entries:number;recordings:number;bytes:number}>
export type Dictations={
  rows?:Take[];total?:number;failed?:number;matching?:number;more?:boolean;counts?:TakeCounts
  /** The entry being transcribed again, and the one playing. */
  retrying?:number|null;playing?:number|null;message?:string
}
/** What a person said when they were asked once. */
export type Consent = 'Unasked' | 'Allowed' | 'Refused'
/** One act Ask was asked for: how it ended, and what left this PC for it. `host/src/steps.rs` has the same names. */
export type Deed = {
  at: number; says: string
  how: 'done' | 'unseen' | 'failed' | 'stopped' | 'declined'
  sent: 'nothing' | 'voice' | 'words' | 'controls' | 'picture'
  /** What was searched for went to Apple's music search as well. */
  apple?: boolean
}
export type Activity = { today:string; days:Record<string,number>; sessionOnly:boolean; unsaved:boolean }
export type Snapshot = {
  activity:Activity
  dock_motion_defaults:Partial<Prefs>
  search_depths:Record<string, number>
  notebook?:NotebookEntry[]
  /** What Ask did, the newest first. */
  deeds?:Deed[]
  update:UpdateInfo
  catalog: {config: ConnectorConfig; description: string; auth: string}[]
  has_token: Record<string, boolean>
  agents: AgentTools
  dock_shortcuts: BuiltIn[]; dock_widgets: BuiltIn[]; max_pins: number; displays: Display[]
  preferences: Prefs; folders: string[]; fixed_drives: string[]; roots: string[]; custom: string[]
  /** The letters of the drives Sable leaves alone. */
  left_alone?: string[]
  controls: Control[]; materials: Material[]; hardware: Hardware; voice: VoiceStatus; import?: ImportStatus
  glass: { active: number; available: boolean; tunable?: boolean }
  /** Whether Sable can take Alt+Tab. When it cannot, Windows keeps it. */
  switcher_available?: boolean
  tray_names?: string[]
  tray_revision?: number
  tray_unavailable?: boolean
  everything_running: boolean; hotkey: string; hotkey_status?: Record<string, HotkeyStatus>; writable?: boolean
  /** Windows starts this copy of Sable at sign-in. */
  start_at_sign_in?: boolean
  /** What Windows calls the program it opens folders with, and whether Sable can tell when a window
      of it has come. Nothing when that is File Explorer. */
  file_manager?: { name: string; follows: boolean } | null
  /** Sable as the program Windows opens folders with. Nothing until the page of Files has asked. */
  folder_opening?: FolderOpening | null
  /** For the gallery, on every page: folders open in Sable, and new captures go into the `Data` of a portable copy. */
  capture_files?: boolean
  capture_portable?: boolean
  files?: FilesPage | null
  player?: {title: string; artist: string; playing: boolean}
  weather: Weather | null; dock_pins: Pin[]; system_reduced: boolean; system_opaque:boolean; clock: string
}
export type FolderOpening = {
  on: boolean
  /** The change is on its way through Windows. */
  busy: boolean
  /** Why this copy of Sable cannot open folders. */
  why_not?: string | null
  /** What went wrong the last time. */
  trouble?: string | null
  /** Part of what Sable had set has gone. */
  repair: boolean
  /** Nobody uninstalls this copy of Sable: its folder is deleted. */
  portable: boolean
  /** Sable runs as administrator, where it opens no window of Files. */
  elevated?: boolean
  /** What opens each kind of place now. No name is File Explorer. */
  who: { what: string; name?: string | null }[]
}
/** What was chosen for the windows of Files, by the names it is kept under. */
export type FilesChoices = {
  start: 'home' | 'this_pc'; tabs: boolean; ready: boolean; restore: boolean
  rows: 'low' | 'middle' | 'high'; view: 'details' | 'small' | 'medium' | 'large'; group: 'none' | 'type' | 'date' | 'size'
  hidden: boolean; system: boolean; endings: boolean; windows_icons: boolean
  pictures: boolean; network: boolean
}
/** The page of Files. Nothing of it is read while another page is open. */
export type FilesPage = {
  choices: FilesChoices
  /** How the file with the choices was found. `copied`: it was damaged, and the last good copy stands in. */
  found: 'whole' | 'copied' | 'lost' | 'held'
  /** The last choice could be written down. */
  kept: boolean
  /** Nothing until every drive has answered, or had its time. One that did not goes by its letter.
   *  `apart` is there and left alone, so nothing more is known of it. `needed`: Windows or Sable is on it. */
  drives?: { id: string; name?: string | null; kind: 'fixed' | 'removable' | 'network' | 'apart' | 'away'; never: boolean; needed: boolean }[] | null
  /** Drives that are left alone whatever is chosen here. */
  alone: string[]
  /** `damaged` is not an empty list. What is still known of it holds until it is made again. */
  list: 'asked' | 'known' | 'damaged' | 'nobody'
  /** The engine's own list was damaged too, and it changes nothing at all until then. */
  stopped: boolean
  /** The last change could not be kept. */
  refused: boolean
  /** Who is left out of the menu, because it hung or ended the process. */
  out: { id: string; name: string; file: string }[]
}
/** A screenshot or a recording on this PC. `at` is when it was made and `title` is its file name. A size or a length nobody knows is 0. */
export type Capture = { id: string; kind: 'Shot' | 'Clip'; at: number; title: string; w: number; h: number; dur_ms: number }
/** What the gallery is sent (`webview_settings/gallery.rs`). These are told apart by `type`, where the rest of
 *  `Incoming` goes by which key is there: `capture` was taken by the pictures the shell makes of this window. */
export type CaptureList = {
  type: 'captures'; request: number
  /** From `offset` on, counted from the newest. `total` is all there are. */
  rows: Capture[]; offset?: number; total: number
  folder: string; custom: boolean; error?: string
}
/** Something was taken, changed or deleted. It comes once, and again only after the list has been asked for. */
export type CapturesChanged = { type: 'captures_changed' }
export type CaptureReply = {
  type: 'capture'; id: string
  action: 'thumb' | 'preview' | 'open' | 'reveal' | 'choose' | 'reset' | 'folder' | 'play' | 'detail' | 'stop' | 'copy' | 'edit'
  /** The picture, or the first frame of a recording. Without it and without an error there is none to be had. */
  image?: string
  /** Where a recording is played from, or a screenshot is read in full, until it is stopped. */
  src?: string
  error?: string
  /** With an error: whether the file is not there any more. Otherwise the shell was busy or could not do it, and may another time. */
  gone?: boolean
  /** After a new folder was set. A picker that was closed sends neither of these nor an error. */
  folder?: string; custom?: boolean
}
export type Assets = { icons: Record<string, string>; wallpaper?: string | null }
export type MemoryEntry = {id:number;body:string;topics:string;enabled:boolean;cloud:boolean;automatic:boolean}
export type MemoryState = {
  available:boolean;paused:boolean;cloud_default:boolean;learn:'Manual'|'Suggest'|'Repeated'
  rows:MemoryEntry[];pending:{key:string;body:string}[];dismissed:number;draft?:string
  message?:string;error?:string
}
export type Incoming = {
  signal_frames?: [string, number, string][]
  /** A picture of a widget the page asked for, or null where it could not be drawn. */
  widget_picture?: {key: string; url: string|null} & Omit<Drawn,'url'>
  /** From the Settings window itself: it fills the display, so its sizing edges are off. */
  window?: {maximized: boolean}
  memory?:MemoryState
  notebook_saved?:boolean
  reader?:{rows?:Turn[];message?:string}
  dictations?:Dictations
  update?:UpdateInfo
  phrase_result?: {id:number;text:string}
  connector_job?: ConnectorJob
  voice_job?: VoiceJob
  state?: Snapshot; assets?: Assets; meter?: number; hardware_result?: { ok: boolean }
  tab?: number; item?: number|null; capture?: boolean; overview?: boolean; section?: string; exercise?: boolean; hotkey_capture?: HotkeyCapture
}
type Bridge = {
  postMessage: (m: object) => void
  addEventListener: (type: string, cb: (e: MessageEvent<Incoming>) => void) => void
  removeEventListener: (type: string, cb: (e: MessageEvent<Incoming>) => void) => void
}
export const web = (window as unknown as { chrome: { webview: Bridge } }).chrome.webview
export const send = (cmd: string, data: object = {}) => web.postMessage({ cmd, ...data })

export const SURFACE_NAMES: [SurfaceKey, string][] = [['dock', 'Dock'], ['notch', 'Notch'], ['search', 'Search'], ['popups', 'Popups']]

/** What a surface is drawn with: its own look when overrides are on and it has left the shared
 *  one, the shared look otherwise. */
export function lookOf(p: Prefs, surface: SurfaceKey): Look {
  const own = p.looks[surface]
  const selected = p.surface_overrides && !own.inherit ? own : sharedLook(p)
  return p.reduce_transparency && selected.material.includes('Glass') ? {...selected,material:'Graphite'} : selected
}
/** The shared look as one value. */
export const sharedLook = (p: Prefs, material = p.material): Look => ({
  inherit: false, material, glass_intensity: p.glass_intensity, border_sheen: p.border_sheen, frost: p.frost,
  accent_tint: p.accent_tint, vibrancy: p.vibrancy, shadow_depth: p.shadow_depth,
})
/** The three glass characters, as the sliders they set. */
export const GLASS_CHARACTERS = {
  Clear: { glass_intensity: .9, frost: .1, vibrancy: .72 },
  Balanced: { glass_intensity: .62, frost: .3, vibrancy: .6 },
  Frosted: { glass_intensity: .3, frost: .82, vibrancy: .44 },
} as const
export type GlassCharacter = keyof typeof GLASS_CHARACTERS | 'Custom'
/** Which character a look's sliders spell, or Custom when they have been moved by hand. */
export function characterOf(look: Pick<Look, 'glass_intensity' | 'frost' | 'vibrancy'>): GlassCharacter {
  const near = (a: number, b: number) => Math.abs(a - b) < .006
  for (const [name, c] of Object.entries(GLASS_CHARACTERS))
    if (near(look.glass_intensity, c.glass_intensity) && near(look.frost, c.frost) && near(look.vibrancy, c.vibrancy)) return name as GlassCharacter
  return 'Custom'
}
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
/** What the compositor does to the desktop behind a sheet: see `dim` and `tone`. */
export type Behind = { dim: [number, number]; tone: [number, number, number] }
/** A colour as a glass's compositor leaves it: `Palette::seen` in the shell. */
function behind(colour: number, { dim: [cap, fall], tone: [amplitude, exponent, offset] }: Behind) {
  const ch = [16, 8, 0].map(shift => (colour >> shift & 255) / 255)
  const y = ch.reduce((sum, v, i) => sum + v ** 2.2 * [.2126, .7152, .0722][i], 0)
  const gain = y > 0 ? Math.min(1, cap * y ** -fall) : 1
  return ch.reduce((out, v) => out << 8 | Math.round(clamp(amplitude * (v * gain) ** exponent + offset, 0, 1) * 255), 0)
}
/** A sheet's fill once it carries the accent, and what the compositor does to the desktop under
 *  it: `Palette::accented` and `Palette::carry` in the shell. A solid takes a little. A glass
 *  takes more, and narrows the desktop until its ink still clears 4.5:1 on any of them. */
export function tinted(m: Material, alpha: number, tint: number, accent: Accent) {
  const amount = clamp(tint, 0, 1)
  const t = m.light ? amount : amount * amount, live = ramp(accent).live
  const back: Behind = { dim: dim(m, alpha), tone: tone(m, alpha) }
  if (!m.glass) return t <= 0 ? { top: m.top, bottom: m.bottom, alpha, back }
    : { top: over(live, m.top, t * .16), bottom: over(live, m.bottom, t * .1), alpha, back }
  const colour = t <= 0 ? m.top : over(live, m.top, t * (m.light ? .2 : .34))
  const ink = m.light ? 0x0a0a0d : 0xffffff, worst = m.light ? 0 : 0xffffff
  while (contrast(ink, over(colour, behind(worst, back), alpha)) < 4.5) {
    if (m.light && back.tone[2] < 1) { back.tone[2] = Math.min(back.tone[2] + .01, 1); back.tone[0] = Math.min(back.tone[0], 1 - back.tone[2]) }
    else if (!m.light && back.dim[0] > 0) back.dim[0] = Math.max(back.dim[0] - .01, 0)
    else if (alpha < .94) alpha += .01
    else break
  }
  return { top: colour, bottom: t <= 0 ? m.bottom : colour, alpha, back }
}
/** Opacity of a glass tint. More intensity shows more of the desktop, more frost shows less. */
export function tintAlpha(m: Material, intensity: number, frost: number) {
  if (!m.glass) return 1
  const base = m.tint[0] + (m.tint[1] - m.tint[0]) * clamp(intensity, 0, 1) ** (m.curve ?? 1)
  return clamp(base + (clamp(frost, 0, 1) - 0.3) * 0.22, m.floor, 0.92)
}
/** How a dark glass dims the desktop behind it: a place of luminance `y` keeps `cap * y ** -fall`
 *  of its light and never more than all of it, so only what is bright gives way. Mirrors
 *  `Material::dim` in the shell. */
export function dim(m: Material, alpha: number): [number, number] {
  const [most, fall] = m.id === 'LiquidGlass' ? [.365, .38] : m.id === 'DarkLiquidGlass' ? [.28, .32] : [1, 0]
  if (!fall) return [1, 0]
  return [clamp((most - (m.top & 255) / 255 * alpha) / Math.max(1 - alpha, .01), .05, 1), fall]
}
/** How a pale glass lifts the desktop behind it: each channel becomes
 *  `amplitude * v ** exponent + offset`. Mirrors `Material::tone` in the shell. */
export function tone(m: Material, alpha: number): [number, number, number] {
  if (m.id !== 'LightLiquidGlass') return [1, 1, 0]
  const lift = clamp((.48 - .973 * alpha) / Math.max(1 - alpha, .01), 0, 1)
  return [1 - lift, 1 - .2 * clamp((.49 - alpha) / .39, 0, 1), lift]
}
/** A look as the CSS variables a sheet is painted from. */
export function sheet(materials: Material[], look: Look, accent: Accent, firm = false, search = false) {
  const m = materials.find((x) => x.id === look.material) ?? materials[0]
  const fill = tinted(m, tintAlpha(m, look.glass_intensity, look.frost), look.accent_tint ?? 0, accent)
  // Match Palette::reading_surface and secondary_ink in the native renderer.
  const base = firm && m.glass ? Math.max(fill.alpha, .84) : fill.alpha
  const alpha = search && m.glass && !m.light ? base + (1 - base) * .54 : base
  const secondary = (search && m.glass) || firm ? (m.light ? '#1b1b23' : '#dcdce4') : (m.light ? '#3a3a44' : '#a6a6ae')
  const sheen = 0.35 + look.border_sheen * 1.4444
  const [, line] = on(accent, m.surface)
  // Mirror Look::saturation so the slider previews the desktop material.
  const v = clamp(look.vibrancy ?? .6, 0, 1)
  const saturation = !m.glass ? 1 : m.light ? .5 + 1.5 * v : 2 * v ** .85
  // The compositor's own blur, then what frost past the default adds to it.
  const blur = 13 + Math.max(0, (clamp(look.frost, 0, 1) - .3) / .7) * 21
  return {
    material: m, alpha, light: m.light, glass: m.glass, contrast: firm, back: fill.back,
    style: [
      `--top:${hex(fill.top)}`, `--bottom:${hex(fill.bottom)}`, `--alpha:${alpha.toFixed(3)}`,
      `--blur:${m.glass ? blur.toFixed(1) : 0}px`,
      // Clear glass has a little body of its own, or it is a hole over a black desktop.
      `--body:${m.id === 'LiquidGlass' ? .03 : 0}`,
      `--sat:${saturation.toFixed(3)}`,
      `--cast:${(clamp(look.shadow_depth ?? .5, 0, 1) * 2).toFixed(3)}`,
      `--rim-top:${Math.min(1, m.rim[0] * sheen).toFixed(3)}`, `--rim-foot:${Math.min(1, m.rim[1] * sheen).toFixed(3)}`,
      `--spec:${(m.specular * Math.min(sheen, 1.5)).toFixed(3)}`,
      `--ink:${m.light ? '#0a0a0d' : '#f4f4f6'}`, `--ink-2:${secondary}`,
      `--ink-rgb:${m.light ? '10 10 13' : '244 244 246'}`,
      `--line:${hex(line)}`,
    ].join(';'),
  }
}
/** The colour the eye sees where a look covers `backdrop`. */
export const seen = (m: Material, look: Look, backdrop: number) => {
  const alpha = tintAlpha(m, look.glass_intensity, look.frost)
  return over(m.top, behind(backdrop, { dim: dim(m, alpha), tone: tone(m, alpha) }), alpha)
}

/** Put text on the clipboard. The page has no web address, so the browser's clipboard interface
 *  is closed to it and the older command does the work. */
export function copyText(text: string) {
  const area = document.createElement('textarea'), back = document.activeElement
  area.value = text
  area.style.cssText = 'position:fixed;opacity:0;pointer-events:none'
  document.body.append(area)
  area.select()
  const done = document.execCommand('copy')
  area.remove()
  if (back instanceof HTMLElement) back.focus({ preventScroll: true })
  return done
}

/** A device as people call it: `Speakers (Realtek USB Audio)` is `Speakers`. */
export const brief = (name: string) => name.replace(/\s*\([^)]*\)\s*$/, '') || name
/** The adapter a device belongs to: the part `brief` leaves out. */
export const adapter = (name: string) => /\(([^)]*)\)\s*$/.exec(name)?.[1] ?? ''

export function clockText(d = new Date(), format: Prefs['clock_format'] = 'Hour12') {
  const h = d.getHours(), mins = String(d.getMinutes()).padStart(2, '0')
  return format === 'Hour24' ? String(h).padStart(2, '0') + ':' + mins
    : (h % 12 || 12) + ':' + mins + (h < 12 ? ' AM' : ' PM')
}
export function countdownText(entry: NotebookEntry, now: number) {
  const left = Math.ceil(Math.max(0, Math.min(entry.due - now, entry.timer_ms ?? 0)) / 1000)
  const parts = [Math.floor(left / 60) % 60, left % 60]
  if ((entry.timer_ms ?? 0) >= 3600000) parts.unshift(Math.floor(left / 3600))
  return parts.map(n => String(n).padStart(2, '0')).join(':')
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
