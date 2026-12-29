<script lang="ts" module>
  /** The room there was the last time, so the cards stand in their places from the start. */
  let was = { width: 0, tall: 132 }
</script>

<script lang="ts">
  /** Everything taken with Sable, screenshots and recordings together, in the order it was made:
   *  flip through it, open it, or find it by name and by day. Then where new ones are saved, and how
   *  a recording behaves. The page asks when it opens, when the window is used again and when the
   *  shell says that something has changed, and what is being looked at stays where it is. */
  import { flushSync, onMount, tick, untrack } from 'svelte'
  import CaptureRange from '../CaptureRange.svelte'
  import CaptureShelf from '../CaptureShelf.svelte'
  import CaptureViewer from '../CaptureViewer.svelte'
  import Empty from '../Empty.svelte'
  import Icon from '../Icon.svelte'
  import Notice from '../Notice.svelte'
  import Row from '../Row.svelte'
  import Segmented from '../Segmented.svelte'
  import Select from '../Select.svelte'
  import ShortcutsCard from '../ShortcutsCard.svelte'
  import Switch from '../Switch.svelte'
  import { arrange, neighbour } from '../captureShelves'
  import { MOST, count, gallery, headings, kindOf, many, midnight, newer, rangeOf, when, type Kind, type News, type Range, type Span } from '../captures.svelte'
  import { CAPTURES, FILES, settings } from '../settings'
  import type { Capture, HotkeyCapture, HotkeyKey } from '../shell'
  let { chapter, capture, startCapture, cancelCapture, resetKey }: {
    chapter: string; capture: HotkeyCapture | null
    startCapture: (action: HotkeyKey) => void; cancelCapture: () => void; resetKey: (action: HotkeyKey) => void
  } = $props()
  const s = settings()
  const rows = $derived(gallery.rows)
  const kinds: [Kind, string][] = [['All', 'All'], ['Shot', 'Screenshots'], ['Clip', 'Recordings']]
  const spans: [Span, string][] = [['All', 'All time'], ['Today', 'Today'], ['Week', 'Last 7 days'], ['Month', 'Last 30 days']]
  const narrowed = $derived(gallery.kind !== 'All' || gallery.span !== 'All' || !!gallery.query)
  const zoom = $derived(s.prefs.settings_text / 100)
  // Read again only when the day turns: the headings are about today.
  const today = $derived((void s.time, midnight()))
  // The room for the cards, as wide as the page, and the height the style sheet gives a picture.
  let width = $state(was.width), tall = $state(was.tall), ruler = $state<HTMLElement>()
  const shelves = $derived((void today, arrange(rows ?? [], headings(), width, tall)))
  function measure(node: HTMLElement) {
    const read = () => { width = node.clientWidth; tall = parseFloat(getComputedStyle(node).getPropertyValue('--tall')) || 132; was = { width, tall } }
    const watch = new ResizeObserver(read)
    read()
    watch.observe(node)
    return () => watch.disconnect()
  }

  /** The card the keyboard is on, the capture that is open large, and a card that has to be in the page for a moment. */
  let stop = $state.raw<Capture>(), viewing = $state(''), pinned = $state('')
  const stands = $derived(rows?.some(r => r.id === stop?.id) ? stop!.id : rows?.[0]?.id ?? '')
  const cards = () => [...document.querySelectorAll<HTMLButtonElement>('#settings-page .tiles [data-shot]')]
  const card = (id: string) => cards().find(c => c.dataset.shot === id)
  const main = () => ruler?.closest('main')

  // One observer for all the cards, and one for the lines they stand in. What is a screen away is made ready.
  const told = new WeakMap<Element, (near: boolean) => void>()
  const eyes = new Map<number, IntersectionObserver>()
  const watching = (margin: number) => (node: Element, tell: (near: boolean) => void) => {
    let eye = eyes.get(margin)
    if (!eye) eyes.set(margin, eye = new IntersectionObserver(seen => { for (const one of seen) told.get(one.target)?.(one.isIntersecting) }, { root: node.closest('main'), rootMargin: margin + 'px 0px' }))
    told.set(node, tell)
    eye.observe(node)
    return () => { eye.unobserve(node); tell(false) }
  }
  const watch = watching(360), later = watching(900)
  /** Lines that can be seen when they are made have their cards with the first picture, not with the second. */
  const reach: typeof watch = (node, tell) => {
    const box = node.getBoundingClientRect()
    if (box.top < innerHeight && box.bottom > 0) tell(true)
    return later(node, tell)
  }
  /** The end of the list brings the next ones by itself, before anyone reaches it. */
  function end(node: HTMLElement) {
    const near = new IntersectionObserver(([one]) => { if (one.isIntersecting) gallery.extend() }, { root: node.closest('main'), rootMargin: '900px 0px' })
    near.observe(node)
    return () => near.disconnect()
  }

  // What a screen reader hears once the answer to a question is there.
  let hoped: 'refresh' | 'filter' | 'search' | 'more' | undefined, had = 0
  const dates = $derived(gallery.span === 'Custom' ? rangeOf(gallery.range) : spans.find(k => k[0] === gallery.span)![1])
  $effect(() => {
    if (gallery.busy) return
    const what = hoped
    hoped = undefined
    untrack(() => {
      const total = gallery.total, shown = gallery.rows?.length ?? 0
      if (gallery.failed) { if (what) s.say('Couldn’t load captures', true) }
      else if (what === 'refresh') s.say('Captures refreshed. ' + (!total ? 'No captures found.' : shown < total ? `Showing ${count(shown)} of ${count(total)}.` : many(total) + '.'))
      else if (what === 'filter') s.say(`Showing ${kinds.find(k => k[0] === gallery.kind)![1]}, ${dates}. ${many(total)}.`)
      else if (what === 'search') s.say(gallery.query ? total ? many(total, gallery.kind, 'matching') + '.' : 'No matching captures.' : many(total) + '.')
      else if (what === 'more' && shown > had) s.say(`Loaded ${count(shown - had)} more captures. Showing ${count(shown)} of ${count(total)}.`)
    })
  })
  const refresh = () => { hoped = 'refresh'; gallery.refresh(true) }
  function filter(to: Parameters<typeof gallery.filter>[0]) {
    hoped = to.query === undefined || Object.keys(to).length > 1 ? 'filter' : 'search'
    fresh = 0
    gallery.filter(to)
  }
  function more() { hoped = 'more'; had = rows?.length ?? 0; gallery.extend() }

  // ---- By name ----
  let field = $state<HTMLInputElement>(), typed = $state(gallery.query), typing = 0
  function search(now = false) {
    clearTimeout(typing)
    const ask = () => { if (typed.trim() !== gallery.query) filter({ query: typed.trim() }) }
    if (now) ask(); else typing = window.setTimeout(ask, 160)
  }
  function clear() { typed = ''; search(true); field?.focus() }
  function fieldKey(e: KeyboardEvent) {
    if (e.isComposing) return
    if (e.key === 'Escape' && typed) { e.preventDefault(); clear() }
    else if (e.key === 'Enter') search(true)
    else if (e.key === 'ArrowDown' && stands) { e.preventDefault(); put(stands) }
  }
  function everything() {
    typed = ''
    filter({ kind: 'All', span: 'All', query: '' })
    field?.focus({ preventScroll: true })
  }

  // ---- By day ----
  // The list that offers a range shows it while the days are chosen, and goes back when they are not.
  let ranging = $state(false), picker = $state<HTMLElement>()
  const RANGE = 'Range', own = $derived('Custom ' + gallery.range.from + ' ' + gallery.range.to)
  const offered = $derived([...spans.map(([value, label]) => ({ value: value as string, label })),
    ...(gallery.span === 'Custom' ? [{ value: own, label: rangeOf(gallery.range) }] : []), { value: RANGE, label: 'Custom range…' }])
  const picked = $derived(ranging ? RANGE : gallery.span === 'Custom' ? own : gallery.span)
  function span(to: string) {
    if (to === RANGE) ranging = true
    else if (to !== own) filter({ span: to as Span })
  }
  const choose = (range: Range) => filter({ span: range.from || range.to ? 'Custom' : 'All', range })
  function ranged() {
    ranging = false
    if (!document.activeElement || document.activeElement === document.body) picker?.querySelector('select')?.focus({ preventScroll: true })
  }

  // ---- What is new ----
  let fresh = $state(0), top = $state(true)
  /** The newest captures are in sight, so there is nothing to tell about. */
  const newest = $derived(top && !gallery.offset && !viewing)
  $effect(() => { if (newest) fresh = 0 })
  function start(node: HTMLElement) {
    const seen = new IntersectionObserver(([one]) => { top = one.isIntersecting }, { root: node.closest('main') })
    seen.observe(node)
    return () => seen.disconnect()
  }
  /** Go on from the first card of a list that has just been put in. */
  function begin(list: Capture[] | null | undefined = rows, smooth = false) {
    const page = main()
    stop = list?.[0]
    fresh = 0
    tick().then(() => {
      page?.scrollTo({ top: 0, behavior: smooth && !s.still && page.scrollTop < 4000 ? 'smooth' : 'auto' })
      card(stands)?.focus({ preventScroll: true })
    })
  }
  const newestFirst = () => { if (gallery.offset) gallery.turn(0, list => begin(list)); else begin(rows, true) }
  const turn = (way: number) => gallery.turn(way, (list, from) => { begin(list); s.say(part(from, gallery.total) + '.') })
  const part = (from: number, total: number) => `Showing ${count(from + 1)} – ${count(Math.min(total, from + MOST))} of ${count(total)}`

  /** A list was read again. Whoever is further down it, or on one of its cards, stays there. */
  $effect.pre(() => {
    const list = rows
    untrack(() => {
      const page = main()
      if (!page || !list) return
      const on = document.activeElement as HTMLElement | null, mine = !!on?.dataset.shot, edge = page.getBoundingClientRect()
      let hold: HTMLElement | undefined
      if (!top) {
        const all = cards(), seen = (c: HTMLElement) => { const box = c.getBoundingClientRect(); return box.bottom > edge.top + 8 && box.top < edge.bottom }
        hold = mine && seen(on!) ? on! : all.find(c => seen(c) && list.some(r => r.id === c.dataset.shot))
      }
      const id = hold?.dataset.shot ?? '', was = hold?.getBoundingClientRect().top ?? 0
      pinned = list.some(r => r.id === id) ? id : ''
      if (stop && !list.some(r => r.id === stop!.id)) stop = list.find(r => !newer(r, stop!)) ?? list.at(-1)
      if (!pinned && !mine) return
      tick().then(() => {
        const now = pinned && card(pinned)
        if (now) page.scrollTop += (now.getBoundingClientRect().top - was) / zoom
        pinned = ''
        if (mine && document.activeElement === document.body) card(stands)?.focus({ preventScroll: true })
      })
    })
  })

  // ---- One of them, large ----
  let copied = $state(false), shown = 0
  function open(shot: Capture) {
    stop = shot
    viewing = shot.id
    copied = false
    gallery.settle()
    s.say(`Preview opened. ${kindOf(shot)}, ${when(shot.at, s.prefs.clock_format)}.`)
  }
  /** Back in the gallery, on the capture that was seen last. */
  async function close(said = 'Preview closed.', quiet = false) {
    if (!viewing) return
    stop = rows?.find(r => r.id === viewing) ?? stop
    viewing = ''
    gallery.settle()
    if (quiet) return
    await tick()
    const on = card(stands)
    ;(on ?? main())?.focus({ preventScroll: true })
    on?.scrollIntoView({ block: 'nearest' })
    s.say(said)
  }
  // Another chapter, or a setting found by search, is asked for over an open capture.
  $effect(() => { if (chapter !== 'Gallery' || s.found) untrack(() => { close('', true); ranging = false }) })

  // Another window may have been used while the other chapter was open.
  let away = untrack(() => chapter !== 'Gallery')
  $effect(() => { const left = chapter !== 'Gallery'; if (away && !left) untrack(() => gallery.refresh()); away = left })

  function keys(e: KeyboardEvent) {
    if (e.key === 'F5') { e.preventDefault(); if (chapter === 'Gallery') refresh() }
  }
  /** Ctrl+F looks for a capture here. Pressed once more it looks for a setting, as everywhere else. */
  function find(e: KeyboardEvent) {
    if (chapter !== 'Gallery' || viewing || !e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || e.key.toLowerCase() !== 'f' || document.activeElement === field) return
    e.preventDefault(); e.stopPropagation()
    field?.focus()
    field?.select()
  }
  /** Bring the keyboard to a card, which may not be in the page yet. */
  function put(id: string) {
    flushSync(() => { stop = rows?.find(r => r.id === id) })
    const on = card(id)
    on?.focus({ preventScroll: true })
    on?.scrollIntoView({ block: 'nearest' })
  }
  /** The arrows go from card to card, and up and down to the one nearest above or below. */
  function move(e: KeyboardEvent) {
    const on = (e.target as Element).closest<HTMLElement>('[data-shot]')
    if (!on || e.altKey || e.ctrlKey || e.metaKey || !/^(Arrow|Home$|End$)/.test(e.key)) return
    e.preventDefault()
    const to = neighbour(shelves, on.dataset.shot!, e.key)
    if (to) put(to.id)
  }
  function hear(news: News) {
    if ('fresh' in news) {
      if (!newest) fresh += news.fresh
      return s.say(news.fresh === 1 ? '1 new capture added.' : `${count(news.fresh)} new captures added.`)
    }
    const { did, id } = news
    if (did === 'choose' || did === 'reset') s.say(`Save folder ${did === 'reset' ? 'reset' : 'changed'} to ${gallery.folder}. Existing files stay where they were saved.`)
    else if (did === 'copy' && id === viewing) {
      s.say(rows?.find(r => r.id === id)?.kind === 'Clip' ? 'File copied.' : 'Image copied.')
      copied = true
      clearTimeout(shown)
      shown = window.setTimeout(() => copied = false, 1500)
    }
  }
  onMount(() => {
    const deaf = gallery.open(hear)
    return () => { deaf(); clearTimeout(typing); clearTimeout(shown); for (const eye of eyes.values()) eye.disconnect() }
  })
</script>

<svelte:window onfocus={() => { if (chapter === 'Gallery') gallery.refresh() }} onkeydown={keys} onkeydowncapture={find}/>

<!-- The page beyond the first 5,000, which are as many as one list holds. -->
{#snippet pager()}
  <div class="pager" role="navigation" aria-label="Captures gallery">
    <button class="add" disabled={!gallery.offset || gallery.busy} onclick={() => turn(-1)}><Icon name="previous" size={14}/>Previous</button>
    <span>{part(gallery.offset, gallery.total)}</span>
    <button class="add" disabled={gallery.offset + MOST >= gallery.total || gallery.busy} onclick={() => turn(1)}>Next<Icon name="right" size={14}/></button>
  </div>
{/snippet}

{#if chapter === 'Gallery'}
  <div class="ruler" bind:this={ruler} {@attach measure}></div>
  <div class="filters" id="s-captures_gallery" class:found={s.found === 'captures_gallery'} {@attach start}>
    <Segmented label="Filter by type" value={gallery.kind} options={kinds.map(([value, label]) => ({ value, label }))} onchange={kind => filter({ kind })}/>
    <span class="dates" bind:this={picker}><Select label="Filter by date" value={picked} options={offered} onchange={span}/></span>
    {#if ranging}<CaptureRange range={gallery.range} {choose} closed={ranged}/>{/if}
    <label class="search"><Icon name="search" size={15}/><input type="search" maxlength="128" autocomplete="off" spellcheck="false" placeholder="Search captures…" aria-label="Search captures by name" aria-keyshortcuts="Control+F"
        data-tip="Search captures" data-keys="Ctrl F" bind:this={field} bind:value={typed} oninput={() => search()} onkeydown={fieldKey}/>{#if typed}<button type="button" data-tip="Clear search" data-keys="Esc" aria-label="Clear search" onclick={clear}><Icon name="close" size={12}/></button>{/if}</label>
    <!-- What the filters found stands after them, and the tools at the far end. Without room for that, both are a line of their own. -->
    <span class="end">
      <span class="count">{rows && !gallery.failed ? many(gallery.total) : ''}</span>
      <button class="tool" data-tip="Open save folder" aria-label="Open save folder" onclick={() => gallery.act('folder')}><Icon name="folder" size={16}/></button>
      <button class="tool" data-tip="Scan for new or changed captures" data-keys="F5" aria-label="Refresh captures" onclick={refresh}><Icon name="retry" size={16}/></button>
    </span>
  </div>
  {#if gallery.failed || gallery.trouble && !viewing}
    <section><Notice tone="bad" text={gallery.failed ? 'Sable couldn’t read your captures right now. Try refreshing.' : gallery.trouble}>
      {#snippet action()}{#if gallery.failed}<button class="add" onclick={refresh}><Icon name="retry" size={15}/>Try again</button>{/if}{/snippet}
    </Notice></section>
  {/if}
  {#if !rows && !gallery.failed}
    <div class="tiles" role="status" aria-label="Loading captures…">
      {#each [1.78, 1.78, 1.55, .72, 1.78, 2.4, 1.78, 1, 1.78] as shape}<i class="wait" style:--shape={shape}></i>{/each}<i class="rest"></i>
    </div>
  {:else if rows && !rows.length}
    <section>
      {#if narrowed}
        <Empty label="No matching captures" hint={gallery.query ? `Nothing matches “${gallery.query}” with the current filters.` : 'Nothing matches the current filters.'}><button class="add" onclick={everything}>Clear filters</button></Empty>
      {:else}
        <Empty label="No captures yet" hint="Screenshots and screen recordings you take with Sable appear here."><button class="add" onclick={() => s.jump(CAPTURES, 'capture_shortcuts')}><Icon name="keyboard" size={15}/>Capture shortcuts</button></Empty>
      {/if}
    </section>
  {:else}
    {#if fresh && !newest && !viewing}
      <!-- It hangs over the cards, so nothing moves when it comes. -->
      <div class="arrivals"><div><span>{fresh === 1 ? '1 new capture' : count(fresh) + ' new captures'}</span><button class="show" aria-label="Jump to newest captures" onclick={newestFirst}><Icon name="up" size={13}/>Show newest</button><button class="tool" data-tip="Dismiss" aria-label="Dismiss" onclick={() => fresh = 0}><Icon name="close" size={12}/></button></div></div>
    {/if}
    {#if gallery.offset}{@render pager()}{/if}
    {#each shelves as shelf (shelf.name)}
      <CaptureShelf {shelf} {tall} kept={[stands, pinned]} {watch} {reach} {move} {open}/>
    {/each}
    {#if gallery.more}
      {#key rows}<div class="more" {@attach end}><button class="add" aria-label="Load more captures" disabled={gallery.busy} onclick={more}>{gallery.busy ? 'Loading more…' : 'Load more'}</button></div>{/key}
    {:else if gallery.offset || gallery.total > MOST}{@render pager()}{/if}
  {/if}
  {#if viewing}<CaptureViewer bind:id={viewing} {copied} {close}/>{/if}
{:else}
  <h2>Save folder</h2>
  <section>
    <Row id="capture_folder" label="Save folder" hint="Where new screenshots and recordings are saved. Defaults to {s.snapshot.capture_portable ? 'Data' : 'Pictures\\Sable'}\Captures. Existing files stay where they were saved.">
      {#snippet name()}<span class="path"><Icon name="folder" size={16}/><span>{gallery.folder || 'Save folder'}</span>{#if gallery.folder && !gallery.custom}<em>Default</em>{/if}</span>{/snippet}
      <span class="keys">
        <button class="add" aria-label="Choose save folder" disabled={!s.snapshot.writable} onclick={() => gallery.act('choose')}>Choose…</button>
        <button class="add" aria-label="Open save folder" onclick={() => gallery.act('folder')}>Open</button>
        <button class="add" aria-label="Reset save folder to default" disabled={!s.snapshot.writable || !gallery.custom} onclick={() => gallery.act('reset')}>Reset</button>
      </span>
    </Row>
    <Notice inset tone="bad" text={gallery.trouble}/>
    <Row id="captures_files" label="Open capture folders in Sable Files" hint={s.snapshot.capture_files ? 'Show in folder and Open save folder open in Sable Files, Sable’s built-in file manager.' : 'Turn on Open folders in Sable to browse captures in Sable Files across Sable and Windows.'}>
      <button class="add" aria-label="Open Files settings" onclick={() => s.jump(FILES, 'open_folders')}>Files settings</button>
    </Row>
  </section>
  <h2>Recording</h2>
  <section>
    <Row id="record_hover" label="Hide recording controls until hover" hint="Keeps the Notch recording bar out of the way while you record. Move the pointer to the top edge of the screen to reveal Save and Discard. Your record shortcut still stops and saves at any time.">
      <Switch label="Hide recording controls until top edge hover" checked={!!s.prefs.record_hover} onchange={record_hover => s.change({ record_hover })}/>
    </Row>
  </section>
  <ShortcutsCard hotkeys={s.prefs.hotkeys} statuses={s.snapshot.hotkey_status ?? {}} writable={!!s.snapshot.writable} {capture} mode="capture" found={s.found}
    onstart={startCapture} oncancel={cancelCapture} onrestore={resetKey}/>
{/if}

<style>
  /* How wide the page is and how tall its pictures are. The cards are placed by both. */
  .ruler,.tiles {--tall:132px}
  .ruler {height:0}
  .filters {display:flex;flex-wrap:wrap;align-items:center;gap:8px;margin:12px 0 0;border-radius:var(--c-md)}
  .end {flex:1 0 auto;display:flex;align-items:center;gap:4px}
  .dates {anchor-name:--capture-dates;display:flex;min-width:0}
  .search {position:relative;display:flex;align-items:center;flex:999 1 168px;max-width:360px;color:var(--text-2)}
  .search :global(svg) {flex:none;pointer-events:none}
  .search>:global(svg) {position:absolute;left:10px}
  .search input {width:100%;height:32px;padding:0 30px 0 32px;font-size:13px;color:var(--text);background:var(--track);border:1px solid var(--border);border-radius:var(--c-md);user-select:text;transition:border-color var(--dur-std),background-color var(--dur-std)}
  .search input:hover {border-color:var(--border-control)}
  .search input:focus-visible {outline:none;border-color:var(--focus-ring);box-shadow:0 0 0 1px var(--focus-ring);background:var(--bg-well)}
  .search button {position:absolute;right:4px;width:24px;height:24px;border-radius:var(--c-xs)}
  .count {margin-right:auto;padding:0 4px;font-size:12.5px;color:var(--text-2);white-space:nowrap;font-variant-numeric:tabular-nums}
  .tool {width:32px;height:32px;border-radius:var(--c-md);color:var(--text-2)}
  .filters~section {margin-top:16px}
  .tiles {display:flex;flex-wrap:wrap;gap:12px 10px;margin-top:18px}
  /* What is left of the last row, so its cards keep the size of the others. */
  .rest {flex:1000 1 0;height:0}
  .wait {flex:var(--shape) 1 calc(var(--shape) * var(--tall));height:var(--tall);margin-bottom:24px;border-radius:min(var(--c-lg),12px);background:var(--track)}
  :global(.dither) .wait {background:var(--instrument),var(--bg-well)}
  .more {display:flex;justify-content:center;margin-top:20px}
  .pager {display:flex;align-items:center;justify-content:center;gap:14px;margin-top:20px;font-size:12.5px;color:var(--text-2);font-variant-numeric:tabular-nums}
  .arrivals {position:sticky;top:12px;z-index:3;height:0;display:flex;justify-content:center;align-items:flex-start}
  .arrivals>div {display:flex;align-items:center;gap:4px;height:38px;padding:0 5px 0 14px;font-size:12.5px;color:var(--text);background:var(--bg-menu);border:1px solid var(--border-control);border-radius:var(--c-lg);box-shadow:var(--menu-light);animation:drop var(--dur-panel) var(--ease-out)}
  .arrivals .show {height:28px;margin-left:8px;padding:0 10px;gap:6px;font-weight:560;border-radius:var(--c-sm);color:var(--live-2)}
  .arrivals .tool {width:28px;height:28px}
  /* Rows part from one another by themselves, and here something stands between them. */
  section :global(.notice+.row::before) {content:"";position:absolute;inset:0 var(--row-x,16px) auto;border-top:1px solid var(--border-subtle)}
  .path {display:flex;align-items:center;gap:8px;min-width:0;font-weight:500}
  .path>:global(svg) {flex:none;color:var(--text-2)}
  .path>span {min-width:0;overflow-wrap:anywhere;user-select:text}
  em {flex:none;padding:0 7px;font:500 11.5px/18px var(--face-ui);color:var(--text-2);border-radius:var(--c-xs);box-shadow:inset 0 0 0 1px var(--border-control)}
  .keys {display:flex;flex-wrap:wrap;gap:8px;flex:none}
  @media (min-width:1500px) {.ruler,.tiles {--tall:156px}}
  @media (max-width:760px) {.ruler,.tiles {--tall:108px} .search {max-width:none}}
</style>
