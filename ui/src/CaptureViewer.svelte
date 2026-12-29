<script lang="ts">
  /** One capture as large as the page, in the place of the gallery: the ones beside it, what it is,
   *  and what can be done with it. A recording plays right here once Play is pressed, and a
   *  screenshot can be brought nearer. The sidebar and the title bar stay as they are. The small
   *  picture stands in until the large one has come, in the same place and at the same size. */
  import { tick, untrack } from 'svelte'
  import { devicePixelRatio } from 'svelte/reactivity/window'
  import CaptureTransport from './CaptureTransport.svelte'
  import Icon from './Icon.svelte'
  import Notice from './Notice.svelte'
  import { PREVIEW, count, gallery, describe, kindOf, lengthOf, newer, sizeOf, when } from './captures.svelte'
  import { Lens } from './lens.svelte'
  import { flip, zoom } from './motion'
  import { Playback } from './playback.svelte'
  import { settings } from './settings'
  import type { Capture } from './shell'
  let { id = $bindable(), copied, close }: {
    id: string
    /** It has just been put on the clipboard. */
    copied: boolean
    /** `said` is why, when it was not asked for. */
    close: (said?: string) => void
  } = $props()
  const s = settings()
  const rows = $derived(gallery.rows ?? []), format = $derived(s.prefs.clock_format)
  // One that has gone from the list gives its place to the one that took it.
  let last: Capture | undefined, note = $state('')
  const at = $derived.by(() => {
    const i = rows.findIndex(r => r.id === id)
    if (i >= 0 || !last) return i
    const next = rows.findIndex(r => !newer(r, last!))
    return next < 0 ? rows.length - 1 : next
  })
  const shot = $derived(rows[at]), key = $derived(shot?.id), clip = $derived(shot?.kind === 'Clip')
  $effect(() => {
    if (!shot) return close('That capture was removed.')
    if (last && shot.id !== id) { note = newer(shot, last) ? 'That capture was removed.' : 'That capture was removed. Showing the next capture.'; way = 0; id = shot.id }
    last = shot
  })
  /** Its place among all of them, and not only those that have been read. */
  const place = $derived(gallery.offset + at)
  const thumb = $derived(shot && gallery.thumb(shot.id)), full = $derived(shot && gallery.preview(shot.id))
  const gone = $derived(!!(full?.gone || thumb?.gone)), url = $derived(gone ? undefined : full?.url ?? thumb?.url), none = $derived(!!full && !url)
  let way = 0, natural = $state(0)
  const ratio = $derived(shot?.w && shot.h ? shot.w / shot.h : natural || 16 / 9)
  let room = $state(0)
  /** Its neighbours, as a row that stays as long as it can near the ends. */
  const beside = $derived.by(() => {
    const most = room < 440 ? 0 : room < 560 ? 5 : room < 720 ? 7 : 9, from = Math.max(0, Math.min(at - (most >> 1), rows.length - most))
    return rows.slice(from, from + most)
  })
  $effect(() => {
    if (!shot) return
    // The one that comes next is made ready first, then the one before.
    const next = [rows[at + (way < 0 ? -1 : 1)], rows[at - (way < 0 ? -1 : 1)]].flatMap(r => r ? [r.id] : []), row = beside.map(r => r.id), now = shot.id
    untrack(() => { gallery.view(now, next, row); if (at > rows.length - 6) gallery.extend() })
  })
  $effect(() => () => gallery.view(''))

  // ---- To another one ----
  // Someone who runs ahead of the list waits for it once, and the keys pressed meanwhile are not saved up.
  let reaching = false
  $effect(() => { if (!gallery.busy) reaching = false })
  /** To the capture in this place, which may not have been read yet. */
  function go(to: number) {
    to = Math.max(0, Math.min(gallery.total - 1, to))
    if (to === place || reaching) return
    const next = rows[to - gallery.offset], turn = Math.sign(to - place)
    if (next) return show(next, turn)
    reaching = true
    gallery.reach(to, shot => { if (shot) show(shot, turn) })
  }
  function show(next: Capture, turn: number) {
    way = turn
    natural = 0
    note = ''
    last = next
    id = next.id
    gallery.settle()
    s.say(`${count(gallery.offset + gallery.rows!.indexOf(next) + 1)} of ${count(gallery.total)}. ${kindOf(next)}, ${when(next.at, format)}.`)
  }

  // ---- What can be done with it ----
  function act(what: 'open' | 'reveal' | 'copy' | 'edit') {
    if (!shot || gone) return
    // Two players at once would talk over each other.
    if (what === 'open') film.pause()
    // While it is read in full nobody else can write to it.
    if (what !== 'copy') nearer = false
    if (what === 'edit') s.say('Opening screenshot in editor.')
    gallery.act(what, shot.id)
  }
  const missing = $derived(gone ? 'File not found on disk.' : undefined)

  // ---- A recording ----
  const film = new Playback(() => s.say('Couldn’t play this recording here. Use Open default player instead.', true))
  // It ends with the capture it belongs to. A list that has only been read again leaves it playing.
  $effect(() => { void key; return () => film.leave() })
  function play() {
    if (!shot || !clip || gone) return
    gallery.settle()
    film.toggle(shot.id)
  }
  /** The button that was pressed makes way for the picture, and the keys go on from here. */
  const begin = () => { play(); self?.focus({ preventScroll: true }) }

  // ---- A screenshot ----
  const lens = new Lens()
  let frame = $state<HTMLElement>(), sight = $state<HTMLElement>(), panning = $state(false)
  const page = $derived(s.prefs.settings_text / 100)
  $effect.pre(() => {
    lens.unit = (devicePixelRatio.current ?? 1) * page
    lens.w = clip || !url ? 0 : shot?.w || size[0]
    lens.h = clip || !url ? 0 : shot?.h || size[1]
  })
  /** It has been brought nearer since it was opened. */
  let nearer = $state(false)
  $effect.pre(() => { void key; untrack(() => { lens.reset(); nearer = false }) })
  /** The picture's own size, where the list does not know it. */
  let size = $state.raw<[number, number]>([0, 0])
  function drawn(e: Event) {
    const img = e.currentTarget as HTMLImageElement
    if (!shot.w) { natural = img.naturalWidth / img.naturalHeight; size = [img.naturalWidth, img.naturalHeight] }
  }
  /** With every pixel it has, once it has been brought nearer. The large picture stands under it, and stays if this
   *  one cannot be had. It belongs to this visit alone, and the shell keeps the file open for as long. */
  let detail = $state.raw<HTMLImageElement>()
  const fuller = $derived(!!shot && !clip && !gone && !!full?.url && Math.max(shot.w, shot.h) > PREVIEW)
  $effect(() => { if (lens.zoomed) nearer = true })
  $effect(() => {
    // A capture that was edited has another large picture, and then this one is read again as well.
    void full?.url
    const one = key
    if (!one || !nearer || !fuller) return
    let here = true
    untrack(() => gallery.detail(one, async src => {
      if (!src || !here) return
      const img = new Image()
      img.alt = ''; img.draggable = false; img.src = src
      try { await img.decode(); if (here) detail = img } catch { /* The large picture is still there. */ }
    }))
    return () => { here = false; detail = undefined; gallery.stop(one) }
  })
  /** Bring it nearer or further. It travels there, unless a wheel or a finger is what moves it. */
  function look(how: () => void) {
    if (!lens.w) return
    const was = lens.box, before = lens.percent
    how()
    const now = lens.box
    tick().then(() => { if (frame) zoom(frame, was, now) })
    if (lens.percent !== before) s.say(lens.zoomed ? `Zoomed to ${lens.percent}%. Drag or use arrow keys to pan, press 0 to fit.` : 'Fit to view')
  }
  /** A point on the screen, counted from the middle of the room there is. */
  function point(e: MouseEvent): [number, number] {
    const box = sight!.getBoundingClientRect()
    return [(e.clientX - box.left - box.width / 2) / page, (e.clientY - box.top - box.height / 2) / page]
  }
  function wheel(e: WheelEvent) {
    if (clip) return
    e.preventDefault()
    if (e.shiftKey) return lens.pan(-(e.deltaX || e.deltaY) / page, 0)
    // A pinch on a touchpad comes as small steps with Ctrl.
    const by = e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode ? 400 : 1)
    lens.to(lens.now * Math.exp(-Math.max(-300, Math.min(300, by)) * (e.ctrlKey ? .01 : .002)), ...point(e))
  }
  /** One finger or the mouse moves it, and two bring it nearer. */
  const held = new Map<number, [number, number]>()
  function press(e: PointerEvent) {
    if (clip || e.button || (e.target as Element).closest('button')) return
    held.set(e.pointerId, point(e))
    if (lens.zoomed || held.size > 1) { sight!.setPointerCapture(e.pointerId); panning = true }
  }
  function drag(e: PointerEvent) {
    const was = held.get(e.pointerId)
    if (!was) return
    const now = point(e), other = [...held].find(([one]) => one !== e.pointerId)?.[1]
    held.set(e.pointerId, now)
    if (other) {
      const apart = (p: [number, number]) => Math.max(8, Math.hypot(p[0] - other[0], p[1] - other[1]))
      lens.to(lens.now * apart(now) / apart(was), (now[0] + other[0]) / 2, (now[1] + other[1]) / 2)
    } else if (panning) lens.pan(now[0] - was[0], now[1] - was[1])
  }
  function lift(e: PointerEvent) { held.delete(e.pointerId); if (!held.size) panning = false }
  /** The wheel is taken from the page, which takes a listener that says so. */
  function space(node: HTMLElement) {
    const watch = new ResizeObserver(() => { lens.room = [node.clientWidth, node.clientHeight] })
    watch.observe(node)
    node.addEventListener('wheel', wheel, { passive: false })
    return () => { watch.disconnect(); node.removeEventListener('wheel', wheel) }
  }

  /** Stands in the window and not in the page, which it covers. What it covers is out of sight and out of reach meanwhile. */
  let self = $state<HTMLElement>()
  function cover(node: HTMLElement) {
    const root = node.closest<HTMLElement>('.window')
    if (!root) return
    root.append(node)
    const under = [...root.querySelectorAll<HTMLElement>(':scope>main,:scope>.chapters')]
    node.focus({ preventScroll: true })
    for (const one of under) one.style.visibility = 'hidden'
    flip(node, 0)
    return () => { for (const one of under) one.style.visibility = ''; node.remove() }
  }
  // Heard before the window's own shortcuts, or Escape would close all of Settings.
  function keys(e: KeyboardEvent) {
    if (e.isComposing || e.altKey || e.metaKey) return
    const on = e.target as HTMLElement, line = !!on.matches?.('input[type=range]')
    if (!line && on.matches?.('input,textarea,select,option') || document.querySelector(':popover-open:not(.tip)')) return
    // The sidebar keeps its own keys. Only what it has no use for is taken from it.
    const outside = !!on.closest?.('.sidebar'), name = e.key.length === 1 ? e.key.toLowerCase() : e.key
    const taken = () => { e.preventDefault(); e.stopPropagation() }
    if (e.ctrlKey) {
      // Words that were marked are copied as words.
      if (name !== 'c' || e.shiftKey || outside || String(getSelection())) return
      act('copy')
      return taken()
    }
    // A line keeps the keys that go along it.
    if (line && /^(Arrow|Page|Home|End)/.test(name)) return
    const x = name === 'ArrowLeft' ? 1 : name === 'ArrowRight' ? -1 : 0, y = name === 'ArrowUp' ? 1 : name === 'ArrowDown' ? -1 : 0
    const to = x ? place - x : outside ? NaN : name === 'PageDown' ? place + 1 : name === 'PageUp' ? place - 1 : name === 'Home' ? 0 : name === 'End' ? gallery.total - 1 : NaN
    if (name === 'Escape') close()
    // Nearer than the room, the arrows go over the picture. Page Up and Page Down still turn to the next.
    else if (!outside && (x && lens.wide || y && lens.high)) lens.pan(x * 80, y * 80)
    else if (to === to) go(to)
    else if (outside) return
    else if (name === 'Enter' && on === self) act('open')
    else if (clip && name === ' ' && !on.closest('button')) { if (!e.repeat) play() }
    else if (clip && name === 'm') { if (!e.repeat) film.mute() }
    else if (clip && (name === 'j' || name === 'l')) film.step(name === 'l' ? 5 : -5)
    else if (!clip && name === 'e') { if (!e.repeat) act('edit') }
    else if (!clip && (name === '+' || name === '=')) look(() => lens.step(1))
    else if (!clip && name === '-') look(() => lens.step(-1))
    else if (!clip && name === '0') look(() => lens.reset())
    else if (!clip && name === '1') look(() => lens.to(1))
    else return
    taken()
  }
</script>

<svelte:window onkeydowncapture={keys}/>

{#if shot}
<div class="viewer" role="dialog" aria-label="Capture preview" tabindex="-1" bind:this={self} bind:clientWidth={room} {@attach node => untrack(() => cover(node))}>
  <div class="bar">
    <button class="tool" data-tip="Close" data-keys="Esc" aria-label="Close preview" onclick={() => close()}><Icon name="close" size={16}/></button>
    <div class="what"><b>{shot.title}</b><small>{[kindOf(shot), when(shot.at, format), sizeOf(shot), clip && shot.dur_ms ? lengthOf(shot.dur_ms) : ''].filter(Boolean).join(' · ')}</small></div>
    <button class="add" disabled={gone} title={missing} data-tip={clip ? 'Copy video file' : 'Copy image'} data-keys="Ctrl C" aria-label={clip ? `Copy ${shot.title} file to clipboard` : `Copy ${shot.title} to clipboard`} onclick={() => act('copy')}>
      <Icon name={copied ? 'check' : 'copy'} size={15}/><span class="swap"><span class:off={copied}>{clip ? 'Copy file' : 'Copy image'}</span><span class:off={!copied}>Copied</span></span></button>
    {#if !clip}<button class="add" disabled={gone} title={missing} data-tip="Edit in Sable" data-keys="E" aria-label="Edit {shot.title} in Sable" onclick={() => act('edit')}><Icon name="pen" size={15}/><span>Edit</span></button>{/if}
    <button class="add" disabled={gone} title={missing} data-tip="Show in folder" aria-label="Show {shot.title} in folder" onclick={() => act('reveal')}><Icon name="folder" size={15}/><span>Show in folder</span></button>
    <button class="add primary" disabled={gone} title={missing} data-tip="Open in default app" aria-label="Open {shot.title}" onclick={() => act('open')}><Icon name="external" size={15}/><span>Open</span></button>
  </div>
  <div class="news">
    <Notice tone="bad" text={gallery.trouble || (gallery.failed ? 'Sable couldn’t read your captures right now. Try refreshing.' : '')}/>
    <Notice tone="plain" text={note}/>
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="sight" class:near={lens.zoomed} class:panning bind:this={sight} {@attach space} onpointerdown={press} onpointermove={drag} onpointerup={lift} onpointercancel={lift}
    ondblclick={e => { if (!clip && !(e.target as Element).closest('button')) { const p = point(e); look(() => lens.toggle(...p)) } }}>
    {#key shot.id}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div class="frame" class:blank={!url} class:clip bind:this={frame} style:--ratio={ratio} style:--most="{shot.w ? shot.w / lens.unit : 9999}px"
        style:width={lens.zoomed ? lens.box.w + 'px' : undefined} style:transform={lens.zoomed ? `translate(${lens.box.x}px,${lens.box.y}px)` : undefined}
        onclick={clip && !gone && film.state !== 'failed' ? begin : undefined} {@attach node => untrack(() => { if (way) flip(node, way) })}>
        {#if url}<img src={url} alt={describe(shot, format)} draggable="false" decoding="sync" onload={drawn}/>{/if}
        {#if detail}<span class="detail" {@attach node => { node.replaceChildren(detail!) }}></span>{/if}
        {#if film.src}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video src={film.src} class:ready={film.state === 'ready'} aria-label={describe(shot, format)} preload="auto" playsinline disablepictureinpicture disableremoteplayback {@attach node => untrack(() => film.hold(node))}
            onloadeddata={film.hear} ondurationchange={film.hear} onplay={film.hear} onpause={film.hear} onended={film.hear} onseeking={film.hear} onseeked={film.hear} ontimeupdate={film.hear} onerror={film.hear}></video>
        {/if}
        {#if gone}
          <p><Icon name="alert" size={26} plain/>This file is no longer at its saved location.</p>
        {:else if clip && film.state === 'failed'}
          <div class="sorry"><Icon name="alert" size={26} plain/><b>Couldn’t play this recording here.</b><small>It may use a format this window can’t decode.</small>
            <button class="add" aria-label="Open {shot.title} in default player" onclick={() => act('open')}><Icon name="external" size={15}/>Open default player</button></div>
        {:else if clip && film.state === 'loading'}
          <span class="wait" role="status">Loading video…</span>
        {:else if clip && !(film.state === 'ready' && (film.playing || film.time > 0 && !film.ended))}
          <button class="play" aria-label={film.ended ? 'Replay recording' : 'Play recording'} data-tip={film.ended ? 'Replay' : 'Play'} data-keys="Space" onclick={e => { e.stopPropagation(); begin() }}><Icon name={film.ended ? 'restart' : 'play'} size={24} plain/></button>
        {:else if none && !clip}
          <p><Icon name="image" size={26} plain/>Preview unavailable for this file.</p>
        {/if}
      </div>
    {/key}
    <button class="turn back" data-tip="Previous" data-keys={lens.wide ? 'Page Up' : '←'} aria-label="Previous capture" disabled={place < 1} onclick={() => go(place - 1)}><Icon name="previous" size={18}/></button>
    <button class="turn on" data-tip="Next" data-keys={lens.wide ? 'Page Down' : '→'} aria-label="Next capture" disabled={place >= gallery.total - 1} onclick={() => go(place + 1)}><Icon name="right" size={18}/></button>
  </div>
  <!-- One row for both kinds, so nothing jumps when a recording follows a screenshot. -->
  <div class="deck">
    {#if clip}
      <CaptureTransport {film} known={shot.dur_ms} off={gone} toggle={play}/>
    {:else}
      <div class="nearness" class:off={!lens.w}>
        <button class="tool" data-tip="Zoom out" data-keys="-" aria-label="Zoom out" disabled={!lens.zoomed} onclick={() => look(() => lens.step(-1))}><Icon name="minus" size={15}/></button>
        <button class="figure" data-tip={lens.zoomed ? 'Fit to view' : 'Actual size (100%)'} data-keys={lens.zoomed ? '0' : '1'} aria-label="Zoom level, {lens.percent}%" disabled={!lens.w} onclick={() => look(() => lens.zoomed ? lens.reset() : lens.to(1))}>{lens.w ? lens.percent + '%' : ''}</button>
        <button class="tool" data-tip="Zoom in" data-keys="+" aria-label="Zoom in" disabled={!lens.w || lens.most} onclick={() => look(() => lens.step(1))}><Icon name="plus" size={15}/></button>
        <button class="fit" data-tip="Fit to view" data-keys="0" aria-label="Fit to view" aria-pressed={!lens.zoomed} disabled={!lens.w} onclick={() => look(() => lens.reset())}>Fit</button>
      </div>
    {/if}
  </div>
  <div class="foot">
    <span class="count"></span>
    {#if rows.length > 1 && beside.length}
      <!-- The arrows go the same way, so the row is for the pointer. -->
      <div class="strip" aria-hidden="true">
        {#each beside as one (one.id)}
          {@const small = gallery.thumb(one.id)}
          <button tabindex="-1" class:current={one.id === shot.id} onclick={() => { go(gallery.offset + rows.indexOf(one)); self?.focus({ preventScroll: true }) }}>{#if small?.url}<img src={small.url} alt="" draggable="false"/>{:else}<Icon name={one.kind === 'Clip' ? 'film' : 'image'} size={14} plain/>{/if}</button>
        {/each}
      </div>
    {/if}
    <span class="count">{count(place + 1)} of {count(gallery.total)}</span>
  </div>
</div>
{/if}

<style>
  .viewer {grid-area:2/2/4/3;position:relative;z-index:2;display:grid;grid-template:auto auto minmax(0,1fr) auto auto / minmax(0,1fr);min-width:0;min-height:0;padding:0 24px 16px;outline:none}
  .bar {display:flex;align-items:center;gap:8px;min-height:44px;padding-bottom:12px}
  .what {flex:1;min-width:0;margin-left:4px}
  .what b,.what small {display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .what b {font-size:13.5px;line-height:18px;font-weight:570;user-select:text}
  .what small {margin:0;line-height:16px;font-variant-numeric:tabular-nums}
  .tool {flex:none;width:32px;height:32px;border-radius:var(--c-md);color:var(--text-2)}
  .bar .tool {margin-left:-6px}
  .bar .add {flex:none}
  /* Both words stand in one place, so the button keeps its width when it answers. */
  .swap {display:grid}
  .swap>span {grid-area:1/1;text-align:left;transition:opacity var(--dur-fast)}
  .swap>.off {opacity:0;visibility:hidden}

  /* The picture is as large as it fits, and never larger than it was taken unless someone asks. */
  .sight {position:relative;min-height:0;display:grid;grid-template:minmax(0,1fr) / minmax(0,1fr);place-items:center;container-type:size;touch-action:none;border-radius:min(var(--r-card),12px)}
  .near {overflow:hidden;cursor:grab}
  .panning {cursor:grabbing}
  .frame {position:relative;display:grid;place-items:center;flex:none;width:min(100cqw,100cqh * var(--ratio),max(var(--most),120px));aspect-ratio:var(--ratio);overflow:hidden;border-radius:min(var(--r-card),12px)}
  .frame.blank {background:var(--bg-well);width:min(100cqw,100cqh * var(--ratio))}
  .frame::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px var(--border-control);pointer-events:none}
  .detail {position:absolute;inset:0}
  .frame :is(img,video,.detail :global(img)) {position:absolute;inset:0;display:block;width:100%;height:100%;object-fit:contain;-webkit-user-drag:none}
  /* The first picture of the list stays until the recording has one of its own. */
  video:not(.ready) {visibility:hidden}
  .frame p {display:grid;justify-items:center;gap:10px;max-width:34ch;margin:0;padding:16px;text-align:center;text-wrap:balance;font-size:13px;line-height:20px;color:var(--text-2)}
  :global(.dither) .frame.blank {background:var(--instrument),var(--bg-well)}
  .turn,.play,.wait,.sorry {color:#fff;background:#101014d1;box-shadow:inset 0 0 0 1px #ffffff29}
  .turn:hover:not(:disabled),.play:hover:not(:disabled) {color:#fff;background:#2c2c33}
  .play {position:relative;width:60px;height:60px;border-radius:min(var(--c-lg) * 1.8,30px)}
  .turn {position:absolute;top:50%;width:36px;height:52px;margin-top:-26px;border-radius:var(--c-md);transition:opacity var(--dur-std),background-color var(--dur-fast)}
  .turn:disabled {opacity:0}
  .back {left:8px}
  .on {right:8px}
  :is(.turn,.play):focus-visible {outline-color:#fff;outline-offset:-4px}
  /* Nobody has to read about a wait that is over at once. */
  .wait {position:relative;padding:7px 14px;font-size:12.5px;line-height:18px;border-radius:var(--c-md);animation:late var(--dur-std) .3s backwards}
  @keyframes late {from {opacity:0}}
  .sorry {position:relative;display:grid;justify-items:center;gap:4px;max-width:min(340px,calc(100% - 16px));padding:18px 22px;text-align:center;border-radius:min(var(--r-card),12px);background:#101014eb}
  .sorry b {margin-top:6px;font-size:13.5px;line-height:20px;font-weight:570;text-wrap:balance}
  .sorry small {margin:0;color:#c9c9d1;text-wrap:balance}
  .sorry .add {margin-top:10px;color:#fff;background:#ffffff1f;border-color:#ffffff2e}
  .sorry .add:hover:not(:disabled) {color:#fff;background:#ffffff33}

  .deck {display:flex;align-items:center;justify-content:center;min-height:44px;padding-top:10px}
  .nearness {display:flex;align-items:center;gap:2px}
  .figure,.fit {height:32px;border-radius:var(--c-md);font-size:12.5px;font-weight:500;color:var(--text-2)}
  .figure {width:56px;font-variant-numeric:tabular-nums;color:var(--text)}
  .fit {margin-left:6px;padding:0 12px}
  .fit[aria-pressed=true] {color:var(--text);background:var(--rail-row-selected)}

  .foot {display:flex;align-items:center;gap:12px;min-height:50px;padding-top:10px}
  .strip {display:flex;gap:6px;min-width:0}
  .strip button {position:relative;width:64px;height:40px;overflow:hidden;border-radius:var(--c-sm);color:var(--text-3);background:var(--bg-well);opacity:.62;transition:opacity var(--dur-fast)}
  .strip button:is(:hover,.current) {opacity:1}
  .strip button::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px var(--border-control)}
  .strip .current::after {box-shadow:inset 0 0 0 2px var(--selection),inset 0 0 0 3px rgb(0 0 0 / .45)}
  .strip img {width:100%;height:100%;object-fit:cover}
  /* One at each end, so the row stands in the middle. */
  .count {flex:1;text-align:right;white-space:nowrap;font-size:12px;color:var(--text-3);font-variant-numeric:tabular-nums}

  @media (max-width:960px) {
    .viewer {padding-inline:16px}
    .bar .add:not(.primary) {width:34px;padding:0}
    .bar .add:not(.primary)>span {position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
  }
  @media (max-width:760px) {
    .bar .primary>span {position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
    .bar .primary {width:34px;padding:0}
    .strip button {width:48px}
  }
  @media (forced-colors:active) {
    .turn,.play,.wait,.sorry {background:Canvas;color:CanvasText;outline:1px solid CanvasText;outline-offset:-1px}
    .sorry :is(small,.add) {color:CanvasText}
    .fit[aria-pressed=true] {outline:2px solid Highlight;outline-offset:-2px}
    .strip .current {outline:3px solid Highlight;outline-offset:-3px}
  }
</style>
