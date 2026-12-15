<script lang="ts">
  import { onMount, tick } from 'svelte'
  import Switch from './Switch.svelte'
  import Slider from './Slider.svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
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
  import { DEFAULT_HOTKEYS, SURFACE_NAMES, dockTools, clockText, everyMinute, lookOf, send, sheet, tiles, web, type HotkeyCapture, type HotkeyKey, type Look, type Pin, type Prefs, type Snapshot, type SurfaceKey } from './shell'

  type Choice = 'material' | 'dock_shape' | 'notch_style' | 'voice_visual' | 'search_scope'
  type Patch = Partial<Prefs> & { search_roots?: string[] }
  type Find = [page: number, id: string, label: string, words: string]
  const themes = [
    { name: 'Obsidian Violet', material: 'PitchObsidian', violet: '#997bff', light: '#d7cdff', cold: '#aaeeff', deep: '#5334b8', hot: '#ffc8db' },
    { name: 'Midnight Frost', material: 'DarkLiquidGlass', violet: '#649ee8', light: '#caf2ff', cold: '#e4ffff', deep: '#254992', hot: '#a2b1ff' },
    { name: 'Graphite Amber', material: 'PitchObsidian', violet: '#e19a51', light: '#ffe5b2', cold: '#fffded', deep: '#964521', hot: '#ec8870' },
    { name: 'Daylight Glass', material: 'LightLiquidGlass', violet: '#7862e3', light: '#ded8ff', cold: '#b8faff', deep: '#373286', hot: '#fdb2cf' },
    { name: 'Aurora Rose', material: 'DarkLiquidGlass', violet: '#ed85b5', light: '#ffd6e6', cold: '#adf3ff', deep: '#903773', hot: '#d099ff' },
  ].map(t => ({ ...t, accent: fromRgb(parseInt(t.violet.slice(1), 16)) }))
  const tempo = { Snappy: 215, Balanced: 340, Fluid: 505 }
  function useTheme(theme: typeof themes[number]) {
    if (!prefs) return
    const { material, accent } = theme
    const looks = { ...prefs.looks }
    for (const [key] of SURFACE_NAMES) looks[key] = { ...looks[key], material, inherit: true }
    change({ material, accent, looks })
  }
  const groups = [
    { name: 'Look', pages: [0, 1, 2] },
    { name: 'Find', pages: [3, 4] },
    { name: 'System', pages: [5, 6, 7, 8] },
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
  ]
  // Every control the filter can find. The id is the id of its row or section.
  const index: Find[] = [
    [8, 'connector_write_safety', 'Write safety', 'connectors read-only confirm in notch access policy'],
    [8, 'custom_mcp', 'Custom MCP servers', 'connectors add server Streamable HTTP local stdio command token'],
    [7, 'monitor_agents', 'Monitor agents in Notch', 'sessions live'],
    [7, 'agent_ear_priority', 'Agent Side Ears', 'attention first always show off media'],
    [7, 'agent_attention_style', 'Attention style', 'agents rail tint quiet approvals'],
    [7, 'dock_agent_badges', 'Dock agent badges', 'corner status'],
    [7, 'agent_attention_chime', 'Attention chime', 'agent sound'],
    [7, 'default_agent_harness', 'Default harness', 'agents dispatch Claude Codex OpenCode Kiro Cursor'],
    [7, 'default_agent_host', 'Default launch host', 'agents dispatch T3 Code Orca Windows Terminal desktop'],
    [7, 'agent_tools', 'Harnesses & Hosts', 'agents enable live hooks remove Claude Codex OpenCode Kiro Cursor T3 Code Orca'],
    [0, 'presets', 'Theme Presets', themes.map(t => t.name.toLowerCase()).join(' ')],
    [0, 'icon_micro_animations', 'Icon Micro-Animations', 'motion interface dock hover focus spring'],
    [0, 'animation_speed', 'Animation Speed', 'motion interface snappy balanced fluid'],
    [0, 'launcher_density', 'Launcher Density', 'motion interface comfortable compact search rows'],
    [2, 'now_playing_side_ears', 'Now-Playing Side Ears', 'media music playback album equalizer swipe'],
    [2, 'notch_trigger', 'Notch Trigger', 'hover click only'],
    [2, 'hover_open_delay', 'Hover Open Delay', 'instant natural deliberate'],
    [2, 'notch_scale', 'Notch Scale', 'size compact balanced expansive'],
    [2, 'default_expanded_tab', 'Default Expanded Tab', 'controls shelf remember last'],
    [0, 'material', 'Material', 'pitch pure obsidian graphite liquid glass light dark surface theme'],
    [0, 'glass', 'Glass intensity, border sheen and frost', 'blur transparency rim sliders'],
    [0, 'overrides', 'Per-surface looks', 'override dock notch search popups own material'],
    [0, 'accent', 'Accent colour', 'hue color oklch hex tone pad green teal cyan violet ramp contrast'],
    [0, 'fades', 'Subtle hover and fade animations', 'motion transitions'],
    [0, 'reduced_motion', 'Reduced motion', 'animation accessibility still'],
    [1, 'dock_shape', 'Dock shape', 'nook rectangular pill'],
    [1, 'icon_style', 'Icon style', 'native squircle glass monochrome'],
    [1, 'dock_icon_size', 'Icon size', 'compact standard large 40 46 54'],
    [1, 'dock_spacing', 'Icon spacing', 'tight balanced airy gap'],
    [1, 'running_indicator', 'Running indicator', 'luminous bar subtle dot minimal line open windows'],
    [1, 'show_open_apps', 'Show open unpinned apps', 'open apps windows taskbar running'],
    [1, 'dock_suite', 'Sable Dock tools', 'sable tools show all shortcuts'],
    [1, 'tool-dictate', 'Show Dictate on Dock', 'sable tools shortcut'],
    [1, 'tool-capture', 'Show Capture on Dock', 'sable tools shortcut'],
    [1, 'tool-search', 'Show Search on Dock', 'sable tools shortcut'],
    [1, 'tool-settings', 'Show Settings on Dock', 'sable tools shortcut'],
    [1, 'show_clock', 'Show clock', 'time'],
    [1, 'clock_format', 'Time format', 'clock 12-hour 24-hour 12h 24h am pm'],
    [1, 'clock_position', 'Clock & weather position', 'side left right'],
    [1, 'show_weather', 'Show weather & temperature', 'forecast local'],
    [1, 'weather_location', 'Weather location', 'city local auto by ip'],
    [1, 'measurement_system', 'Regional units', 'units & metrics us metric miles km'],
    [1, 'temperature_unit', 'Temperature unit', 'fahrenheit celsius °f °c'],
    [1, 'pins', 'Sync Windows Taskbar', 'windows taskbar sync pinned apps'],
    [1, 'magnification', 'Hover magnification', 'zoom wave size'],
    [1, 'hover_reach', 'Hover reach', 'neighbours wave width'],
    [1, 'hover_tint', 'Hover glow', 'whisper balanced defined tint highlight'],
    [1, 'exit_smoothness', 'Return smoothness', 'ultra gentle balanced crisp custom exit milliseconds'],
    [1, 'launch_bounce', 'Launch bounce', 'hop jump open app off subtle lively'],
    [1, 'window_previews', 'Window hover previews', 'thumbnail running delay size close'],
    [1, 'bottom_offset', 'Bottom offset', 'position distance edge'],
    [1, 'screen_edge', 'Align to full screen edge', 'taskbar work area'],
    [1, 'dock_screens', 'Dock display', 'monitor screen all primary focused pick multi second'],
    [1, 'hide_on_fullscreen', 'Hide behind full-screen apps', 'fullscreen game video auto hide'],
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
    [3, 'preview_pane', 'Open with Preview Pane', 'details ctrl p'],
    [3, 'search_scope', 'Search scope', 'quick standard deep files'],
    [3, 'max_depth', 'Max folder depth', 'levels subfolders'],
    [3, 'roots', 'Indexed folders and drives', 'add folder index paths'],
    [3, 'everything', 'Everything integration', 'voidtools index'],
    [3, 'hotkey', 'Keyboard shortcuts', 'global shortcut hotkey rebind alt space grave shelf capture record ctrl shift win'],
    [4, 'voice_mode', 'Voice engine', 'cloud local on-device openrouter windows offline sapi dictation stt'],
    [4, 'whisper', 'Whisper model library', 'local runtime install download ggml tiny base small turbo'],
    [4, 'local_llm', 'Local AI cleanup and Ask', 'server localhost ollama lm studio models detect url'],
    [4, 'screen_context', 'Screen context and privacy', 'app terms full snippet password ocr style excluded apps'],
    [4, 'voice_key', 'OpenRouter API key', 'credential manager vellum import key secret voice'],
    [4, 'voice_models', 'Speech-to-text and assistant models', 'stt transcribe cohere whisper deepseek gemini claude voice'],
    [4, 'voice_live_preview', 'Live dictation preview strip', 'notch card streaming interim caret preview'],
    [4, 'voice_cleanup_style', 'Dictation cleanup style', 'raw clean concise email code tidy'],
    [4, 'voice_web_search', 'Web search in Ask', 'globe plugin search online voice assistant'],
    [4, 'voice_speak_replies', 'Speak replies', 'tts speech synthesizer voice read aloud'],
    [4, 'voice_insert_mode', 'Insert behavior', 'paste copy clipboard dictation voice'],
    [4, 'voice_shortcuts', 'Voice shortcuts', 'hotkey dictate ask ctrl win shift rebind hold talk'],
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
    PitchObsidian: 'Near black, like a cut-out of the screen. The Notch default.',
    PureObsidian: 'Deep and even. The Dock default.',
    Graphite: 'A lifted, cooler grey.',
    LiquidGlass: 'A live blur of the desktop under a smoked tint.',
    LightLiquidGlass: 'Pale glass with dark ink and a two-tone edge.',
    DarkLiquidGlass: 'A live blur, held dark for contrast.',
  }
  const returns: [string, string][] = [['UltraGentle', 'Ultra gentle'], ['Gentle', 'Gentle'], ['Balanced', 'Balanced'], ['Crisp', 'Crisp'], ['Custom', 'Custom']]
  const returnMs: Record<string, number> = { UltraGentle: 720, Gentle: 510, Balanced: 300, Crisp: 175 }
  const parts: ['glass_intensity' | 'frost' | 'border_sheen', string][] = [['glass_intensity', 'Glass intensity'], ['frost', 'Frost'], ['border_sheen', 'Border sheen']]
  const options = (items: [string, string][]) => items.map(([value, label]) => ({ value, label }))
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
  let pick = $state(0)
  let found = $state('')
  let voiceJob = $state<import('./shell').VoiceJob>()
  let scene = $state('Rest')
  let surface = $state('all')
  let scrolled = $state(false)
  let main = $state<HTMLElement>()
  let field = $state<HTMLInputElement>()
  let rail = $state<HTMLElement>()
  let plate = $state(0)
  let capture = $state<HotkeyCapture | null>(null)
  let flash = 0, toast = 0, captureErrTimer = 0
  // Settings the user has just moved. The shell's echo of an older value never overrides them.
  const touched = new Map<string, number>()
  const prefs = $derived(snapshot?.preferences)
  const time = $derived(snapshot?.writable === false ? snapshot.clock : clockText(minute, prefs?.clock_format))
  const enabled = $derived(dockTools.filter(key => prefs?.dock_suite[key]))
  const toolNames = ['Dictate', 'Capture', 'Search', 'Settings']
  const shortcuts = $derived([prefs?.hotkeys.dictate, prefs?.hotkeys.capture_region, prefs?.hotkeys.search, 'Ctrl+,'])
  const pinned = $derived(snapshot?.dock_pins.filter(p => !p.open_only) ?? [])
  function setCity(value: string) {
    change({ weather_location: [...value.replace(/[\x00-\x1f\x7f-\x9f]/g, '').trim()].slice(0, 80).join('') })
    city = null
  }
  const calm = $derived(!!prefs?.reduced_motion)
  const theme = $derived(prefs && themes.find(t => t.material === prefs?.material && ramp(t.accent).live === ramp(prefs.accent).live))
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
    return [...index, ...apps, ...connectors].filter(([, , label, more]) => words.every(w => (label + ' ' + more).toLowerCase().includes(w))).slice(0, 8)
  })
  const counts = $derived(pages.map((_, i) => finds.filter(f => f[0] === i).length))
  const paths = $derived(snapshot ? [...new Set([...snapshot.folders, ...snapshot.fixed_drives, ...snapshot.custom])] : [])
  $effect(() => { document.documentElement.classList.toggle('calm', calm) })
  $effect(() => { if (prefs) apply(prefs.accent) })
  $effect(() => { void query; pick = 0 })
  $effect(() => {
    void [page, snapshot && 1]
    plate = rail?.querySelectorAll<HTMLButtonElement>('button')[page]?.offsetTop ?? 0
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

  function navigate(i: number) {
    if (i === page) return
    cancelHotkeyCapture()
    // Control Visibility opens the Notch on the stage; Voice previews Listening.
    if (i === 8) scene = 'Lookup'
    else if (i === 7) scene = 'Agents'
    else if (i === 6) scene = 'Expanded'
    else if (page === 6 && scene === 'Expanded') scene = 'Rest'
    else if (i === 4) scene = 'Listening'
    else if (page === 4 && scene === 'Listening') scene = 'Rest'
    else if (page === 7 || page === 8) scene = 'Rest'
    from = page; page = i; surface = pages[i].surface
    scrolled = false
    if (main) main.scrollTop = 0
    send('page', { tab: i })
  }
  function change(patch: Patch) {
    if (!snapshot) return
    if (patch.launcher_density) { surface = 'search'; scene = 'Rest' }
    if (patch.default_expanded_tab) { surface = 'notch'; scene = 'Expanded' }
    if (patch.now_playing_side_ears !== undefined || patch.notch_trigger || patch.hover_open_delay) { surface = 'notch'; scene = 'Rest' }
    if (patch.measurement_system) {
      const us = patch.measurement_system === 'Us'
      patch.temperature_unit = us ? 'Fahrenheit' : 'Celsius'
      patch.clock_format = us ? 'Hour12' : 'Hour24'
    }
    Object.assign(snapshot.preferences, patch)
    for (const key of Object.keys(patch)) touched.set(key, Date.now())
    send('patch', { patch })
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
    if (page === 7 || page === 8) return
    send('preview_notch_state', { state: ({ Hover: 'Rest', Launch: 'Rest', Searching: 'Searching Web', Actions: 'Rest', Recording: 'Rest' } as Record<string, string>)[state] ?? state })
  }
  /** Open the page a setting lives on, bring its row into view and ring it. */
  async function jump([to, id]: Find) {
    query = ''
    field?.blur()
    navigate(to)
    await tick()
    if (to === 4 && !document.getElementById('s-' + id)) id = 'voice_mode'
    document.getElementById('s-' + id)?.scrollIntoView({ block: 'center', behavior: calm ? 'auto' : 'smooth' })
    found = id
    clearTimeout(flash)
    flash = setTimeout(() => found = '', 1900)
  }
  function filterKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (finds.length) pick = (pick + (e.key === 'ArrowDown' ? 1 : finds.length - 1)) % finds.length
    } else if (e.key === 'Enter' && finds[pick]) jump(finds[pick])
  }
  function railKey(e: KeyboardEvent) {
    const n = pages.length
    const to = e.key === 'ArrowDown' ? (page + 1) % n : e.key === 'ArrowUp' ? (page + n - 1) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1
    if (to < 0) return
    e.preventDefault()
    navigate(to)
    rail?.querySelectorAll<HTMLButtonElement>('button')[to]?.focus()
  }
  function keys(e: KeyboardEvent) {
    if (capture && !capture.done && !capture.cancelled) return
    const typing = e.target instanceof HTMLInputElement && e.target.type !== 'range'
    if (e.key === 'Escape') {
      if (query) { query = ''; field?.blur() } else if (typing) (e.target as HTMLElement).blur(); else send('window_close')
    } else if ((e.ctrlKey && e.key.toLowerCase() === 'f') || (e.key === '/' && !typing)) {
      e.preventDefault()
      field?.focus()
      field?.select()
    } else if (e.ctrlKey && e.key >= '1' && e.key <= String(pages.length)) {
      e.preventDefault()
      navigate(+e.key - 1)
    }
  }
  function mark(label: string) {
    const q = query.trim().split(/\s+/)[0] ?? '', at = label.toLowerCase().indexOf(q.toLowerCase())
    return at < 0 || !q ? [label, '', ''] : [label.slice(0, at), label.slice(at, at + q.length), label.slice(at + q.length)]
  }
  onMount(() => {
    web.addEventListener('message', async ({ data }) => {
      if (data.assets) {
        icons = { ...icons, ...data.assets.icons }
        if (data.assets.wallpaper !== undefined) wallpaper = data.assets.wallpaper
      }
      if (data.meter !== undefined) meter = data.meter
      if (data.voice_job) voiceJob = data.voice_job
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
      if (data.tab !== undefined) navigate(data.tab)
      if (data.tab !== undefined && data.capture) {
        // Only the proof asks for a capture. Its window opens on the real desktop, so a
        // pointer resting there would paint a hover into the picture.
        document.documentElement.style.pointerEvents = 'none'
        // A capture shows each page with its surface doing something.
        scene = ['Rest', 'Hover', 'Listening', 'Searching', 'Listening', 'Rest', 'Expanded', 'Agents', 'Lookup'][data.tab] ?? 'Rest'
        await tick()
        if (data.tab === 8) document.querySelector<HTMLButtonElement>('#s-connector-github > button')?.click()
        // With more than one display, the picture is of where each surface is placed: its
        // Display row, under the heading of the section it is the first row of.
        const row = document.getElementById('s-' + (data.section ?? ['', 'dock_screens', 'notch_screens', 'search_screen'][data.tab]))
        const head = row?.parentElement?.previousElementSibling
        if (data.section) row?.scrollIntoView({block:'center'})
        else (row?.previousElementSibling || head?.tagName !== 'H2' ? row : head)?.scrollIntoView({ block: 'start' })
        await document.fonts.ready
        setTimeout(() => send('rendered', { tab: data.tab }), 900)
      }
    })
    send('hydrate')
    return everyMinute(() => minute = new Date())
  })
</script>

<svelte:window onkeydown={keys}/>
{#snippet toggle(label: string, field: keyof Prefs, hint = '')}
  <div class="row" id={'s-' + field} class:found={found === field}><div>{label}{#if hint}<small>{hint}</small>{/if}</div>
    <Switch {label} checked={!!prefs?.[field]} onchange={v => change({ [field]: v })}/>
  </div>
{/snippet}
{#snippet slider(id: string, label: string, value: number, min: number, max: number, format: (v: number) => string, set: (v: number) => void, hint = '', off = false, step = 1)}
  <div class="row" id={'s-' + id} class:found={found === id} class:off inert={off}><div>{label}{#if hint}<small>{hint}</small>{/if}</div>
    <div class="range"><Slider {label} {value} {min} {max} {format} {step} onchange={set}/><output>{format(value)}</output></div>
  </div>
{/snippet}
{#snippet segmented(field: keyof Prefs, label: string, items: [string, string][], hint = '')}
  <div class="row" id={'s-' + field} class:found={found === field}><div>{label}{#if hint}<small>{hint}</small>{/if}</div>
    <Segmented {label} value={String(prefs?.[field])} options={options(items)} onchange={v => change({ [field]: v })}/>
  </div>
{/snippet}
{#snippet picture(key: string, size: number, glyph = 'app')}
  {#if !icons[key]}<span class="well" style:width="{size}px" style:height="{size}px"><Icon name={glyph} size={size * .55}/></span>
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
          {@const skin = sheet(snapshot.materials, { inherit: false, material: key, glass_intensity: prefs.glass_intensity, border_sheen: prefs.border_sheen, frost: prefs.frost }, prefs.accent)}
          <div class="model swatch" class:bright={skin.light}>
            <div class="slab" style={skin.style}>
              <Sheet d="M14 0h156a14 14 0 0 1 14 14v18a14 14 0 0 1-14 14H14A14 14 0 0 1 0 32V14A14 14 0 0 1 14 0Z" w={184} h={46} look={skin}/>
              <span>{#each mini.slice(0, 3) as id}{@render picture(id, 24)}{/each}{#if prefs.show_clock}<b>{time}</b>{/if}</span>
            </div>
          </div>
        {:else}
          <div class="scope" aria-hidden="true">
            {#each Array(9) as _, j}<i class:lit={j < 3 * (i + 1)}></i>{/each}
          </div>
        {/if}
        <div class="caption">{title}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        {#if detail}<small>{detail}</small>{/if}
      </button>
    {/each}
  </div>
{/snippet}

{#if snapshot && prefs}
<div class="window" style:--tempo="{tempo[prefs.animation_speed]}ms"
  style:--cut-violet={theme?.violet ?? 'var(--live)'} style:--cut-deep={theme?.deep ?? 'var(--live-deep)'}
  style:--cut-light={theme?.light ?? 'var(--live-pale)'} style:--cut-cold={theme?.cold ?? '#aaeeff'} style:--cut-hot={theme?.hot ?? '#ffc8db'}
  class:still={calm || !prefs.fades} style:--tint={tints[prefs.hover_tint] ?? 1}>
  <OpticalPaint/>
  <header>
    <div class="brand"><span class="well"><Icon name="brand" size={24}/></span>Sable <span>Settings</span></div>
    <div class="drag" role="presentation" onmousedown={e => { if (e.button === 0) send('window_drag') }}></div>
    <div class="filter">
      <Icon name="search"/>
      <input bind:this={field} type="search" role="combobox" aria-expanded={!!query.trim()} aria-controls="finds" aria-autocomplete="list"
        aria-activedescendant={finds.length ? 'find-' + pick : undefined} placeholder="Search settings…" aria-label="Search settings" bind:value={query} onkeydown={filterKey}/>
      {#if !query}<kbd>Ctrl F</kbd>{/if}
      {#if query.trim()}
        <ul id="finds" role="listbox" aria-label="Matching settings">
          {#each finds as find, i}
            {@const [before, hit, after] = mark(find[2])}
            <li id={'find-' + i} role="option" aria-selected={i === pick} tabindex="-1" onpointermove={() => pick = i} onpointerdown={e => { e.preventDefault(); jump(find) }}>
              <span class="well"><Icon name={pages[find[0]].icon} size={14}/></span>
              <span>{before}<mark>{hit}</mark>{after}</span><small>{pages[find[0]].title}</small>
            </li>
          {:else}<li class="none" role="option" aria-selected="false" aria-disabled="true">No setting matches “{query.trim()}”</li>{/each}
        </ul>
      {/if}
    </div>
    <button aria-label="Minimize" onclick={() => send('window_minimize')}><Icon name="minimize"/></button>
    <button aria-label="Close" onclick={() => send('window_close')}><Icon name="close"/></button>
  </header>
  <nav bind:this={rail} aria-label="Settings pages">
    <i class="plate" aria-hidden="true" style:transform="translateY({plate}px)"></i>
    {#each groups as group}
      <h3>{group.name}</h3>
      {#each group.pages as i}
        <button class:current={page === i} aria-current={page === i ? 'page' : undefined} tabindex={page === i ? 0 : -1} onclick={() => navigate(i)} onkeydown={railKey}>
          <span class="well"><Icon name={pages[i].icon} size={15}/></span>{pages[i].title}
          {#if counts[i]}<em>{counts[i]}</em>{/if}
        </button>
      {/each}
    {/each}
    <p><span><kbd>Ctrl</kbd><kbd>1</kbd>–<kbd>9</kbd> pages</span><span><kbd>/</kbd> search</span></p>
  </nav>
  <main bind:this={main} onscroll={() => scrolled = (main?.scrollTop ?? 0) > 40}>
    <div class="column">
    <Stage agentPage={page === 7} connectorPage={page === 8} {snapshot} {icons} {wallpaper} {time} bind:scene bind:surface {scrolled} compact={page === 4 || page === 5} {calm} onscene={play} onvoice={page === 4 ? change : undefined}/>
    {#key page}
    <article style:--dir={page >= from ? 1 : -1}>
      <h1>{pages[page].title}</h1>
      {#if page === 0}
        <h2>Theme Presets</h2>
        <div class="themes" id="s-presets" class:found={found === 'presets'}>
          {#each themes as preset}
            {@const edge = preset.material === 'LightLiquidGlass' ? '#f8f9ff' : '#161420'}
            <button aria-pressed={theme === preset && SURFACE_NAMES.every(([k]) => prefs.looks[k].inherit)} onclick={() => useTheme(preset)}>
              <span style:background="linear-gradient(145deg,{edge} 10%,{preset.deep} 46%,{preset.violet} 65%,{preset.light} 68%,{edge} 95%)"><Icon name="check" size={15}/></span>
              {preset.name}
            </button>
          {/each}
        </div>
        <h2>Material<span>The shared look. Each surface can leave it below.</span></h2>
        {@render choices('material', snapshot.materials.map(m => [m.id, m.label, blurbs[m.id] ?? '']))}
        <section id="s-glass" class:found={found === 'glass'}>
          {@render slider('glass_intensity', 'Glass intensity', percent(prefs.glass_intensity), 0, 100, v => v + '%', v => change({ glass_intensity: v / 100 }), 'How much of the desktop a glass material lets through.')}
          {@render slider('frost', 'Frost', percent(prefs.frost), 0, 100, v => v + '%', v => change({ frost: v / 100 }), 'How far a glass material blurs and mists what is behind it.')}
          {@render slider('border_sheen', 'Border sheen', percent(prefs.border_sheen), 0, 100, v => v + '%', v => change({ border_sheen: v / 100 }), 'Light caught along the edge of every surface.')}
          <div class="row status"><Icon name="layers" size={15}/>
            {#if !snapshot.glass.available}Windows refused the glass backplate. Glass materials are drawn as a tinted sheet.
            {:else if snapshot.glass.active}{snapshot.glass.active} glass backplate{snapshot.glass.active > 1 ? 's' : ''} in use. Each is released when its surface goes back to a solid.
            {:else}No glass backplate is in use. One is created only while a surface is drawn in glass.{/if}
          </div>
        </section>
        <h2>Per-surface looks</h2>
        <section id="s-overrides" class:found={found === 'overrides'}>
          <div class="row"><div>Let each surface leave the shared look<small>The Dock, Top Notch, Search and popups can each take their own material and glass.</small></div>
            <Switch label="Per-surface looks" checked={prefs.surface_overrides} onchange={v => change({ surface_overrides: v })}/>
          </div>
          {#if prefs.surface_overrides}
            {#each SURFACE_NAMES as [key, name]}
              {@const mine = prefs.looks[key]}
              {@const shown = lookOf(prefs, key)}
              <div class="row lead">
                <span class="well"><Icon name={({ dock: 'dock', notch: 'notch', search: 'search', popups: 'layers' })[key]} size={15}/></span>
                <div class="grow">{name}<small>{snapshot.materials.find(m => m.id === shown.material)?.label}</small></div>
                <Segmented label="{name} look" value={mine.inherit ? 'shared' : 'own'} options={[{ value: 'shared', label: 'Shared' }, { value: 'own', label: 'Own look' }]}
                  onchange={v => own(key, v === 'shared' ? { inherit: true } : { inherit: false })}/>
              </div>
              {#if !mine.inherit}
                <div class="own">
                  <div class="chips" role="radiogroup" aria-label="{name} material">
                    {#each snapshot.materials as m}
                      <button role="radio" aria-checked={mine.material === m.id} class:glass={m.glass} title={m.label} onclick={() => own(key, { material: m.id })}>
                        <i style:background="linear-gradient(#{m.top.toString(16).padStart(6, '0')},#{m.bottom.toString(16).padStart(6, '0')})"></i>{m.label}
                      </button>
                    {/each}
                  </div>
                  {#each parts as [part, label]}
                    <label><span>{label}</span><Slider label="{name} {label.toLowerCase()}" value={percent(mine[part])} min={0} max={100} step={1} width={150} format={v => v + '%'} onchange={v => own(key, { [part]: v / 100 })}/><output>{percent(mine[part])}%</output></label>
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
        <h2>Motion &amp; Interface</h2>
        <section>
          {@render toggle('Icon Micro-Animations', 'icon_micro_animations', 'Animate icons on hover, during playback and while listening.')}
          {@render segmented('animation_speed', 'Animation Speed', [['Snappy', 'Snappy'], ['Balanced', 'Balanced'], ['Fluid', 'Fluid']])}
          {@render segmented('launcher_density', 'Launcher Density', [['Comfortable', 'Comfortable'], ['Compact', 'Compact']])}
          {@render toggle('Subtle hover and fade animations', 'fades')}
          {@render toggle('Reduced motion', 'reduced_motion', snapshot.system_reduced ? 'Windows animations are off. This switch controls Sable separately.' : 'Show each state immediately.')}
        </section>
      {:else if page === 1}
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
              <kbd>{shortcuts[i]}</kbd>
              <Switch label={'Show ' + toolNames[i] + ' on Dock'} checked={prefs.dock_suite[tool]}
                onchange={v => prefs && change({ dock_suite: { ...prefs.dock_suite, [tool]: v } })}/>
            </div>
          {/each}
        </section>
        <h2>Clock, Weather &amp; Units</h2>
        <section>
          {@render toggle('Show clock', 'show_clock')}
          {@render segmented('clock_format', 'Time format', [['Hour12', '12-hour'], ['Hour24', '24-hour']])}
          {@render segmented('clock_position', 'Clock & weather position', [['Left', 'Left'], ['Right', 'Right']])}
          {@render toggle('Show weather & temperature', 'show_weather', 'Forecast by Open-Meteo. Auto uses your IP address for an approximate location.')}
          <div class="row" id="s-weather_location" class:found={found === 'weather_location'}>
            <div><label for="city">Weather location</label>
              {#if prefs.show_weather && snapshot.weather}<small>{snapshot.weather.city}</small>{/if}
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
        <h2 class="dock-items">Dock items<span class="count">{pinned.length} of {snapshot.max_pins}</span><button class="add" onclick={() => send('sync_taskbar')}>Sync Windows Taskbar</button><button class="add" disabled={full} onclick={() => send('add_app')}><Icon name="plus" size={15}/>Add App…</button></h2>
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
        <h2>Dock shape</h2>
        {@render choices('dock_shape', [['Nook', 'Nook', 'Sits on the screen edge.'], ['Rectangular', 'Rectangular', 'Floats with crisp corners.'], ['Pill', 'Pill', 'Floats, fully rounded.']])}
        <h2>Icons</h2>
        <section>
          {@render segmented('icon_style', 'Icon style', [['Native', 'Native'], ['SquircleGlass', 'Squircle glass'], ['Monochrome', 'Monochrome']], 'Each app as it ships, set into a machined well, or in greys.')}
          {@render segmented('dock_icon_size', 'Icon size', [['Compact', 'Compact 40 px'], ['Standard', 'Standard 46 px'], ['Large', 'Large 54 px']])}
          {@render segmented('dock_spacing', 'Icon spacing', [['Tight', 'Tight'], ['Balanced', 'Balanced'], ['Airy', 'Airy']])}
          {@render segmented('running_indicator', 'Running indicator', [['LuminousBar', 'Luminous bar'], ['SubtleDot', 'Subtle dot'], ['MinimalLine', 'Minimal line']], 'Marks apps with open windows.')}
        </section>
        <h2>Hover and motion</h2>
        <section>
          {@render slider('magnification', 'Hover magnification', percent(prefs.magnification), 0, 65, v => v + '%', v => change({ magnification: v / 100 }))}
          <div class="row" id="s-hover_reach" class:found={found === 'hover_reach'}><div>Hover reach<small>Icons on each side that rise with the one under the pointer.</small></div>
            <Segmented label="Hover reach" value={String(prefs.hover_reach)} options={options([['1', '1 neighbour'], ['2', '2 neighbours'], ['3', '3 neighbours']])} onchange={v => change({ hover_reach: +v })}/>
          </div>
          {@render segmented('hover_tint', 'Hover glow', [['Whisper', 'Whisper'], ['Balanced', 'Balanced'], ['Defined', 'Defined']], 'How strongly a hovered icon takes the accent.')}
          <div class="row" id="s-exit_smoothness" class:found={found === 'exit_smoothness'}><div>Return smoothness<small>The wave settles in about {prefs.exit_smoothness === 'Custom' ? prefs.return_ms : returnMs[prefs.exit_smoothness]} ms.</small></div>
            <Segmented label="Return smoothness" value={prefs.exit_smoothness} options={options(returns)} onchange={v => change({ exit_smoothness: v })}/>
          </div>
          {#if prefs.exit_smoothness === 'Custom'}
            {@render slider('return_ms', 'Custom return time', prefs.return_ms, 120, 900, v => v + ' ms', v => change({ return_ms: v }), '', false, 10)}
          {/if}
          {@render segmented('launch_bounce', 'Launch bounce', [['Off', 'Off'], ['Subtle', 'Subtle'], ['Lively', 'Lively']], 'An app hops when you open it from the Dock.')}
        </section>
        <h2>Window previews</h2>
        <section>
          {@render toggle('Window hover previews', 'window_previews', 'Rest on a running app to see its windows. Move across to another app without waiting again.')}
          {@render slider('preview_delay_ms', 'Delay before a preview opens', prefs.preview_delay_ms, 150, 900, v => v + ' ms', v => change({ preview_delay_ms: v }), '', !prefs.window_previews, 10)}
          <div class="row" id="s-preview_size" class:off={!prefs.window_previews} inert={!prefs.window_previews}><div>Preview size<small>Several windows share the row and shrink before they scroll.</small></div>
            <Segmented label="Preview size" value={prefs.preview_size} options={options([['Compact', 'Compact 200 px'], ['Standard', 'Standard 240 px'], ['Large', 'Large 288 px']])} onchange={v => change({ preview_size: v })}/>
          </div>
        </section>
        <h2>Position</h2>
        <section>
          {#if many}
            <DisplayRow id="s-dock_screens" what="Dock" value={prefs.dock_screens} displays={snapshot.displays} found={found === 'dock_screens'} onchange={v => change({ dock_screens: v })}/>
          {/if}
          {@render slider('bottom_offset', 'Bottom offset', prefs.dock_shape === 'Nook' ? 0 : prefs.bottom_offset, 0, 24, v => v + ' px', v => change({ bottom_offset: v }), prefs.dock_shape === 'Nook' ? 'The Nook always sits on the screen edge.' : '', prefs.dock_shape === 'Nook')}
          {@render toggle('Align to full screen edge', 'screen_edge')}
          {@render toggle('Hide behind full-screen apps', 'hide_on_fullscreen', 'The Dock steps aside on a display while a full-screen app or game covers it.')}
        </section>
      {:else if page === 2}
        <section>
          {@render toggle('Now-Playing Side Ears', 'now_playing_side_ears', 'Show cover art and levels while playing. Swipe sideways to skip tracks.')}
          {@render segmented('notch_trigger', 'Notch Trigger', [['HoverAndClick', 'Hover & Click'], ['ClickOnly', 'Click only']])}
          <div class:off={prefs.notch_trigger === 'ClickOnly'} inert={prefs.notch_trigger === 'ClickOnly'}>
            {@render segmented('hover_open_delay', 'Hover Open Delay', [['Instant', 'Instant'], ['Natural', 'Natural'], ['Deliberate', 'Deliberate']])}
          </div>
          {@render segmented('notch_scale', 'Notch Scale', [['Compact', 'Compact'], ['Balanced', 'Balanced'], ['Expansive', 'Expansive']])}
          {@render segmented('default_expanded_tab', 'Default Expanded Tab', [['Controls', 'Controls'], ['Shelf', 'Shelf'], ['Agents', 'Agents'], ['RememberLast', 'Remember last']])}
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
          {@render toggle('Animate companion and globe', 'animate_avatar')}
          {@render toggle('Notch hover peek', 'notch_peek', 'The resting Notch widens and breathes under the pointer.')}
        </section>
        {#if many}
          <h2>Position</h2>
          <section>
            <DisplayRow id="s-notch_screens" what="Top Notch" value={prefs.notch_screens} displays={snapshot.displays} found={found === 'notch_screens'} onchange={v => change({ notch_screens: v })}/>
          </section>
        {/if}
      {:else if page === 3}
        <h2>Results</h2>
        <section>
          {@render toggle('Show suggested apps', 'show_suggested')}
          {@render toggle('Show recently opened', 'show_recent')}
          {@render toggle('Open with Preview Pane', 'preview_pane', 'Ctrl P shows or hides it while you search.')}
        </section>
        <h2>Search scope</h2>
        {@render choices('search_scope', [['Quick', 'Quick', 'Fastest. Desktop, Documents and Downloads.'], ['Standard', 'Standard', 'Adds Pictures, Projects, Music and Videos.'], ['Deep', 'Deep', 'Use your own folders. Large drives take longer.']])}
        <section>{@render slider('max_depth', 'Max folder depth', prefs.max_depth || 13, 1, 13, v => v === 13 ? 'Unlimited' : String(v), v => change({ max_depth: v === 13 ? 0 : v }))}</section>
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
        />
      {:else if page === 4}
        <Voice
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
        <Agents {prefs} tools={snapshot.agents} writable={!!snapshot.writable} {found} onchange={change}/>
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
