/** Checks the shell asks for when it photographs a Settings page offline (`capture`), and the few
 *  clicks its desktop proof makes (`exercise`). They drive the real controls. Nothing here runs
 *  while a person uses Settings. */
import { tick } from 'svelte'
import { SIDE, placeOf, type Find } from './settings'
import { hubKey, type Incoming, type Prefs, type Snapshot } from './shell'

export type Bench = {
  readonly main: HTMLElement | undefined
  readonly field: HTMLInputElement | undefined
  readonly snapshot: Snapshot
  readonly prefs: Prefs
  readonly finds: Find[]
  readonly query: string
  /** Put a state on the stage, and a surface with it. */
  stage: (scene: string, surface?: string) => void
  /** Open the page and chapter a row is in. */
  go: (page: number, id?: string) => Promise<void>
  /** Do what choosing a search result does. */
  jump: (page: number, id: string) => Promise<void>
  /** Let go of the ring around the row a search opened. */
  settle: () => void
  timer: () => void
}
const wait = (ms: number) => new Promise(resolve => setTimeout(resolve, ms))
const fail = (why: string): never => { throw new Error(why) }
const type = (field: HTMLInputElement, value: string, event = 'input') => { field.value = value; field.dispatchEvent(new Event(event, { bubbles: true })) }

export async function exercise(b: Bench) {
  await b.go(1, 'dock_shape')
  b.main?.querySelector<HTMLButtonElement>('[data-set="dock_shape:Rectangular"]')?.click()
  await b.go(2, 'voice_visual')
  b.main?.querySelector<HTMLButtonElement>('[data-set="voice_visual:Halftone"]')?.click()
  b.main?.querySelectorAll<HTMLButtonElement>('[data-moods] [role=radio]')[4]?.click()
}

const checks: Record<string, (b: Bench) => Promise<void>> = {
  async activity_week(b) {
    const panel = b.main!.querySelector<HTMLElement>('#s-dictation_activity')!
    const totals = () => Array.from(panel.querySelectorAll('strong'), node => Number(node.textContent?.replaceAll(',', '')))
    const click = async (selector: string) => { panel.querySelector<HTMLButtonElement>(selector)!.click(); await tick() }
    const activity = b.snapshot.activity
    const monday = b.prefs.measurement_system === 'Metric'
    const weekly = monday ? 3607 : 4232
    if (totals().join() !== [987, weekly, 8562, 7].join()) fail('Unexpected activity totals')
    await click('[aria-expanded=false]')
    await click('[aria-label="Previous week"]')
    if (panel.querySelector('time')?.dateTime !== (monday ? '2026-12-21' : '2026-12-20')) fail('Previous week failed')
    await click('[aria-label="Next week"]')
    if (!panel.querySelector('time[aria-current=date]')) fail('Return to current week failed')
    // Exercise the state replacement that occurs while Settings stays open.
    b.snapshot.activity = { ...activity, days: { ...activity.days, [activity.today]: 1000 } }
    await tick()
    if (totals().join() !== [1000, weekly + 13, 8575, 7].join()) fail('Activity failed to refresh')
    b.snapshot.activity = { ...activity, today: '2027-01-04' }
    await tick()
    if (totals().join() !== [0, 0, 8562, 7].join()) fail('Week rollover failed')
    b.snapshot.activity = activity
    await tick()
  },
  async memory(b) {
    const root = () => b.main?.querySelector('#s-memory')
    const edit = async () => { root()?.querySelector<HTMLButtonElement>('button[aria-label="Edit memory"]')?.click(); await tick() }
    await memoryList(b)
    const body = root()?.querySelector('textarea') ?? fail('Missing memory editor')
    const key = (options: KeyboardEventInit) => body.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...options }))
    for (const options of [{ key: 'Escape', isComposing: true }, { key: 'Enter', ctrlKey: true, keyCode: 229 }]) {
      const untouched = key(options)
      await tick()
      if (!untouched || !body.isConnected) fail('Memory shortcut interrupted composition')
    }
    key({ key: 'Escape' }); await tick()
    if (root()?.querySelector('textarea')) fail('Escape did not dismiss the draft')
    await edit()
    if (!root()?.querySelector('textarea')) fail('Draft did not reopen')
    root()?.querySelector<HTMLButtonElement>('.end button')?.click(); await tick()
    if (root()?.querySelector('textarea')) fail('Cancel draft failed')
  },
  async answers(b) {
    const find = <T extends Element>(selector: string) => b.main?.querySelector<T>(selector)
    // The isolated WebView receives its sample through the live reader channel.
    for (let i = 0; i < 50 && !find('.turn'); i++) await wait(30)
    const field = find<HTMLInputElement>('#s-answers input')
    if (!field || !find('.turn')) return fail('No answer fixture')
    type(field, 'sundial'); await tick()
    if (b.main?.querySelectorAll('.turn').length !== 1 || !find('.paper mark')) fail('Full answer lookup failed')
    type(field, ''); await tick()
    const stars = find<HTMLButtonElement>('[aria-label="Starred only"]')
    stars?.click(); await tick()
    if (b.main?.querySelectorAll('.turn').length !== 2) fail('Star filter failed')
    stars?.click(); await tick()
    find<HTMLButtonElement>('#s-answers .primary')?.click(); await tick()
    if (!find('#s-answers .actions p')) fail('Missing follow-up consent')
    find<HTMLButtonElement>('#s-answers .actions button')?.click(); await tick()
    find<HTMLButtonElement>('#s-answers [aria-label="Copy answer"]')?.click()
  },
  async app_styles(b) {
    const find = <T extends Element>(selector: string) => b.main?.querySelector<T>('#s-app_styles ' + selector)
    const chip = find<HTMLButtonElement>('.chips button[title$="Formal"]'), slack = find<HTMLElement>('.client[aria-label="Slack"]')
    if (!slack || !chip) return fail('Writing fixture missing')
    const dataTransfer = new DataTransfer()
    const drag = (el: HTMLElement, kind: string) => el.dispatchEvent(new DragEvent(kind, { bubbles: true, cancelable: true, dataTransfer }))
    drag(slack, 'dragstart'); drag(chip, 'dragover'); drag(chip, 'drop')
    await tick()
    if (!b.prefs.app_writing_styles.some(r => r.app === 'slack' && r.style === 'Formal')) fail('Style drop failed')
    find<HTMLButtonElement>('.guide button')?.click()
    await tick()
    if (b.prefs.app_writing_styles.some(r => r.app === 'slack')) fail('Style undo failed')
    const field = find<HTMLInputElement>('input[type=search]') ?? fail('No app search')
    type(field, 'C:\\Apps\\SLACK.EXE'); await tick()
    if (b.main?.querySelectorAll('#s-app_styles .client').length !== 1) fail('Path lookup failed')
    for (const [query, title] of [['Claude Code', 'Claude'], ['T3 Code', 'T3 Code'], ['Codex', 'Codex'], ['ChatGPT', 'ChatGPT']]) {
      type(field, query); await tick()
      if (find<HTMLSelectElement>('.client[aria-label="' + title + '"] select')?.value !== 'Code') fail('Missing Coding assignment for ' + query)
    }
    type(field, ''); await tick()
  },
  async hub_shortcuts(b) {
    const step = async (by: number) => { (b.main?.querySelector<HTMLButtonElement>(`#s-hub_shortcuts [data-step="${by}"]`) ?? fail('Missing Hub favourites')).click(); await tick() }
    const [first, second] = b.prefs.hub_items.map(hubKey)
    await step(1)
    if (hubKey(b.prefs.hub_items[0]) !== second || hubKey(b.prefs.hub_items[1]) !== first) fail('Hub move failed')
    await step(-1)
    if (hubKey(b.prefs.hub_items[0]) !== first) fail('Hub move back failed')
  },
  async dock_motion(b) {
    b.stage('Hover')
    const before = b.prefs.dock_tracking_ms, button = (name: string) => b.main?.querySelector<HTMLButtonElement>(`[data-${name}-motion]`)
    b.prefs.dock_tracking_ms = 75
    await tick()
    const reset = button('reset')
    if (!reset || reset.disabled) return fail('Dock motion reset unavailable')
    reset.click()
    await tick()
    if (!reset.disabled || !button('undo')) fail('Dock reset failed')
    button('undo')?.click()
    await tick()
    if (b.prefs.dock_tracking_ms !== 75) fail('Dock undo failed')
    b.prefs.dock_tracking_ms = before
  },
  async side_notch_scale(b) {
    // A composing keystroke belongs to the text service, and changing pages must blur the old
    // editor first.
    await b.go(1, 'weather_location')
    const editor = b.main?.querySelector<HTMLInputElement>('#city') ?? fail('Missing location editor')
    editor.focus()
    // An inactive proof window updates activeElement without sending
    // a native blur event. Check it before Svelte unmounts the page.
    if (document.activeElement !== editor) fail('Location editor did not take focus')
    editor.dispatchEvent(new KeyboardEvent('keydown', { key: '3', ctrlKey: true, isComposing: true, bubbles: true }))
    await tick()
    if (!editor.isConnected) fail('Shortcut interrupted composition')
    editor.dispatchEvent(new KeyboardEvent('keydown', { key: '3', ctrlKey: true, bubbles: true }))
    if (document.activeElement === editor || !editor.isConnected) fail('Editor still focused at page change')
    await tick()
    if (editor.isConnected) fail('Shortcut did not change the page')
    const field = b.field ?? fail('Missing Settings search')
    field.focus()
    type(field, 'side notch scale')
    await tick()
    if (b.finds[0]?.[1] !== 'side_notch_scale') fail('Side Notch scale not searchable')
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', isComposing: true, bubbles: true }))
    if (!b.query) fail('Escape interrupted composition')
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    if (b.query) fail('Escape did not clear Settings search')
    await b.go(SIDE, 'side_notch_scale')
  },
  async max_depth(b) {
    const slider = b.main?.querySelector<HTMLInputElement>('#s-max_depth input') ?? fail('Missing folder depth slider')
    const reset = b.main?.querySelector<HTMLButtonElement>('[data-reset-depth]') ?? fail('Missing folder depth reset')
    for (const scope of ['Deep', 'Quick', 'Standard']) {
      b.main?.querySelector<HTMLButtonElement>('[data-set="search_scope:' + scope + '"]')?.click()
      await tick()
      const depth = b.snapshot.search_depths[scope]
      if (b.prefs.search_scope !== scope || slider.valueAsNumber !== depth) fail('Wrong search preset depth')
      if (scope === 'Standard' && b.main?.querySelectorAll('#s-roots input:checked').length !== b.snapshot.folders.length)
        fail('Standard folders did not follow the preset')
      type(slider, slider.max)
      await tick()
      if (b.prefs.max_depth !== 0 || reset.disabled) fail('Unlimited depth failed')
      reset.click()
      await tick()
      if (slider.valueAsNumber !== depth || !reset.disabled) fail('Reset depth failed')
    }
    b.stage('Files')
  },
  async search_category(b) {
    const picker = b.main?.querySelector<HTMLSelectElement>('#search-group') ?? fail('Missing search category')
    for (const group of ['Apps', 'Settings']) {
      picker.value = group
      picker.dispatchEvent(new Event('change', { bubbles: true }))
      await tick()
      if (!document.querySelector('.filters .current') || document.querySelector('.search .kind')?.textContent !== group)
        fail('Preview did not follow search category')
    }
  },
  async interface_style(b) {
    const style = document.querySelector('#s-interface_style [role=radiogroup]')
    for (const key of ['Home', 'ArrowRight', 'End']) {
      style?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
      await tick()
      if (!!document.querySelector('.window.focus') !== (key === 'End') ||
        !!document.querySelector('.window.dither') !== (key === 'ArrowRight')) fail('Interface style did not switch')
    }
    const eclipse = () => b.main?.querySelector<HTMLButtonElement>('[data-theme=Eclipse]')
    eclipse()?.click()
    await tick()
    if (eclipse()?.ariaPressed !== 'true') fail('Eclipse theme did not apply')
  },
  async focus_tone(b) {
    b.main?.querySelector<HTMLButtonElement>('[aria-controls="focus-options"]')?.click()
    await tick()
    if (!document.querySelector('#s-focus_tone')?.getClientRects().length) fail('Focus customization did not open')
    const desktop = b.main?.querySelector<HTMLButtonElement>('#s-focus_desktop [role=switch]') ?? fail('Missing desktop style switch')
    for (const enabled of [false, true]) {
      desktop.click()
      await tick()
      if (!!document.querySelector('.window.desktop-focus') !== enabled ||
        desktop.getAttribute('aria-checked') !== String(enabled)) fail('Desktop scope did not switch')
    }
  },
  async settings_search(b) {
    const field = b.field ?? fail('Missing Settings search')
    field.focus()
    for (const [term, first] of [['focus', 'interface_style'], ['Dither', 'interface_style'], ['Focus borders', 'focus_edges'], ['Eclipse', 'presets'], ['glass', 'glass_character']]) {
      type(field, term)
      await tick()
      if (b.finds[0]?.[1] !== first) fail('Wrong first result for ' + term)
    }
    if (b.finds[1]?.[1] !== 'glass') fail('Missing glass finish controls')
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
    await tick()
    if (!document.querySelector('#find-1[aria-selected=true]')) fail('Settings search did not advance')
  },
  async signal_color(b) {
    const menu = b.main?.querySelector<HTMLDetailsElement>('.signals details') ?? fail('Missing status light controls')
    menu.open = true
    await tick()
    if (menu.querySelectorAll('.samples canvas').length !== 8) fail('Missing status light frames')
    for (const id of ['signal_mode', 'signal_color']) {
      const radios = b.main?.querySelectorAll<HTMLButtonElement>('#s-' + id + ' [role=radio]')
      if (!radios || radios.length !== 3) return fail('Missing choices for ' + id)
      const initial = Array.from(radios).find(button => button.ariaChecked === 'true')
      radios[1].click()
      await tick()
      if (radios[1].ariaChecked !== 'true') fail('Cannot change ' + id)
      initial?.click()
      await tick()
    }
  },
  async phrases(b) {
    const field = document.querySelector<HTMLInputElement>('#try-spelling')
    if (!field) return
    type(field, 'check 11 labs and open router')
    await tick()
    const selector = b.main?.querySelector<HTMLSelectElement>('[aria-label="Built-in term category"]')
    if (!selector || selector.options.length < 2) return
    selector.selectedIndex = 1
    selector.dispatchEvent(new Event('change', { bubbles: true }))
    await tick()
    if (!b.main?.querySelector('.builtin .term')) fail('Missing category terms')
  },
}
async function memoryList(b: Bench) {
  const root = () => b.main?.querySelector('#s-memory')
  for (let i = 0; i < 60 && !root()?.querySelector('.entry'); i++) await wait(30)
  const field = root()?.querySelector<HTMLInputElement>('input[type=search]') ?? fail('Missing memory fixture')
  type(field, 'desktop apps'); await tick()
  if (root()?.querySelectorAll('.entry').length !== 1) fail('Topic filter failed')
  type(field, ''); await tick()
  root()?.querySelector<HTMLButtonElement>('button[aria-label="Edit memory"]')?.click(); await tick()
  if (root()?.querySelector<HTMLInputElement>('#memory-topics')?.value !== 'Sable, desktop apps' || root()?.querySelector('[aria-label="Allow in cloud Ask"]')?.getAttribute('aria-checked') !== 'false')
    fail('Private memory editor did not load')
}
/** Voice is reached the same way by keyboard, by history and by search. */
async function voiceChapters(b: Bench) {
  const at = () => document.querySelector('.chapters [aria-checked=true]')
  const current = () => at()?.textContent?.trim()
  const alt = async (key: string) => { window.dispatchEvent(new KeyboardEvent('keydown', { key, altKey: true, cancelable: true })); await tick() }
  at()?.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }))
  await tick()
  if (current() !== 'Writing') fail('Voice arrow navigation failed')
  await alt('ArrowLeft')
  if (current() !== 'Transcript') fail('Voice history failed')
  await alt('ArrowRight')
  if (current() !== 'Writing') fail('Voice forward navigation failed')
  await b.jump(4, 'voice_live_preview')
  if (current() !== 'Transcript' || !b.main?.querySelector('#s-voice_live_preview')?.getClientRects().length) fail('Voice search landed in a hidden section')
  b.settle()
  b.main?.scrollTo({ top: 0, behavior: 'instant' })
}

/** Set the page up for its picture and check it on the way. Resolves when it can be taken. */
export async function capture(b: Bench, data: Incoming) {
  const tab = data.tab!, section = data.section ?? '', page = placeOf(tab, section)
  // A capture's window opens on the real desktop, so a pointer resting there would paint a hover
  // into the picture.
  document.documentElement.style.pointerEvents = 'none'
  // A capture shows each page with its surface doing something.
  b.stage(['Rest', 'Hover', 'Listening', 'Searching', 'Listening', 'Rest', 'Expanded', 'Agents', 'Lookup'][page] ?? 'Rest')
  await tick()
  if (page === 12 && section.startsWith('memory') && section !== 'memory') await memoryList(b)
  await checks[section]?.(b)
  if (section.startsWith('notch_') && page === 2) b.stage('Rest', 'notch')
  if (section === 'timer') b.timer()
  if (section === 'dock_widget_hover') b.stage('Clock', 'dock')
  if (section === 'dock_widget_delay_ms') b.stage('Weather', 'dock')
  if (section === 'search_file_details') b.stage('Files', 'search')
  // A row of choices answers to its arrow keys.
  for (const control of section === 'focus_tone' ? ['focus_tone', 'focus_edges', 'focus_icons']
    : ['corner_style', 'settings_icons', 'glass', 'dock_widget_style', 'side_notch_scale'].includes(section) ? [section] : []) {
    const row = document.getElementById('s-' + control)
    const selected = () => row?.querySelector<HTMLButtonElement>('[role=radio][aria-checked=true]')
    const initial = selected() ?? fail('Missing selection in ' + control)
    for (const key of ['ArrowRight', 'ArrowLeft']) {
      selected()?.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
      await tick()
      if (!selected() || (selected() === initial) !== (key === 'ArrowLeft')) fail('Arrow navigation failed in ' + control)
    }
    initial.blur()
  }
  if (data.overview && page === 4 && section === 'voice_live_preview') await voiceChapters(b)
  if (page === 8) document.querySelector<HTMLButtonElement>('#s-connector-github > button')?.click()
  // With more than one display, the picture is of where each surface is placed: its
  // Display row, under the heading of the section it is the first row of.
  const row = document.getElementById('s-' + (section === 'activity_week' ? 'dictation_activity' : section || ['', 'dock_screens', 'notch_screens', 'search_screen'][page]))
  const head = row?.parentElement?.previousElementSibling
  const folded = row?.closest('details')
  if (folded) { folded.open = true; await tick() }
  if (section === 'signal_color') row?.closest('.signals')?.scrollIntoView({ block: 'center' })
  else if (section && !data.overview) row?.scrollIntoView({ block: ['hotkey', 'app_styles', 'voice_shortcuts'].includes(section) ? 'start' : 'center' })
  else if (!data.overview) (row?.previousElementSibling || head?.tagName !== 'H2' ? row : head)?.scrollIntoView({ block: 'start' })
  // Only the offline review host asks for this. These harmless
  // actions cross the same message bridge as real update requests.
  if (data.overview && page === 9) {
    const update = b.snapshot.update, action = update.ready ? 'confirm' : update.available ? 'download' : 'check'
    b.main?.querySelector<HTMLButtonElement>('[data-update="' + action + '"]')?.click()
    await tick()
    if (action === 'confirm' && !b.main?.querySelector('[data-update="install"]')) fail('Update confirmation did not appear')
  }
  await document.fonts.ready
}
