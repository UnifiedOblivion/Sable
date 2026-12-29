<script lang="ts">
  /** Everything taken with Sable, screenshots and recordings together, in the order it was made:
   *  flip through it, open it, or find it in its folder. Then where new ones are saved, and how a
   *  recording behaves. The page asks when it opens and when the window is used again. */
  import { onMount, tick, untrack } from 'svelte'
  import CaptureTile from '../CaptureTile.svelte'
  import CaptureViewer from '../CaptureViewer.svelte'
  import Empty from '../Empty.svelte'
  import Icon from '../Icon.svelte'
  import Notice from '../Notice.svelte'
  import Row from '../Row.svelte'
  import Segmented from '../Segmented.svelte'
  import Select from '../Select.svelte'
  import ShortcutsCard from '../ShortcutsCard.svelte'
  import Switch from '../Switch.svelte'
  import { gallery, headingOf, kindOf, many, midnight, when, type Kind, type Span } from '../captures.svelte'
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
  const narrowed = $derived(gallery.kind !== 'All' || gallery.span !== 'All')
  // Read again only when the day turns: the headings are about today.
  const today = $derived((void s.time, midnight()))
  const groups = $derived.by(() => {
    void today
    const made: { name: string; shots: Capture[] }[] = []
    for (const shot of rows ?? []) {
      const name = headingOf(shot.at)
      if (made.at(-1)?.name !== name) made.push({ name, shots: [] })
      made.at(-1)!.shots.push(shot)
    }
    return made
  })

  /** The card the keyboard is on, and the capture that is open large. */
  let stop = $state(''), viewing = $state('')
  const stands = $derived(rows?.some(r => r.id === stop) ? stop : rows?.[0]?.id)
  const cards = () => [...document.querySelectorAll<HTMLButtonElement>('#settings-page .tiles [data-shot]')]

  // One observer for all the cards. What is a screen away is made ready.
  const told = new WeakMap<Element, (near: boolean) => void>()
  let eye: IntersectionObserver | undefined
  function watch(node: Element, tell: (near: boolean) => void) {
    eye ??= new IntersectionObserver(seen => { for (const one of seen) told.get(one.target)?.(one.isIntersecting) }, { root: node.closest('main'), rootMargin: '360px 0px' })
    told.set(node, tell)
    eye.observe(node)
    return () => { eye?.unobserve(node); tell(false) }
  }
  /** The end of the list brings the next ones by itself, before anyone reaches it. */
  function end(node: HTMLElement) {
    const near = new IntersectionObserver(([one]) => { if (one.isIntersecting) gallery.extend() }, { root: node.closest('main'), rootMargin: '900px 0px' })
    near.observe(node)
    return () => near.disconnect()
  }

  // What a screen reader hears once the answer to a question is there.
  let hoped: 'refresh' | 'filter' | undefined
  $effect(() => {
    if (gallery.busy) return
    const what = hoped
    hoped = undefined
    untrack(() => {
      if (gallery.failed) { if (what) s.say('Couldn’t load captures', true) }
      else if (what === 'refresh') s.say(gallery.total ? `Captures refreshed. ${gallery.total} shown.` : 'Captures refreshed. No captures found.')
      else if (what === 'filter') s.say(`Showing ${kinds.find(k => k[0] === gallery.kind)![1]}, ${spans.find(k => k[0] === gallery.span)![1]}. ${many(gallery.total, 'All')}.`)
    })
  })
  const refresh = () => { hoped = 'refresh'; gallery.refresh(true) }
  const filter = (to: { kind?: Kind; span?: Span }) => { hoped = 'filter'; gallery.filter(to) }

  function open(shot: Capture) {
    stop = viewing = shot.id
    gallery.settle()
    s.say(`Preview opened. ${kindOf(shot)}, ${when(shot.at, s.prefs.clock_format)}.`)
  }
  /** Back in the gallery, on the capture that was seen last. */
  async function close(quiet = false) {
    if (!viewing) return
    stop = viewing
    viewing = ''
    gallery.settle()
    if (quiet) return
    await tick()
    const card = cards().find(c => c.dataset.shot === stop)
    card?.focus({ preventScroll: true })
    card?.scrollIntoView({ block: 'nearest' })
    s.say('Preview closed.')
  }
  // Another chapter, or a setting found by search, is asked for over an open capture.
  $effect(() => { if (chapter !== 'Gallery' || s.found) untrack(() => close(true)) })

  function keys(e: KeyboardEvent) {
    if (e.key === 'F5') { e.preventDefault(); if (chapter === 'Gallery') refresh() }
  }
  /** The arrows go from card to card, and up and down to the one nearest above or below. */
  function move(e: KeyboardEvent) {
    const on = (e.target as Element).closest<HTMLButtonElement>('[data-shot]')
    if (!on || e.altKey || e.ctrlKey || e.metaKey) return
    const all = cards(), at = all.indexOf(on)
    let to = e.key === 'ArrowRight' ? at + 1 : e.key === 'ArrowLeft' ? at - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? all.length - 1 : -2
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const way = e.key === 'ArrowDown' ? 1 : -1, here = on.getBoundingClientRect(), middle = here.left + here.width / 2
      let line = NaN, best = Infinity
      for (let i = at + way; all[i]; i += way) {
        const box = all[i].getBoundingClientRect()
        if (Math.abs(box.top - here.top) < 4) continue
        if (line !== line) line = box.top
        if (Math.abs(box.top - line) > 4) break
        const off = Math.abs(box.left + box.width / 2 - middle)
        if (off < best) { best = off; to = i }
      }
    }
    if (to === -2) return
    e.preventDefault()
    const next = all[Math.max(0, Math.min(all.length - 1, to))]
    stop = next.dataset.shot!
    next.focus({ preventScroll: true })
    next.scrollIntoView({ block: 'nearest' })
  }
  onMount(() => {
    const stopHearing = gallery.open(action => s.say(`Save folder ${action === 'reset' ? 'reset' : 'changed'} to ${gallery.folder}. Existing files stay where they were saved.`))
    return () => { stopHearing(); eye?.disconnect() }
  })
</script>

<svelte:window onfocus={() => gallery.refresh()} onkeydown={keys}/>

{#if chapter === 'Gallery'}
  <div class="filters" id="s-captures_gallery" class:found={s.found === 'captures_gallery'}>
    <Segmented label="Filter by type" value={gallery.kind} options={kinds.map(([value, label]) => ({ value, label }))} onchange={kind => filter({ kind })}/>
    <Select label="Filter by date" value={gallery.span} options={spans.map(([value, label]) => ({ value, label }))} onchange={span => filter({ span })}/>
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
        <Empty label="No matching captures" hint="Nothing matches the current filters."><button class="add" onclick={() => filter({ kind: 'All', span: 'All' })}>Show all captures</button></Empty>
      {:else}
        <Empty label="No captures yet" hint="Screenshots and screen recordings you take with Sable appear here."><button class="add" onclick={() => s.jump(CAPTURES, 'capture_shortcuts')}><Icon name="keyboard" size={15}/>Capture shortcuts</button></Empty>
      {/if}
    </section>
  {:else}
    {#each groups as { name, shots } (name)}
      <h2>{name}</h2>
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div class="tiles" role="list" aria-label={name} onkeydown={move}>
        {#each shots as shot (shot.id)}
          <CaptureTile {shot} stop={shot.id === stands} short={name === 'Today' || name === 'Yesterday'} {watch} open={() => open(shot)}/>
        {/each}
        <i class="rest"></i>
      </div>
    {/each}
    {#if gallery.more}
      {#key rows}<div class="more" {@attach end}><button class="add" aria-label="Load more captures" disabled={gallery.busy} onclick={() => gallery.extend()}>{gallery.busy ? 'Loading more…' : 'Load more'}</button></div>{/key}
    {/if}
  {/if}
  {#if viewing}<CaptureViewer bind:id={viewing} {close}/>{/if}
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
    <Row id="captures_files" label="Open capture folders in Sable Files" hint={s.snapshot.capture_files ? 'Show in folder and Open folder open in Sable Files, Sable’s built-in file manager.' : 'Turn on Open folders in Sable to browse captures in Sable Files across Sable and Windows.'}>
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
  .filters {display:flex;flex-wrap:wrap;align-items:center;gap:8px;margin:12px 0 0;border-radius:var(--c-md)}
  .end {flex:1 0 auto;display:flex;align-items:center;gap:4px}
  .count {margin-right:auto;padding:0 4px;font-size:12.5px;color:var(--text-2);white-space:nowrap;font-variant-numeric:tabular-nums}
  .tool {width:32px;height:32px;border-radius:var(--c-md);color:var(--text-2)}
  .filters~section {margin-top:16px}
  .filters~h2 {margin-top:20px}
  h2+.tiles {margin-top:0}
  .tiles {--tall:132px;display:flex;flex-wrap:wrap;gap:12px 10px;margin-top:18px}
  /* What is left of the last row, so its cards keep the size of the others. */
  .rest {flex:1000 1 0;height:0}
  .wait {flex:var(--shape) 1 calc(var(--shape) * var(--tall));height:var(--tall);margin-bottom:24px;border-radius:min(var(--c-lg),12px);background:var(--track)}
  :global(.dither) .wait {background:var(--instrument),var(--bg-well)}
  .more {display:flex;justify-content:center;margin-top:20px}
  /* Rows part from one another by themselves, and here something stands between them. */
  section :global(.notice+.row::before) {content:"";position:absolute;inset:0 var(--row-x,16px) auto;border-top:1px solid var(--border-subtle)}
  .path {display:flex;align-items:center;gap:8px;min-width:0;font-weight:500}
  .path>:global(svg) {flex:none;color:var(--text-2)}
  .path>span {min-width:0;overflow-wrap:anywhere;user-select:text}
  em {flex:none;padding:0 7px;font:500 11.5px/18px var(--face-ui);color:var(--text-2);border-radius:var(--c-xs);box-shadow:inset 0 0 0 1px var(--border-control)}
  .keys {display:flex;flex-wrap:wrap;gap:8px;flex:none}
  @media (min-width:1500px) {.tiles {--tall:156px}}
  @media (max-width:760px) {.tiles {--tall:108px}}
</style>
