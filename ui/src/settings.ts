/** What every settings page shares: the state it reads, the one way to change it, and the map of
 *  pages and chapters that navigation and search both follow. */
import { getContext, setContext } from 'svelte'
import type { Prefs, Snapshot } from './shell'
import { THEMES } from './themes'

export type Patch = Partial<Prefs> & { search_roots?: string[] }
export type Find = [page: number, id: string, label: string, words: string]
export type Settings = {
  readonly prefs: Prefs
  readonly snapshot: Snapshot
  /** The id of the row a search has just opened, while its ring is on. */
  readonly found: string
  /** Nothing should move, by choice or because Windows says so. */
  readonly still: boolean
  /** This window is on a pale page. */
  readonly light: boolean
  /** Glass is drawn solid, by choice or because Windows says so. */
  readonly opaque: boolean
  /** What the pictures of widgets depend on, as one text: `describe` in drawn.svelte.ts. */
  readonly look: string
  readonly icons: Record<string, string>
  readonly time: string
  readonly shortDate: string
  change: (patch: Patch) => void
  jump: (page: number, id: string) => void
  /** Show a state on the stage. */
  show: (surface: string, scene: string) => void
  /** Tell a screen reader what has just happened. `trouble` interrupts. */
  say: (text: string, trouble?: boolean) => void
}
const KEY = Symbol('settings')
export const provideSettings = (s: Settings) => setContext(KEY, s)
export const settings = () => getContext<Settings>(KEY)

/** A choice, its label and, where the label is only a figure, the name shown as its tooltip. */
export type Item = [value: string, label: string, hint?: string]
export const options = (items: Item[]) => items.map(([value, label, hint]) => ({ value, label, hint }))
export const percent = (v: number) => Math.round(v * 100)
export const pct = (v: number) => v + '%'
export const ms = (v: number) => v + ' ms'
export const px = (v: number) => v + ' px'

/** `before` is what the page was called, for whoever still searches for that. */
export type Page = { title: string; icon: string; surface: string; before?: string }
/** The page numbers are the shell's. Their order on screen is `GROUPS`. */
export const PAGES: Page[] = [
  { title: 'Appearance', icon: 'appearance', surface: 'all' },
  { title: 'Dock', icon: 'dock', surface: 'dock' },
  { title: 'Notch', icon: 'notch', surface: 'notch', before: 'top notch' },
  { title: 'Search & Scope', icon: 'search', surface: 'search' },
  { title: 'Voice & Assistant', icon: 'wave', surface: 'notch' },
  { title: 'Hardware & Controls', icon: 'control', surface: 'all' },
  { title: 'Control Visibility', icon: 'eye', surface: 'notch' },
  { title: 'Agents', icon: 'agents', surface: 'all' },
  { title: 'Connectors', icon: 'connectors', surface: 'notch' },
  { title: 'General & Updates', icon: 'updates', surface: 'all' },
  { title: 'Notes & Alerts', icon: 'notes', surface: 'all' },
  { title: 'Ask history', icon: 'history', surface: 'all' },
  { title: 'Memory', icon: 'memory', surface: 'all' },
  { title: 'Dictation history', icon: 'dictation', surface: 'all' },
  { title: 'Side Notch', icon: 'side', surface: 'side' },
  { title: 'Widgets', icon: 'grid', surface: 'dock' },
  { title: 'Ask', icon: 'sparkle', surface: 'all', before: 'what ask may do' },
  { title: 'Files', icon: 'folder', surface: 'all', before: 'file manager explorer' },
  { title: 'Captures', icon: 'camera', surface: 'all', before: 'screenshots recordings screen capture gallery media' },
]
export const SIDE = 14, WIDGETS = 15, ASK = 16, FILES = 17, CAPTURES = 18
export const GROUPS = [
  { name: 'Desktop', pages: [0, 1, 2, SIDE, WIDGETS, 3, FILES] },
  { name: 'Voice', pages: [4, ASK, 13, 11, 12] },
  { name: 'Work', pages: [7, 8, 10, CAPTURES] },
  { name: 'System', pages: [5, 6, 9] },
]
export const ORDER = GROUPS.flatMap(g => g.pages)

/** A long page in chapters. `ids` are the rows a chapter holds, for search to open the right one.
 *  The first chapter takes any row that is not named. */
export type Chapter = { name: string; icon: string; ids: string[] }
export const CHAPTERS: Record<number, Chapter[]> = {
  0: [
    { name: 'Themes', icon: 'sparkle', ids: [] },
    { name: 'Material', icon: 'layers', ids: ['material', 'glass', 'glass_character', 'glass_lens', 'glass_dispersion', 'glass_follow_light', 'glass_intensity', 'frost', 'vibrancy', 'accent_tint', 'border_sheen', 'shadow_depth', 'overrides'] },
    { name: 'Color', icon: 'drop', ids: ['accent'] },
    { name: 'Details', icon: 'controls', ids: ['corner_style', 'numerals', 'companion', 'widget_icons', 'signal_mode', 'signal_color', 'signal_glow', 'signal_response'] },
    { name: 'Motion', icon: 'motion', ids: ['icon_micro_animations', 'icon_motion', 'view_change', 'animation_speed', 'fades', 'reduced_motion'] },
  ],
  1: [
    { name: 'Layout', icon: 'dock', ids: [] },
    { name: 'Icons', icon: 'app', ids: ['icon_style', 'dock_icon_size', 'dock_spacing', 'running_indicator', 'indicator_intensity', 'dock_hover_light', 'dither_accent', 'hover_tint'] },
    { name: 'Motion', icon: 'motion', ids: ['dock_motion', 'hover_curve', 'magnification', 'hover_reach', 'hover_lift', 'dock_tracking_ms', 'hover_ms', 'exit_smoothness', 'return_ms', 'launch_bounce', 'bounce_count', 'dock_press'] },
    { name: 'Items', icon: 'tray', ids: ['pins', 'dock_suite', 'show_open_apps', 'tool-dictate', 'tool-capture', 'tool-search', 'tool-settings'] },
    { name: 'Clock & weather', icon: 'sun', ids: ['dock_widget_style', 'dock_details', 'dock_widget_hover', 'dock_widget_delay_ms', 'show_clock', 'clock_format', 'clock_position', 'show_weather', 'weather_art', 'weather_hours', 'weather_location', 'measurement_system', 'temperature_unit'] },
    { name: 'Previews', icon: 'layers', ids: ['window_previews', 'preview_delay_ms', 'preview_switch', 'preview_size', 'preview_private',
      'switcher_enabled', 'switcher_layout', 'switcher_size', 'switcher_scope', 'switcher_minimized', 'switcher_grouped', 'switcher_private', 'switcher_delay_ms'] },
  ],
  2: [
    { name: 'Layout', icon: 'notch', ids: [] },
    { name: 'Resting line', icon: 'clock', ids: ['notch_order', 'notch_clock', 'notch_date', 'notch_sky', 'notch_temp', 'notch_timer', 'notch_weather', 'now_playing_side_ears'] },
    { name: 'Hub', icon: 'grid', ids: ['default_expanded_tab', 'hub_shortcuts', 'hub_player_beside', 'hub_prefer_shortcuts', 'tray_apps'] },
    { name: 'Voice', icon: 'wave', ids: ['visualizer', 'edge_light', 'states', 'animate_avatar', 'avatar_tempo'] },
    { name: 'Motion', icon: 'motion', ids: ['notch_response', 'notch_elasticity', 'edge_ms', 'edge_hide_ms', 'hover_close_ms', 'notch_peek'] },
  ],
  3: [
    { name: 'Bar', icon: 'search', ids: [] },
    { name: 'Results', icon: 'sections', ids: ['show_suggested', 'show_recent', 'search_type_labels', 'search_file_details'] },
    { name: 'Preview', icon: 'eye', ids: ['preview_pane', 'preview_width', 'preview_icon_size', 'preview_light', 'preview_intensity', 'preview_rows', 'preview_paths', 'preview_pictures'] },
    { name: 'Files', icon: 'folder', ids: ['search_scope', 'max_depth', 'roots', 'everything'] },
    { name: 'Shortcuts', icon: 'keyboard', ids: ['hotkey'] },
  ],
  4: [
    { name: 'Models', icon: 'chip', ids: [] },
    { name: 'Transcript', icon: 'sections', ids: ['voice_live_preview', 'transcript_lines', 'dictation_gesture', 'waveform_gain', 'smooth_pauses', 'deepgram_terms'] },
    { name: 'Writing', icon: 'nib', ids: ['voice_cleanup_style', 'voice_polish', 'cleanup_strength', 'spoken_lists', 'app_styles', 'automatic_styles', 'concise_coding', 'style_instructions'] },
    { name: 'Dictionary', icon: 'type', ids: ['phrases'] },
    { name: 'Editing', icon: 'pen', ids: ['review_edits', 'voice_insert_mode', 'follow_focus'] },
    { name: 'Context', icon: 'lasso', ids: ['circle', 'circle_while_dictating', 'screen_context'] },
    { name: 'Audio', icon: 'sound', ids: ['speech', 'sounds', 'voice_speak_replies', 'reply_seconds', 'cue_agent_done', 'cue_report', 'cue_acts'] },
    { name: 'Shortcuts', icon: 'keyboard', ids: ['voice_shortcuts', 'standalone_import'] },
  ],
  9: [
    { name: 'Updates', icon: 'download', ids: [] },
    { name: 'This window', icon: 'app', ids: ['settings_theme', 'settings_density', 'preview_layout', 'inset_sidebar', 'window_tinting', 'settings_icons', 'show_shortcut_hints'] },
    { name: 'Accessibility', icon: 'eye', ids: ['settings_text', 'announce', 'reduced_motion', 'reduce_transparency', 'increase_contrast'] },
  ],
  17: [
    { name: 'Folders', icon: 'folder', ids: [] },
    { name: 'List', icon: 'sections', ids: ['files_rows', 'files_view', 'files_group', 'files_hidden', 'files_system', 'files_endings', 'files_windows_icons', 'files_pictures', 'files_network', 'files_online', 'files_filters', 'files_saved'] },
    { name: 'Protection', icon: 'shield', ids: ['files_never', 'files_out'] },
  ],
  18: [
    { name: 'Gallery', icon: 'image', ids: [] },
    { name: 'Saving & recording', icon: 'record', ids: ['capture_folder', 'record_hover', 'captures_files', 'capture_shortcuts'] },
  ],
}
/** The chapter a row is in, or the first one of its page. */
export function chapterFor(page: number, id = '') {
  const list = CHAPTERS[page]
  return list ? (list.find(c => c.ids.includes(id) || id === 'chapter:' + c.name) ?? list[0]).name : ''
}
/** Where a row lives now, for a caller that still knows its old page. */
export function placeOf(page: number, id = ''): number {
  if (page === 2 && id.startsWith('side_notch')) return SIDE
  if (page === 0 && (id === 'dictation_activity' || id === 'activity_week')) return 13
  if (id === 'ask_acts' || id === 'desktop_actions' || id === 'voice_web_access') return ASK
  if (id === 'open_folders' || id === 'replace_explorer') return FILES
  return page
}

/** Every control the filter can find. The id is the id of its row or section. */
export const INDEX: Find[] = [
  [13, 'dictations', 'Dictation history', 'past dictations transcripts raw cleaned text heard written review copy timestamps dates retry failed'],
  [13, 'dictation_activity', 'Dictation activity', 'metrics statistics stats days dictated daily weekly words lifetime count history totals'],
  [13, 'keep_dictations', 'Save dictation history', 'privacy retain transcripts raw text local'],
  [13, 'dictation_audio', 'Keep recordings', 'voice audio on disk failed takes retry every take privacy none'],
  [13, 'dictation_audio_keep', 'Delete recordings after', 'retention window week two weeks month forever never automatic'],
  [13, 'dictation_delete', 'Delete dictations and recordings', 'clear history remove older than purge storage disk space'],
  [11, 'answers', 'Ask history', 'assistant conversations previous questions responses replies favorites starred continue'],
  [11, 'answer_text_size', 'Answer text size', 'reading history font zoom'],
  [11, 'answer_excerpts', 'Show answer excerpts', 'history list preview privacy'],
  [11, 'keep_answers', 'Save Ask history', 'privacy retain answers shelf local conversations'],
  [12, 'memory', 'Assistant memory', 'remember add forget personalize preferences saved topics Ask'],
  [12, 'learning', 'Learn preferences', 'automatic memory suggestions review repeated'],
  [12, 'cloud_default', 'Cloud access for new memories', 'allow sharing privacy Ask local permission'],
  [10, 'notebook', 'Notes & alerts', 'reminders alarm timer notes planner memo'],
  [ASK, 'ask_acts', 'Let Ask act on this PC', 'sable and windows actions assistant settings voice commands undo automate desktop photos music playlist volume launch close allow'],
  [ASK, 'ask_model_acts', 'Let the model choose actions', 'ask your words send cloud openrouter privacy allow leaves this pc'],
  [ASK, 'ask_inside_apps', 'Work inside apps', 'ask window buttons controls picture screenshot click type privacy allow leaves this pc'],
  [ASK, 'ask_song_search', 'Song lookup', 'ask music play song name search itunes apple privacy leaves this pc'],
  [ASK, 'ask_private_hosts', 'Only hosts that store nothing', 'ask zero data retention zdr provider openrouter privacy store requests'],
  [ASK, 'deeds', 'Recent Ask actions', 'history list acts done journal log sent undo'],
  [4, 'circle_while_dictating', 'Circle during dictation', 'ask reference crop hands-free'],
  [4, 'app_styles', 'Styles by app', 'writing per app assign drag executable path browse coding work'],
  [4, 'automatic_styles', 'Automatic styles', 'writing per app detect editors mail chat documents coding'],
  [4, 'concise_coding', 'Use Concise coding in coding apps', 'writing automatic editors terminals agents code'],
  [4, 'style_instructions', 'Style instructions', 'writing custom prompt tone rules per style cleanup'],
  [4, 'cleanup_strength', 'Cleanup strength', 'light balanced thorough filler repeats redundancy rephrase tidy dictation polish'],
  [4, 'spoken_lists', 'Format lists automatically', 'dictation bullets numbered steps first second format'],
  [0, 'interface_style', 'Interface style', 'focus sable dither linear minimal quiet navigation appearance layout halftone'],
  [0, 'dither_strength', 'Dither intensity', 'halftone strength dot texture'],
  [0, 'print_pattern', 'Print pattern', 'dither halftone dots bayer pixels lines weave glyphs characters cells squares texture'],
  [0, 'saved_themes', 'Your looks', 'save theme custom share code import export copy preset'],
  [0, 'numerals', 'Large numerals', 'dot matrix figures digits clock weather temperature font'],
  [0, 'companion', 'Companion', 'marten sphere sign character face avatar voice assistant mascot'],
  [0, 'icon_motion', 'How icons move', 'lively subtle animation bounce wave glyph'],
  [0, 'view_change', 'View transition', 'change between views morph points fade notch search panel crossfade'],
  [WIDGETS, 'desk_widgets', 'Widgets on the desktop', 'add remove move arrange place size small medium large display monitor corner clock weather calendar timer media system battery storage agents notes'],
  [WIDGETS, 'widget_faces', 'Widget faces', 'gallery clock weather calendar timer media system battery storage agents notes dial digits flip points rings bars ticks layout desktop dock hub'],
  [WIDGETS, 'desk_widgets_locked', 'Lock all widgets', 'desktop pin hold drag move accidental'],
  [WIDGETS, 'desk_widgets_hidden', 'Hide all widgets', 'desktop show clear presentation screen sharing'],
  [WIDGETS, 'dock_widgets', 'Widgets in the Dock', 'instruments clock weather timer media system battery order arrange'],
  [WIDGETS, 'hub_widgets', 'Widgets in the Hub', 'notch tiles clock weather calendar timer system battery storage notes order arrange'],
  [WIDGETS, 'focus_goal_hours', 'Weekly focus goal', 'timer hours week session pomodoro deep work'],
  [0, 'signal_mode', 'Status lights','matrix indicators animated still classic voice agents'],
  [0, 'widget_icons', 'Tool icons', 'widget icons theme color accent outline symbols tools side notch search hub shelf'],
  [0, 'signal_color', 'Light color', 'signal spectrum accent pearl status indicator'],
  [0, 'signal_glow', 'Light glow', 'signal status brightness bloom'],
  [0, 'signal_response', 'Light response', 'signal status listening meter voice calm lively sensitivity movement'],
  [0, 'focus_tone', 'Focus surface tone', 'neutral slate sand warm cool'],
  [0, 'focus_edges', 'Focus borders', 'soft balanced crisp edge definition separators'],
  [0, 'focus_icons', 'Focus icons', 'settings outline accent color sidebar'],
  [0, 'focus_desktop', 'Focus on desktop', 'dock notch search menus popups'],
  [9, 'updates', 'Software update', 'github version check now install restart download sable'],
  [9, 'check_updates', 'Automatic update checks', 'release github start'],
  [9, 'start_at_sign_in', 'Start with Windows', 'startup boot sign in login launch autostart open automatically'],
  [CAPTURES, 'captures_gallery', 'Captures gallery', 'captures screenshots recordings videos photos media history grid preview filter search date range play zoom copy edit today month'],
  [CAPTURES, 'capture_folder', 'Save folder', 'captures save folder path pictures sable captures directory location choose reset open shelf fallback'],
  [CAPTURES, 'record_hover', 'Hide recording controls until hover', 'screen recording hide recording controls hover top edge notch bar save discard auto hide stop'],
  [CAPTURES, 'captures_files', 'Open capture folders in Sable Files', 'sable files file manager explorer show in folder location enable windows'],
  [CAPTURES, 'capture_shortcuts', 'Capture shortcuts', 'screenshot record region screen ocr hotkey keybind mp4'],
  [FILES, 'sable_files', 'Sable Files', 'sable files file manager folders browse explorer open window directory try built in'],
  [FILES, 'open_folders', 'Open folders in Sable', 'file manager files default explorer windows e drives this pc recycle bin repair give back'],
  [FILES, 'folder_routes', 'What opens folders now', 'file manager files explorer routes windows e repair broken'],
  [FILES, 'replace_explorer', 'Replace File Explorer', 'file manager folders windows explorer default open redirect show in folder'],
  [FILES, 'files_start', 'Start page of Files', 'file manager home this pc windows e opens first'],
  [FILES, 'files_tabs', 'Open folders in windows or tabs', 'files file manager new window tab explorer'],
  [FILES, 'files_restore', 'Restore tabs and splits', 'files reopen previous session split panes tabs remember window'],
  [FILES, 'files_filters', 'Filters you can type', 'files search subfolders ctrl f ext kind size modified date filters'],
  [FILES, 'files_saved', 'Saved filters', 'files find search filter shortcuts alt favorites presets'],
  [FILES, 'files_ready', 'Keep Files ready', 'file manager memory ram background fast open at once'],
  [FILES, 'files_rows', 'Row height in Files', 'file manager list density compact regular spacious spacing size'],
  [FILES, 'files_view', 'View for new folders', 'files file manager details list grid tiles icons small medium large thumbnails'],
  [FILES, 'files_group', 'Groups in new folders', 'files file manager group by type date size headings sort'],
  [FILES, 'files_hidden', 'Show hidden files', 'files file manager folders dot ctrl h invisible'],
  [FILES, 'files_system', 'Show Windows’ own files', 'files file manager system protected hidden desktop ini'],
  [FILES, 'files_endings', 'Show file name extensions', 'files file manager ending type suffix docx exe txt names'],
  [FILES, 'files_windows_icons', 'Windows’ folder icons', 'files file manager yellow explorer custom icon drives'],
  [FILES, 'files_pictures', 'Pictures instead of icons', 'files file manager thumbnails previews photos videos documents'],
  [FILES, 'files_network', 'Read files on network drives', 'files file manager share server nas slow thumbnails preview'],
  [FILES, 'files_online', 'Online-only files', 'files file manager onedrive cloud download placeholder preview'],
  [FILES, 'files_never', 'Drives left alone', 'files file manager never change drive skip ignore exclude hide failing bad disk backup safe protect lock'],
  [FILES, 'files_out', 'Other apps in the menu', 'files file manager context menu right click extension shell crashed left out ask again'],
  [9, 'settings_theme', 'Settings appearance', 'theme light dark system'],
  [9, 'settings_density', 'List spacing', 'density compact spacious regular layout'],
  [9, 'preview_layout', 'Desktop preview', 'show expand hide automatic'],
  [9, 'inset_sidebar', 'Floating sidebar', 'navigation inset rail edge to edge'],
  [9, 'settings_icons', 'Settings icons', 'color colour navigation sidebar monochrome mono accent tinted'],
  [9, 'show_shortcut_hints', 'Keyboard hints', 'shortcut labels'],
  [9, 'settings_text', 'Text size', 'larger smaller bigger font zoom scale magnify accessibility readable'],
  [9, 'announce', 'Announce changes', 'screen reader narrator nvda jaws speak saved accessibility'],
  [9, 'reduce_transparency', 'Reduce transparency', 'solid glass accessibility'],
  [9, 'increase_contrast', 'Increase contrast', 'accessibility high borders text legibility keyline thicker glass'],
  [9, 'window_tinting', 'Tint window with accent', 'settings color colour neutral black grey wallpaper tinting'],
  [9, 'reduced_motion', 'Motion', 'reduce animation accessibility still reduced balanced calm full windows'],
  [0, 'corner_style', 'Control corners', 'rounded subtle capsule pill radius toggles buttons tabs chips switches square'],
  [0, 'glass_character', 'Glass character', 'clear balanced frosted preset liquid'],
  [0, 'glass_lens', 'Lens depth', 'liquid edge light reflections'],
  [0, 'glass_dispersion', 'Split light', 'glass rim rainbow prism chromatic dispersion colour refraction'],
  [0, 'glass_follow_light', 'Highlight follows the pointer', 'glass rim light specular cursor'],
  [0, 'vibrancy', 'Vibrancy', 'saturation colour desktop behind glass vivid muted'],
  [0, 'accent_tint', 'Accent tint', 'tinted glass colour hue wash material'],
  [0, 'shadow_depth', 'Shadow depth', 'drop shadow elevation flat'],
  [1, 'dock_visibility', 'Show Dock', 'hide maximize bottom edge reveal automatic smart'],
  [1, 'edge_band', 'Edge sensitivity', 'reveal area zone top and bottom width'],
  [1, 'dock_hide_ms', 'Dock hide duration', 'slide away retreat speed'],
  [1, 'dock_reveal_ms', 'Dock reveal time', 'bottom edge slide in duration speed'],
  [2, 'edge_hide_ms', 'Notch hide duration', 'slide away retreat speed'],
  [2, 'hover_close_ms', 'Keep panel open', 'delay pointer leaves hover notch'],
  [2, 'avatar_tempo', 'Companion tempo', 'speed voice character animation avatar'],
  [2, 'notch_response', 'Transition speed', 'expand collapse notch'],
  [2, 'notch_elasticity', 'Spring bounce', 'overshoot soften animation'],
  [4, 'transcript_lines', 'Transcript height', 'text lines size scroll'],
  [2, 'edge_ms', 'Notch reveal time', 'speed edge animation'],
  [1, 'hover_ms', 'Hover response', 'speed animation zoom'],
  [1, 'indicator_intensity', 'Indicator intensity', 'active glow luminous running'],
  [1, 'hover_lift', 'Hover lift', 'rise height animation'],
  [1, 'bounce_count', 'Launch bounces', 'hop animation count'],
  [1, 'dock_press', 'Icons give when pressed', 'click press squash feedback dock'],
  [2, 'notch_visibility', 'Show Notch', 'top notch disable hide hover edge reveal activity only agent timer recording update low battery'],
  [2, 'edge_light', 'Edge light while listening', 'glow screen top siri voice activity off subtle vivid horizon'],
  [SIDE, 'side_notch', 'Show the Side Notch', 'side widget sidebar edge tab agents timers lights status tasks left right'],
  [SIDE, 'side_notch_show', 'Show the Side Notch always or while something runs', 'side widget visible hide idle active'],
  [SIDE, 'side_notch_scale', 'Side Notch scale', 'side dock widget sidebar size height edge tab icons panel small compact balanced expansive large wide max 160 190'],
  [SIDE, 'side_notch_view', 'Side Notch opening view', 'side widget live agents ask assistant answers questions replies history notes reminders quick tools shortcuts'],
  [SIDE, 'side_notch_width', 'Side Notch panel width', 'side widget wider panel size'],
  [SIDE, 'side_notch_rows', 'Side Notch rows per page', 'side widget list density count length height'],
  [SIDE, 'side_notch_hover', 'Open Side Notch on hover', 'side widget click privacy'],
  [SIDE, 'side_notch_agents', 'Agents in the Side Notch', 'side widget sessions live'],
  [SIDE, 'side_notch_excerpts', 'Side Notch answer previews', 'side widget ask assistant questions responses privacy'],
  [SIDE, 'side_notch_edge', 'Side Notch screen edge', 'side widget left right position'],
  [SIDE, 'side_notch_timers', 'Timers in the Side Notch', 'side widget countdown'],
  [2, 'notch_width', 'Resting width', 'notch size wider thinner'],
  [2, 'notch_order', 'Resting line order', 'notch rest arrange position move left right layout customize clock date weather temperature'],
  [2, 'notch_clock', 'Notch clock', 'time resting display hour'],
  [2, 'notch_date', 'Notch date', 'weekday calendar'],
  [2, 'notch_sky', 'Notch weather icon', 'sky symbol forecast conditions resting'],
  [2, 'notch_temp', 'Notch temperature', 'weather degrees forecast resting'],
  [2, 'notch_timer', 'Timer countdown', 'resting stop timer alarm progress'],
  [4, 'phrases', 'Dictionary and snippets', 'vocabulary substitutions replacements phrases expand spelling built in words elevenlabs'],
  [4, 'speech', 'Assistant voice', 'elevenlabs windows openrouter speech speed volume voice model'],
  [4, 'sounds', 'Sound effects', 'cues hotkeys key sound level mute palette glass wood pulse'],
  [4, 'reply_seconds', 'Keep answers visible', 'reply duration reading time ask assistant'],
  [4, 'dictation_gesture', 'Hands-free dictation', 'double tap lock hold push to talk'],
  [4, 'waveform_gain', 'Waveform response', 'audio sensitivity animation sound motion word count'],
  [4, 'smooth_pauses', 'Allow longer pauses', 'live transcript sentence punctuation'],
  [4, 'deepgram_terms', 'Recognition hints', 'deepgram dictionary keyterms transcription'],
  [4, 'follow_focus', 'Follow focus while dictating', 'paste target window at release'],
  [4, 'voice_models', 'Cleanup and Edit model', 'pricing prices custom openrouter catalog refresh'],
  [8, 'connector_write_safety', 'Write safety', 'connectors read-only confirm in notch access policy'],
  [8, 'custom_mcp', 'Custom MCP servers', 'connectors add server Streamable HTTP local stdio command token'],
  [7, 'monitor_agents', 'Monitor agents in Notch', 'sessions live'],
  [7, 'monitor_t3', 'T3 Code activity', 'agents thread monitor hooks provider model enable'],
  [7, 'agent_approvals', 'Review requests in the Notch', 'Claude Code Codex approval permissions'],
  [7, 'agent_ear_priority', 'Agent Side Ears', 'attention first always show off media'],
  [7, 'agent_attention_style', 'Attention style', 'agents tint quiet approvals'],
  [7, 'agent_activity', 'Show what agents are doing', 'step tool file activity working privacy'],
  [7, 'agent_rows', 'Agents per page', 'sessions notch rows more visible compact three five'],
  [4, 'cue_agent_done', 'Sound when an agent finishes', 'agents cue chime done failed studio'],
  [4, 'cue_acts', 'Sound when Ask acts', 'act done question failed cue chime'],
  [4, 'cue_report','Sound when a research report is ready', 'answer report timer cue studio recorded'],
  [7, 'dock_agent_badges', 'Dock agent badges', 'corner status'],
  [7, 'agent_attention_chime', 'Attention chime', 'agent sound'],
  [7, 'default_agent_harness', 'Default harness', 'agents dispatch Claude Codex OpenCode Kiro Cursor'],
  [7, 'default_agent_host', 'Default launch host', 'agents dispatch T3 Code Orca Windows Terminal desktop'],
  [7, 'agent_tools', 'Harnesses & Hosts', 'agents enable live hooks remove Claude Codex OpenCode Kiro Cursor T3 Code Orca'],
  [0, 'presets', 'Theme presets', 'looks gallery ' + THEMES.map(t => t.name.toLowerCase()).join(' ')],
  [0, 'icon_micro_animations', 'Icon animations', 'motion interface dock hover focus spring'],
  [0, 'animation_speed', 'Animation speed', 'motion interface snappy balanced fluid'],
  [3, 'launcher_density', 'Search density', 'motion interface comfortable compact search rows'],
  [3, 'search_layout', 'Search layout', 'classic streamlined results action bar menu types calculator conversion time zones'],
  [3, 'search_compact', 'Open Search as a single line', 'compact mode small bar grows typing minimal raycast'],
  [3, 'search_type_labels', 'Show result types', 'streamlined labels secondary category command settings'],
  [3, 'search_file_details', 'File type and size', 'extension bytes mb details metadata columns list results files'],
  [3, 'search_category', 'Opening category', 'search filters start apps files settings actions commands shelf browse'],
  [3, 'search_filters', 'Always show categories', 'search filter toolbar buttons ctrl keyboard shortcuts'],
  [2, 'now_playing_side_ears', 'Now playing side ears', 'media music playback album equalizer swipe'],
  [2, 'notch_trigger', 'Notch trigger', 'hover click only'],
  [2, 'hover_open_delay', 'Hover open delay', 'instant natural deliberate'],
  [2, 'notch_scale', 'Notch scale', 'size compact balanced expansive'],
  [2, 'default_expanded_tab', 'Open Notch to', 'default expanded tab controls shelf agents remember last hub media player tray background apps hidden icons power menu'],
  [2, 'hub_shortcuts', 'Hub favorites', 'nook notch widgets customize rearrange shortcuts favourites apps controls timers most used menu search capture dictate circle copy text tray agents ask'],
  [2, 'hub_player_beside', 'Player with favorites', 'hub music video player playback notch automatic beside shortcuts now playing'],
  [2, 'hub_prefer_shortcuts', 'Keep shortcuts in front', 'hub music video player playback notch'],
  [0, 'material', 'Material', 'pitch pure obsidian graphite liquid glass light dark surface theme'],
  [0, 'glass', 'Glass finish', 'transparency frost edge highlight intensity blur border sheen rim sliders'],
  [0, 'overrides', 'Individual looks', 'per-surface override dock notch search popups own material'],
  [0, 'accent', 'Accent color', 'hue colour oklch hex tone pad green teal cyan violet ramp contrast'],
  [0, 'fades', 'Subtle hover and fade animations', 'motion transitions'],
  [1, 'dock_shape', 'Dock shape', 'nook rectangular pill'],
  [1, 'icon_style', 'Icon style', 'native squircle glass monochrome'],
  [1, 'dock_icon_size', 'Icon size', 'compact standard large 40 46 54'],
  [1, 'dock_spacing', 'Icon spacing', 'tight balanced airy gap'],
  [1, 'running_indicator', 'Running indicator', 'luminous bar window tabs subtle dot minimal line open windows'],
  [1, 'dock_hover_light', 'Hover light', 'dock icon glow line pool under pointer off'],
  [1, 'dither_accent', 'Dither marks', 'dock dots dithered fade weather clock off'],
  [1, 'show_open_apps', 'Show open unpinned apps', 'open apps windows taskbar running'],
  [1, 'dock_suite', 'Sable Dock tools', 'sable tools show all shortcuts'],
  [1, 'tool-dictate', 'Show Dictate on Dock', 'sable tools shortcut'],
  [1, 'tool-capture', 'Show Capture on Dock', 'sable tools shortcut'],
  [1, 'tool-search', 'Show Search on Dock', 'sable tools shortcut'],
  [1, 'tool-settings', 'Show Settings on Dock', 'sable tools shortcut'],
  [1, 'dock_details', 'Date and conditions', 'time day forecast weather detail'],
  [1, 'dock_widget_style', 'Clock and weather layout', 'dial analog dock widgets separate compact integrated time date conditions taskbar'],
  [1, 'dock_widget_hover', 'Clock and weather hover', 'detail cards calendar month conditions'],
  [1, 'dock_widget_delay_ms', 'Detail delay', 'clock weather calendar hover time'],
  [1, 'show_clock', 'Show clock', 'time'],
  [1, 'clock_format', 'Time format', 'clock 12-hour 24-hour 12h 24h am pm'],
  [1, 'clock_position', 'Clock & weather position', 'side left right'],
  [1, 'show_weather', 'Show weather & temperature', 'forecast local'],
  [1, 'weather_art', 'Weather artwork', 'halftone dots optical glass sun cloud rain illustration'],
  [1, 'weather_hours', 'Hourly forecast', 'weather next hours temperature curve strip'],
  [1, 'weather_location', 'Weather location', 'city local auto by ip'],
  [1, 'measurement_system', 'Regional units', 'units & metrics us metric miles km'],
  [1, 'temperature_unit', 'Temperature unit', 'fahrenheit celsius °f °c'],
  [1, 'pins', 'Sync Windows Taskbar', 'windows taskbar sync pinned apps'],
  [1, 'magnification', 'Hover magnification', 'zoom wave size'],
  [1, 'hover_curve', 'Wave shape', 'linear smooth steep curve motion hover macos dock'],
  [1, 'dock_motion', 'Reset Dock motion and scale', 'defaults restore reset to default'],
  [1, 'dock_tracking_ms', 'Pointer smoothing', 'direct follow tracking lag hover spring'],
  [1, 'hover_reach', 'Hover reach', 'neighbours wave width'],
  [1, 'hover_tint', 'Hover glow', 'whisper balanced defined tint highlight'],
  [1, 'exit_smoothness', 'Return smoothness', 'ultra gentle balanced crisp custom exit milliseconds'],
  [1, 'launch_bounce', 'Launch bounce', 'hop jump open app off subtle lively'],
  [1, 'window_previews', 'Window hover previews', 'thumbnail running delay size close'],
  [1, 'preview_switch', 'Switching apps', 'dock window previews hover pause instant delay timer'],
  [1, 'preview_private', 'Private previews', 'hide thumbnails window content titles privacy screen sharing dock'],
  [1, 'switcher_enabled', 'Replace Alt+Tab', 'window switcher alt tab alt+tab switch windows task switcher app switcher keyboard replace windows'],
  [1, 'switcher_layout', 'Switcher layout', 'window switcher alt tab grid strip list thumbnails rows layout'],
  [1, 'switcher_grouped', 'Group windows by app', 'alt tab switcher group windows application'],
  [1, 'switcher_size', 'Switcher size', 'window switcher alt tab compact standard large card size'],
  [1, 'switcher_scope', 'Windows shown', 'window switcher alt tab scope all displays active display current monitor screen'],
  [1, 'switcher_minimized', 'Include minimized windows', 'window switcher alt tab minimized hidden restore taskbar'],
  [1, 'switcher_private', 'Private switcher', 'window switcher alt tab private privacy hide thumbnails titles screen sharing'],
  [1, 'switcher_delay_ms', 'Delay before panel opens', 'window switcher alt tab quick switch delay milliseconds instant panel'],
  [1, 'bottom_offset', 'Bottom offset', 'position distance edge'],
  [1, 'screen_edge', 'Align to full screen edge', 'taskbar work area'],
  [1, 'dock_screens', 'Dock display', 'monitor screen all primary focused pick multi second'],
  [1, 'hide_on_fullscreen', 'Hide behind full-screen apps', 'fullscreen game video auto hide'],
  [1, 'hide_windows_taskbar', 'Hide the Windows taskbar', 'start menu tray system bar remove disable replace explorer'],
  [1, 'pins', 'Dock items', 'pinned apps reorder remove unpin add app shortcut widget spacer divider recycle bin this pc downloads volume media storage network'],
  [2, 'notch_screens', 'Notch display', 'top notch monitor screen all primary focused pick multi second'],
  [3, 'search_screen', 'Search display', 'monitor screen primary focused pick multi second'],
  [2, 'notch_shoulder', 'Notch shoulders', 'curve corner edge flare concave tight natural broad shape'],
  [2, 'notch_style', 'Notch resting style', 'hardware notch floating pill minimal hairline'],
  [2, 'tray_apps', 'Tray apps', 'notch system tray favorites show hide order icons hidden background apps'],
  [2, 'states', 'More Notch states', 'glance thinking speaking expanded preview'],
  [2, 'visualizer','Vocal visualizer', 'aurora silk halftone matrix studio bars waveform horizon ripple'],
  [2, 'animate_avatar', 'Animate companion and globe', 'avatar marten motion'],
  [2, 'notch_peek', 'Notch hover peek', 'hover widen breathe'],
  [3, 'show_suggested', 'Show suggested apps', 'home results'],
  [3, 'show_recent', 'Show recently opened', 'history home'],
  [3, 'preview_pane', 'Open with preview pane', 'details ctrl p'],
  [3, 'preview_light', 'Icon lighting', 'halo glow luminous hue preview file color accent'],
  [3, 'preview_intensity', 'Glow intensity', 'light luminosity brightness preview'],
  [3, 'preview_width', 'Preview width', 'column split divider drag right pane'],
  [3, 'preview_icon_size', 'Preview icon size', 'scale artwork'],
  [3, 'preview_rows', 'Detail rows', 'metadata tinted rules file information'],
  [3, 'preview_paths', 'Show paths in previews', 'privacy location'],
  [3, 'preview_pictures', 'Preview local images', 'thumbnail photo file pictures'],
  [3, 'search_scope', 'Search scope', 'quick standard deep files'],
  [3, 'max_depth', 'Max folder depth', 'levels subfolders unlimited reset depth limit'],
  [3, 'roots', 'Indexed folders and drives', 'add folder index paths'],
  [3, 'everything', 'Everything integration', 'voidtools index'],
  [3, 'hotkey', 'Keyboard shortcuts', 'global shortcut hotkey rebind alt space grave shelf capture record ctrl shift win dock notch focus screen reader narrator accessibility'],
  [4, 'voice_mode', 'Voice engine', 'cloud local on-device openrouter windows offline sapi dictation stt'],
  [4, 'whisper', 'Speech model library', 'local runtime install download ggml whisper parakeet tiny base small turbo'],
  [4, 'voice_send_names', 'Names for transcription', 'spelling dictionary open apps privacy keyterms'],
  [4, 'voice_live_router', 'Live words over OpenRouter', 'preview scribe elevenlabs streaming live transcript'],
  [4, 'local_llm', 'Local AI cleanup and Ask', 'server localhost ollama lm studio models detect url'],
  [4, 'circle', 'Circle a reference', 'circle to ask image screenshot crop ocr vision loop dictate gesture'],
  [4, 'screen_context', 'Screen context and privacy', 'app terms full snippet password ocr style excluded apps'],
  [4, 'voice_key', 'OpenRouter API key', 'credential manager vellum import key secret voice'],
  [4, 'voice_models', 'Speech-to-text and assistant models', 'stt transcribe microsoft mai cohere whisper scribe deepseek gemini gpt vision voice'],
  [4, 'voice_live_preview', 'Live transcript', 'notch card streaming interim caret preview'],
  [4, 'voice_polish', 'Polish with the cleanup model', 'filler false starts restart repeat redundancy stutter default dictation cleanup rephrase'],
  [4, 'voice_cleanup_style', 'Writing style', 'raw clean default dictation concise email code coding tidy formal notes casual writing profiles per app'],
  [4, 'review_edits', 'Review voice edits', 'polish selected text selection rewrite preview apply copy edit clipboard compare original'],
  [ASK, 'voice_web_access', 'Web search and research', 'globe search online internet look up browse deep research report sources citations automatic voice assistant'],
  [4, 'voice_speak_replies', 'Speak replies', 'tts speech synthesizer voice read aloud'],
  [4, 'voice_insert_mode', 'Insert behavior', 'paste copy clipboard dictation voice'],
  [4, 'voice_shortcuts', 'Voice shortcuts', 'hotkey dictate ask edit ctrl win shift rebind hold talk hands free'],
  [4, 'voice_deepgram', 'Deepgram live preview key', 'deepgram vellum streaming key credential'],
  [4, 'standalone_import', 'Import standalone history', 'screencut vellum history db read only import'],
  [5, 'output', 'Output device', 'speakers headphones audio sound switch'],
  [5, 'volume', 'Master volume', 'mute sound level'],
  [5, 'mixer', 'App volume mixer', 'per app sound sessions'],
  [5, 'input', 'Microphone', 'input device mic mute level meter'],
  [5, 'displays', 'Displays and brightness', 'monitor ddc dark mode apps windows'],
  [5, 'network', 'Network', 'ethernet ipv4 wi-fi bluetooth adapter'],
  [5, 'power', 'Focus and power', 'lock sleep restart display off recycle bin media keys play pause'],
  [6, 'places', 'Control visibility and order', 'expanded notch search quick controls drawer show hide reorder'],
]

/** The pages and their chapters by name, after every setting, for someone who knows the place. */
const PLACES: Find[] = PAGES.flatMap((p, i): Find[] => {
  const known = p.before ?? p.title
  return [[i, 'page', p.title, 'page ' + known], ...(CHAPTERS[i] ?? []).map((c): Find => [i, 'chapter:' + c.name, c.name, 'chapter ' + known])]
})

/** What a search finds, best first. A direct name match always comes before a word that many
 *  controls share in their hints. */
export function lookUp(query: string, extra: Find[]): Find[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return []
  const phrase = words.join(' '), matches: { item: Find; rank: number }[] = []
  for (const item of [...INDEX, ...extra, ...PLACES]) {
    const label = item[2].toLowerCase(), hints = item[3].toLowerCase()
    if (!words.every(w => label.includes(w) || hints.includes(w))) continue
    // A style name is a visible choice. Show the picker before settings
    // belonging to that style, even when a different style is active.
    const style = item[1] === 'interface_style' && ['sable', 'dither', 'focus'].includes(phrase)
    const rank = label === phrase || style ? 0 : label.startsWith(phrase) ? 1
      : words.every(w => label.includes(w)) ? 2 : hints.includes(phrase) ? 3 : 4
    matches.push({ item, rank })
  }
  return matches.sort((a, b) => a.rank - b.rank).slice(0, 8).map(m => m.item)
}
