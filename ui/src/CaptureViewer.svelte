<script lang="ts">
  /** One capture as large as the page, in the place of the gallery: the ones beside it, what it is,
   *  and what can be done with it. The sidebar and the title bar stay as they are. The small picture
   *  stands in until the large one has come, in the same place and at the same size. */
  import { untrack } from 'svelte'
  import Icon from './Icon.svelte'
  import Notice from './Notice.svelte'
  import { gallery, describe, kindOf, lengthOf, sizeOf, when } from './captures.svelte'
  import { flip } from './motion'
  import { settings } from './settings'
  let { id = $bindable(), close }: { id: string; close: () => void } = $props()
  const s = settings()
  const rows = $derived(gallery.rows ?? []), format = $derived(s.prefs.clock_format)
  // One that has gone from the list gives its place to the one that took it.
  let last = 0
  const at = $derived.by(() => { const i = rows.findIndex(r => r.id === id); return i < 0 ? Math.min(last, rows.length - 1) : i })
  $effect(() => { last = at; if (at < 0) close(); else if (rows[at].id !== id) id = rows[at].id })
  const shot = $derived(rows[at])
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

  function go(to: number) {
    const next = rows[Math.max(0, Math.min(rows.length - 1, to))]
    if (!next || next.id === shot?.id) return
    way = Math.sign(to - at)
    natural = 0
    id = next.id
    gallery.settle()
    s.say(`${rows.indexOf(next) + 1} of ${gallery.total}. ${kindOf(next)}, ${when(next.at, format)}.`)
  }
  const act = (what: 'open' | 'reveal') => { if (shot && !gone) gallery.act(what, shot.id) }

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
    if (e.isComposing || e.altKey || e.ctrlKey || e.metaKey) return
    const on = e.target as HTMLElement
    if (on.matches?.('input,textarea,select,option') || document.querySelector(':popover-open:not(.tip)')) return
    // The sidebar keeps its own keys. Only what it has no use for is taken from it.
    const outside = !!on.closest?.('.sidebar')
    const to = e.key === 'ArrowRight' ? at + 1 : e.key === 'ArrowLeft' ? at - 1 : outside ? NaN : e.key === 'PageDown' ? at + 1 : e.key === 'PageUp' ? at - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? rows.length - 1 : NaN
    if (e.key === 'Escape') close()
    else if (to === to) go(to)
    else if (e.key === 'Enter' && on === self) act('open')
    else return
    e.preventDefault(); e.stopPropagation()
  }
</script>

<svelte:window onkeydowncapture={keys}/>

{#if shot}
<div class="viewer" role="dialog" aria-label="Capture preview" tabindex="-1" bind:this={self} bind:clientWidth={room} {@attach node => untrack(() => cover(node))}>
  <div class="bar">
    <button class="tool" data-tip="Close" data-keys="Esc" aria-label="Close preview" onclick={() => close()}><Icon name="close" size={16}/></button>
    <div class="what"><b>{shot.title}</b><small>{[kindOf(shot), when(shot.at, format), sizeOf(shot), shot.kind === 'Clip' && shot.dur_ms ? lengthOf(shot.dur_ms) : ''].filter(Boolean).join(' · ')}</small></div>
    <button class="add" disabled={gone} title={gone ? 'File not found on disk.' : undefined} onclick={() => act('reveal')}><Icon name="folder" size={15}/><span>Show in folder</span></button>
    <button class="add primary" disabled={gone} title={gone ? 'File not found on disk.' : 'Open in default app'} onclick={() => act('open')}><Icon name="external" size={15}/><span>Open</span></button>
  </div>
  <Notice tone="bad" text={gallery.trouble}/>
  <div class="sight">
    {#key shot.id}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="frame" class:blank={!url} style:--ratio={ratio} style:--most="{shot.w ? shot.w / (devicePixelRatio * s.prefs.settings_text / 100) : 9999}px" ondblclick={() => act('open')} {@attach node => untrack(() => { if (way) flip(node, way) })}>
        {#if url}<img src={url} alt={describe(shot, format)} draggable="false" decoding="sync" onload={e => { const drawn = e.currentTarget as HTMLImageElement; if (!shot.w) natural = drawn.naturalWidth / drawn.naturalHeight }}/>{/if}
        {#if gone || none}
          <p><Icon name={gone ? 'alert' : shot.kind === 'Clip' ? 'film' : 'image'} size={26} plain/>{gone ? 'This file is no longer at its saved location.' : shot.kind === 'Clip' ? 'Video preview isn’t available here. Open the file to play it.' : 'Preview unavailable for this file.'}</p>
        {:else if shot.kind === 'Clip' && url}
          <button class="play" aria-label="Open {shot.title}" data-tip="Open in default app" onclick={() => act('open')}><Icon name="play" size={24}/></button>
        {/if}
      </div>
    {/key}
    <button class="turn back" data-tip="Previous" data-keys="←" aria-label="Previous capture" disabled={at < 1} onclick={() => go(at - 1)}><Icon name="previous" size={18}/></button>
    <button class="turn on" data-tip="Next" data-keys="→" aria-label="Next capture" disabled={at >= rows.length - 1} onclick={() => go(at + 1)}><Icon name="right" size={18}/></button>
  </div>
  <div class="foot">
    <span class="count"></span>
    {#if rows.length > 1 && beside.length}
      <!-- The arrows go the same way, so the row is for the pointer. -->
      <div class="strip" aria-hidden="true">
        {#each beside as one (one.id)}
          {@const small = gallery.thumb(one.id)}
          <button tabindex="-1" class:current={one.id === shot.id} onclick={() => { go(rows.indexOf(one)); self?.focus({ preventScroll: true }) }}>{#if small?.url}<img src={small.url} alt="" draggable="false"/>{:else}<Icon name={one.kind === 'Clip' ? 'film' : 'image'} size={14} plain/>{/if}</button>
        {/each}
      </div>
    {/if}
    <span class="count">{(at + 1).toLocaleString('en-US')} of {gallery.total.toLocaleString('en-US')}</span>
  </div>
</div>
{/if}

<style>
  .viewer {grid-area:2/2/4/3;position:relative;z-index:2;display:grid;grid-template:auto auto minmax(0,1fr) auto / minmax(0,1fr);min-width:0;min-height:0;padding:0 24px 16px;outline:none}
  .bar {display:flex;align-items:center;gap:8px;min-height:44px;padding-bottom:12px}
  .what {flex:1;min-width:0;margin-left:4px}
  .what b,.what small {display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .what b {font-size:13.5px;line-height:18px;font-weight:570;user-select:text}
  .what small {margin:0;line-height:16px;font-variant-numeric:tabular-nums}
  .tool {flex:none;width:32px;height:32px;margin-left:-6px;border-radius:var(--c-md);color:var(--text-2)}
  .bar .add {flex:none}

  /* The picture is as large as it fits, and never larger than it was taken. */
  .sight {position:relative;min-height:0;display:grid;place-items:center;container-type:size}
  .frame {position:relative;display:grid;place-items:center;width:min(100cqw,100cqh * var(--ratio),max(var(--most),120px));aspect-ratio:var(--ratio);overflow:hidden;border-radius:min(var(--r-card),12px)}
  .frame.blank {background:var(--bg-well);width:min(100cqw,100cqh * var(--ratio))}
  .frame::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px var(--border-control);pointer-events:none}
  .frame img {position:absolute;inset:0;display:block;width:100%;height:100%;object-fit:contain;-webkit-user-drag:none}
  .frame p {display:grid;justify-items:center;gap:10px;max-width:34ch;margin:0;padding:16px;text-align:center;text-wrap:balance;font-size:13px;line-height:20px;color:var(--text-2)}
  :global(.dither) .frame.blank {background:var(--instrument),var(--bg-well)}
  .turn,.play {color:#fff;background:#101014d1;box-shadow:inset 0 0 0 1px #ffffff29}
  .turn:hover:not(:disabled),.play:hover:not(:disabled) {color:#fff;background:#2c2c33}
  .play {position:relative;width:60px;height:60px;border-radius:min(var(--c-lg) * 1.8,30px)}
  .turn {position:absolute;top:50%;width:36px;height:52px;margin-top:-26px;border-radius:var(--c-md);transition:opacity var(--dur-std),background-color var(--dur-fast)}
  .turn:disabled {opacity:0}
  .back {left:8px}
  .on {right:8px}
  :is(.turn,.play):focus-visible {outline-color:#fff;outline-offset:-4px}

  .foot {display:flex;align-items:center;gap:12px;min-height:56px;padding-top:12px}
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
  }
  @media (max-width:760px) {
    .bar .add span {position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
    .bar .add {width:34px;padding:0}
    .strip button {width:48px}
  }
  @media (forced-colors:active) {
    .turn,.play {background:Canvas;color:CanvasText;outline:1px solid CanvasText;outline-offset:-1px}
    .strip .current {outline:3px solid Highlight;outline-offset:-3px}
  }
</style>
