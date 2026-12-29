<script lang="ts">
  /** The Settings window: its frame, its map of pages, and the one copy of the settings that every
   *  page reads. Pages live in `pages/` or in a component of their own; `settings.ts` holds the
   *  map and what search can find. */
  import { onMount, tick, untrack } from 'svelte'
  import './atelier.css'
  import './sable.css'
  import './focus.css'
  import './dither.css'
  import { provideSignals } from './SignalLight.svelte'
  import Segmented from './Segmented.svelte'
  import Finder from './Finder.svelte'
  import Icon from './Icon.svelte'
  import SettingIcon from './SettingIcon.svelte'
  import SectionMenu from './SectionMenu.svelte'
  import Tip from './Tip.svelte'
  import OpticalPaint from './OpticalPaint.svelte'
  import { answer, arrive, travel, type Span } from './motion'
  import { soften, type Backdrop } from './backdrop'
  import { picture } from './print'
  import Vista from './Vista.svelte'
  import Stage from './Stage.svelte'
  import Appearance from './pages/Appearance.svelte'
  import Dock from './pages/Dock.svelte'
  import Notch from './pages/Notch.svelte'
  import Side from './pages/Side.svelte'
  import Search from './pages/Search.svelte'
  import General from './pages/General.svelte'
  import Widgets from './pages/Widgets.svelte'
  import Ask from './pages/Ask.svelte'
  import Files from './pages/Files.svelte'
  import Captures from './pages/Captures.svelte'
  import { describe } from './drawn.svelte'
  import Voice from './Voice.svelte'
  import Agents from './Agents.svelte'
  import Connectors from './Connectors.svelte'
  import Hardware from './Hardware.svelte'
  import Visibility from './Visibility.svelte'
  import Notebook from './Notebook.svelte'
  import DictationActivity from './DictationActivity.svelte'
  import DictationHistory from './DictationHistory.svelte'
  import Memory from './Memory.svelte'
  import AskHistory from './AskHistory.svelte'
  import { apply, ramp } from './accent'
  import { patchOf, sceneFor, themeAt, themeOf, worn } from './themes'
  import { ASK, CAPTURES, CHAPTERS, FILES, GROUPS, ORDER, PAGES, SIDE, WIDGETS, chapterFor, lookUp, placeOf, provideSettings, type Find, type Patch } from './settings'
  import { DEFAULT_HOTKEYS, clockText, everyMinute, send, tempo, web, type ConnectorJob, type HotkeyCapture, type HotkeyKey, type Incoming, type Prefs, type Snapshot, type VoiceJob } from './shell'

  const tints: Record<string, number> = { Whisper: .5, Balanced: 1, Defined: 1.7 }

  let snapshot = $state<Snapshot>()
  let icons = $state<Record<string, string>>({})
  let wallpaper = $state<string | null>(null)
  let frames = $state.raw<Incoming['signal_frames']>()
  let meter = $state(0)
  let refused = $state(false)
  let maximized = $state(false)
  let minute = $state(new Date())
  let connectorJob = $state<ConnectorJob>()
  let voiceJob = $state<VoiceJob>()
  let capture = $state<HotkeyCapture | null>(null)

  let page = $state(0)
  let from = $state(0)
  let chapter = $state(chapterFor(0))
  type Stop = { page: number; scroll: number; chapter: string }
  let previousPages = $state<Stop[]>([])
  let nextPages = $state<Stop[]>([])
  let query = $state('')
  let found = $state('')
  let scene = $state('Rest')
  let surface = $state('all')
  let trial = $state<number | null>(null)
  let editingFocus = $state(false)
  // The widget on the desktop whose menu opened this window.
  let asked = $state(0)
  let scrolled = $state(false)
  let folded = $state(false), drawer = $state(false)
  // Ctrl is down: the sidebar shows the number of each page.
  let numbered = $state(false)
  // The page's own size, after Settings text size has scaled it.
  let room = $state(1040), tall = $state(820), view = $state(720)
  let lightSystem = $state(false), stillSystem = $state(false)
  let plate = $state<Span>([0, 0])

  let main = $state<HTMLElement>()
  let article = $state<HTMLElement>()
  let field = $state<HTMLInputElement>()
  let rail = $state<HTMLElement>()
  let plateEl = $state<HTMLElement>()
  let notebook = $state<ReturnType<typeof Notebook>>()
  let reader = $state<ReturnType<typeof AskHistory>>()
  let flash = 0, toast = 0, captureErrTimer = 0, quiet = 0, plated = 0
  // What a screen reader is told: news in its own time, and trouble at once.
  let said = $state(''), alarm = $state(''), unsaved = false
  // Settings the user has just moved. The shell's echo of an older value never overrides them.
  const touched = new Map<string, number>()

  const prefs = $derived(snapshot?.preferences)
  const focus = $derived(prefs?.interface_style === 'Focus')
  const dither = $derived(prefs?.interface_style === 'Dither')
  const sable = $derived(!focus && !dither)
  const calm = $derived(!!prefs?.reduced_motion || !!(prefs?.follow_windows_motion && (snapshot?.system_reduced || stillSystem)))
  const zoom = $derived((prefs?.settings_text ?? 100) / 100)
  // With little room the sidebar folds to its glyphs and opens over the page when it is asked for.
  const narrow = $derived(room < 760)
  const collapsed = $derived(narrow ? !drawer : folded)
  // A wide window sets the desktop preview beside the settings: the two-column rule in atelier.css.
  const wide = $derived(room >= 1500)
  const low = $derived(tall < 600)
  /** The preview is folded away. It is open again on the next page that has one. */
  let shut = $state(false)
  $effect(() => { if (!showPreview) shut = false })
  const still = $derived(calm || !prefs?.fades)
  const opaque = $derived(!!prefs?.reduce_transparency || !!(prefs?.follow_windows_transparency && snapshot?.system_opaque))
  const look = $derived(prefs && snapshot ? describe(prefs, snapshot.weather, opaque) : '')
  const firm = $derived(opaque || !!prefs?.increase_contrast)
  const light = $derived(prefs?.settings_theme === 'Light' || (prefs?.settings_theme === 'System' && lightSystem))
  const iconStyle = $derived(focus ? prefs?.focus_icons : !prefs?.settings_icons ? 'Outline' : prefs.tint_settings_icons ? 'Accent' : 'Color')
  const time = $derived(snapshot?.writable === false ? snapshot.clock : clockText(minute, prefs?.clock_format))
  const shortDate = $derived(snapshot?.writable === false ? 'Mon 14' : ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'][minute.getDay()] + ' ' + minute.getDate())
  const effective = $derived(snapshot && (calm !== prefs?.reduced_motion || opaque !== prefs?.reduce_transparency)
    ? { ...snapshot, preferences: { ...snapshot.preferences, reduced_motion: calm, reduce_transparency: opaque } } : snapshot)

  const live = $derived(prefs ? ramp(prefs.accent).live : 0)
  const theme = $derived(prefs && themeOf(prefs, live))
  const tone = $derived(theme?.tone ?? (prefs ? sceneFor(prefs.accent, prefs.interface_style) : 0))
  const themeName = $derived(theme?.name ?? prefs?.saved_themes?.find(t => worn(t, prefs, live))?.name ?? 'Your own look')
  const trying = $derived(page === 0 && trial !== null ? themeAt(trial) : undefined)
  const shown = $derived(effective && trying ? { ...effective, preferences: { ...effective.preferences, ...patchOf(trying, effective.preferences) } } : effective)

  // With the whole desktop on stage a look stands beside it. One surface alone wears the look whole.
  const beside = $derived(trying && shown && surface === 'all' ? { snapshot: shown, tone: trying.tone, name: trying.name } : undefined)
  /** The page and chapter a step back or forward leads to, for the arrows to name. */
  const nameOf = (stop?: Stop) => stop && PAGES[stop.page].title + (stop.chapter && stop.page === page ? ', ' + stop.chapter : '')
  const previous = $derived(nameOf(previousPages.at(-1))), next = $derived(nameOf(nextPages.at(-1)))
  const chapters = $derived(CHAPTERS[page])
  const showPreview = $derived(prefs?.preview_layout !== 'Hidden' && ([0, 1, 2, 6, 7, 8, SIDE].includes(page) || (page === 3 && chapter !== 'Shortcuts')
    || (page === 4 && (chapter === 'Transcript' || prefs?.preview_layout === 'Expanded'))))
  const finds = $derived.by(() => {
    if (!query.trim() || !snapshot) return []
    return lookUp(query, [
      ...snapshot.dock_pins.filter(p => !p.open_only).map((p): Find => [1, 'pins', p.name, 'pinned app']),
      ...snapshot.catalog.map(({ config, description }): Find => [8, 'connector-' + config.id, config.name, 'Connectors token endpoint discover tools ' + description]),
    ])
  })
  const counts = $derived(PAGES.map((_, i) => finds.filter(f => f[0] === i).length))

  provideSignals({ get prefs() { return prefs! }, get calm() { return still }, get frames() { return frames } })
  provideSettings({
    get prefs() { return prefs! }, get snapshot() { return snapshot! }, get found() { return found }, get still() { return still }, get light() { return light }, get opaque() { return opaque }, get look() { return look },
    get icons() { return icons }, get time() { return time }, get shortDate() { return shortDate },
    change, jump, say, show(on, state) { surface = on; scene = state },
  })
  /** Tell a screen reader something the page shows. The same words twice are still news. */
  function say(text: string, trouble = false) {
    if (!prefs?.announce && !trouble) return
    if (trouble) alarm = alarm === text ? text + '\u00a0' : text
    else said = said === text ? text + '\u00a0' : text
  }

  $effect(() => { document.documentElement.classList.toggle('calm', still) })
  $effect(() => { if (prefs) apply(prefs.accent) })
  // The light behind the window in the Sable style. The last one stays until the next is made.
  let backdrop = $state.raw<Backdrop | null>(null)
  $effect(() => {
    if (!sable || firm) return
    let gone = false
    soften(picture(tone), light, !!prefs?.window_tinting).then(made => { if (!gone && made) backdrop = made })
    return () => { gone = true }
  })
  // Where the page's column stands in the window, for a pinned strip to repeat the light behind it.
  let column = $state<HTMLElement>()
  let ox = $state(0), oy = $state(0)
  $effect(() => {
    if (!sable || !column || !main) return
    const place = () => { ox = column!.getBoundingClientRect().left / zoom; oy = main!.getBoundingClientRect().top / zoom }
    const watch = new ResizeObserver(place)
    watch.observe(column); watch.observe(main)
    return () => watch.disconnect()
  })
  $effect(() => { void [page, prefs?.settings_density, prefs?.interface_style]; if (untrack(() => plate[1])) seat() })
  // The sidebar folds and opens with the room there is, which moves the rows under the plate. The
  // first seat comes from here too, once the page has been laid out and before it is painted.
  $effect(() => {
    if (!rail) return
    const watch = new ResizeObserver(seat)
    watch.observe(rail)
    return () => watch.disconnect()
  })
  /** Stand the plate behind the open page. */
  function seat() {
    const current = rail?.querySelector<HTMLElement>('button.current')
    if (!rail || !current) return
    const to: Span = [current.offsetTop, current.offsetHeight], from = untrack(() => plate)
    if (from[0] === to[0] && from[1] === to[1]) return
    plate = to
    // Only a turn to another page is a journey. A change of spacing moves the plate at once.
    if (plateEl && plated !== page) travel(plateEl, 'y', from, to)
    plated = page
    // Its neighbour shows as well, so the list never looks as if it ends at the open page.
    if (to[0] < rail.scrollTop + to[1] || to[0] + 2 * to[1] > rail.scrollTop + rail.clientHeight) current.scrollIntoView({ block: 'nearest' })
  }

  /** What shows the windows of an app: the Dock's previews, or the switcher where those are off. */
  const windowed = () => prefs?.window_previews ? 'Preview' : prefs?.switcher_enabled ? 'Switcher' : 'Hover'
  /** What the stage shows when a page or a chapter opens. */
  function opening(to: number, part: string) {
    if (to === SIDE) return prefs?.side_notch_view ?? 'Live'
    if (to === 1 && part === 'Clock & weather' && prefs?.dock_widget_hover) return prefs?.show_weather ? 'Weather' : prefs?.show_clock ? 'Clock' : 'Rest'
    return ({ '1Motion': 'Hover', '1Previews': windowed(), '2Hub': 'Hub', '2Voice': 'Listening', '3Results': 'Searching', '3Preview': 'Preview', '3Files': 'Files' } as Record<string, string>)[to + part]
      ?? ({ 4: 'Listening', 6: 'Expanded', 7: 'Agents', 8: 'Lookup' } as Record<number, string>)[to] ?? 'Rest'
  }
  function navigate(to: number, destination = chapterFor(to), history = false) {
    if ((to === page && chapter === destination) || !PAGES[to]) return
    // Finish editing while the outgoing page and its input context still exist.
    const active = document.activeElement
    if (active instanceof HTMLElement && main?.contains(active) && active.matches('input,textarea,[contenteditable]')) active.blur()
    if (!history) {
      previousPages = [...previousPages.slice(-29), { page, chapter, scroll: main?.scrollTop ?? 0 }]
      nextPages = []
    }
    cancelCapture()
    const list = CHAPTERS[to], turned = to === page && list
    const way = turned ? list.findIndex(c => c.name === destination) - list.findIndex(c => c.name === chapter) : 0
    query = ''
    trial = null
    const direction = turned ? Math.sign(way) : ORDER.indexOf(to) >= ORDER.indexOf(page) ? 1 : -1
    // Whoever had the keyboard inside the page that is leaving gets it back on the new one.
    const inside = active instanceof HTMLElement && !!article?.contains(active)
    if (to !== page) { from = page; surface = PAGES[to].surface }
    page = to
    chapter = destination
    scene = opening(to, destination)
    scrolled = false
    drawer = false
    if (main) main.scrollTop = 0
    if (!turned) send('page', { tab: to })
    tick().then(() => {
      if (article) arrive(article, direction, !!turned)
      if (inside && document.activeElement === document.body) main?.focus({ preventScroll: true })
      if (!rail?.contains(document.activeElement)) say(where())
    })
  }
  const where = () => [PAGES[page].title, chapter].filter(Boolean).join(', ')
  function revisit(forward: boolean) {
    const target = (forward ? nextPages : previousPages).pop()
    if (!target || !main) return
    ;(forward ? previousPages : nextPages).push({ page, chapter, scroll: main.scrollTop })
    navigate(target.page, target.chapter, true)
    tick().then(() => { if (main) main.scrollTop = target.scroll })
  }

  /** Bring forward the surface a change shows on, in the state that shows it. */
  function follow(patch: Patch) {
    const has = (...keys: (keyof Prefs)[]) => keys.some(k => patch[k] !== undefined)
    const on = (where: string, state: string) => { surface = where; scene = state }
    const previews = Object.keys(patch).some(k => k.startsWith('preview_') && k !== 'preview_layout')
    if (page === 1 && previews) on('dock', chapter === 'Previews' ? windowed() : prefs?.window_previews ? 'Preview' : 'Hover')
    if (page === 1 && has('window_previews')) on('dock', patch.window_previews ? 'Preview' : 'Hover')
    if (page === 1 && chapter === 'Previews' && Object.keys(patch).some(k => k.startsWith('switcher_')))
      on('dock', patch.switcher_enabled !== false ? 'Switcher' : prefs?.window_previews ? 'Preview' : 'Hover')
    if (has('hover_curve', 'dock_tracking_ms', 'hover_reach', 'hover_lift', 'hover_ms', 'magnification')) on('dock', 'Hover')
    if (has('bounce_count', 'launch_bounce')) on('dock', 'Launch')
    if (page === 3 && previews) on('search', 'Preview')
    if (has('search_category', 'search_filters', 'search_compact', 'show_suggested', 'show_recent')) on('search', 'Rest')
    if (has('launcher_density', 'search_layout', 'search_type_labels')) on('search', 'Searching')
    if (has('search_file_details')) on('search', 'Files')
    if (has('notch_order', 'notch_sky', 'notch_temp', 'notch_clock', 'notch_date', 'notch_timer', 'notch_width', 'notch_visibility', 'now_playing_side_ears', 'notch_trigger', 'hover_open_delay', 'notch_style', 'notch_shoulder')) on('notch', 'Rest')
    if (has('dock_widget_style', 'show_clock', 'show_weather')) on('dock', 'Rest')
    if (patch.dock_widget_hover && prefs) on('dock', prefs.show_clock ? 'Clock' : prefs.show_weather ? 'Weather' : 'Rest')
    if (has('visualizer') || (has('companion') && page === 0)) on('notch', 'Listening')
    if (has('icon_motion', 'icon_micro_animations') && page === 0) on('dock', 'Hover')
    if (has('numerals') && page === 0) on('dock', 'Rest')
    if (has('default_expanded_tab', 'hub_prefer_shortcuts', 'hub_player_beside')) on('notch', 'Expanded')
    if (has('hub_items')) on('notch', 'Hub')
    if (patch.side_notch_view) scene = patch.side_notch_view
    else if (has('side_notch_width', 'side_notch_rows') && scene === 'Rest') scene = prefs!.side_notch_view
    else if (has('side_notch_excerpts')) scene = 'Ask'
    else if (has('side_notch_agents', 'side_notch_timers')) scene = 'Live'
  }
  function change(patch: Patch) {
    if (!snapshot) return
    follow(patch)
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
    for (const key of Object.keys(patch)) {
      touched.set(key, Date.now())
      const row = document.getElementById('s-' + key)
      if (row) answer(row)
    }
    send('patch', { patch })
    unsaved = true
  }
  /** The shell has written what was changed here. Said once a run of changes has ended. */
  function saved() {
    if (!unsaved) return
    clearTimeout(quiet)
    quiet = window.setTimeout(() => { unsaved = false; say('Saved') }, 700)
  }
  /** Play a state on the stage and on the desktop Notch. */
  function play(state: string) {
    scene = state
    if (page === 7 || page === 8 || ['search', 'dock', 'side'].includes(surface)) return
    send('preview_notch_state', { state: ({ Hover: 'Rest', Launch: 'Rest', Searching: 'Searching Web', Actions: 'Rest', Recording: 'Rest' } as Record<string, string>)[state] ?? state })
  }
  /** Open the page a setting lives on, bring its row into view and ring it. */
  async function jump(at: number, id: string, keyed = false) {
    query = ''
    field?.blur()
    // A row that shows only for one style or mode gives way to the choice that brings it out.
    if (id === 'desktop_actions') id = 'ask_acts'
    if (id === 'notch_weather') id = 'notch_order'
    if (id === 'dither_pattern') id = 'print_pattern'
    if ((id === 'dither_strength' || id === 'dither_accent' || id === 'print_pattern') && !dither) id = 'interface_style'
    if (id.startsWith('signal_') && prefs?.signal_mode === 'Classic') id = 'signal_mode'
    // Light response shows with animated lights only.
    if (id === 'signal_response' && (still || !prefs?.icon_micro_animations || prefs?.signal_mode !== 'Matrix')) id = 'signal_mode'
    if (id.startsWith('switcher_') && !prefs?.switcher_enabled) id = 'switcher_enabled'
    if (at === 0 && id.startsWith('focus_')) {
      editingFocus = true
      if (!focus) id = 'interface_style'
    }
    const to = id === 'interface_style' ? 0 : placeOf(at, id)
    navigate(to, chapterFor(to, id))
    if (id.startsWith('switcher_')) scene = 'Switcher'
    await tick()
    if (to === 4 && !document.getElementById('s-' + id))
      id = ({ Editing: 'voice_insert_mode', Transcript: 'voice_live_preview', Writing: 'voice_cleanup_style' } as Record<string, string>)[chapter] ?? 'voice_mode'
    const row = document.getElementById('s-' + id)
    const details = row?.closest('details')
    if (details) details.open = true
    row?.scrollIntoView({ block: ['hotkey', 'app_styles', 'voice_shortcuts', 'capture_shortcuts'].includes(id) ? 'start' : 'center', behavior: still ? 'auto' : 'smooth' })
    // Someone who came by keyboard goes on from the control they looked for.
    if (keyed) (row?.querySelector<HTMLElement>('button:enabled:not([tabindex="-1"]),input:enabled,select:enabled,textarea') ?? main)?.focus({ preventScroll: true })
    found = id
    clearTimeout(flash)
    flash = window.setTimeout(() => found = '', 1900)
  }
  const sideSettings = () => jump(SIDE, 'side_notch')
  async function newTimer() {
    navigate(10)
    await tick()
    notebook?.selectTimer()
  }

  function startCapture(action: HotkeyKey) {
    clearTimeout(captureErrTimer)
    capture = { action, keys: '', done: false, cancelled: false, error: null }
    send('hotkey_capture_start', { action })
  }
  function cancelCapture() {
    clearTimeout(captureErrTimer)
    if (capture && !capture.done && !capture.cancelled) {
      capture = null
      send('hotkey_capture_cancel')
    }
  }
  function resetKeys() {
    cancelCapture()
    change({ hotkeys: { ...DEFAULT_HOTKEYS } })
  }
  function resetKey(action: HotkeyKey) {
    if (!prefs) return
    cancelCapture()
    change({ hotkeys: { ...prefs.hotkeys, [action]: DEFAULT_HOTKEYS[action] } })
  }

  // A field can handle Escape or Enter before the window's shortcut handler.
  // Keep IME keys out of those handlers without cancelling native text input.
  function compositionKey(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) e.stopPropagation()
  }
  function railKey(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const n = ORDER.length, current = ORDER.indexOf(page)
    const to = e.key === 'ArrowDown' ? (current + 1) % n : e.key === 'ArrowUp' ? (current + n - 1) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1
    if (to < 0) return
    e.preventDefault()
    navigate(ORDER[to])
    rail?.querySelectorAll<HTMLButtonElement>('button')[to]?.focus()
  }
  function keys(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return
    if (capture && !capture.done && !capture.cancelled) return
    if (e.key === 'Control' && !e.repeat) numbered = true
    const typing = e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement || (e.target instanceof HTMLInputElement && e.target.type !== 'range')
    // A customizable select delivers keys to the focused option. Leave
    // navigation, typeahead and dismissal to the browser while it is open.
    if (e.defaultPrevented || e.target instanceof HTMLOptionElement ||
      (e.target instanceof HTMLSelectElement && e.target.matches(':is(:open)'))) return
    if (e.key === 'F6') {
      e.preventDefault()
      // A capture that is open stands where the page does.
      const regions = [field, rail?.querySelector<HTMLElement>('button.current'), document.querySelector<HTMLElement>('.window>.viewer') ?? main]
      const current = e.target === field ? 0 : rail?.contains(e.target as Node) ? 1 : 2
      regions[(current + (e.shiftKey ? 2 : 1)) % 3]?.focus({ preventScroll: true })
    } else if (e.altKey && !typing && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault(); revisit(e.key === 'ArrowRight')
    } else if (e.key === 'Escape') {
      if (document.querySelector(':is(:popover-open)')) return
      e.preventDefault()
      if (query) { query = ''; field?.blur() } else if (typing) (e.target as HTMLElement).blur(); else send('window_close')
    } else if ((e.ctrlKey && e.key.toLowerCase() === 'f') || (e.key === '/' && !typing)) {
      e.preventDefault()
      field?.focus()
      field?.select()
    } else if (e.ctrlKey && e.key === 'Tab' && chapters) {
      e.preventDefault()
      const n = chapters.length, i = chapters.findIndex(c => c.name === chapter)
      navigate(page, chapters[(i + (e.shiftKey ? n - 1 : 1)) % n].name)
    } else if (e.ctrlKey && e.key >= '0' && e.key <= '9') {
      e.preventDefault()
      navigate(ORDER[e.key === '0' ? 9 : +e.key - 1])
    }
  }

  const bench = {
    get main() { return main }, get field() { return field }, get snapshot() { return snapshot! }, get prefs() { return prefs! },
    get finds() { return finds }, get query() { return query },
    stage(state: string, on?: string) { scene = state; if (on) surface = on },
    async go(to: number, id = '') { navigate(to, chapterFor(to, id)); await tick() },
    jump, settle() { found = '' }, timer() { notebook?.selectTimer() },
  }
  /** The page and the chapter a request leads to: from the Dock's own menu, the Side Notch, a spoken
   *  command, or anything else in the shell that opens Settings on a page. */
  function goal({ tab = 0, item, section = tab === 2 && item != null ? 'side_notch' : '' }: Incoming) {
    const to = placeOf(tab, section)
    return [to, chapterFor(to, section)] as const
  }
  /** Begin on the page the window was opened for. No other page has been built yet, so there is
   *  none to leave: nothing travels, and there is no way back. */
  function begin(data: Incoming) {
    [page, chapter] = goal(data)
    from = plated = page
    surface = PAGES[page].surface
    scene = opening(page, chapter)
  }
  /** A page asked for while the window is still being built. */
  let early: Incoming | undefined
  async function receive(data: Incoming) {
    if (data.signal_frames) frames = data.signal_frames
    if (data.window) maximized = !!data.window.maximized
    if (data.assets) {
      icons = { ...icons, ...data.assets.icons }
      if (data.assets.wallpaper !== undefined) wallpaper = data.assets.wallpaper
    }
    if (data.meter !== undefined) meter = data.meter
    if (data.voice_job) voiceJob = data.voice_job
    if (data.connector_job) connectorJob = data.connector_job
    if (data.update && snapshot) snapshot.update = data.update
    if (data.hardware_result && !data.hardware_result.ok) {
      refused = true
      say('Windows did not accept that change.', true)
      clearTimeout(toast)
      toast = window.setTimeout(() => refused = false, 3200)
    }
    if (data.hotkey_capture) {
      const told = data.hotkey_capture
      clearTimeout(captureErrTimer)
      capture = told.cancelled || (told.done && !told.error) ? null : told
      if (capture?.done) captureErrTimer = window.setTimeout(() => { capture = null }, 4200)
    }
    if (data.state) {
      const first = !snapshot
      if (first) Object.assign(data, early)
      // Keep what was set here in the last moment: this state may have left before it arrived.
      if (snapshot) for (const [key, at] of touched) {
        if (Date.now() - at < 600) (data.state.preferences as Record<string, unknown>)[key] = (snapshot.preferences as Record<string, unknown>)[key]
        else touched.delete(key)
      }
      snapshot = data.state
      if (first && data.tab !== undefined) begin(data)
      saved()
      await tick()
      if (first) {
        send('ready')
        if (data.tab !== undefined) { send('page', { tab: page }); say(where()) }
      }
    }
    if (data.exercise) await (await import('./proof')).exercise(bench)
    if (data.tab === undefined) return
    const [to, part] = goal(data)
    navigate(to, part)
    if (to === WIDGETS) asked = data.item || 0
    if (data.item != null) {
      await tick()
      if (to === 11) reader?.openTurn(data.item)
      else if (to === 10) { if (data.item === 0) notebook?.selectTimer(); else await notebook?.revealNote(data.item) }
      else if (to === SIDE) await sideSettings()
    }
    if (data.capture) {
      await (await import('./proof')).capture(bench, data)
      setTimeout(() => send('rendered', { tab: data.tab }), 900)
    }
  }
  onMount(() => {
    const system = matchMedia('(prefers-color-scheme: light)'), sync = () => lightSystem = system.matches
    sync()
    system.addEventListener('change', sync)
    const less = matchMedia('(prefers-reduced-motion: reduce)'), settle = () => stillSystem = less.matches
    settle()
    less.addEventListener('change', settle)
    const bootHost = window as unknown as { __sableBoot?: { take: () => Incoming[] } }
    const boot = bootHost.__sableBoot
    const queued = boot?.take() ?? []
    delete bootHost.__sableBoot
    let chain = Promise.resolve()
    const enqueue = (data: Incoming) => {
      if (!snapshot && !data.state && data.tab !== undefined && !data.capture) early = data
      else chain = chain.then(() => receive(data))
    }
    const onMessage = (e: MessageEvent<Incoming>) => enqueue(e.data)
    web.addEventListener('message', onMessage)
    for (const data of queued) enqueue(data)
    if (!boot) send('hydrate')
    const stop = everyMinute(() => minute = new Date())
    return () => { system.removeEventListener('change', sync); less.removeEventListener('change', settle); web.removeEventListener('message', onMessage); stop() }
  })
</script>

<svelte:window onkeydowncapture={compositionKey} onkeydown={keys} onkeyup={e => { if (e.key === 'Control') numbered = false }} onblur={() => numbered = false}/>

{#if snapshot && prefs}
<!-- Everything scales as one. The window inside lays itself out for the room that leaves. -->
<div class="page" style:--zoom={zoom} bind:clientWidth={room} bind:clientHeight={tall}>
<div class="window" class:sable class:focus class:dither class:light class:collapsed class:narrow class:drawer={narrow && drawer} class:still class:solid={opaque} class:inset={prefs.inset_sidebar}
  class:mono={iconStyle === 'Outline'} class:tint-icons={iconStyle === 'Accent'} class:tinted={prefs.window_tinting} class:contrast={prefs.increase_contrast}
  class:desktop-focus={focus && prefs.focus_desktop} class:balanced={prefs.balanced_motion} class:animated-icons={prefs.icon_micro_animations && !still} class:steady={prefs.icon_motion === 'Subtle'}
  class:chaptered={!!chapters} class:shut={shut && showPreview} class:beside={wide && showPreview && !!shown} class:broad={wide && (page === WIDGETS || page === CAPTURES)} class:reading={scrolled} class:lit={sable && !firm && !!backdrop}
  style:--backdrop={sable && backdrop ? `url(${backdrop.url})` : undefined} style:--ground={sable && !firm && backdrop ? backdrop.ground : undefined}
  data-widget-icons={!prefs.widget_icons || prefs.widget_icons === 'Theme' ? (focus && prefs.focus_desktop ? prefs.focus_icons : 'Color') : prefs.widget_icons}
  data-tone={focus ? prefs.focus_tone : undefined} data-edges={focus ? prefs.focus_edges : undefined} data-pattern={dither ? prefs.print_pattern : undefined}
  data-spacing={prefs.settings_density} data-corners={prefs.corner_style}
  style:--dither-strength={dither && !prefs.increase_contrast ? prefs.dither_strength : 0}
  style:--glass-lens={firm ? 0 : prefs.glass_lens} style:--split={firm ? 0 : prefs.glass_dispersion}
  style:--tempo="{tempo[prefs.animation_speed]}ms" style:--tint={tints[prefs.hover_tint] ?? 1}
  style:--cut-violet={theme?.violet ?? 'var(--live)'} style:--cut-deep={theme?.deep ?? 'var(--live-deep)'}
  style:--cut-light={theme?.light ?? 'var(--live-pale)'} style:--cut-cold={theme?.cold ?? '#aaeeff'} style:--cut-hot={theme?.hot ?? '#ffc8db'}>
  <OpticalPaint/>
  {#if !maximized}
    {#each ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'] as edge}
      <div class="edge {edge}" role="presentation" onmousedown={e => { if (e.button === 0) { e.preventDefault(); send('window_resize', { edge }) } }}></div>
    {/each}
  {/if}

  <aside class="sidebar">
    <div class="brand">
      <div class="drag" role="presentation" onmousedown={e => { if (e.button === 0 && e.detail < 2) send('window_drag') }} ondblclick={() => send('window_maximize')}></div>
      <span class="well"><Icon name="brand" size={24}/></span><span class="name">Sable</span>
      <button class="rail-toggle" data-tip={collapsed ? 'Expand sidebar' : 'Collapse sidebar'} aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
        aria-controls="settings-pages" aria-expanded={!collapsed} onclick={() => { if (narrow) drawer = !drawer; else folded = !folded }}><Icon name="sidebar" size={17}/></button>
    </div>
    <Finder bind:query bind:field {finds} open={(find, keyed) => jump(find[0], find[1], keyed)}/>
    <nav id="settings-pages" bind:this={rail} aria-label="Settings pages">
      <i class="plate" aria-hidden="true" bind:this={plateEl} style:transform="translateY({plate[0]}px)" style:height="{plate[1]}px"></i>
      {#each GROUPS as group}
        <div class="group" role="group" aria-labelledby="group-{group.name}">
          <h2 id="group-{group.name}">{group.name}</h2>
          {#each group.pages as i}
            {@const nth = ORDER.indexOf(i)}
            {@const reach = prefs.show_shortcut_hints && nth < 10}
            <button data-tip={collapsed || reach ? PAGES[i].title : undefined} data-keys={reach ? 'Ctrl ' + (nth + 1) % 10 : undefined} aria-keyshortcuts={nth < 10 ? 'Control+' + (nth + 1) % 10 : undefined}
              class:current={page === i} aria-current={page === i ? 'page' : undefined} tabindex={page === i ? 0 : -1} onclick={() => navigate(i)} onkeydown={railKey}>
              <SettingIcon name={PAGES[i].icon}/><span class="destination">{PAGES[i].title}</span>
              {#if counts[i]}<em>{counts[i]}</em>
              {:else if numbered && reach}<kbd aria-hidden="true">{(nth + 1) % 10}</kbd>
              {:else if i === 9 && snapshot.update?.available}<em class="available" role="img" aria-label="Update available"><Icon name="updates" size={14}/></em>{/if}
            </button>
          {/each}
        </div>
      {/each}
    </nav>
    <button class="wearing" data-tip="Change the theme" aria-label="Theme: {themeName}, {prefs.interface_style}. Change it" onclick={() => jump(0, 'presets')}>
      <span class="scene"><Vista {tone} as={prefs.interface_style} pattern={prefs.print_pattern} strength={prefs.increase_contrast ? 0 : prefs.dither_strength} paper={light} calm/></span>
      <span class="what"><b>{themeName}</b><small>{prefs.interface_style}</small></span>
    </button>
  </aside>

  <header>
    <div class="drag" role="presentation" onmousedown={e => { if (e.button === 0 && e.detail < 2) send('window_drag') }} ondblclick={() => send('window_maximize')}></div>
    <div class="history">
      <button data-tip={previous ? 'Back to ' + previous : 'Back'} data-keys="Alt ←" aria-label={previous ? 'Back to ' + previous : 'Back'} aria-keyshortcuts="Alt+ArrowLeft" disabled={!previousPages.length} onclick={() => revisit(false)}><Icon name="previous"/></button>
      <button data-tip={next ? 'Forward to ' + next : 'Forward'} data-keys="Alt →" aria-label={next ? 'Forward to ' + next : 'Forward'} aria-keyshortcuts="Alt+ArrowRight" disabled={!nextPages.length} onclick={() => revisit(true)}><Icon name="right"/></button>
    </div>
    <SectionMenu {article} title={PAGES[page].title} context={GROUPS.find(group => group.pages.includes(page))?.name} {chapters} {chapter} go={part => navigate(page, part)} {still} {zoom}
      way={ORDER.indexOf(page) >= ORDER.indexOf(from) ? 1 : -1}/>
    <button class="caption-key" aria-label="Minimize" onclick={() => send('window_minimize')}><Icon name="minimize"/></button>
    <button class="caption-key" aria-label={maximized ? 'Restore' : 'Maximize'} onclick={() => send('window_maximize')}><Icon name={maximized ? 'restore' : 'maximize'}/></button>
    <button class="caption-key close" aria-label="Close" onclick={() => send('window_close')}><Icon name="close"/></button>
  </header>
  {#if chapters}
    <div class="chapters">
      {#key page}
        <Segmented tabs="settings-page" icons label={PAGES[page].title + ' chapters'} value={chapter} options={chapters.map(({ name, icon }) => ({ value: name, label: name, icon }))} onchange={v => navigate(page, v)}/>
      {/key}
    </div>
  {/if}
  {#if narrow && drawer}<button class="scrim" tabindex="-1" aria-label="Collapse sidebar" onclick={() => drawer = false}></button>{/if}

  <main tabindex="-1" bind:this={main} aria-label={PAGES[page].title} bind:clientHeight={view} onscroll={() => scrolled = (main?.scrollTop ?? 0) > 40}>
    <div class="column" bind:this={column} class:beside={wide && showPreview && !!shown} class:broad={wide && (page === WIDGETS || page === CAPTURES)}>
      {#if showPreview && shown}
        <Stage overview={page === 0} tone={beside ? tone : trying?.tone ?? tone} trying={!!trying} versus={beside} agentPage={page === 7} connectorPage={page === 8} switcher={page === 1 && chapter === 'Previews'} snapshot={beside && effective ? effective : shown} {icons} {wallpaper} {time} {light} {ox} {oy}
          bind:scene bind:surface bind:closed={shut} scrolled={!wide && scrolled && prefs.preview_layout === 'Automatic'} compact={!wide && prefs.preview_layout === 'Automatic' && (page === 4 || low)} side={wide} room={view} calm={still}
          onscene={play} onvoice={page === 4 ? change : undefined}/>
      {:else}<div class="stage absent"></div>{/if}
      {#key page}
        <article bind:this={article} id="settings-page" role={chapters ? 'tabpanel' : undefined} aria-label={chapters ? chapter : undefined}>
          {#if page === 0}
            <Appearance {chapter} {tone} {opaque} bind:trial bind:editingFocus/>
          {:else if page === 1}
            <Dock {chapter}/>
          {:else if page === 2}
            <Notch {chapter} {scene} {play} {newTimer}/>
          {:else if page === SIDE}
            <Side/>
          {:else if page === WIDGETS}
            <Widgets {wallpaper} {tone} {tall} item={asked}/>
          {:else if page === 3}
            <Search {chapter} {capture} {startCapture} {cancelCapture} {resetKeys} {resetKey}/>
          {:else if page === 9}
            <General {chapter} {opaque}/>
          {:else if page === 4}
            <Voice {icons} {chapter} {prefs} {capture} {found} jump={id => jump(4, id)} job={voiceJob}
              startJob={(cmd, data) => { voiceJob = { ...data, done: false }; send(cmd, data) }}
              voice={snapshot.voice} hotkeyStatus={snapshot.hotkey_status ?? {}} historyImport={snapshot.import} onchange={change}
              onStartCapture={startCapture} onCancelCapture={cancelCapture} onRestoreShortcut={resetKey}
              saveKey={key => send('voice_save_key', { key })} clearKey={() => send('voice_clear_key')} importVellum={() => send('voice_import_vellum_key')}
              saveDeepgramKey={key => send('voice_save_deepgram_key', { key })} clearDeepgramKey={() => send('voice_clear_deepgram_key')} importVellumDeepgram={() => send('voice_import_vellum_deepgram_key')}
              importScreenCutHistory={() => send('import_screen_cut')} importVellumHistory={() => send('import_vellum')}/>
          {:else if page === 5}
            <Hardware hw={snapshot.hardware} {meter} {icons} {found} act={action => send('hardware', { action })} open={p => send('open_page', { page: p })}/>
          {:else if page === 6}
            <Visibility controls={snapshot.controls} places={prefs.controls} {found} onchange={controls => change({ controls })}/>
          {:else if page === 7}
            <Agents {prefs} tools={snapshot.agents} writable={!!snapshot.writable} {found} onchange={change} {sideSettings}/>
          {:else if page === 8}
            <Connectors {snapshot} {found} onchange={change} bind:job={connectorJob}/>
          {:else if page === 10}
            <Notebook bind:this={notebook} entries={snapshot.notebook ?? []} spoken={prefs.ask_acts} {found} ask={() => jump(ASK, 'ask_acts')}/>
          {:else if page === ASK}
            <Ask/>
          {:else if page === FILES}
            <Files {chapter}/>
          {:else if page === CAPTURES}
            <Captures {chapter} {capture} {startCapture} {cancelCapture} {resetKey}/>
          {:else if page === 11}
            <AskHistory bind:this={reader} {prefs} {found} onchange={change}/>
          {:else if page === 12}
            <Memory {found} cloudAsk={prefs.voice_mode === 'Cloud'} hasTools={prefs.connectors.some(c => c.enabled && c.access !== 'Disabled')}/>
          {:else}
            <DictationActivity activity={snapshot.activity} monday={prefs.measurement_system === 'Metric'} calm={still} found={found === 'dictation_activity'}/>
            <DictationHistory {prefs} {found} {still} onchange={change}/>
          {/if}
        </article>
      {/key}
    </div>
  </main>
  {#if refused}<div class="toast"><Icon name="alert" size={16}/>Windows did not accept that change.</div>{/if}
  <p class="heard" role="status">{said}</p>
  <p class="heard" role="alert">{alarm}</p>
  <Tip {zoom}/>
</div>
</div>
{/if}
