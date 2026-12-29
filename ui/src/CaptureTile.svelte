<script lang="ts">
  /** One capture in the gallery: its picture, as wide as its shape asks for, the time under it, and
   *  what can be done with it once the pointer or the keyboard is there. */
  import { untrack } from 'svelte'
  import Icon from './Icon.svelte'
  import { gallery, describe, lengthOf, when } from './captures.svelte'
  import { settings } from './settings'
  import type { Capture } from './shell'
  let { shot, stop, short, watch, open }: {
    shot: Capture
    /** Tab stops here. The arrows reach the others. */
    stop: boolean
    /** The heading has said the day. */
    short: boolean
    /** Tells the card when it comes near what can be seen. */
    watch: (node: Element, told: (near: boolean) => void) => () => void
    open: () => void
  } = $props()
  const s = settings()
  let near = $state(false)
  // Only the cards that can be seen soon look at the pictures, so one that arrives does not wake all of them.
  const shown = $derived(near ? gallery.thumb(shot.id) : undefined)
  // One that was here already stands at once. One that arrives comes in.
  const fresh = untrack(() => !gallery.thumb(shot.id))
  // A very long or tall one keeps a width that can be pressed and stands whole in it, as does one smaller than its card.
  const ratio = $derived(shot.w && shot.h ? shot.w / shot.h : 16 / 9), shape = $derived(Math.min(2.6, Math.max(.72, ratio)))
  const whole = $derived(shape !== ratio || (shot.w > 0 && shot.w < 200))
  const format = $derived(s.prefs.clock_format)
</script>

<div class="tile" role="listitem" style:--shape={shape} {@attach node => watch(node, on => { near = on; gallery.pass(shot.id, on) })}>
  <button class="picture" class:whole class:bare={!shown?.url} data-shot={shot.id} tabindex={stop ? 0 : -1} aria-label={describe(shot, format, shown?.gone)} onclick={open}>
    {#if shown?.url}<img src={shown.url} alt="" draggable="false" decoding="async" class:fresh/>
    {:else if shown}<span class="none"><Icon name={shown.gone ? 'alert' : shot.kind === 'Clip' ? 'film' : 'image'} size={20} plain/>{shown.gone ? 'Missing' : 'No preview'}</span>{/if}
    {#if shot.kind === 'Clip'}<span class="length"><Icon name="play" size={12}/>{shot.dur_ms ? lengthOf(shot.dur_ms) : ''}</span>{/if}
  </button>
  {#if !shown?.gone}
    <span class="acts">
      <button tabindex={stop ? 0 : -1} data-tip="Open in default app" aria-label="Open {shot.title}" onclick={() => gallery.act('open', shot.id)}><Icon name="external" size={15}/></button>
      <button tabindex={stop ? 0 : -1} data-tip="Show in folder" aria-label="Show {shot.title} in folder" onclick={() => gallery.act('reveal', shot.id)}><Icon name="folder" size={15}/></button>
    </span>
  {/if}
  <small aria-hidden="true">{when(shot.at, format, short)}</small>
</div>

<style>
  /* A row keeps one height and its cards share the width by their shapes. The size is known before
     the picture is, so nothing moves when it comes and a card out of sight costs nothing. */
  .tile {position:relative;flex:var(--shape) 1 calc(var(--shape) * var(--tall));min-width:0;max-width:100%;height:calc(var(--tall) + 24px);content-visibility:auto}
  .picture {--round:min(var(--c-lg),12px);position:relative;display:block;width:100%;height:var(--tall);overflow:hidden;border-radius:var(--round);background:var(--bg-well)}
  .picture:hover:not(:disabled) {background-color:var(--bg-well)}
  .picture:active:not(:disabled) {transform:scale(.985)}
  /* The edge lies over the picture, so a dark one still ends somewhere. */
  .picture::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px var(--border-control);pointer-events:none;transition:box-shadow var(--dur-fast)}
  .picture:hover::after {box-shadow:inset 0 0 0 1px var(--border-strong)}
  .picture:focus-visible {outline:none}
  .picture:focus-visible::after {box-shadow:inset 0 0 0 2px var(--focus-ring),inset 0 0 0 3px rgb(0 0 0 / .5)}
  img {display:block;width:100%;height:100%;object-fit:cover;-webkit-user-drag:none}
  .whole img {object-fit:scale-down}
  .fresh {animation:come var(--dur-std) var(--ease-out)}
  @keyframes come {from {opacity:0}}
  .none {position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:6px;font-size:12px;line-height:16px;color:var(--text-3)}
  /* What lies on a picture stands on a dark plate of its own, whatever is under it. */
  .length,.acts button {color:#fff;background:#101014d1;box-shadow:inset 0 0 0 1px #ffffff29}
  .length {position:absolute;left:8px;bottom:8px;display:flex;align-items:center;gap:5px;height:20px;padding:0 7px 0 5px;border-radius:var(--c-xs);font:500 11.5px/20px var(--face-mono)}
  .length:empty {display:none}
  .acts {position:absolute;top:8px;right:8px;display:flex;gap:4px;opacity:0;transition:opacity var(--dur-fast)}
  .tile:is(:hover,:focus-within) .acts {opacity:1}
  .acts button {width:28px;height:28px;border-radius:var(--c-sm)}
  .acts button:hover:not(:disabled) {color:#fff;background:#2c2c33}
  .acts button:focus-visible {outline-color:#fff;outline-offset:-3px}
  small {margin:6px 2px 0;font-size:12px;line-height:16px;color:var(--text-3);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  @media (hover:none) {.acts {opacity:1}}

  :global(.sable) .picture::after {box-shadow:var(--rim)}
  :global(.sable) .picture:hover::after {box-shadow:var(--rim),inset 0 0 0 1px var(--border-strong)}
  :global(.dither) .bare {background:var(--instrument),var(--bg-well)}
  @media (forced-colors:active) {
    .picture {outline:1px solid ButtonBorder;outline-offset:-1px}
    .picture:focus-visible {outline:3px solid Highlight;outline-offset:-3px}
    .length,.acts button {background:Canvas;color:CanvasText;outline:1px solid CanvasText;outline-offset:-1px}
  }
</style>
