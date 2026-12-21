<script lang="ts">
  import { onMount, tick } from 'svelte'
  import Updates from './Updates.svelte'
  import Coast from './Coast.svelte'
  import './atelier.css'
  import './focus.css'
  import './dither.css'
  import SignalLight, {provideSignals} from './SignalLight.svelte'
  import type {Incoming} from './shell'
  import Switch from './Switch.svelte'
  import Slider from './Slider.svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
  import SettingIcon from './SettingIcon.svelte'
  import { HUB_TOOLS, HUB_DEFAULTS, HUB_MOST, HUB_TIMERS, NOTCH_PARTS, NOTCH_ORDER, SEARCH_GROUPS, hubKey, hubName as nameHub, temperature, type HubAction, type HubItem, type NotchPart } from './shell'
  import HubFavourite from './HubFavourite.svelte'
  import Preview from './Preview.svelte'
  import Sheet from './Sheet.svelte'
  import Stage from './Stage.svelte'
  import AccentPicker from './AccentPicker.svelte'
  import Voice from './Voice.svelte'
  import Agents from './Agents.svelte'
  import Connectors from './Connectors.svelte'
  import type { ConnectorJob } from './shell'
  let connectorJob = $state<ConnectorJob>()
  import Hardware from './Hardware.svelte'
  import Visibility from './Visibility.svelte'
  import DisplayRow from './DisplayRow.svelte'
  import ShortcutsCard from './ShortcutsCard.svelte'
  import Optic from './Optic.svelte'
  import OpticalPaint from './OpticalPaint.svelte'
  import { apply, fromRgb, ramp, type Accent } from './accent'
  import { DEFAULT_HOTKEYS, GLASS_CHARACTERS, SURFACE_NAMES, characterOf, cornerRadius, dockTools, clockText, everyMinute, lookOf, send, sharedLook, sheet, tiles, web, type CornerStyle, type GlassCharacter, type HotkeyCapture, type HotkeyKey, type Look, type Pin, type Prefs, type Snapshot, type SurfaceKey } from './shell'

  type Choice = 'material' | 'dock_shape' | 'notch_style' | 'voice_visual' | 'search_scope'
  type Patch = Partial<Prefs> & { search_roots?: string[] }
  type Find = [page: number, id: string, label: string, words: string]
  // A theme is a material, an accent and how much of that accent the sheets carry.
  const themes = [
    { name: 'Obsidian Violet', material: 'PitchObsidian', tint: 0, violet: '#997bff', light: '#d7cdff', cold: '#aaeeff', deep: '#5334b8', hot: '#ffc8db' },
    { name: 'Midnight Frost', material: 'DarkLiquidGlass', tint: .4, violet: '#649ee8', light: '#caf2ff', cold: '#e4ffff', deep: '#254992', hot: '#a2b1ff' },
    { name: 'Graphite Amber', material: 'PitchObsidian', tint: .3, violet: '#e19a51', light: '#ffe5b2', cold: '#fffded', deep: '#964521', hot: '#ec8870' },
    { name: 'Daylight Glass', material: 'LightLiquidGlass', tint: .25, violet: '#7862e3', light: '#ded8ff', cold: '#b8faff', deep: '#373286', hot: '#fdb2cf' },
    { name: 'Aurora Rose', material: 'DarkLiquidGlass', tint: .45, violet: '#ed85b5', light: '#ffd6e6', cold: '#adf3ff', deep: '#903773', hot: '#d099ff' },
    { name: 'Eclipse', material: 'DarkLiquidGlass', tint: .12, violet: '#7884eb', light: '#c8ceff', cold: '#dfedff', deep: '#394274', hot: '#e0d7ff' },
  ].map(t => {
    const accent = fromRgb(parseInt(t.violet.slice(1), 16))
    return { ...t, accent, live: ramp(accent).live }
  })
  import Notebook from './Notebook.svelte'
  import DictationActivity from './DictationActivity.svelte'
  import Memory from './Memory.svelte'
  import AskHistory from './AskHistory.svelte'
  import DictationHistory from './DictationHistory.svelte'
  import { tempo } from './shell'
  import StylePicker from './StylePicker.svelte'
  import SectionMenu from './SectionMenu.svelte'
  import SideViews from './SideViews.svelte'
  let trial = $state<number | null>(null)
  function useTheme(theme: typeof themes[number]) {
    const {material,accent,tint}=theme
    // Per-surface choices stay intact. Turning overrides back on restores them.
    change({material,accent,accent_tint:tint,surface_overrides:false})
    trial=null
  }
  const corners: [CornerStyle, string][] = [['Subtle', 'Subtle'], ['Rounded', 'Rounded'], ['Capsule', 'Capsule']]
  const groups = [
    { name: 'Desktop', pages: [0, 1, 2] },
    { name: 'Search & voice', pages: [3, 4, 13, 11, 12] },
    { name: 'System', pages: [5, 6, 7, 8, 9, 10] },
  ]
  const pages = [
    { title: 'Appearance', icon: 'appearance', surface: 'all' },
    { title: 'Dock', icon: 'dock', surface: 'dock' },
    { title: 'Top Notch', icon: 'notch', surface: 'notch' },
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
  ]
  // Every control the filter can find. The id is the id of its row or section.
  const index: Find[] = [
    [13,'dictations','Dictation history','past dictations transcripts raw cleaned text heard written review copy timestamps dates retry failed'],
    [13,'keep_dictations','Save dictation history','privacy retain transcripts raw text local'],
    [13,'dictation_audio','Keep recordings','voice audio on disk failed takes retry every take privacy none'],
    [13,'dictation_audio_keep','Delete recordings after','retention window week two weeks month forever never automatic'],
    [13,'dictation_delete','Delete dictations and recordings','clear history remove older than purge storage disk space'],
    [11,'answers','Ask history','assistant conversations previous questions responses replies favorites starred continue'],
    [11,'answer_text_size','Answer text size','reading history font zoom'],
    [11,'answer_excerpts','Show answer excerpts','history list preview privacy'],
    [11,'keep_answers','Save Ask history','privacy retain answers shelf local conversations'],
    [12,'memory','Assistant memory','remember add forget personalize preferences saved topics Ask'],
    [12,'learning','Learn preferences','automatic memory suggestions review repeated'],
    [12,'cloud_default','Cloud access for new memories','allow sharing privacy Ask local permission'],
    [10,'notebook','Notes & alerts','reminders alarm timer notes planner memo'],
    [10,'desktop_actions','Sable and Windows actions','assistant settings voice commands undo automate ask desktop photos music playlist volume launch close'],
    [4,'circle_while_dictating','Circle during dictation','ask reference crop hands-free'],
    [4,'app_styles','Styles by app','writing per app assign drag executable path browse coding work'],
    [4,'automatic_styles','Automatic styles','writing per app detect editors mail chat documents coding'],
    [4,'style_instructions','Style instructions','writing custom prompt tone rules per style cleanup'],
    [0,'dictation_activity','Dictation activity','metrics statistics stats days dictated daily weekly words lifetime count history totals'],
    [0,'interface_style','Interface style','focus sable dither linear minimal quiet navigation appearance layout halftone'],
    [0,'dither_strength','Dither intensity','halftone strength dot texture'],
    [0,'signal_mode','Status lights','matrix indicators animated still classic voice agents'],
    [0,'widget_icons','Widget icons','theme color accent outline symbols tools side notch search hub shelf'],
    [0,'signal_color','Light color','signal spectrum accent pearl status indicator'],
    [0,'signal_glow','Light glow','signal status brightness bloom'],
    [0,'signal_response','Light response','signal status listening meter voice calm lively sensitivity movement'],
    [0,'focus_tone','Focus surface tone','neutral slate sand warm cool'],
    [0,'focus_edges','Focus borders','soft balanced crisp edge definition separators'],
    [0,'focus_icons','Focus icons','settings outline accent color sidebar'],
    [0,'focus_desktop','Focus on desktop','dock notch search menus popups'],
    [9,'updates','Software update','github version check now install restart download sable'],
    [9,'check_updates','Automatic update checks','release github start'],
    [9,'start_at_sign_in','Start with Windows','startup boot sign in login launch autostart open automatically'],
    [9,'settings_theme','Settings appearance','theme light dark system'],
    [9,'settings_density','List spacing','density compact spacious regular layout'],
    [9,'preview_layout','Desktop preview','show expand hide automatic'],
    [9,'inset_sidebar','Floating sidebar','navigation inset rail edge to edge'],
    [9,'settings_icons','Settings icons','color colour navigation sidebar monochrome mono accent tinted'],
    [9,'show_shortcut_hints','Keyboard hints','shortcut labels'],
    [9,'reduce_transparency','Reduce transparency','solid glass accessibility'],
    [9,'increase_contrast','Increase contrast','accessibility borders text legibility keyline thicker glass'],
    [9,'window_tinting','Tint window with accent','settings color colour neutral black grey wallpaper tinting'],
    [0,'corner_style','Control corners','rounded subtle capsule pill radius toggles buttons tabs chips switches square'],
    [0,'glass_character','Glass character','clear balanced frosted preset liquid'],
    [0,'glass_lens','Lens depth','liquid edge light reflections'],
    [0,'vibrancy','Vibrancy','saturation colour desktop behind glass vivid muted'],
    [0,'accent_tint','Accent tint','tinted glass colour hue wash material'],
    [0,'shadow_depth','Shadow depth','drop shadow elevation flat'],
    [1, 'dock_visibility', 'Show Dock', 'hide maximize bottom edge reveal automatic smart'],
    [1, 'edge_band','Edge sensitivity','reveal area zone top and bottom width'],
    [1, 'dock_hide_ms','Dock hide duration','slide away retreat speed'],
    [1, 'dock_reveal_ms','Dock reveal time','bottom edge slide in duration speed'],
    [2, 'edge_hide_ms','Notch hide duration','slide away retreat speed'],
    [2, 'hover_close_ms','Keep panel open','delay pointer leaves hover notch'],
    [2, 'avatar_tempo','Companion tempo','speed voice character animation avatar'],
    [2, 'notch_response','Transition speed','expand collapse notch'],
    [2, 'notch_elasticity','Spring bounce','overshoot soften animation'],
    [4, 'transcript_lines','Transcript height','text lines size scroll'],
    [2, 'edge_ms', 'Notch reveal time', 'speed edge animation'],
    [1, 'hover_ms', 'Hover response', 'speed animation zoom'],
    [1,'indicator_intensity','Indicator intensity','active glow luminous running'],
    [1, 'hover_lift', 'Hover lift', 'rise height animation'],
    [1, 'bounce_count', 'Launch bounces', 'hop animation count'],
    [2, 'notch_visibility', 'Show Top Notch', 'disable hide hover edge reveal activity only'],
    [2, 'side_notch', 'Show the Side Notch', 'side widget sidebar edge tab agents timers lights status tasks left right'],
    [2, 'side_notch_show', 'Show the Side Notch always or while something runs', 'side widget visible hide idle active'],
    [2, 'side_notch_scale', 'Side Notch scale', 'side dock widget sidebar size height edge tab icons panel small compact balanced expansive large wide max 160 190'],
    [2, 'side_notch_view', 'Side Notch opening view', 'side widget live agents ask assistant answers questions replies history notes reminders quick tools shortcuts'],
    [2, 'side_notch_width', 'Side Notch panel width', 'side widget wider panel size'],
    [2, 'side_notch_rows', 'Side Notch rows per page', 'side widget list density count length height'],
    [2, 'side_notch_hover', 'Open Side Notch on hover', 'side widget click privacy'],
    [2, 'side_notch_agents', 'Agents in the Side Notch', 'side widget sessions live'],
    [2, 'side_notch_excerpts', 'Side Notch answer previews', 'side widget ask assistant questions responses privacy'],
    [2, 'side_notch_edge', 'Side Notch screen edge', 'side widget left right position'],
    [2, 'side_notch_timers', 'Timers in the Side Notch', 'side widget countdown'],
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
    [7, 'agent_rows', 'Sessions per page', 'agents notch rows more visible compact three five'],
    [4, 'cue_agent_done', 'Sound when an agent finishes', 'agents cue chime done failed studio'],
    [4, 'cue_report', 'Sound when a research report is ready', 'answer report timer cue studio recorded'],
    [7, 'dock_agent_badges', 'Dock agent badges', 'corner status'],
    [7, 'agent_attention_chime', 'Attention chime', 'agent sound'],
    [7, 'default_agent_harness', 'Default harness', 'agents dispatch Claude Codex OpenCode Kiro Cursor'],
    [7, 'default_agent_host', 'Default launch host', 'agents dispatch T3 Code Orca Windows Terminal desktop'],
    [7, 'agent_tools', 'Harnesses & Hosts', 'agents enable live hooks remove Claude Codex OpenCode Kiro Cursor T3 Code Orca'],
    [0, 'presets', 'Theme presets', themes.map(t => t.name.toLowerCase()).join(' ')],
    [0, 'icon_micro_animations', 'Icon animations', 'motion interface dock hover focus spring'],
    [0, 'animation_speed', 'Animation speed', 'motion interface snappy balanced fluid'],
    [3, 'launcher_density', 'Search density', 'motion interface comfortable compact search rows'],
    [3, 'search_layout', 'Search layout', 'classic streamlined results action bar menu types calculator conversion time zones'],
    [3, 'search_type_labels', 'Show result types', 'streamlined labels secondary category command settings'],
    [3, 'search_file_details', 'File type and size', 'extension bytes mb details metadata columns list results files'],
    [3, 'search_category', 'Opening category', 'search filters start apps files settings actions commands shelf browse'],
    [3, 'search_filters', 'Always show categories', 'search filter toolbar buttons ctrl keyboard shortcuts'],
    [2, 'now_playing_side_ears', 'Now playing side ears', 'media music playback album equalizer swipe'],
    [2, 'notch_trigger', 'Notch trigger', 'hover click only'],
    [2, 'hover_open_delay', 'Hover open delay', 'instant natural deliberate'],
    [2, 'notch_scale', 'Notch scale', 'size compact balanced expansive'],
    [2, 'default_expanded_tab', 'Open Notch to', 'default expanded tab controls shelf agents remember last hub media player tray background apps hidden icons power menu'],
    [2, 'hub_shortcuts', 'Hub favourites', 'nook notch widgets customize rearrange shortcuts favorites apps controls timers most used menu search capture dictate circle copy text tray agents ask'],
    [2, 'hub_player_beside', 'Player with favourites', 'hub music video player playback notch automatic beside shortcuts now playing'],
    [2, 'hub_prefer_shortcuts', 'Keep shortcuts in front', 'hub music video player playback notch'],
    [0, 'material', 'Material', 'pitch pure obsidian graphite liquid glass light dark surface theme'],
    [0, 'glass', 'Glass finish', 'transparency frost edge highlight intensity blur border sheen rim sliders'],
    [0, 'overrides', 'Per-surface looks', 'override dock notch search popups own material'],
    [0, 'accent', 'Accent colour', 'hue color oklch hex tone pad green teal cyan violet ramp contrast'],
    [0, 'fades', 'Subtle hover and fade animations', 'motion transitions'],
    [9, 'reduced_motion', 'Motion', 'reduce animation accessibility still reduced balanced calm full windows'],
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
    [1, 'weather_location', 'Weather location', 'city local auto by ip'],
    [1, 'measurement_system', 'Regional units', 'units & metrics us metric miles km'],
    [1, 'temperature_unit', 'Temperature unit', 'fahrenheit celsius °f °c'],
    [1, 'pins', 'Sync Windows Taskbar', 'windows taskbar sync pinned apps'],
    [1, 'magnification', 'Hover magnification', 'zoom wave size'],
    [1, 'hover_curve', 'Wave shape', 'linear smooth steep curve motion hover macos dock'],
    [1, 'dock_motion', 'Reset Dock motion and scale', 'defaults restore reset to default'],
    [1, 'dock_tracking_ms','Pointer smoothing','direct follow tracking lag hover spring'],
    [1, 'hover_reach', 'Hover reach', 'neighbours wave width'],
    [1, 'hover_tint', 'Hover glow', 'whisper balanced defined tint highlight'],
    [1, 'exit_smoothness', 'Return smoothness', 'ultra gentle balanced crisp custom exit milliseconds'],
    [1, 'launch_bounce', 'Launch bounce', 'hop jump open app off subtle lively'],
    [1, 'window_previews', 'Window hover previews', 'thumbnail running delay size close'],
    [1, 'preview_switch', 'Switching apps', 'dock window previews hover pause instant delay timer'],
    [1, 'preview_private', 'Private previews', 'hide thumbnails window content titles privacy screen sharing dock'],
    [1, 'bottom_offset', 'Bottom offset', 'position distance edge'],
    [1, 'screen_edge', 'Align to full screen edge', 'taskbar work area'],
    [1, 'dock_screens', 'Dock display', 'monitor screen all primary focused pick multi second'],
    [1, 'hide_on_fullscreen', 'Hide behind full-screen apps', 'fullscreen game video auto hide'],
    [1, 'hide_windows_taskbar', 'Hide the Windows taskbar', 'start menu tray system bar remove disable replace explorer'],
    [1, 'pins', 'Dock items', 'pinned apps reorder remove unpin add app shortcut widget spacer divider recycle bin this pc downloads volume media storage network'],
    [2, 'notch_screens', 'Top Notch display', 'monitor screen all primary focused pick multi second'],
    [3, 'search_screen', 'Search display', 'monitor screen primary focused pick multi second'],
    [2, 'notch_style', 'Notch resting style', 'hardware notch floating pill minimal hairline'],
    [2, 'states', 'More Notch states', 'glance thinking speaking expanded preview'],
    [2, 'voice_visual', 'Vocal visualizer', 'aurora silk halftone matrix studio bars waveform'],
    [2, 'animate_avatar', 'Animate companion and globe', 'avatar marten motion'],
    [2, 'notch_peek', 'Notch hover peek', 'hover widen breathe'],
    [3, 'show_suggested', 'Show suggested apps', 'home results'],
    [3, 'show_recent', 'Show recently opened', 'history home'],
    [3, 'preview_pane', 'Open with preview pane', 'details ctrl p'],
    [3,'preview_light','Icon lighting','halo glow luminous hue preview file color accent'],
    [3,'preview_intensity','Glow intensity','light luminosity brightness preview'],
    [3,'preview_width','Preview width','column split divider drag right pane'],
    [3,'preview_icon_size','Preview icon size','scale artwork'],
    [3,'preview_rows','Detail rows','metadata tinted rules file information'],
    [3,'preview_paths','Show paths in previews','privacy location'],
    [3,'preview_pictures','Preview local images','thumbnail photo file pictures'],
    [3, 'search_scope', 'Search scope', 'quick standard deep files'],
    [3, 'max_depth', 'Max folder depth', 'levels subfolders unlimited reset depth limit'],
    [3, 'roots', 'Indexed folders and drives', 'add folder index paths'],
    [3, 'everything', 'Everything integration', 'voidtools index'],
    [3, 'hotkey', 'Keyboard shortcuts', 'global shortcut hotkey rebind alt space grave shelf capture record ctrl shift win'],
    [4, 'voice_mode', 'Voice engine', 'cloud local on-device openrouter windows offline sapi dictation stt'],
    [4, 'whisper', 'Whisper model library', 'local runtime install download ggml tiny base small turbo'],
    [4, 'local_llm', 'Local AI cleanup and Ask', 'server localhost ollama lm studio models detect url'],
    [4, 'circle', 'Circle a reference', 'circle to ask image screenshot crop ocr vision loop dictate gesture'],
    [4, 'screen_context', 'Screen context and privacy', 'app terms full snippet password ocr style excluded apps'],
    [4, 'voice_key', 'OpenRouter API key', 'credential manager vellum import key secret voice'],
    [4, 'voice_models', 'Speech-to-text and assistant models', 'stt transcribe microsoft mai cohere whisper scribe deepseek gemini gpt vision voice'],
    [4, 'voice_live_preview', 'Live transcript', 'notch card streaming interim caret preview'],
    [4, 'voice_polish', 'Polish with the cleanup model', 'filler false starts restart repeat redundancy stutter default dictation cleanup rephrase'],
    [4, 'voice_cleanup_style', 'Writing style', 'raw clean default dictation concise email code coding tidy formal notes casual writing profiles per app'],
    [4, 'review_edits', 'Review voice edits', 'polish selected text selection rewrite preview apply copy edit clipboard compare original'],
    [4, 'voice_web_access', 'Web search and research in Ask', 'globe search online internet look up browse deep research report sources citations automatic voice assistant'],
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
  const tints: Record<string, number> = { Whisper: .5, Balanced: 1, Defined: 1.7 }
  const blurbs: Record<string, string> = {
    PitchObsidian: 'Black with a fine edge. The Notch default.',
    PureObsidian: 'Soft black with a subtle lift. The Dock default.',
    Graphite: 'Neutral charcoal with more separation.',
    LiquidGlass: 'Clear smoked glass. The desktop shows through most.',
    LightLiquidGlass: 'Pale frosted glass with dark ink. Reads on any wallpaper.',
    DarkLiquidGlass: 'Black glass with muted background colors.',
  }
  const returns: [string, string][] = [['UltraGentle', 'Ultra gentle'], ['Gentle', 'Gentle'], ['Balanced', 'Balanced'], ['Crisp', 'Crisp'], ['Custom', 'Custom']]
  const returnMs: Record<string, number> = { UltraGentle: 720, Gentle: 510, Balanced: 300, Crisp: 175 }
  type Part = 'glass_intensity' | 'frost' | 'vibrancy' | 'accent_tint' | 'border_sheen' | 'shadow_depth'
  // The six numbers of a finish, each with what moving it does. The first three belong to glass.
  const parts: [Part, string, string][] = [
    ['glass_intensity', 'Transparency', 'Show more of the desktop.'],
    ['frost', 'Frost', 'Blur details behind the glass.'],
    ['vibrancy', 'Vibrancy', 'Intensify background colors.'],
    ['accent_tint', 'Accent tint', 'Blend in your accent color.'],
    ['border_sheen', 'Edge highlight', 'Brighten the rim.'],
    ['shadow_depth', 'Shadow depth', 'Deepen the shadow below.'],
  ]
  const characters: [GlassCharacter, string][] = [['Clear', 'Clear'], ['Balanced', 'Balanced'], ['Frosted', 'Frosted']]
  /** A choice, its label and, where the label is only a figure, the name shown as its tooltip. */
  type Item = [value: string, label: string, hint?: string]
  const options = (items: Item[]) => items.map(([value, label, hint]) => ({ value, label, hint }))
  // Choices labelled by their figure. The row names the one in use.
  const speeds: Item[] = [['Swift','1.7×','Swift'],['Snappy','1.4×','Snappy'],['Brisk','1.18×','Brisk'],['Balanced','1×','Balanced'],['Gentle','0.86×','Gentle'],['Fluid','0.72×','Fluid'],['Relaxed','0.58×','Relaxed']]
  const delays: Item[] = [['Instant','60 ms','Instant'],['Quick','130 ms','Quick'],['Natural','220 ms','Natural'],['Deliberate','420 ms','Deliberate'],['Patient','700 ms','Patient']]
  const scales: Item[] = [['Small','82%','Small'],['Compact','90%','Compact'],['Balanced','100%','Balanced'],['Expansive','112%','Expansive'],['Large','124%','Large'],['Wide','136%','Wide']]
  const percent = (v: number) => Math.round(v * 100)

  let snapshot = $state<Snapshot>()
  let icons = $state<Record<string, string>>({})
  let wallpaper = $state<string | null>(null)
  let meter = $state(0)
  let refused = $state(false)
  let minute = $state(new Date())
  let city = $state<string | null>(null)
  let query = $state('')
  let page = $state(0)
  let from = $state(0)
  const chapters=['Models','Transcript','Writing','Dictionary','Editing','Context','Audio','Shortcuts']
  const chapterFor = (id:string) => {
    if(['voice_live_preview','transcript_lines','dictation_gesture','waveform_gain','smooth_pauses','deepgram_terms'].includes(id))return 'Transcript'
    if(['voice_cleanup_style','voice_polish','app_styles','automatic_styles','style_instructions'].includes(id))return 'Writing'
    if(id==='phrases')return 'Dictionary'
    if(['review_edits','voice_insert_mode','follow_focus'].includes(id))return 'Editing'
    if(['circle','circle_while_dictating','screen_context'].includes(id))return 'Context'
    if(['speech','sounds','voice_speak_replies','reply_seconds'].includes(id))return 'Audio'
    if(['voice_shortcuts','standalone_import'].includes(id))return 'Shortcuts'
    return 'Models'
  }
  let chapter=$state('Models')
  type Stop={page:number;scroll:number;chapter:string}
  let previousPages=$state<Stop[]>([])
  let nextPages=$state<Stop[]>([])
  let lightSystem=$state(false)
  let pick = $state(0)
  let found = $state('')
  let voiceJob = $state<import('./shell').VoiceJob>()
  let scene = $state('Rest')
  let surface = $state('all')
  let scrolled = $state(false)
  // A wide window sets the desktop preview beside the settings.
  let wide = $state(false)
  let main = $state<HTMLElement>()
  let notebook=$state<ReturnType<typeof Notebook>>()
  let reader=$state<ReturnType<typeof AskHistory>>()
  const sideSettings=()=>jump([2,'side_notch','Side Notch',''])
  async function newTimer(){
    navigate(10)
    await tick()
    notebook?.selectTimer()
  }
  let field = $state<HTMLInputElement>()
  let rail = $state<HTMLElement>()
  let collapsed = $state(false)
  let article = $state<HTMLElement>()
  let plate = $state(0)
  let capture = $state<HotkeyCapture | null>(null)
  let flash = 0, toast = 0, captureErrTimer = 0
  // Settings the user has just moved. The shell's echo of an older value never overrides them.
  const touched = new Map<string, number>()
  const prefs = $derived(snapshot?.preferences)
  const scopeDepth = $derived(snapshot?.search_depths[snapshot.preferences.search_scope])
  const focus = $derived(prefs?.interface_style === 'Focus')
  const dither = $derived(prefs?.interface_style === 'Dither')
  let frames=$state.raw<Incoming['signal_frames']>()
  let maximized=$state(false)
  let replay=$state(0)
  const examples=['Listening','Searching','Thinking','Writing','Coding','Uploading','Syncing','Done'] as const
  provideSignals({get prefs(){return prefs!},get calm(){return still},get frames(){return frames}})
  let editingFocus = $state(false)
  // What Focus is set to, in words, while its options are folded away.
  const focusSummary = $derived(prefs ? prefs.focus_tone + ' tone, ' + (prefs.increase_contrast ? 'high-contrast' : prefs.focus_edges.toLowerCase())
    + ' borders, ' + prefs.focus_icons.toLowerCase() + ' icons.' + (prefs.focus_desktop ? ' Also on the desktop.' : '') : '')
  const iconStyle = $derived(focus ? prefs?.focus_icons : !prefs?.settings_icons ? 'Outline' : prefs.tint_settings_icons ? 'Accent' : 'Color')
  const light=$derived(prefs?.settings_theme==='Light'||(prefs?.settings_theme==='System'&&lightSystem))
  const showPreview=$derived(prefs?.preview_layout!=='Hidden'&&page!==13&&page!==12&&page!==11&&page!==10&&page!==9&&page!==5 &&
    (page!==4 || chapter==='Transcript' || prefs?.preview_layout==='Expanded'))
  const time = $derived(snapshot?.writable === false ? snapshot.clock : clockText(minute, prefs?.clock_format))
  const shortDate = $derived(snapshot?.writable === false ? 'Mon 14' : ['Sun','Mon','Tue','Wed','Thu','Fri','Sat'][minute.getDay()] + ' ' + minute.getDate())
  const enabled = $derived(dockTools.filter(key => prefs?.dock_suite[key]))
  const toolNames = ['Dictate', 'Capture', 'Search', 'Settings']
  const shortcuts = $derived([prefs?.hotkeys.dictate, prefs?.hotkeys.capture_region, prefs?.hotkeys.search, 'Ctrl+,'])
  const pinned = $derived(snapshot?.dock_pins.filter(p => !p.open_only) ?? [])
  function setCity(value: string) {
    change({ weather_location: [...value.replace(/[\x00-\x1f\x7f-\x9f]/g, '').trim()].slice(0, 80).join('') })
    city = null
  }
  const calm = $derived(!!prefs?.reduced_motion || !!(prefs?.follow_windows_motion && snapshot?.system_reduced))
  const still = $derived(calm || !prefs?.fades)
  const opaque = $derived(!!prefs?.reduce_transparency || !!(prefs?.follow_windows_transparency && snapshot?.system_opaque))
  const effective = $derived(snapshot && (calm!==prefs?.reduced_motion || opaque!==prefs?.reduce_transparency)
    ? {...snapshot,preferences:{...snapshot.preferences,reduced_motion:calm,reduce_transparency:opaque}} : snapshot)
  const prefsLive = $derived(prefs ? ramp(prefs.accent).live : 0)
  const theme = $derived(prefs && themes.find(t => t.material === prefs.material && t.live === prefsLive))
  const previewTheme=$derived(page===0 && trial!==null?themes[trial]:undefined)
  const shownSnapshot=$derived(effective && previewTheme ? {...effective,preferences:{
    ...effective.preferences, material:previewTheme.material, accent:previewTheme.accent,
    accent_tint:previewTheme.tint, surface_overrides:false
  }} : effective)
  const character=$derived(prefs ? characterOf(prefs) : 'Custom')
  // Whether any surface is drawn in glass now, so the glass sliders have something to move.
  const glassy=$derived(!!snapshot && !!prefs && SURFACE_NAMES.some(([key]) =>
    snapshot!.materials.find(m => m.id === lookOf(prefs!, key).material)?.glass))
  // The Dock items a small picture can draw, and whether there is a choice of display to make.
  const apps = $derived(tiles(snapshot?.dock_pins ?? []))
  const mini = $derived([...enabled.map(key => 'suite:' + dockTools.indexOf(key)), ...apps.map(a => a.id)].slice(0, 5))
  const many = $derived((snapshot?.displays.length ?? 0) > 1)
  const full = $derived(!!snapshot && pinned.length >= snapshot.max_pins)
  /** What an item without an icon of its own is drawn as, and what it is called under its name. */
  const glyphOf = (pin: Pin) => pin.kind === 'Spacer' ? (pin.style === 'Divider' ? 'divider' : 'spacer')
    : ({ 'widget:volume': 'suite5', 'widget:media': 'suite6', 'widget:system': 'suite4', 'shortcut:recycle-bin': 'bin' } as Record<string, string>)[pin.id]
      ?? (pin.kind === 'Shortcut' || pin.kind === 'Folder' ? 'folder' : 'app')
  const kindOf = (pin: Pin) => pin.kind === 'Shortcut' || pin.kind === 'Widget' || pin.kind === 'Folder' ? pin.kind : ''
  const finds = $derived.by(() => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
    if (!words.length || !snapshot) return []
    const apps: Find[] = pinned.map(p => [1, 'pins', p.name, 'pinned app'])
    const connectors: Find[] = snapshot.catalog.map(({config, description}) => [8, 'connector-' + config.id, config.name, 'Connectors token endpoint discover tools ' + description])
    // Rank before truncating. A direct name match should always survive
    // when many other controls include the same word in their search hints.
    const phrase = words.join(' ')
    const matches = []
    for (const item of [...index, ...apps, ...connectors]) {
      const label = item[2].toLowerCase()
      const hints = item[3].toLowerCase()
      if (!words.every(w => label.includes(w) || hints.includes(w))) continue
      // A style name is a visible choice. Show the picker before settings
      // belonging to that style, even when a different style is active.
      const style = item[1] === 'interface_style' && ['sable','dither','focus'].includes(phrase)
      const rank = label === phrase || style ? 0 : label.startsWith(phrase) ? 1
        : words.every(w => label.includes(w)) ? 2 : hints.includes(phrase) ? 3 : 4
      matches.push({item, rank})
    }
    return matches.sort((a,b) => a.rank - b.rank).slice(0, 8).map(m => m.item)
  })
  const counts = $derived(pages.map((_, i) => finds.filter(f => f[0] === i).length))
  const paths = $derived(snapshot ? [...new Set([...snapshot.folders, ...snapshot.fixed_drives, ...snapshot.custom])] : [])
  $effect(() => { document.documentElement.classList.toggle('calm', still) })
  $effect(() => { if (prefs) apply(prefs.accent) })
  $effect(() => { void query; pick = 0 })
  $effect(() => {
    void [page, prefs?.settings_density, focus, collapsed]
    const current = rail?.querySelector<HTMLElement>('button.current')
    if (!rail || !current) return
    plate = current.offsetTop
    if (plate < rail.scrollTop || plate + current.offsetHeight > rail.scrollTop + rail.clientHeight)
      current.scrollIntoView({block:'nearest'})
  })

  function startHotkeyCapture(action: HotkeyKey) {
    clearTimeout(captureErrTimer)
    capture = { action, keys: '', done: false, cancelled: false, error: null }
    send('hotkey_capture_start', { action })
  }
  function cancelHotkeyCapture() {
    clearTimeout(captureErrTimer)
    if (capture && !capture.done && !capture.cancelled) {
      capture = null
      send('hotkey_capture_cancel')
    }
  }
  function resetHotkeys() {
    cancelHotkeyCapture()
    change({ hotkeys: { ...DEFAULT_HOTKEYS } })
  }
  function resetHotkey(action: HotkeyKey) {
    if (!prefs) return
    cancelHotkeyCapture()
    change({ hotkeys: { ...prefs.hotkeys, [action]: DEFAULT_HOTKEYS[action] } })
  }

  function revisit(forward:boolean){
    const target=(forward?nextPages:previousPages).pop()
    if(!target||!main)return
    const trail=forward?previousPages:nextPages
    trail.push({page,chapter,scroll:main.scrollTop})
    navigate(target.page,true,target.chapter)
    tick().then(()=>{if(main) main.scrollTop=target.scroll})
  }
  function navigate(i: number, history=false, destination='Models') {
    if ((i === page && (i!==4 || chapter===destination)) || !pages[i]) return
    // Finish editing while the outgoing page and its input context still exist.
    const active = document.activeElement
    if (active instanceof HTMLElement && main?.contains(active) && active.matches('input,textarea,[contenteditable]')) active.blur()
    if(!history){
      previousPages=[...previousPages.slice(-29),{page,chapter,scroll:main?.scrollTop??0}]
      nextPages=[]
    }
    cancelHotkeyCapture()
    // Control Visibility opens the Notch on the stage; Voice previews Listening.
    scene = i===8?'Lookup':i===7?'Agents':i===6?'Expanded':i===4?'Listening':'Rest'
    query=''
    trial=null
    chapter=destination
    from = page; page = i; surface = pages[i].surface
    scrolled = false
    if (main) main.scrollTop = 0
    send('page', { tab: i })
  }
  let motionUndo=$state<Patch>()
  const motionChanged=$derived(!!prefs && Object.entries(snapshot?.dock_motion_defaults??{}).some(([key,v])=>prefs?.[key as keyof Prefs]!==v))
  function resetDockMotion(){
    if(!prefs || !snapshot)return
    const values=snapshot.dock_motion_defaults
    const restore=Object.fromEntries(Object.keys(values).map(k=>[k,prefs?.[k as keyof Prefs]]))
    change(values)
    motionUndo=restore
    scene='Hover'
  }
  function undoDockReset(){
    if(motionUndo)change(motionUndo)
    motionUndo=undefined
    scene='Hover'
  }

  function change(patch: Patch) {
    if (!snapshot) return
    if (page===1 && Object.keys(patch).some(k=>k==='window_previews'||k.startsWith('preview_')&&k!=='preview_layout')){surface='dock';scene='Hover'}
    if (Object.keys(patch).some(k=>Object.hasOwn(snapshot?.dock_motion_defaults??{}, k)))motionUndo=undefined
    if (patch.hover_curve || patch.dock_tracking_ms !== undefined || patch.hover_reach !== undefined || patch.hover_lift !== undefined || patch.hover_ms || patch.magnification !== undefined) { surface = 'dock'; scene = 'Hover' }
    if (patch.bounce_count || patch.launch_bounce) { surface = 'dock'; scene = 'Launch' }
    if (Object.keys(patch).some(k=>page===3 && k.startsWith('preview_'))) {surface='search';scene='Searching'}
    if (patch.launcher_density || patch.search_layout || patch.search_category || patch.search_filters !== undefined || patch.search_type_labels !== undefined) { surface = 'search'; scene = 'Rest' }
    if (patch.search_file_details !== undefined) { surface = 'search'; scene = 'Files' }
    if (patch.notch_weather || patch.notch_order || patch.notch_sky !== undefined || patch.notch_temp !== undefined || patch.notch_clock !== undefined || patch.notch_date !== undefined || patch.notch_timer !== undefined) {surface='notch'; scene='Rest'}
    if (patch.dock_widget_style || patch.show_clock!==undefined || patch.show_weather!==undefined) { surface = 'dock'; scene = 'Rest' }
    if (patch.dock_widget_hover && prefs) { surface='dock'; scene=prefs.show_clock?'Clock':prefs.show_weather?'Weather':'Rest' }
    if (patch.default_expanded_tab) { surface = 'notch'; scene = 'Expanded' }
    if (patch.hub_items || patch.hub_prefer_shortcuts !== undefined || patch.hub_player_beside !== undefined) { surface = 'notch'; scene = patch.hub_items ? 'Hub' : 'Expanded' }
    if (patch.notch_width || patch.notch_visibility || patch.now_playing_side_ears !== undefined || patch.notch_trigger || patch.hover_open_delay) { surface = 'notch'; scene = 'Rest' }
    if (patch.measurement_system) {
      const us = patch.measurement_system === 'Us'
      patch.temperature_unit = us ? 'Fahrenheit' : 'Celsius'
      patch.clock_format = us ? 'Hour12' : 'Hour24'
    }
    // Reflect the preset immediately, even if a previous slider drag is
    // still being acknowledged by the host. A folder edit keeps its limit.
    if (patch.search_scope && patch.search_scope !== snapshot.preferences.search_scope && !patch.search_roots) {
      patch.max_depth ??= snapshot.search_depths[patch.search_scope]
      // Use the selected folders for the next checkbox click, even if the
      // native search worker hasn't sent the new snapshot yet.
      if (patch.search_scope === 'Quick') snapshot.roots = snapshot.folders.slice(0, 3)
      else if (patch.search_scope === 'Standard') snapshot.roots = [...snapshot.folders]
      else if (snapshot.custom.length) snapshot.roots = [...snapshot.custom]
    }
    if (patch.search_roots) snapshot.roots = [...patch.search_roots]
    Object.assign(snapshot.preferences, patch)
    for (const key of Object.keys(patch)) touched.set(key, Date.now())
    send('patch', { patch })
  }
  const hubName = (item: HubItem) => nameHub(item, snapshot)
  const hubKind = (item: HubItem) => 'Pin' in item ? 'Dock item' : 'Control' in item ? 'Control' : 'Timer' in item ? 'Timer' : ''
  const hubHas = (item: HubItem) => !!prefs?.hub_items.some(i => hubKey(i) === hubKey(item))
  const hubDefault = $derived(!!prefs && prefs.hub_items.length === HUB_DEFAULTS.length && prefs.hub_items.every((v, i) => 'Action' in v && v.Action === HUB_DEFAULTS[i]))
  const hubFull = $derived(!!prefs && prefs.hub_items.length >= HUB_MOST)
  const hubLast = $derived(!!prefs && prefs.hub_items.length < 2)
  /** Add a favourite to the end, or take it out. The Hub keeps at least one and at most eight. */
  function toggleHub(item: HubItem) {
    if (!prefs) return
    const key = hubKey(item), has = hubHas(item)
    if (has ? prefs.hub_items.length < 2 : prefs.hub_items.length >= HUB_MOST) return
    change({hub_items: has ? prefs.hub_items.filter(i => hubKey(i) !== key) : [...prefs.hub_items, item]})
  }
  // The resting Notch line: each part shows what it would read right now.
  const restDefault = $derived(!!prefs && prefs.notch_order.every((part, i) => part === NOTCH_ORDER[i]))
  const restAny = $derived(!!prefs && (prefs.notch_date || prefs.notch_clock || prefs.notch_sky || prefs.notch_temp))
  const restNow = $derived.by((): Record<NotchPart, string> => {
    const sky = snapshot?.weather
    return {
      Date: shortDate, Clock: time,
      Sky: sky ? sky.city : 'No reading yet',
      Temp: sky && prefs ? temperature(sky.c, prefs.temperature_unit) : 'No reading yet'
    }
  })
  function moveRest(from: number, to: number) {
    if (!prefs) return
    const next = [...prefs.notch_order]
    next.splice(to, 0, ...next.splice(from, 1))
    change({notch_order: next})
  }
  function moveHub(from: number, to: number) {
    if (!prefs) return
    const next = [...prefs.hub_items]
    next.splice(to, 0, ...next.splice(from, 1))
    change({hub_items: next})
  }
  function setCharacter(name: string) {
    if (name in GLASS_CHARACTERS) change({ ...GLASS_CHARACTERS[name as keyof typeof GLASS_CHARACTERS] })
  }
  function own(key: SurfaceKey, part: Partial<Look>) {
    if (prefs) change({ looks: { ...prefs.looks, [key]: { ...prefs.looks[key], ...part } } })
  }
  function root(path: string) {
    if (!snapshot) return
    const active = snapshot.roots
    change({ search_scope: 'Deep', search_roots: active.includes(path) ? active.filter(p => p !== path) : [...active, path] })
  }
  /** Play a state on the stage and on the desktop Notch. */
  function play(state: string) {
    scene = state
    if (page === 7 || page === 8 || surface === 'search' || surface === 'dock') return
    send('preview_notch_state', { state: ({ Hover: 'Rest', Launch: 'Rest', Searching: 'Searching Web', Actions: 'Rest', Recording: 'Rest' } as Record<string, string>)[state] ?? state })
  }
  /** Open the page a setting lives on, bring its row into view and ring it. */
  async function jump([to, id]: Find) {
    query = ''
    field?.blur()
    navigate(to,false,chapterFor(id))
    if (id.startsWith('hub_')) scene='Hub'
    if (to===2 && id==='notch_weather') id='notch_order'
    if (to===2 && ['notch_clock','notch_timer','notch_date','notch_order','notch_sky','notch_temp'].includes(id)) scene='Rest'
    if ((id==='dither_strength' || id==='dither_accent') && !dither) id='interface_style'
    if (id.startsWith('signal_') && prefs?.signal_mode==='Classic') id='signal_mode'
    // Light response shows with animated lights only.
    if (id==='signal_response' && (still || !prefs?.icon_micro_animations || prefs?.signal_mode!=='Matrix')) id='signal_mode'
    if (to === 0 && id.startsWith('focus_')) {
      editingFocus = true
      if (!focus) id = 'interface_style'
    }
    await tick()
    if (to === 4 && !document.getElementById('s-' + id)) {
      id = chapter==='Editing'?'voice_insert_mode':chapter==='Transcript'?'voice_live_preview':chapter==='Writing'?'voice_cleanup_style':'voice_mode'
    }
    const details=document.getElementById('s-'+id)?.closest('details')
    if(details) details.open=true
    document.getElementById('s-' + id)?.scrollIntoView({ block: ['hotkey','app_styles','voice_shortcuts'].includes(id)?'start':'center', behavior: still ? 'auto' : 'smooth' })
    found = id
    clearTimeout(flash)
    flash = setTimeout(() => found = '', 1900)
  }
  // A field can handle Escape or Enter before the window's shortcut handler.
  // Keep IME keys out of those handlers without cancelling native text input.
  function compositionKey(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) e.stopPropagation()
  }
  function filterKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (finds.length) pick = (pick + (e.key === 'ArrowDown' ? 1 : finds.length - 1)) % finds.length
    } else if (e.key === 'Enter' && finds[pick]) jump(finds[pick])
  }
  function choiceKey(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || !(e.currentTarget instanceof HTMLElement)) return
    const list = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('button[role=radio]:enabled'))
    const i = list.findIndex(button => button === e.target)
    if (i < 0) return
    const next = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? (i + 1) % list.length
      : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? (i + list.length - 1) % list.length
      : e.key === 'Home' ? 0 : e.key === 'End' ? list.length - 1 : -1
    if (next < 0) return
    e.preventDefault()
    list[next].focus()
    list[next].click()
  }
  function railKey(e: KeyboardEvent) {
    if(e.altKey||e.ctrlKey||e.metaKey) return
    const order=groups.flatMap(g=>g.pages)
    const n=order.length, current=order.indexOf(page)
    const to = e.key === 'ArrowDown' ? (current + 1) % n : e.key === 'ArrowUp' ? (current + n - 1) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1
    if (to < 0) return
    e.preventDefault()
    navigate(order[to])
    rail?.querySelectorAll<HTMLButtonElement>('button')[to]?.focus()
  }
  function keys(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return
    if (capture && !capture.done && !capture.cancelled) return
    const typing = e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement || (e.target instanceof HTMLInputElement && e.target.type !== 'range')
    // A customizable select delivers keys to the focused option. Leave
    // navigation, typeahead and dismissal to the browser while it is open.
    if(e.defaultPrevented || e.target instanceof HTMLOptionElement ||
      (e.target instanceof HTMLSelectElement && e.target.matches(':is(:open)')))return
    if(e.key==='F6'){
      e.preventDefault()
      const regions=[field,rail?.querySelector<HTMLElement>('button.current'),main]
      const current=e.target===field?0:rail?.contains(e.target as Node)?1:2
      regions[(current+(e.shiftKey?2:1))%3]?.focus({preventScroll:true})
    }else if(e.altKey&&!typing&&(e.key==='ArrowLeft'||e.key==='ArrowRight')){
      e.preventDefault();revisit(e.key==='ArrowRight')
    }else if (e.key === 'Escape') {
      if (document.querySelector(':is(:popover-open)')) return
      e.preventDefault()
      if (query) { query = ''; field?.blur() } else if (typing) (e.target as HTMLElement).blur(); else send('window_close')
    } else if ((e.ctrlKey && e.key.toLowerCase() === 'f') || (e.key === '/' && !typing)) {
      e.preventDefault()
      field?.focus()
      field?.select()
    } else if (e.ctrlKey && e.key >= '0' && e.key <= '9') {
      e.preventDefault()
      navigate(e.key==='0'?9:+e.key - 1)
    }
  }
  function mark(label: string) {
    const q = query.trim().split(/\s+/)[0] ?? '', at = label.toLowerCase().indexOf(q.toLowerCase())
    return at < 0 || !q ? [label, '', ''] : [label.slice(0, at), label.slice(at, at + q.length), label.slice(at + q.length)]
  }
  onMount(() => {
    const system=matchMedia('(prefers-color-scheme: light)')
    const sync=()=>lightSystem=system.matches
    sync()
    system.addEventListener('change',sync)
    // The same width as the two-column rule in atelier.css.
    const roomy=matchMedia('(min-width:1500px)')
    const fit=()=>wide=roomy.matches
    fit()
    roomy.addEventListener('change',fit)
    const handle = async (data: Incoming) => {
      if (data.signal_frames) frames=data.signal_frames
      if (data.window) maximized=!!data.window.maximized
      if (data.assets) {
        icons = { ...icons, ...data.assets.icons }
        if (data.assets.wallpaper !== undefined) wallpaper = data.assets.wallpaper
      }
      if (data.meter !== undefined) meter = data.meter
      if (data.voice_job) voiceJob = data.voice_job
      if(data.update&&snapshot) snapshot.update=data.update
      if (data.hardware_result && !data.hardware_result.ok) {
        refused = true
        clearTimeout(toast)
        toast = setTimeout(() => refused = false, 3200)
      }
      if (data.hotkey_capture) {
        clearTimeout(captureErrTimer)
        if (data.hotkey_capture.cancelled || (data.hotkey_capture.done && !data.hotkey_capture.error)) {
          capture = null
        } else {
          capture = data.hotkey_capture
          if (data.hotkey_capture.done && data.hotkey_capture.error) {
            captureErrTimer = setTimeout(() => { capture = null }, 4200)
          }
        }
      }
      if (data.connector_job) connectorJob = data.connector_job
      if (data.state) {
        const first = !snapshot
        // Keep what was set here in the last moment: this state may have left before it arrived.
        if (snapshot) for (const [key, at] of touched) {
          if (Date.now() - at < 600) (data.state.preferences as Record<string, unknown>)[key] = (snapshot.preferences as Record<string, unknown>)[key]
          else touched.delete(key)
        }
        snapshot = data.state
        await tick()
        if (first) send('ready')
      }
      if (data.exercise) {
        // The proof drives real controls: a shape, a visualizer and a stage state.
        navigate(1)
        await tick()
        main?.querySelector<HTMLButtonElement>('[data-set="dock_shape:Rectangular"]')?.click()
        navigate(2)
        await tick()
        main?.querySelector<HTMLButtonElement>('[data-set="voice_visual:Halftone"]')?.click()
        main?.querySelectorAll<HTMLButtonElement>('[data-moods] [role=radio]')[4]?.click()
      }
      // The Dock's own menu opens Settings on a page.
      if (data.tab !== undefined) navigate(data.tab,false,chapterFor(data.section??''))
      if (data.item!=null) {
        await tick()
        if(data.tab===11) reader?.openTurn(data.item)
        if(data.tab===10) {
          if(data.item===0)notebook?.selectTimer()
          else await notebook?.revealNote(data.item)
        }
        if(data.tab===2)await sideSettings()
      }
      if (data.tab !== undefined && data.capture) {
        // Only the proof asks for a capture. Its window opens on the real desktop, so a
        // pointer resting there would paint a hover into the picture.
        document.documentElement.style.pointerEvents = 'none'
        // A capture shows each page with its surface doing something.
        scene = ['Rest', 'Hover', 'Listening', 'Searching', 'Listening', 'Rest', 'Expanded', 'Agents', 'Lookup'][data.tab] ?? 'Rest'
        await tick()
        if (data.tab===0 && data.section==='activity_week' && snapshot) {
          const panel = main!.querySelector<HTMLElement>('#s-dictation_activity')!
          const totals = () => Array.from(panel.querySelectorAll('strong'), node=>Number(node.textContent?.replaceAll(',','')))
          const click = async (selector:string) => {
            panel.querySelector<HTMLButtonElement>(selector)!.click()
            await tick()
          }
          const activity = snapshot.activity
          const monday = snapshot.preferences.measurement_system==='Metric'
          const weekly = monday ? 3607 : 4232
          if(totals().join()!==[987,weekly,8562,7].join()) throw new Error('Unexpected activity totals')
          await click('[aria-expanded=false]')
          await click('[aria-label="Previous week"]')
          const firstDay=()=>panel.querySelector('time')?.dateTime
          if(firstDay()!==(monday?'2026-12-21':'2026-12-20')) throw new Error('Previous week failed')
          await click('[aria-label="Next week"]')
          if(!panel.querySelector('time[aria-current=date]')) throw new Error('Return to current week failed')
          // Exercise the state replacement that occurs while Settings stays open.
          snapshot.activity={...activity,days:{...activity.days,[activity.today]:1000}}
          await tick()
          if(totals().join()!==[1000,weekly+13,8575,7].join()) throw new Error('Activity failed to refresh')
          snapshot.activity={...activity,today:'2027-01-04'}
          await tick()
          if(totals().join()!==[0,0,8562,7].join()) throw new Error('Week rollover failed')
          snapshot.activity=activity
          await tick()
        }
        if(data.tab===12 && data.section?.startsWith('memory')) {
          const root=()=>main?.querySelector('#s-memory')
          for(let i=0;i<60&&!root()?.querySelector('.entry');i++)await new Promise(resolve=>setTimeout(resolve,30))
          const find=root()?.querySelector<HTMLInputElement>('input[type=search]')
          if(!find)throw new Error('Missing memory fixture')
          find.value='desktop apps';find.dispatchEvent(new Event('input',{bubbles:true}));await tick()
          if(root()?.querySelectorAll('.entry').length!==1)throw new Error('Topic filter failed')
          find.value='';find.dispatchEvent(new Event('input',{bubbles:true}));await tick()
          root()?.querySelector<HTMLButtonElement>('button[aria-label="Edit memory"]')?.click();await tick()
          if(root()?.querySelector<HTMLInputElement>('#memory-topics')?.value!=='Sable, desktop apps'||root()?.querySelector('[aria-label="Allow in cloud Ask"]')?.getAttribute('aria-checked')!=='false')throw new Error('Private memory editor did not load')
          if(data.section==='memory'){
            const body=root()?.querySelector('textarea')
            if(!body)throw new Error('Missing memory editor')
            const key=(options:KeyboardEventInit)=>body.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,cancelable:true,...options}))
            for(const options of [{key:'Escape',isComposing:true},{key:'Enter',ctrlKey:true,keyCode:229}]){
              const untouched=key(options)
              await tick()
              if(!untouched||!body.isConnected)throw new Error('Memory shortcut interrupted composition')
            }
            key({key:'Escape'});await tick()
            if(root()?.querySelector('textarea'))throw new Error('Escape did not dismiss the draft')
            root()?.querySelector<HTMLButtonElement>('button[aria-label="Edit memory"]')?.click();await tick()
            if(!root()?.querySelector('textarea'))throw new Error('Draft did not reopen')
            root()?.querySelector<HTMLButtonElement>('.end button')?.click();await tick()
            if(root()?.querySelector('textarea'))throw new Error('Cancel draft failed')
          }
        }
        if(data.tab===11 && data.section==='answers') {
          // The isolated WebView receives its sample through the live reader channel.
          for(let i=0;i<50&&!main?.querySelector('.turn');i++)await new Promise(resolve=>setTimeout(resolve,30))
          const find=main?.querySelector<HTMLInputElement>('#s-answers input')
          if(!find||!main?.querySelector('.turn'))throw new Error('No answer fixture')
          find.value='sundial';find.dispatchEvent(new Event('input',{bubbles:true}));await tick()
          if(main?.querySelectorAll('.turn').length!==1||!main.querySelector('.paper mark'))throw new Error('Full answer lookup failed')
          find.value='';find.dispatchEvent(new Event('input',{bubbles:true}));await tick()
          const stars=main?.querySelector<HTMLButtonElement>('[aria-label="Starred only"]')
          stars?.click();await tick()
          if(main?.querySelectorAll('.turn').length!==2)throw new Error('Star filter failed')
          stars?.click();await tick()
          main?.querySelector<HTMLButtonElement>('#s-answers .primary')?.click();await tick()
          if(!main?.querySelector('#s-answers .actions p'))throw new Error('Missing follow-up consent')
          main?.querySelector<HTMLButtonElement>('#s-answers .actions button')?.click();await tick()
          main?.querySelector<HTMLButtonElement>('#s-answers [aria-label="Copy answer"]')?.click()
        }
        // Exercise the real pickers in the isolated review window.
        if (data.section==='app_styles' && data.tab===4){
          const chip=main?.querySelector<HTMLButtonElement>('#s-app_styles .chips button[title$="Formal"]')
          const slack=main?.querySelector<HTMLElement>('#s-app_styles .client[aria-label="Slack"]')
          if(!slack||!chip||!prefs)throw new Error('Writing fixture missing')
          const dataTransfer=new DataTransfer()
          const drag=(el:HTMLElement,type:string)=>el.dispatchEvent(new DragEvent(type,{bubbles:true,cancelable:true,dataTransfer}))
          drag(slack,'dragstart')
          drag(chip,'dragover')
          drag(chip,'drop')
          await tick()
          if(!prefs.app_writing_styles.some(r=>r.app==='slack'&&r.style==='Formal'))throw new Error('Style drop failed')
          main?.querySelector<HTMLButtonElement>('#s-app_styles .guide button')?.click()
          await tick()
          if(prefs.app_writing_styles.some(r=>r.app==='slack'))throw new Error('Style undo failed')
          const find=main?.querySelector<HTMLInputElement>('#s-app_styles input[type=search]')
          if(!find)throw new Error('No app search')
          find.value='C:\\Apps\\SLACK.EXE'
          find.dispatchEvent(new Event('input',{bubbles:true}))
          await tick()
          if(main?.querySelectorAll('#s-app_styles .client').length!==1)throw new Error('Path lookup failed')
          for (const [query,title] of [['Claude Code','Claude'],['T3 Code','T3 Code'],['Codex','Codex'],['ChatGPT','ChatGPT']]){
            find.value=query
            find.dispatchEvent(new Event('input',{bubbles:true}))
            await tick()
            const style=main?.querySelector<HTMLSelectElement>('#s-app_styles .client[aria-label="'+title+'"] select')
            if(style?.value!=='Code')throw new Error('Missing Coding assignment for '+query)
          }
          find.value=''
          find.dispatchEvent(new Event('input',{bubbles:true}))
          await tick()
        }
        if (data.section === 'hub_shortcuts') {
          const down = main?.querySelector<HTMLButtonElement>('.hub-list .pin button[aria-label$=" down"]')
          if (!down || !prefs) throw new Error('Missing Hub favourites')
          const [first, second] = prefs.hub_items.map(hubKey)
          down.click()
          await tick()
          if (hubKey(prefs.hub_items[0])!==second || hubKey(prefs.hub_items[1])!==first) throw new Error('Hub move failed')
          main?.querySelector<HTMLButtonElement>('.hub-list .pin:nth-child(2) button[aria-label$=" up"]')?.click()
          await tick()
          if (hubKey(prefs.hub_items[0])!==first) throw new Error('Hub move back failed')
        }
        if(data.section==='dock_motion' && prefs && snapshot){
          scene='Hover'
          const before=prefs.dock_tracking_ms
          prefs.dock_tracking_ms=75
          await tick()
          const button=main?.querySelector<HTMLButtonElement>('[data-reset-motion]')
          if(!button || button.disabled)throw new Error('Dock motion reset unavailable')
          button.click()
          await tick()
          if(!button.disabled || !motionUndo || motionChanged)throw new Error('Dock reset failed')
          undoDockReset()
          if(prefs.dock_tracking_ms!==75)throw new Error('Dock undo failed')
          prefs.dock_tracking_ms=before
        }
        if (data.section?.startsWith('notch_') && data.tab===2) {surface='notch';scene='Rest'}
        if (data.section==='side_notch_scale' && data.tab===2 && field) {
          // Offline Settings proof. A composing keystroke belongs to the
          // text service, and changing pages must blur the old editor first.
          navigate(1)
          await tick()
          const editor=main?.querySelector<HTMLInputElement>('#city')
          if (!editor) throw new Error('Missing location editor')
          editor.focus()
          // An inactive proof window updates activeElement without sending
          // a native blur event. Check it before Svelte unmounts the page.
          if (document.activeElement!==editor) throw new Error('Location editor did not take focus')
          editor.dispatchEvent(new KeyboardEvent('keydown',{key:'3',ctrlKey:true,isComposing:true,bubbles:true}))
          await tick()
          if (!editor.isConnected) throw new Error('Shortcut interrupted composition')
          editor.dispatchEvent(new KeyboardEvent('keydown',{key:'3',ctrlKey:true,bubbles:true}))
          if (document.activeElement===editor || !editor.isConnected) throw new Error('Editor still focused at page change')
          await tick()
          if (editor.isConnected) throw new Error('Shortcut did not change the page')
          field.focus()
          field.value='side notch scale'
          field.dispatchEvent(new Event('input',{bubbles:true}))
          await tick()
          if (finds[0]?.[1]!=='side_notch_scale') throw new Error('Side Notch scale not searchable')
          field.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',isComposing:true,bubbles:true}))
          if (!query) throw new Error('Escape interrupted composition')
          field.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}))
          if (query) throw new Error('Escape did not clear Settings search')
        }
        if (data.section==='timer') notebook?.selectTimer()
        if (data.section==='dock_widget_hover') {surface='dock';scene='Clock'}
        if (data.section==='dock_widget_delay_ms') {surface='dock';scene='Weather'}
        if (data.section === 'search_file_details') {surface = 'search'; scene = 'Files'}
        if (data.section === 'max_depth' && prefs && snapshot) {
          const slider = main?.querySelector<HTMLInputElement>('#s-max_depth input')
          const reset = main?.querySelector<HTMLButtonElement>('[data-reset-depth]')
          if (!slider || !reset) throw new Error('Missing folder depth controls')
          for (const scope of ['Deep', 'Quick', 'Standard']) {
            main?.querySelector<HTMLButtonElement>('[data-set="search_scope:' + scope + '"]')?.click()
            await tick()
            const depth = snapshot.search_depths[scope]
            if (prefs.search_scope !== scope || slider.valueAsNumber !== depth) throw new Error('Wrong search preset depth')
            if (scope === 'Standard' && main?.querySelectorAll('#s-roots input:checked').length !== snapshot.folders.length)
              throw new Error('Standard folders did not follow the preset')
            slider.value = slider.max
            slider.dispatchEvent(new Event('input', { bubbles:true }))
            await tick()
            if (prefs.max_depth !== 0 || reset.disabled) throw new Error('Unlimited depth failed')
            reset.click()
            await tick()
            if (slider.valueAsNumber !== depth || !reset.disabled) throw new Error('Reset depth failed')
          }
          scene = 'Files'
        }
        if (data.section === 'search_category') {
          const picker = main?.querySelector<HTMLSelectElement>('#search-group')
          if (!picker) throw new Error('Missing search category')
          for (const group of ['Apps','Settings']) {
            picker.value = group
            picker.dispatchEvent(new Event('change',{bubbles:true}))
            await tick()
            if (!document.querySelector('.filters .current') || document.querySelector('.search .kind')?.textContent!==group)
              throw new Error('Preview did not follow search category')
          }
        }
        if (data.section === 'interface_style') {
          const style = document.querySelector('#s-interface_style [role=radiogroup]')
          for (const key of ['Home', 'ArrowRight', 'End']) {
            style?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
            await tick()
            if (!!document.querySelector('.window.focus') !== (key === 'End') ||
              !!document.querySelector('.window.dither') !== (key === 'ArrowRight')) throw new Error('Interface style did not switch')
          }
          main?.querySelector<HTMLButtonElement>('#s-presets button:last-child')?.click()
          await tick()
          if (!main?.querySelector('#s-presets button:last-child[aria-pressed=true]')) throw new Error('Eclipse theme did not apply')
        }
        if (data.section === 'focus_tone') {
          main?.querySelector<HTMLButtonElement>('[aria-controls="focus-options"]')?.click()
          await tick()
          if (!document.querySelector('#s-focus_tone')?.getClientRects().length) throw new Error('Focus customization did not open')
          const desktop = main?.querySelector<HTMLButtonElement>('#s-focus_desktop [role=switch]')
          if (!desktop) throw new Error('Missing desktop style switch')
          for (const enabled of [false, true]) {
            desktop.click()
            await tick()
            if (!!document.querySelector('.window.desktop-focus') !== enabled ||
              desktop.getAttribute('aria-checked') !== String(enabled)) throw new Error('Desktop scope did not switch')
          }
        }
        if (data.section === 'settings_search' && field) {
          field.focus()
          for (const [term, first] of [['focus','interface_style'], ['Dither','interface_style'], ['Focus borders','focus_edges'], ['Eclipse','presets'], ['glass','glass_character']]) {
            field.value = term
            field.dispatchEvent(new Event('input', { bubbles: true }))
            await tick()
            if (finds[0]?.[1] !== first) throw new Error('Wrong first result for ' + term)
          }
          if (finds[1]?.[1] !== 'glass') throw new Error('Missing glass finish controls')
          field.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
          await tick()
          if (!document.querySelector('#find-1[aria-selected=true]')) throw new Error('Settings search did not advance')
        }
        const controls = data.section === 'focus_tone' ? ['focus_tone', 'focus_edges', 'focus_icons']
          : ['corner_style', 'settings_icons', 'glass','dock_widget_style','side_notch_scale'].includes(data.section ?? '') ? [data.section] : []
        for (const control of controls) {
          const row = document.getElementById('s-' + control)
          const selected = () => row?.querySelector<HTMLButtonElement>('[role=radio][aria-checked=true]')
          const initial = selected()
          if (!initial) throw new Error('Missing selection in ' + control)
          for (const key of ['ArrowRight', 'ArrowLeft']) {
            selected()?.dispatchEvent(new KeyboardEvent('keydown', {key, bubbles:true, cancelable:true}))
            await tick()
            if (!selected() || (selected() === initial) !== (key === 'ArrowLeft'))
              throw new Error('Arrow navigation failed in ' + control)
          }
          initial.blur()
        }
        if (data.overview && data.tab===4 && data.section==='voice_live_preview') {
          // Offline navigation smoke test. Reach the same transcript by
          // keyboard, history and search, including the hidden-panel case.
          const current=()=>main?.querySelector('.chapters [aria-checked=true]')?.textContent?.trim()
          const shortcut=(key:string)=>window.dispatchEvent(new KeyboardEvent('keydown',{key,altKey:true,cancelable:true}))
          main?.querySelector('.chapters [aria-checked=true]')?.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true,cancelable:true}))
          await tick()
          if(current()!=='Writing') throw new Error('Voice arrow navigation failed')
          shortcut('ArrowLeft')
          await tick()
          if(current()!=='Transcript') throw new Error('Voice history failed')
          shortcut('ArrowRight')
          await tick()
          if(current()!=='Writing') throw new Error('Voice forward navigation failed')
          await jump([4,'voice_live_preview','',''])
          if(current()!=='Transcript'||!main?.querySelector('#s-voice_live_preview')?.getClientRects().length)
            throw new Error('Voice search landed in a hidden section')
          found=''
          if(main) main.scrollTo({top:0,behavior:'instant'})
        }
        if (data.section==='signal_color') {
          const menu=main?.querySelector<HTMLDetailsElement>('.signals details')
          if(!menu)throw new Error('Missing status light controls')
          menu.open=true
          await tick()
          if(menu.querySelectorAll('.samples canvas').length!==examples.length)throw new Error('Missing status light frames')
          for(const id of ['signal_mode','signal_color']){
            const radios=main?.querySelectorAll<HTMLButtonElement>('#s-'+id+' [role=radio]')
            if(!radios || radios.length!==3)throw new Error('Missing choices for '+id)
            const initial=Array.from(radios).find(button=>button.ariaChecked==='true')
            radios[1].click()
            await tick()
            if(radios[1].ariaChecked!=='true')throw new Error('Cannot change '+id)
            initial?.click()
            await tick()
          }
        }
        if (data.section==='phrases'){
          const field=document.querySelector<HTMLInputElement>('#try-spelling')
          if(field){
            field.value='check 11 labs and open router'
            field.dispatchEvent(new Event('input',{bubbles:true}))
            await tick()
            const selector=main?.querySelector<HTMLSelectElement>('[aria-label="Built-in term category"]')
            if(selector && selector.options.length>1) {
              selector.selectedIndex=1
              selector.dispatchEvent(new Event('change',{bubbles:true}))
              await tick()
              if(!main?.querySelector('.builtin .term'))throw new Error('Missing category terms')
            }
          }
        }
        if (data.tab === 8) document.querySelector<HTMLButtonElement>('#s-connector-github > button')?.click()
        // With more than one display, the picture is of where each surface is placed: its
        // Display row, under the heading of the section it is the first row of.
        const row = document.getElementById('s-' + (data.section ?? ['', 'dock_screens', 'notch_screens', 'search_screen'][data.tab]))
        const head = row?.parentElement?.previousElementSibling
        if(row?.closest('details')) {
          row.closest('details')!.open=true
          await tick()
        }
        if(data.section==='signal_color')row?.closest('.signals')?.scrollIntoView({block:'center'})
        else if (data.section==='activity_week' || data.section==='dictation_activity') document.getElementById('s-dictation_activity')?.scrollIntoView({block:'center'})
        else if (data.section && !data.overview) row?.scrollIntoView({block:['hotkey','app_styles','voice_shortcuts'].includes(data.section)?'start':'center'})
        else if(!data.overview) (row?.previousElementSibling || head?.tagName !== 'H2' ? row : head)?.scrollIntoView({ block: 'start' })
        // Only the offline review host asks for this. These harmless
        // actions cross the same message bridge as real update requests.
        if(data.overview && data.tab===9) {
          const action=snapshot?.update.ready?'confirm':snapshot?.update.available?'download':'check'
          main?.querySelector<HTMLButtonElement>('[data-update="'+action+'"]')?.click()
          await tick()
          if(action==='confirm' && !main?.querySelector('[data-update="install"]'))throw new Error('Update confirmation did not appear')
        }
        await document.fonts.ready
        setTimeout(() => send('rendered', { tab: data.tab }), 900)
      }
    }
    const bootHost = window as unknown as { __sableBoot?: { take: () => Incoming[] } }
    const boot = bootHost.__sableBoot
    const queued = boot?.take() ?? []
    delete bootHost.__sableBoot
    let chain = Promise.resolve()
    const enqueue = (data: Incoming) => { chain = chain.then(() => handle(data)) }
    const onMessage = (e: MessageEvent<Incoming>) => enqueue(e.data)
    web.addEventListener('message', onMessage)
    for (const data of queued) enqueue(data)
    if (!boot) send('hydrate')
    const stop=everyMinute(() => minute = new Date())
    return ()=>{system.removeEventListener('change',sync);roomy.removeEventListener('change',fit);web.removeEventListener('message',onMessage);stop()}
  })
</script>

<svelte:window onkeydowncapture={compositionKey} onkeydown={keys}/>
{#snippet toggle(label: string, field: keyof Prefs, hint = '', off = false)}
  <div class="row" id={'s-' + field} class:found={found === field} class:off inert={off}><div>{label}{#if hint}<small>{hint}</small>{/if}</div>
    <Switch {label} checked={!!prefs?.[field]} onchange={v => change({ [field]: v })}/>
  </div>
{/snippet}
{#snippet slider(id: string, label: string, value: number, min: number, max: number, format: (v: number) => string, set: (v: number) => void, hint = '', off = false, step = 1)}
  <div class="row" id={'s-' + id} class:found={found === id} class:off inert={off}><div>{label}{#if hint}<small>{hint}</small>{/if}</div>
    <div class="range"><Slider {label} {value} {min} {max} {format} {step} onchange={set}/><output>{format(value)}</output></div>
  </div>
{/snippet}
{#snippet segmented(field: keyof Prefs, label: string, items: Item[], hint = '')}
  <div class="row" id={'s-' + field} class:found={found === field}><div>{label}{#if hint}<small>{hint}</small>{/if}</div>
    <Segmented {label} value={String(prefs?.[field])} options={options(items)} onchange={v => change({ [field]: v })}/>
  </div>
{/snippet}
{#snippet picture(key: string, size: number, glyph = 'app')}
  {#if !icons[key] && (glyph === 'folder' || glyph === 'app')}<SettingIcon name={glyph} {size}/>
  {:else if !icons[key]}<span class="well" style:width="{size}px" style:height="{size}px"><Icon name={glyph} size={size * .55}/></span>
  {:else if key.startsWith('suite:')}<img class="suite" src={icons[key]} alt="" style:width="{size * 1.28}px" style:margin="{-size * .12}px {-size * .14}px {-size * .16}px"/>
  {:else}<img src={icons[key]} alt="" style:width="{size}px" style:height="{size}px"/>{/if}
{/snippet}
{#snippet choices(field: Choice, items: string[][])}
  <div class="cards" id={'s-' + field} class:found={found === field}>
    {#each items as [key, title, detail], i}
      {@const chosen = prefs?.[field] === key}
      <button aria-pressed={chosen} class="card" data-set={field + ':' + key} onclick={() => change({ [field]: key })}>
        {#if field === 'dock_shape' || field === 'notch_style'}
          <div class="model">
            <svg viewBox="0 0 200 76" aria-hidden="true">
              <defs><linearGradient id={field + i} x2="0" y2="1"><stop stop-color="#26262c"/><stop offset="1" stop-color="#0c0c10"/></linearGradient></defs>
              {#if field === 'notch_style'}
                <path d="M0 9.5H200" stroke="#ffffff38" stroke-dasharray="1 5"/>
                <path d={key === 'HardwareNotch' ? 'M42 10C50 10 54 13 54 21V35Q54 53 72 53H128Q146 53 146 35V21C146 13 150 10 158 10Z' : key === 'FloatingPill' ? 'M70 17H130A18 18 0 0 1 130 53H70A18 18 0 0 1 70 17Z' : 'M76 18H124A2.5 2.5 0 0 1 124 23H76A2.5 2.5 0 0 1 76 18Z'} fill={'url(#' + field + i + ')'} stroke="#ffffff4a"/>
                {#if key !== 'MinimalHairline'}<rect x="92" y="39" width="16" height="2.4" rx="1.2" fill="#f4f4f6" opacity=".5"/>{/if}
              {:else}
                <path d={key === 'Nook' ? 'M8 66C20 66 26 60 26 48V31Q26 19 38 19H162Q174 19 174 31V48C174 60 180 66 192 66Z' : key === 'Pill' ? 'M46 19H154A20 20 0 0 1 154 59H46A20 20 0 0 1 46 19Z' : 'M33 19H167Q173 19 173 25V53Q173 59 167 59H33Q27 59 27 53V25Q27 19 33 19Z'} fill={'url(#' + field + i + ')'} stroke="#ffffff4a"/>
                {#if key === 'Nook'}<path d="M0 66.5H200" stroke="#ffffff38" stroke-dasharray="1 5"/>{/if}
                <circle cx="100" cy="37" r="19" fill="var(--live)" opacity={.16 * (tints[prefs?.hover_tint ?? 'Balanced'] ?? 1)}/>
                {#each mini as id, n}
                  {@const w = n === 2 ? 23 : 19}
                  {#if id && icons[id]}
                    {@const k = id.startsWith('suite:') ? 1.28 : 1}
                    <image href={icons[id]} x={100 + (n - (mini.length - 1) / 2) * 24 - w * k / 2} y={(n === 2 ? 23 : 28) - (k > 1 ? w * .12 : 0)} width={w * k} height={w * k}/>
                  {/if}
                {/each}
                <rect x="95.5" y={key === 'Nook' ? 56 : 51} width="10" height="1.6" fill="white" rx=".8"/>
              {/if}
            </svg>
          </div>
        {:else if field === 'voice_visual'}
          <div class="model"><Preview kind={key}/></div>
        {:else if field === 'material' && snapshot && prefs}
          {@const skin = sheet(snapshot.materials, sharedLook(prefs, key), prefs.accent, prefs.increase_contrast)}
          <div class="model swatch" class:bright={skin.light}>
            <Coast tone={skin.light ? 3 : 1}/>
            <div class="slab" style={skin.style}>
              <Sheet d="M12 0h160a12 12 0 0 1 12 12v22a12 12 0 0 1-12 12H12A12 12 0 0 1 0 34V12A12 12 0 0 1 12 0Z" w={184} h={46} look={skin}/>
              <span>{#each mini.slice(0, 3) as id}{@render picture(id, 24)}{/each}{#if prefs.show_clock}<b>{time}</b>{/if}</span>
            </div>
          </div>
        {:else}
          {@const depth = chosen ? prefs?.max_depth : snapshot?.search_depths[key]}
          <div class="scope">
            {#each Array(12) as _, j}<i aria-hidden="true" class:lit={j < (depth || 12)}></i>{/each}
            <span>{depth ? depth + (depth === 1 ? ' level' : ' levels') : 'Unlimited'}</span>
          </div>
        {/if}
        <div class="caption">{title}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        {#if detail}<small>{detail}</small>{/if}
      </button>
    {/each}
  </div>
{/snippet}

{#if snapshot && prefs}
<div class="window" class:focus class:inset={prefs.inset_sidebar} class:light class:mono={iconStyle==='Outline'} class:tint-icons={iconStyle==='Accent'} class:solid={opaque} class:tinted={prefs.window_tinting} class:contrast={prefs.increase_contrast}
  class:desktop-focus={focus && prefs.focus_desktop}
  data-widget-icons={!prefs.widget_icons || prefs.widget_icons==='Theme' ? (focus && prefs.focus_desktop ? prefs.focus_icons : 'Color') : prefs.widget_icons}
  class:dither style:--dither-strength={dither && !prefs.increase_contrast ? prefs.dither_strength : 0}
  style:--glass-lens={prefs.increase_contrast || opaque ? 0 : prefs.glass_lens}
  data-tone={focus ? prefs.focus_tone : undefined} data-edges={focus ? prefs.focus_edges : undefined}
  data-spacing={prefs.settings_density} data-corners={prefs.corner_style} style:--tempo="{tempo[prefs.animation_speed]}ms"
  style:--cut-violet={theme?.violet ?? 'var(--live)'} style:--cut-deep={theme?.deep ?? 'var(--live-deep)'}
  style:--cut-light={theme?.light ?? 'var(--live-pale)'} style:--cut-cold={theme?.cold ?? '#aaeeff'} style:--cut-hot={theme?.hot ?? '#ffc8db'}
  class:collapsed class:still class:balanced={prefs.balanced_motion} class:animated-icons={prefs.icon_micro_animations && !still}
  style:--tint={tints[prefs.hover_tint] ?? 1}>
  <OpticalPaint/>
  {#if !maximized}
    {#each ['n','s','e','w','ne','nw','se','sw'] as edge}
      <div class="edge {edge}" role="presentation" onmousedown={e => { if (e.button === 0) { e.preventDefault(); send('window_resize', {edge}) } }}></div>
    {/each}
  {/if}
  <header>
    <div class="brand"><span class="well"><Icon name="brand" size={24}/></span>Sable <span>Settings</span></div>
    <div class="drag" role="presentation" onmousedown={e => { if (e.button === 0 && e.detail < 2) send('window_drag') }} ondblclick={() => send('window_maximize')}></div>
    <button class="rail-toggle" title={collapsed?'Expand sidebar':'Collapse sidebar'} aria-label={collapsed?'Expand sidebar':'Collapse sidebar'}
      aria-controls="settings-pages" aria-expanded={!collapsed} onclick={()=>collapsed=!collapsed}><Icon name="sidebar" size={18}/></button>
    <div class="history">
      <button title="Back · Alt+Left" aria-label="Back" disabled={!previousPages.length} onclick={()=>revisit(false)}><Icon name="previous"/></button>
      <button title="Forward · Alt+Right" aria-label="Forward" disabled={!nextPages.length} onclick={()=>revisit(true)}><Icon name="right"/></button>
    </div>
    <SectionMenu {article} title={pages[page].title} context={groups.find(group=>group.pages.includes(page))?.name} {still}/>
    <div class="filter">
      <Icon name="search"/>
      <input bind:this={field} type="search" role="combobox" aria-expanded={!!query.trim()} aria-controls="finds" aria-autocomplete="list"
        aria-activedescendant={finds.length ? 'find-' + pick : undefined} placeholder="Search settings…" aria-label="Search settings" bind:value={query} onblur={e=>{ if(!field?.parentElement?.contains(e.relatedTarget as Node)) query='' }} onkeydown={filterKey}/>
      {#if !query && prefs.show_shortcut_hints}<kbd>Ctrl F</kbd>{:else if query}<button aria-label="Clear search" onclick={()=>{query='';field?.focus()}}><Icon name="close" size={13}/></button>{/if}
      {#if query.trim()}
        <ul id="finds" role="listbox" aria-label="Matching settings">
          {#each finds as find, i}
            {@const [before, hit, after] = mark(find[2])}
            <li id={'find-' + i} role="option" aria-selected={i === pick} tabindex="-1" onpointermove={() => pick = i} onpointerdown={e => { e.preventDefault(); jump(find) }}>
              <SettingIcon name={pages[find[0]].icon} size={22}/>
              <span>{before}<mark>{hit}</mark>{after}</span><small>{pages[find[0]].title}</small>
            </li>
          {:else}<li class="none" role="option" aria-selected="false" aria-disabled="true">No setting matches “{query.trim()}”</li>{/each}
        </ul>
      {/if}
    </div>
    <button aria-label="Minimize" onclick={() => send('window_minimize')}><Icon name="minimize"/></button>
    <button aria-label={maximized ? 'Restore' : 'Maximize'} title={maximized ? 'Restore' : 'Maximize'} onclick={() => send('window_maximize')}><Icon name={maximized ? 'restore' : 'maximize'}/></button>
    <button aria-label="Close" onclick={() => send('window_close')}><Icon name="close"/></button>
  </header>
  <nav id="settings-pages" bind:this={rail} aria-label="Settings pages">
    <i class="plate" aria-hidden="true" style:transform="translateY({plate}px)"></i>
    {#each groups as group}
      <h3>{group.name}</h3>
      {#each group.pages as i}
        <button title={pages[i].title + (prefs.show_shortcut_hints && i<10 ? '  ·  Ctrl+' + ((i+1)%10) : '')} class:current={page === i} aria-current={page === i ? 'page' : undefined} tabindex={page === i ? 0 : -1} onclick={() => navigate(i)} onkeydown={railKey}>
          <SettingIcon name={pages[i].icon}/><span class="destination">{pages[i].title}</span>
          {#if counts[i]}<em>{counts[i]}</em>{:else if i===9 && snapshot.update?.available}<em class="available" aria-label="Update available" title="Update available"><Icon name="updates" size={14}/></em>{/if}
        </button>
      {/each}
    {/each}
  </nav>
  <main class:reading={scrolled} tabindex="-1" bind:this={main} aria-label={pages[page].title} onscroll={() => scrolled = (main?.scrollTop ?? 0) > 40}>
    <div class="column" class:beside={wide && showPreview && !!shownSnapshot}>
    {#if page===4}
      <div class="chapters">
        <Segmented label="Voice and assistant sections" value={chapter} options={chapters.map(value=>({value,label:value}))}
          onchange={v=>navigate(4,false,v)}/>
      </div>
    {/if}
    {#if showPreview && shownSnapshot}
    <Stage overview={page===0} tone={trial ?? (theme ? themes.indexOf(theme) : focus ? 5 : 0)} trying={!!previewTheme} agentPage={page === 7} connectorPage={page === 8} snapshot={shownSnapshot} {icons} {wallpaper} {time} {shortDate} bind:scene bind:surface scrolled={!wide && scrolled && prefs.preview_layout==='Automatic'} compact={!wide && prefs.preview_layout==='Automatic' && page===4} side={wide} calm={still} onscene={play} onvoice={page === 4 ? change : undefined}/>
    {:else}<div class="stage absent"></div>{/if}
    {#key page}
    <article bind:this={article} style:--dir={page >= from ? 1 : -1}>
      {#if page===12}
        <Memory {found} cloudAsk={prefs.voice_mode==='Cloud'} hasTools={prefs.connectors.some(c=>c.enabled&&c.access!=='Disabled')}/>
      {:else if page===13}
        <DictationHistory {prefs} {found} {still} onchange={change}/>
      {:else if page===11}
        <AskHistory bind:this={reader} {prefs} {found} onchange={change}/>
      {:else if page===10}
        <Notebook bind:this={notebook} entries={snapshot.notebook??[]} enabled={prefs.desktop_actions} {found} onchange={v=>change({desktop_actions:v})}/>
      {:else if page===9}
        <section id="s-updates" class:found={found==='updates'}>
          <Updates update={snapshot.update} writable={!!snapshot.writable}/>
          {@render toggle('Check for updates automatically','check_updates','Check GitHub at startup and every 12 hours. Downloads always wait for you.')}
        </section>
        <h2>Startup</h2>
        <section>
          <div class="row" id="s-start_at_sign_in" class:found={found === 'start_at_sign_in'} class:off={!snapshot.writable} inert={!snapshot.writable}>
            <div>Start Sable when I sign in<small>Opens the Dock and Notch with Windows. This is the same entry as <b>Startup apps</b> in Windows Settings, and it follows this copy of Sable.</small></div>
            <Switch label="Start Sable when I sign in" checked={!!snapshot.start_at_sign_in} onchange={v => send('start_at_sign_in', {on: v})}/>
          </div>
        </section>
        <h2>Settings window</h2>
        <section>
          {@render segmented('settings_theme','Appearance',[['System','System'],['Light','Light'],['Dark','Dark']],'Only changes Settings. Desktop materials stay as chosen.')}
          {@render segmented('settings_density','List spacing',[['Compact','Compact'],['Regular','Regular'],['Spacious','Spacious']])}
          {@render segmented('preview_layout','Desktop preview',[['Automatic','Automatic'],['Expanded','Expanded'],['Hidden','Hidden']],'Automatic shrinks the preview as you scroll. A wide window sets it beside the settings.')}
          {@render toggle('Floating sidebar','inset_sidebar','Inset navigation from the window edges.')}
          {@render toggle('Tint window with accent','window_tinting','Add a subtle tint to the neutral background.')}
          <div class="row" id="s-settings_icons" class:found={found==='settings_icons'}>
            <div>Settings icons<small>Saved separately for Sable and Focus.</small></div>
            <Segmented label="Settings icons" value={iconStyle ?? 'Outline'}
              options={options([['Color','Color'],['Accent','Accent'],['Outline','Outline']])}
              onchange={v=>change(focus ? {focus_icons:v as Prefs['focus_icons']} : {settings_icons:v!=='Outline',tint_settings_icons:v==='Accent'})}/>
          </div>
          {@render toggle('Show keyboard hints','show_shortcut_hints','Show shortcuts in Settings. Press F6 to move between areas.')}
        </section>
        <h2>Accessibility</h2>
        <section>
          <div class="row" id="s-reduced_motion" class:found={found==='reduced_motion'}>
            <div>Motion<small>{calm
              ? prefs.follow_windows_motion && !prefs.reduced_motion
                ? 'Windows animations are off. Choose Full to animate Sable independently.'
                : 'Live audio levels stay visible. Other animations are reduced.'
              : prefs.follow_windows_motion
                ? 'Sable follows the Windows animation setting.'
                : prefs.balanced_motion
                  ? 'Lights step half as often, panels settle without a bounce and nothing moves while idle.'
                  : 'Sable animates independently of Windows, including the voice panel.'}</small></div>
            <Segmented label="Motion" value={prefs.reduced_motion?'Reduced':prefs.follow_windows_motion?'Windows':prefs.balanced_motion?'Balanced':'Full'}
              options={options([['Windows','Windows'],['Full','Full'],['Balanced','Balanced'],['Reduced','Reduced']])}
              onchange={v=>change({follow_windows_motion:v==='Windows',reduced_motion:v==='Reduced',balanced_motion:v==='Balanced'})}/>
          </div>
          <div class="row" id="s-reduce_transparency" class:found={found==='reduce_transparency'}>
            <div>Transparency<small>{opaque?'Graphite replaces glass. Your finishes are saved.':'Use the materials you chose in Appearance.'}</small></div>
            <Segmented label="Transparency" value={prefs.reduce_transparency?'Reduced':prefs.follow_windows_transparency?'Windows':'Full'}
              options={options([['Windows','Windows'],['Full','Full'],['Reduced','Reduced']])}
              onchange={v=>change({follow_windows_transparency:v==='Windows',reduce_transparency:v==='Reduced'})}/>
          </div>
          <div class="row" id="s-increase_contrast" class:found={found==='increase_contrast'}>
            <div>Contrast<small>{prefs.increase_contrast?'Firmer edges, brighter secondary text and thicker glass, here and on the desktop.':'Edges and secondary text as designed.'}</small></div>
            <Segmented label="Contrast" value={prefs.increase_contrast?'Increased':'Standard'}
              options={options([['Standard','Standard'],['Increased','Increased']])}
              onchange={v=>change({increase_contrast:v==='Increased'})}/>
          </div>
        </section>
      {:else if page === 0}
        <h2 class="style-heading">Interface style
          <Segmented label="Settings appearance" value={prefs.settings_theme}
            options={options([['System','System'],['Light','Light'],['Dark','Dark']])}
            onchange={v=>change({settings_theme:v as Prefs['settings_theme']})}/>
        </h2>
        <div class="style-picker" id="s-interface_style" class:found={found==='interface_style'}>
          <StylePicker value={prefs.interface_style} animate={!still && prefs.icon_micro_animations}
            balanced={prefs.balanced_motion} duration={tempo[prefs.animation_speed]}
            onchange={interface_style=>change({interface_style})}/>
          {#if dither}
            {@render slider('dither_strength','Dither intensity',percent(prefs.dither_strength),0,100,v=>v+'%',v=>change({dither_strength:v/100}),
              prefs.increase_contrast?'Increased contrast hides background textures.':'Adjust the texture in Settings and on the desktop.',prefs.increase_contrast)}
          {:else if focus}
            <div class="row">
              <div>Focus settings<small>{focusSummary}</small></div>
              <button class="add" aria-expanded={editingFocus} aria-controls="focus-options" onclick={()=>editingFocus=!editingFocus}>
                <Icon name="controls" size={15}/>Customize<Icon name={editingFocus?'up':'down'} size={13}/>
              </button>
            </div>
            <div id="focus-options" hidden={!editingFocus}>
              <div class="row" id="s-focus_tone" class:found={found==='focus_tone'}>
                <div>Surface tone<small>Adjust the base color without changing your accent.</small></div>
                <Segmented label="Surface tone" value={prefs.focus_tone}
                  options={(['Neutral','Slate','Sand'] as const).map(value=>({value,label:value}))}
                  onchange={v=>change({focus_tone:v})}/>
              </div>
              {@render segmented('focus_edges','Borders',[['Soft','Soft'],['Balanced','Balanced'],['Crisp','Crisp']],prefs.increase_contrast?'Increased contrast takes priority.':'Adjust the strength of outlines and dividers.')}
              {@render segmented('focus_icons','Settings icons',[['Color','Color'],['Accent','Accent'],['Outline','Outline']])}
              {@render toggle('Use Focus on the desktop','focus_desktop','Apply the tone and borders to the Dock, Notch, Search and menus.')}
            </div>
          {/if}
        </div>
        <h2>Themes<span>{previewTheme && showPreview ? 'Previewing '+previewTheme.name+' · Click to apply' : prefs.surface_overrides ? 'Applying a theme pauses custom finishes' : 'Applies the accent and material to every surface'}</span></h2>
        <div class="themes" id="s-presets" class:found={found === 'presets'}>
          {#each themes as preset,i}
            <button title={"Apply "+preset.name+" to all surfaces"} onpointerenter={()=>trial=i} onpointerleave={()=>trial=null}
              onfocus={()=>trial=i} onblur={()=>trial=null} aria-pressed={theme === preset && (!prefs.surface_overrides || SURFACE_NAMES.every(([k]) => prefs.looks[k].inherit))} onclick={() => useTheme(preset)}>
              <span class="vista" style:--preset={preset.violet}><Coast tone={i}/><i></i><Icon name="check" size={15}/></span>
              <b>{preset.name}</b>
            </button>
          {/each}
        </div>
        <DictationActivity activity={snapshot.activity} monday={prefs.measurement_system==='Metric'}
          calm={still} found={found==='dictation_activity'}/>
        <h2>Material<span>{opaque?'Reduce transparency is on':'Choose a finish or customize each surface below'}</span></h2>
        {@render choices('material', snapshot.materials.map(m => [m.id, m.label, blurbs[m.id] ?? '']))}
        <h2>Finish<span>{glassy ? 'Shared by every surface without a look of its own' : 'Transparency, frost and vibrancy apply to glass finishes'}</span></h2>
        <section id="s-glass" class:found={found === 'glass'}>
          <div class="row" id="s-glass_character" class:found={found === 'glass_character'}>
            <div>Glass character<small>{character === 'Custom' ? 'Choose a preset to reset the three glass sliders.' : 'Sets transparency, frost and vibrancy.'}</small></div>
            <Segmented label="Glass character" value={character as string} options={options(character === 'Custom' ? [...characters, ['Custom', 'Custom']] : characters).map(o => ({ ...o, disabled: o.value === 'Custom' }))}
              onchange={setCharacter}/>
          </div>
          <div class="finish">
            {@render slider('glass_lens','Lens depth',percent(prefs.glass_lens),0,100,v=>v+'%',v=>change({glass_lens:v/100}),
              prefs.increase_contrast?'Increased contrast keeps glass edges plain.':'Shape the inner reflections on all glass surfaces.',opaque||prefs.increase_contrast)}
            {#each parts as [part, label, hint]}
              {@render slider(part, label, percent(prefs[part]), 0, 100, v => v + '%', v => change({ [part]: v / 100 }), hint)}
            {/each}
          </div>
          <div class="row status"><Icon name="layers" size={15}/>
            {#if opaque}Reduce transparency is on, so glass finishes are drawn in Graphite.
            {:else if !snapshot.glass.available}Windows backdrop effects are unavailable. Sable uses a tinted surface instead.
            {:else if snapshot.glass.tunable === false}Windows is using standard blur. Frost and vibrancy change only the preview.
            {:else if snapshot.glass.active}Live glass is active on {snapshot.glass.active} surface{snapshot.glass.active > 1 ? 's' : ''}.
            {:else if glassy}Glass is ready. The backdrop appears when you open a surface that uses it.
            {:else}Choose a glass material to use transparency, frost and vibrancy.{/if}
          </div>
        </section>
        <h2>Per-surface looks</h2>
        <section id="s-overrides" class:found={found === 'overrides'}>
          <div class="row"><div>Customize individual surfaces<small>Set a different finish for the Dock, Top Notch, Search or popups. Turn this off to use the shared finish.</small></div>
            <Switch label="Per-surface looks" checked={prefs.surface_overrides} onchange={v => change({ surface_overrides: v })}/>
          </div>
          {#if prefs.surface_overrides}
            {#each SURFACE_NAMES as [key, name]}
              {@const mine = prefs.looks[key]}
              {@const shown = lookOf(prefs, key)}
              <div class="row lead">
                <SettingIcon name={({ dock: 'dock', notch: 'notch', search: 'search', popups: 'layers' })[key]}/>
                <div class="grow">{name}<small>{snapshot.materials.find(m => m.id === shown.material)?.label}</small></div>
                <Segmented label="{name} look" value={mine.inherit ? 'shared' : 'own'} options={[{ value: 'shared', label: 'Shared' }, { value: 'own', label: 'Own look' }]}
                  onchange={v => own(key, v === 'shared' ? { inherit: true } : { inherit: false })}/>
              </div>
              {#if !mine.inherit}
                <div class="own">
                  <div class="chips" role="radiogroup" tabindex="-1" onkeydown={choiceKey} aria-label="{name} material">
                    {#each snapshot.materials as m}
                      <button role="radio" aria-checked={mine.material === m.id} tabindex={mine.material === m.id ? 0 : -1} class:glass={m.glass} title={m.label} onclick={() => own(key, { material: m.id })}>
                        <i style:background="linear-gradient(#{m.top.toString(16).padStart(6, '0')},#{m.bottom.toString(16).padStart(6, '0')})"></i>{m.label}
                      </button>
                    {/each}
                  </div>
                  {#each parts as [part, label, hint]}
                    <label title={hint}><span>{label}</span><Slider label="{name} {label.toLowerCase()}" value={percent(mine[part])} min={0} max={100} step={1} width={150} format={v => v + '%'} onchange={v => own(key, { [part]: v / 100 })}/><output>{percent(mine[part])}%</output></label>
                  {/each}
                </div>
              {/if}
            {/each}
          {/if}
        </section>
        <h2>Accent<span>Selection, motion and playback.</span></h2>
        <section id="s-accent" class:found={found === 'accent'}>
          <AccentPicker value={prefs.accent} onchange={(accent: Accent) => change({ accent })}/>
        </section>
        <h2>Controls<span>Tabs, buttons, chips and switches, here and on the desktop</span></h2>
        <section>
          <div class="row" id="s-corner_style" class:found={found === 'corner_style'}>
            <div>Control corners<small>{prefs.corner_style === 'Capsule' ? 'Fully round ends.' : prefs.corner_style === 'Subtle' ? 'Nearly square, with a small radius.' : 'A rounded rectangle that follows each control’s height.'}</small></div>
            <div class="corners" role="radiogroup" tabindex="-1" onkeydown={choiceKey} aria-label="Control corners">
              {#each corners as [value, label]}
                <button role="radio" aria-checked={prefs.corner_style === value} tabindex={prefs.corner_style === value ? 0 : -1} onclick={() => change({ corner_style: value })}>
                  <i style:--k="{cornerRadius(value, 18)}px" aria-hidden="true"></i>{label}
                </button>
              {/each}
            </div>
          </div>
        </section>
        <h2>Widget icons</h2>
        <section id="s-widget_icons" class:found={found==='widget_icons'}>
          <div class="row">
            <div>Tool artwork<small>Theme follows your desktop style. Choose a finish for Sable tools without changing app logos.</small>
              <div class="widget-finishes" aria-hidden="true">
                {#each ['reply','memo','agents','shelf','mic','timer'] as name}<WidgetIcon {name} size={28}/>{/each}
              </div>
            </div>
            <Segmented label="Widget icons" value={prefs.widget_icons??'Theme'}
              options={['Theme','Color','Accent','Outline'].map(value=>({value,label:value}))}
              onchange={v=>change({widget_icons:v as Prefs['widget_icons']})}/>
          </div>
        </section>
        <h2>Status lights</h2>
        <section class="signals">
          {@render segmented('signal_mode','Light style',[['Matrix','Matrix'],['Still','Still'],['Classic','Classic']],
            prefs.signal_mode==='Classic'?'Original icons for voice, Search and agents.':prefs.signal_mode==='Still' || still || !prefs.icon_micro_animations?'Still matrix symbols for voice, Search and agents.':'Animated matrix symbols for voice, Search and agents.')}
          {#if prefs.signal_mode!=='Classic'}
            <details class="tuning">
              <summary><Icon name="down" size={14}/>Customize status lights<span>{prefs.signal_color} · {percent(prefs.signal_glow)}% glow</span></summary>
              {#key replay}
                <div class="samples" aria-label="Status light examples" role="group">
                  {#each examples as state}
                    <div><SignalLight {state} size={34} preview/>{state}</div>
                  {/each}
                </div>
              {/key}
              {#if !still && prefs.icon_micro_animations && prefs.signal_mode==='Matrix'}
                <div class="replay"><button onclick={()=>replay++}><Icon name="undo" size={13}/>Replay animations</button></div>
              {/if}
              {@render segmented('signal_color','Light color',[['Spectrum','Spectrum'],['Accent','Accent'],['Pearl','Pearl']],'Spectrum assigns a color to each activity.')}
              {@render slider('signal_glow','Light glow',percent(prefs.signal_glow),0,100,v=>v+'%',v=>change({signal_glow:v/100}),
                prefs.increase_contrast?'Increased contrast turns off the glow.':'Adjust the light around each dot.',prefs.increase_contrast)}
              {#if !still && prefs.icon_micro_animations && prefs.signal_mode==='Matrix'}
                {@render segmented('signal_response','Light response',[['Calm','Calm'],['Balanced','Balanced'],['Lively','Lively']],
                  'The listening and speaking lights fill for '+(prefs.signal_response==='Calm'?'a raised voice':prefs.signal_response==='Lively'?'quiet speech':'speech at a normal level')+'.')}
              {/if}
            </details>
          {/if}
        </section>
        <h2>Motion &amp; interface</h2>
        <section>
          {@render toggle('Icon animations', 'icon_micro_animations', 'Animate icons on hover, during playback and while listening.')}
          {@render segmented('animation_speed', 'Animation speed', speeds, prefs.animation_speed + (prefs.animation_speed === 'Balanced' ? '. The pace Sable was designed at.' : tempo[prefs.animation_speed] > tempo.Balanced ? '. Slower than the designed pace.' : '. Faster than the designed pace.'))}
          {@render toggle('Subtle hover and fade animations', 'fades')}
        </section>
      {:else if page === 1}
        <h2>Visibility and position</h2>
        <section>
          {@render segmented('dock_visibility', 'Show Dock', [['Always','Always'],['Smart','Smart'],['Edge','On hover']], 'Smart hides it in maximized windows. Move to the bottom edge to bring it back.')}
          {#if many}
            <DisplayRow id="s-dock_screens" what="Dock" value={prefs.dock_screens} displays={snapshot.displays} found={found === 'dock_screens'} onchange={v => change({ dock_screens: v })}/>
          {/if}
          {@render toggle('Hide the Windows taskbar', 'hide_windows_taskbar', 'Put the taskbar away on every display while Sable runs. It returns when you turn this off or quit Sable. Start and the Win key keep working.')}
          {@render toggle('Align to full screen edge', 'screen_edge')}
          {@render toggle('Hide behind full-screen apps', 'hide_on_fullscreen', 'The Dock steps aside on a display while a full-screen app or game covers it.')}
          <details class="tuning">
            <summary>Edge timing and placement<span>Reveal, hide, sensitivity and offset</span><Icon name="down" size={15}/></summary>
          {@render slider('dock_reveal_ms','Dock reveal time',prefs.dock_reveal_ms,90,550,v=>v+' ms',v=>change({dock_reveal_ms:v}),'How quickly the Dock slides into view.',false,10)}
          {@render slider('dock_hide_ms','Dock hide duration',prefs.dock_hide_ms,80,680,v=>v+' ms',v=>change({dock_hide_ms:v}),'How quickly it slides off screen.',false,10)}
          {@render slider('edge_band', 'Edge sensitivity', prefs.edge_band, 1, 14, v=>v+' px', v=>change({edge_band:v}), 'Distance from the top or bottom edge that triggers a reveal.')}
          {@render slider('bottom_offset', 'Bottom offset', prefs.dock_shape === 'Nook' ? 0 : prefs.bottom_offset, 0, 24, v => v + ' px', v => change({ bottom_offset: v }), prefs.dock_shape === 'Nook' ? 'The Nook always sits on the screen edge.' : '', prefs.dock_shape === 'Nook')}
          </details>
        </section>
        <h2>Dock shape</h2>
        {@render choices('dock_shape', [['Nook', 'Nook', 'Sits on the screen edge.'], ['Rectangular', 'Rectangular', 'Floats with crisp corners.'], ['Pill', 'Pill', 'Floats, fully rounded.']])}
        <h2>Icons</h2>
        <section>
          {@render segmented('icon_style', 'Icon style', [['Native', 'Native'], ['SquircleGlass', 'Glass'],['Porcelain','Porcelain'],['Carbon','Carbon'], ['Monochrome', 'Mono']], 'Keep original artwork or frame each icon in a light or dark finish.')}
          {@render segmented('dock_icon_size', 'Icon size', [['Compact', 'Compact 40 px'], ['Standard', 'Standard 46 px'], ['Large', 'Large 54 px']])}
          {@render segmented('dock_spacing', 'Icon spacing', [['Tight', 'Tight'], ['Balanced', 'Balanced'], ['Airy', 'Airy']])}
          {@render segmented('running_indicator', 'Running indicator', [['LuminousBar', 'Luminous bar'], ['SubtleDot', 'Window tabs'], ['MinimalLine', 'Minimal line']], prefs.running_indicator==='SubtleDot'?'Overlapping tabs mean the app has more than one window.':'Marks apps with open windows.')}
          {@render slider('indicator_intensity','Indicator intensity',prefs.indicator_intensity,10,160,v=>v+'%',v=>change({indicator_intensity:v}),'Above 100%, add a soft glow.',false,5)}
          {@render segmented('dock_hover_light', 'Hover light', [['Glow', 'Soft glow'], ['Line', 'Glow and line'], ['Off', 'Off']], 'The light under an icon when you point at it.')}
          {#if dither}
            {@render segmented('dither_accent', 'Dither marks', [['Fade', 'Dithered fade'], ['Dots', 'Dots'], ['Off', 'Off']], 'Under a lit icon, and under the weather and the clock.')}
          {/if}
        </section>
        <h2>Motion and scale</h2>
        <section>
          <div class="row" id="s-dock_motion" class:found={found==='dock_motion'}>
            <div>Dock defaults<small>Reset size, spacing and motion. Keep pins, theme and placement.</small></div>
            <div style="display:flex;gap:8px;flex:0 0 auto;align-items:center">
              {#if motionUndo}<button class="add" onclick={undoDockReset}>Undo</button>{/if}
              <button class="add" data-reset-motion disabled={!motionChanged} onclick={resetDockMotion}>Reset to default</button>
            </div>
          </div>
          {@render segmented('hover_curve', 'Wave shape', [['Dock','Dock'],['Smooth','Smooth'],['Steep','Steep'],['Linear','Linear']], prefs.hover_curve==='Dock'?'Icons expand together around the pointer.':'Change how the magnification falls off across nearby icons.')}
          {@render slider('magnification', 'Hover magnification', percent(prefs.magnification), 0, 80, v => v ? '+'+v+'%' : 'Off', v => change({ magnification: v / 100 }))}
          {@render slider('hover_reach', 'Hover reach', prefs.hover_reach, 0, 4, v => v === 0 ? 'One icon' : v + ' per side', v => change({ hover_reach: v }), 'How many neighbouring icons lift with the pointer.')}
          {@render slider('dock_tracking_ms','Pointer smoothing',prefs.dock_tracking_ms,0,100,v=>v?v+' ms':'Direct',v=>change({dock_tracking_ms:v}),'Direct keeps the largest icon under the pointer. Increase to soften lateral movement.',!prefs.magnification,5)}
          <details class="tuning">
          <summary>Fine-tune motion<span>Lift, response, return and launch</span><Icon name="down" size={15}/></summary>
          {@render slider('hover_lift', 'Hover lift', prefs.hover_lift, 0, 85, v => v + '%', v => change({ hover_lift: v }), 'At zero, the icons grow from the same baseline.')}
          {@render slider('hover_ms', 'Hover response', prefs.hover_ms, 70, 500, v => v + ' ms', v => change({ hover_ms: v }), 'Time to reach 90% of the selected magnification.', false, 10)}
          <div class="row" id="s-exit_smoothness" class:found={found === 'exit_smoothness'}><div>Return smoothness<small>The wave contracts by 90% in about {prefs.exit_smoothness === 'Custom' ? prefs.return_ms : returnMs[prefs.exit_smoothness]} ms.</small></div>
            <Segmented label="Return smoothness" value={prefs.exit_smoothness} options={options(returns)} onchange={v => change({ exit_smoothness: v })}/>
          </div>
          {#if prefs.exit_smoothness === 'Custom'}
            {@render slider('return_ms', 'Custom return time', prefs.return_ms, 120, 900, v => v + ' ms', v => change({ return_ms: v }), '', false, 10)}
          {/if}
          {@render segmented('launch_bounce', 'Launch bounce', [['Off', 'Off'], ['Subtle', 'Subtle'], ['Lively', 'Lively']], 'An app hops when you open it from the Dock.')}
          {@render slider('bounce_count', 'Launch bounces', prefs.bounce_count, 1, 3, String, v => change({ bounce_count: v }), '', prefs.launch_bounce === 'Off')}
          {@render segmented('hover_tint', 'Hover glow', [['Whisper', 'Whisper'], ['Balanced', 'Balanced'], ['Defined', 'Defined']], 'How strongly a hovered icon takes the accent.')}
          </details>
        </section>
        <h2>Sable Dock tools</h2>
        <section id="s-dock_suite" class:found={found === 'dock_suite'}>
          <div class="row">
            <div class="tool-name">Show all Sable tools<span class="tool-count">{enabled.length === 4 ? 'All 4' : enabled.length ? enabled.length + ' of 4' : 'Hidden'}</span></div>
            <Switch label="Show all Sable tools" checked={enabled.length === 4}
              onchange={v => change({ dock_suite: { dictate: v, capture: v, search: v, settings: v } })}/>
          </div>
          {#each dockTools as tool, i}
            <div class="row tool-row" id={'s-tool-' + tool} class:found={found === 'tool-' + tool}>
              <div class="tool-name"><Optic name={tool} size={30}/>{toolNames[i]}</div>
              {#if prefs.show_shortcut_hints}<kbd>{shortcuts[i]}</kbd>{/if}
              <Switch label={'Show ' + toolNames[i] + ' on Dock'} checked={prefs.dock_suite[tool]}
                onchange={v => prefs && change({ dock_suite: { ...prefs.dock_suite, [tool]: v } })}/>
            </div>
          {/each}
        </section>
        <h2>Clock and weather</h2>
        <section>
          {@render segmented('dock_widget_style','Widget layout',[['Integrated','Integrated'],['Separate','Separate'],['Compact','Compact'],['Dial','Dial']],
            prefs.dock_widget_style==='Dial'?'A live clock face beside the time.':prefs.dock_widget_style==='Compact'?'A single line leaves more room for apps.':prefs.dock_widget_style==='Separate'?'Give the clock and weather their own backgrounds.':'Set the clock and weather directly on the Dock.')}
          {#if prefs.dock_widget_style!=='Compact'}
            {@render toggle('Date and conditions', 'dock_details', 'Show the day below the time and conditions below the temperature.')}
          {:else}
            <div class="row" id="s-dock_details" class:found={found==='dock_details'}>
              <div>Date and conditions<small>Choose another layout to show a second line.</small></div>
            </div>
          {/if}
          {@render segmented('dock_widget_hover','On hover',[['Off','Off'],['Highlight','Highlight'],['Detail','Details']],
            prefs.dock_widget_hover==='Detail'?'See the month over the clock and local conditions over the weather.':'Click the clock or weather for details.')}
          {@render slider('dock_widget_delay_ms','Detail delay',prefs.dock_widget_delay_ms,0,1200,v=>v?v+' ms':'Instant',v=>change({dock_widget_delay_ms:v}),'',prefs.dock_widget_hover!=='Detail',20)}
          {@render toggle('Show clock', 'show_clock')}
          {@render segmented('clock_format', 'Time format', [['Hour12', '12-hour'], ['Hour24', '24-hour']])}
          {@render segmented('clock_position', 'Clock & weather position', [['Left', 'Left'], ['Right', 'Right']])}
          {@render toggle('Show weather & temperature', 'show_weather', 'Conditions from Open-Meteo. Auto uses GeoJS to estimate your city by IP.')}
          <div class="row" id="s-weather_location" class:found={found === 'weather_location'}>
            <div><label for="city">Weather location</label>
              {#if (prefs.show_weather || prefs.notch_weather!=='Off') && snapshot.weather}<small>{snapshot.weather.city}</small>{/if}
            </div>
            <form class="location" onsubmit={event => { event.preventDefault(); setCity(city ?? prefs?.weather_location ?? '') }}>
              <input id="city" placeholder="Auto (by IP)" autocomplete="off" value={city ?? prefs.weather_location}
                oninput={e => city = [...e.currentTarget.value].slice(0,80).join('')}/>
              <button class="add" disabled={!(city ?? prefs.weather_location).trim()}>Set</button>
              <button class="add" type="button" onclick={() => setCity('')}>Auto</button>
            </form>
          </div>
          {@render segmented('measurement_system', 'Regional units', [['Us', 'US'], ['Metric', 'Metric']],
            prefs.measurement_system === 'Us' ? 'US defaults to °F, mph, miles and a 12-hour clock.' : 'Metric defaults to °C, km/h, kilometres and a 24-hour clock.')}
          {@render segmented('temperature_unit', 'Temperature unit', [['Fahrenheit', '°F'], ['Celsius', '°C']])}
        </section>
        <h2 class="dock-items">Dock items<span class="count">{pinned.length} of {snapshot.max_pins}</span><button class="add" onclick={() => send('sync_taskbar')}>Sync Windows Taskbar</button><button class="add" disabled={full} onclick={() => send('add_app')}><Icon name="plus" size={15}/>Add app…</button></h2>
        <section id="s-pins" class:found={found === 'pins'}>
          {@render toggle('Show open unpinned apps', 'show_open_apps', 'Keep running apps after the last pinned item until they close.')}
          <div class="row adds"><div>Shortcuts</div>
            <div class="chips">
              {#each snapshot.dock_shortcuts as item (item.id)}
                <button aria-pressed={item.present} disabled={full && !item.present} onclick={() => send('add_item', { id: item.id })}><Icon name={item.present ? 'check' : 'plus'} size={13}/>{item.name}</button>
              {/each}
            </div>
          </div>
          <div class="row adds"><div>Widgets</div>
            <div class="chips">
              {#each snapshot.dock_widgets as item (item.id)}
                <button aria-pressed={item.present} disabled={full && !item.present} onclick={() => send('add_item', { id: item.id })}><Icon name={item.present ? 'check' : 'plus'} size={13}/>{item.name}</button>
              {/each}
              <span class="rule" aria-hidden="true"></span>
              <button disabled={full} onclick={() => send('add_item', { id: 'spacer:gap' })}><Icon name="plus" size={13}/>Spacer</button>
              <button disabled={full} onclick={() => send('add_item', { id: 'spacer:divider' })}><Icon name="plus" size={13}/>Divider</button>
            </div>
          </div>
          {#each pinned as pin, i (pin.id)}
            {@const tag = kindOf(pin)}
            <div class="row pin">{@render picture(pin.id, 28, glyphOf(pin))}<span>{pin.name}{#if pin.windows}<small>Running</small>{:else if tag}<small class="kind">{tag}</small>{/if}</span>
              {#each [-1, 1] as d}
                <button aria-label={'Move ' + pin.name + (d < 0 ? ' up' : ' down')} disabled={i + d < 0 || i + d >= pinned.length} onclick={() => send('reorder_pin', { id: pin.id, to: i + d })}><Icon name={d < 0 ? 'up' : 'down'}/></button>
              {/each}
              <button aria-label={'Remove ' + pin.name + ' from the Dock'} title="Remove" onclick={() => send('unpin_app', { id: pin.id })}><Icon name="close" size={15}/></button>
            </div>
          {:else}<div class="row">Add an app here, or drag one onto the Dock.</div>{/each}
        </section>
        <h2>Window previews</h2>
        <section>
          {@render toggle('Window hover previews', 'window_previews', 'Rest on a running app to see its windows. Move up into the preview to choose a window.')}
          {@render slider('preview_delay_ms', 'Delay before a preview opens', prefs.preview_delay_ms, 150, 900, v => v + ' ms', v => change({ preview_delay_ms: v }), '', !prefs.window_previews, 10)}
          <div class="row" id="s-preview_switch" class:found={found==='preview_switch'} class:off={!prefs.window_previews} inert={!prefs.window_previews}>
            <div>Switching apps<small>{prefs.preview_switch==='Instant'?'Show each window as the pointer crosses its app.':prefs.preview_switch==='Full'?`Wait the full ${prefs.preview_delay_ms} ms on each new app.`:`Skip apps you pass over. Pause for ${Math.round(Math.max(90,Math.min(180,prefs.preview_delay_ms/2)))} ms to switch.`}</small></div>
            <Segmented label="Switching apps" value={prefs.preview_switch} options={options([['Instant','Instant'],['Brief','Brief pause'],['Full','Full delay']])} onchange={v=>change({preview_switch:v as Prefs['preview_switch']})}/>
          </div>
          <div class="row" id="s-preview_size" class:off={!prefs.window_previews} inert={!prefs.window_previews}><div>Preview size<small>Several windows share the row and shrink before they scroll.</small></div>
            <Segmented label="Preview size" value={prefs.preview_size} options={options([['Compact', 'Compact 200 px'], ['Standard', 'Standard 240 px'], ['Large', 'Large 288 px']])} onchange={v => change({ preview_size: v })}/>
          </div>
          {@render toggle('Private previews','preview_private','Replace titles and thumbnails with app icons and window numbers.', !prefs.window_previews)}
        </section>
      {:else if page === 2}
        <h2>Visibility and size</h2>
        <section>
          {@render segmented('notch_visibility', 'Show Top Notch', [['Always','Always'],['Edge','On hover'],['Activity','Activity only']], 'On hover reveals it at the top center. Activity only includes active agents and running timers.')}
          {@render slider('notch_width', 'Resting width', prefs.notch_width, 92, 340, v => v + ' px', v => change({ notch_width: v }), 'The listening view expands to fit your transcript.', false, 2)}
          {@render toggle('Now playing side ears', 'now_playing_side_ears', 'Show cover art and levels while playing. Swipe sideways to skip tracks.')}
          {@render segmented('notch_trigger', 'Notch trigger', [['HoverAndClick', 'Hover & Click'], ['ClickOnly', 'Click only']])}
          <div class:off={prefs.notch_trigger === 'ClickOnly'} inert={prefs.notch_trigger === 'ClickOnly'}>
            {@render segmented('hover_open_delay', 'Hover open delay', delays, prefs.hover_open_delay + '. How long the pointer rests before the Notch opens.')}
          </div>
          {@render segmented('notch_scale', 'Notch scale', scales, prefs.notch_scale + '. Sizes the Notch and its panels together.')}
        </section>
        <h2>At rest</h2>
        <section>
          <div class="row" id="s-notch_order" class:found={found==='notch_order'}>
            <div>Resting line<small>Switch on what the Notch shows at rest and set the order: top to bottom here, left to right there. The Notch widens just enough to fit, even in Hairline. Weather uses the Dock location; Auto uses GeoJS to estimate your city by IP.</small></div>
            <button class="add" disabled={restDefault} onclick={()=>change({notch_order:NOTCH_ORDER})}>Reset order</button>
          </div>
          <div class="rest-list">
            {#each prefs.notch_order as part, i (part)}
              {@const [name, field, glyph] = NOTCH_PARTS[part]}
              <div class="row pin rest-part" class:idle={!prefs[field]} id={'s-' + field} class:found={found === field}>
                <Icon name={glyph} size={19}/><span>{name}<small class="kind">{restNow[part]}</small></span>
                {#each [-1, 1] as d}
                  <button aria-label={'Move ' + name + (d < 0 ? ' up' : ' down')} title={d < 0 ? 'Move left in the Notch' : 'Move right in the Notch'} disabled={i + d < 0 || i + d >= prefs.notch_order.length} onclick={() => moveRest(i, i + d)}><Icon name={d < 0 ? 'up' : 'down'}/></button>
                {/each}
                <Switch label={name} checked={prefs[field]} onchange={v => change({[field]: v})}/>
              </div>
            {/each}
          </div>
          {#if restAny}
            <div class="row">
              <div>Shared with the Dock<small>{[prefs.notch_clock?(prefs.clock_format==='Hour12'?'12-hour':'24-hour'):'',prefs.notch_sky||prefs.notch_temp?(snapshot.weather?.city??(prefs.weather_location||'Auto')):'',prefs.notch_temp?(prefs.temperature_unit==='Celsius'?'°C':'°F'):''].filter(Boolean).join(' · ') || 'Clock format, location and units'}</small></div>
              <button class="add" onclick={()=>{jump([1,prefs?.notch_sky||prefs?.notch_temp?'weather_location':'clock_format','Clock & weather',''])}}>Clock & weather…</button>
            </div>
          {/if}
          {@render toggle('Timer countdown','notch_timer','Show the next timer due with a Stop button. Your usual view returns when it ends.')}
          <div class="row"><div>Timers<small>{prefs.desktop_actions?'Ask “Start a timer for 15 minutes” or set one in Notes & Alerts.':'Start a countdown in Notes & Alerts.'}</small></div><button class="add" onclick={newTimer}>Set a timer…</button></div>
        </section>
        <h2>Hub and tabs</h2>
        <section>
          <div class="row" id="s-default_expanded_tab" class:found={found === 'default_expanded_tab'}>
            <label for="first-panel">Open Notch to<small>Choose the first tab you see when the Notch expands.</small></label>
            <select id="first-panel" value={prefs.default_expanded_tab} onchange={e => change({ default_expanded_tab: e.currentTarget.value as Prefs['default_expanded_tab'] })}>
              {#each ['Hub','Shelf','Controls','Agents','Tray','RememberLast'] as tab}
                <option value={tab}>{tab === 'RememberLast' ? 'Last used tab' : tab}</option>
              {/each}
            </select>
          </div>
          <div class="row" id="s-hub_shortcuts" class:found={found==='hub_shortcuts'}>
            <div>Hub favourites<span class="tool-count">{prefs.hub_items.length} of {HUB_MOST}</span><small>The tools, Dock items, controls and timers you use most, one click away. Up to five stand in one row; more make two. Right-click one in the Notch to swap or remove it.</small></div>
            <button class="add" disabled={hubDefault} onclick={()=>change({hub_items:HUB_DEFAULTS.map(Action=>({Action}))})}>Reset</button>
          </div>
          <div class="hub-list">
            {#each prefs.hub_items as item, i (hubKey(item))}
              {@const name = hubName(item)}
              {@const kind = hubKind(item)}
              <div class="row pin"><HubFavourite {item} {icons} size={28} label={name}/><span>{name}{#if kind}<small class="kind">{kind}</small>{/if}</span>
                {#each [-1, 1] as d}
                  <button aria-label={'Move ' + name + (d < 0 ? ' up' : ' down')} disabled={i + d < 0 || i + d >= prefs.hub_items.length} onclick={() => moveHub(i, i + d)}><Icon name={d < 0 ? 'up' : 'down'}/></button>
                {/each}
                <button aria-label={'Remove ' + name + ' from the Hub'} title="Remove" disabled={hubLast} onclick={() => toggleHub(item)}><Icon name="close" size={15}/></button>
              </div>
            {/each}
          </div>
          {#snippet hubChips(label: string, items: HubItem[])}
            {#if items.length}
              <div class="row adds"><div>{label}</div>
                <div class="chips">
                  {#each items as item (hubKey(item))}
                    {@const on = hubHas(item)}
                    <button aria-pressed={on} disabled={on ? hubLast : hubFull} onclick={() => toggleHub(item)}><Icon name={on ? 'check' : 'plus'} size={13}/>{hubName(item)}</button>
                  {/each}
                </div>
              </div>
            {/if}
          {/snippet}
          {@render hubChips('Tools', (Object.keys(HUB_TOOLS) as HubAction[]).map(Action => ({Action})))}
          {@render hubChips('Dock items', tiles(pinned).map(p => ({Pin: p.id})))}
          {@render hubChips('Controls', snapshot.controls.map(c => ({Control: c.id})))}
          {@render hubChips('Timers', HUB_TIMERS.map(Timer => ({Timer})))}
          {@render toggle('Player with favourites','hub_player_beside','While something plays, playback controls sit above one row of favourites. Turn off to have the two take turns.')}
          {@render toggle('Keep shortcuts in front','hub_prefer_shortcuts','While media is available, choose Player in the Hub to see playback controls.',prefs.hub_player_beside)}
        </section>
        <h2>Side Notch</h2>
        <section>
          {@render toggle('Show the Side Notch','side_notch','Click the tab on your main display to open it. Drag it along the edge to reposition it, or pin the panel to keep it open.')}
          <SideViews {prefs} {found} onchange={change}/>
          {@render segmented('side_notch_show','Show it',[['Always','Always'],['Active','While something runs']],prefs.side_notch_show==='Active' && !(prefs.monitor_agents&&prefs.side_notch_agents||prefs.side_notch_timers)?'Both activity sources are off. The tab stays visible for Ask, Notes and Tools.':'Choose Always to reach saved answers and tools while nothing is running.')}
          {@render toggle('Open on hover','side_notch_hover','Turn off to require a click before showing saved questions or notes.')}
          {@render segmented('side_notch_edge','Screen edge',[['Left','Left'],['Right','Right']])}
          {@render segmented('side_notch_scale','Side Notch scale',[...scales,['ExtraLarge','160%','Extra large'],['Max','190%','Maximum']],'Scales the tab, text and panel together. Sable fits the panel to your display.')}
          {@render slider('side_notch_width','Panel width',prefs.side_notch_width,236,396,v=>v+' px',v=>change({side_notch_width:v}),'Width before scaling. A wider panel shows more of each reply.',false,4)}
          {@render slider('side_notch_rows','Rows per page',prefs.side_notch_rows,2,6,String,v=>change({side_notch_rows:v}),'Fewer rows leave more room for replies. Use the arrows at the bottom to see more.')}
          {@render toggle('Agent sessions','side_notch_agents',prefs.monitor_agents?'Show active sessions and their status lights in Live.':'Enable monitoring in Agents to see sessions here.')}
          {@render toggle('Timers','side_notch_timers','Click a countdown in Live to stop it.')}
          {@render toggle('Answer previews','side_notch_excerpts','Show up to four lines of the saved reply under each question in Ask.')}
          <div class="row" class:off={!prefs.side_notch} inert={!prefs.side_notch}><div>Position<small>{prefs.side_notch_place===.5?'Centred on the edge.':'Moved along the edge.'}</small></div>
            <button class="add" disabled={prefs.side_notch_place===.5} onclick={()=>change({side_notch_place:.5})}>Centre</button>
          </div>
        </section>
        <h2>Notch resting style</h2>
        {@render choices('notch_style', [['HardwareNotch', 'Hardware notch', 'Hangs from the screen edge.'], ['FloatingPill', 'Floating pill', 'Sits just below the edge.'], ['MinimalHairline', 'Minimal hairline', 'A thin line until you reach for it.']])}
        <section>
          <div class="row" id="s-states" class:found={found === 'states'}><div>More Notch states<small>Shown on the stage and on the desktop Notch.</small></div>
            <Segmented label="More Notch states" value={scene} options={options([['Glance', 'Glance'], ['Thinking', 'Thinking'], ['Speaking', 'Speaking'], ['Expanded', 'Expanded']])} onchange={play}/>
          </div>
        </section>
        <h2>Vocal visualizer</h2>
        {@render choices('voice_visual', [['Aurora', 'Aurora Silk'], ['Halftone', 'Halftone Matrix'], ['StudioBars', 'Studio Bars']])}
        <h2>Motion</h2>
        <section>
          {@render slider('edge_ms','Notch reveal time',prefs.edge_ms,90,550,v=>v+' ms',v=>change({edge_ms:v}),'Time to slide in from the top edge.',false,10)}
          {@render slider('edge_hide_ms','Notch hide duration',prefs.edge_hide_ms,80,680,v=>v+' ms',v=>change({edge_hide_ms:v}),'Time to slide out of view.',false,10)}
          {@render slider('notch_response', 'Transition speed', prefs.notch_response,55,170,v=>v+'%',v=>change({notch_response:v}), 'Fine-tune expansion and collapse independently of the Dock.',false,5)}
          {@render slider('notch_elasticity', 'Spring bounce', prefs.notch_elasticity,0,100,v=>v+'%',v=>change({notch_elasticity:v}),'Lower for a softer stop. Raise for a more elastic opening.',false,5)}
          {@render slider('hover_close_ms', 'Keep panel open', prefs.hover_close_ms,100,1500,v=>v+' ms',v=>change({hover_close_ms:v}), 'Time to wait after leaving a panel opened by hover.',prefs.notch_trigger==='ClickOnly',20)}
          {@render toggle('Animate companion and globe', 'animate_avatar')}
          {@render slider('avatar_tempo','Companion tempo',prefs.avatar_tempo,55,170,v=>v+'%',v=>change({avatar_tempo:v}),'Adjust the rhythm of Sable’s gestures while keeping audio in sync.',!prefs.animate_avatar,5)}
          {@render toggle('Notch hover peek', 'notch_peek', 'The resting Notch widens and breathes under the pointer.')}
        </section>
        {#if many}
          <h2>Position</h2>
          <section>
            <DisplayRow id="s-notch_screens" what="Top Notch" value={prefs.notch_screens} displays={snapshot.displays} found={found === 'notch_screens'} onchange={v => change({ notch_screens: v })}/>
          </section>
        {/if}
      {:else if page === 3}
        <h2>Search bar</h2>
        <section>
          {@render segmented('search_layout','Search layout',[['Streamlined','Streamlined'],['Classic','Classic']],
            prefs.search_layout==='Streamlined'?'One filter menu, single-line results and a compact action bar.':'Keep category icons, detailed rows and keyboard hints in view.')}
          <div class="row" id="s-search_category" class:found={found==='search_category'}>
            <label for="search-group">Opening category<small>Start every new search here. Press Esc to return to All.</small></label>
            <select id="search-group" value={prefs.search_category} onchange={e=>change({search_category:e.currentTarget.value as Prefs['search_category']})}>
              {#each SEARCH_GROUPS as [group],i}<option value={group}>{group} · Ctrl + {i}</option>{/each}
            </select>
          </div>
          {@render toggle('Always show categories','search_filters','Ctrl + / opens filters. Ctrl + 1–5 selects a category. Ctrl + 0 clears it. When off, filters appear only after you choose one.')}
          {#if prefs.search_category==='Shelf'}<div class="row"><div><b>Find text inside a screenshot</b><small>Choose Screenshots from the filter menu. Search uses text already recognized on your Shelf.</small></div></div>{/if}
          {@render segmented('launcher_density', 'Result spacing', [['Comfortable', 'Comfortable'], ['Compact', 'Compact']])}
        </section>
        <h2>Results</h2>
        <section>
          {@render toggle('Show suggested apps', 'show_suggested')}
          {@render toggle('Show result types','search_type_labels','In Streamlined, show labels such as Application and Command. Turn off for longer titles.')}
          {@render toggle('File type and size','search_file_details','Show both beside each filename. Turn off to move them to the preview pane.')}
          {@render toggle('Show recently opened', 'show_recent')}
        </section>
        <h2>Preview pane<button class="add" onclick={()=>change({preview_width:390,preview_icon_size:72,preview_light:'Icon',preview_intensity:32,preview_rows:'Tinted'})}>Reset appearance</button></h2>
        <section>
          {@render toggle('Open with preview pane', 'preview_pane', 'Press Ctrl + P to show or hide it during a search.')}
          {@render slider('preview_width','Preview width',prefs.preview_width,360,490,v=>Math.round(v/9.6)+'%',v=>change({preview_width:v}),'You can also drag the divider in Search.',false,5)}
          {@render slider('preview_icon_size','Preview icon size',prefs.preview_icon_size,48,88,v=>v+' px',v=>change({preview_icon_size:v}),'',false,2)}
          {@render segmented('preview_light','Icon lighting',[['Off','Off'],['Neutral','Neutral'],['Icon','Icon color'],['Accent','Accent']],'Choose the light behind the selected icon.')}
          {@render slider('preview_intensity','Glow intensity',prefs.preview_intensity,0,100,v=>v+'%',v=>change({preview_intensity:v}),'',prefs.preview_light==='Off')}
          {@render segmented('preview_rows','Detail rows',[['Plain','Plain'],['Rules','Lines'],['Tinted','Tinted']])}
          {@render toggle('Show paths in previews','preview_paths','Show app and file locations in the right pane.')}
          {@render toggle('Preview local images','preview_pictures','Show a thumbnail for supported images up to 32 MB. Skip cloud placeholders.')}
        </section>
        <h2>Search scope
          {#if scopeDepth !== undefined}
            <button class="add" data-reset-depth disabled={prefs.max_depth === scopeDepth} onclick={() => change({max_depth:scopeDepth})}>Reset depth to {scopeDepth}</button>
          {/if}
        </h2>
        {@render choices('search_scope', [['Quick', 'Quick', 'Desktop, Documents and Downloads.'], ['Standard', 'Standard', 'Adds Pictures, Projects, Music and Videos.'], ['Deep', 'Deep', 'Choose your own folders and drives.']])}
        <section>
          {@render slider('max_depth', 'Max folder depth', prefs.max_depth || 13, 1, 13,
            v => v === 13 ? 'Unlimited' : String(v), v => change({ max_depth: v === 13 ? 0 : v }),
            prefs.max_depth === 0 ? 'Search all subfolders. Large drives can take longer.' :
            prefs.max_depth === 1 ? 'Only files directly in each selected folder.' :
            'Each selected folder counts as level 1. Fewer levels speed up searches.')}
        </section>
        <h2>Indexed folders and drives<button class="add" onclick={() => send('pick_folder')}><Icon name="plus" size={15}/>Add folder…</button></h2>
        <section class="roots" id="s-roots" class:found={found === 'roots'}>
          {#each paths as path}
            {@const drive = snapshot.fixed_drives.includes(path)}
            <label title={path}><input type="checkbox" checked={snapshot.roots.includes(path)} onchange={() => root(path)}/><Icon name={drive ? 'drive' : 'folder'}/><span>{drive ? path.slice(0, 2) : snapshot.folders.includes(path) ? path.split('\\').at(-1) : path}</span></label>
          {/each}
          <small>Drive D: is never indexed.</small>
        </section>
        <section>
          {@render toggle('Everything integration', 'everything', snapshot.everything_running ? 'Everything is running.' : 'Everything is not running. Search uses local folders.')}
          {#if many}
            <DisplayRow id="s-search_screen" what="Search" all={false} value={prefs.search_screen} displays={snapshot.displays} found={found === 'search_screen'} onchange={v => change({ search_screen: v })}/>
          {/if}
        </section>
        <ShortcutsCard
          hotkeys={prefs.hotkeys}
          statuses={snapshot.hotkey_status ?? {}}
          writable={!!snapshot.writable}
          {capture}
          mode="all"
          {found}
          onstart={startHotkeyCapture}
          oncancel={cancelHotkeyCapture}
          onreset={resetHotkeys}
          onrestore={resetHotkey}
        />
      {:else if page === 4}
        <Voice {icons}
          {chapter}
          jump={id=>jump([4,id,'',''])}
          {prefs}
          job={voiceJob}
          startJob={(cmd, data) => { voiceJob = { ...data, done:false }; send(cmd, data) }}
          voice={snapshot.voice}
          hotkeyStatus={snapshot.hotkey_status ?? {}}
          {capture}
          historyImport={snapshot.import}
          {found}
          onchange={change}
          onStartCapture={startHotkeyCapture}
          onCancelCapture={cancelHotkeyCapture}
          onRestoreShortcut={resetHotkey}
          saveKey={key => send('voice_save_key', { key })}
          clearKey={() => send('voice_clear_key')}
          importVellum={() => send('voice_import_vellum_key')}
          saveDeepgramKey={key => send('voice_save_deepgram_key', { key })}
          clearDeepgramKey={() => send('voice_clear_deepgram_key')}
          importVellumDeepgram={() => send('voice_import_vellum_deepgram_key')}
          importScreenCutHistory={() => send('import_screen_cut')}
          importVellumHistory={() => send('import_vellum')}
        />
      {:else if page === 7}
        <Agents {prefs} tools={snapshot.agents} writable={!!snapshot.writable} {found} onchange={change} {sideSettings}/>
      {:else if page === 8}
        <Connectors {snapshot} {found} onchange={change} bind:job={connectorJob}/>
      {:else if page === 5}
        <Hardware hw={snapshot.hardware} {meter} {icons} {found} act={action => send('hardware', { action })} open={p => send('open_page', { page: p })}/>
      {:else}
        <Visibility controls={snapshot.controls} places={prefs.controls} {found} onchange={controls => change({ controls })}/>
      {/if}
    </article>
    {/key}
    </div>
  </main>
  {#if refused}<div class="toast" role="status">Windows did not accept that change.</div>{/if}
</div>
{/if}
