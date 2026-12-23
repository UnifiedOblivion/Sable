<script lang="ts">
  /** What stands on one of the two Notches or on Search, as the shell drew it. Another view takes
   *  over in the style's own way. What moves there plays its frames to and fro on the compositor. */
  import { turnView, type Way } from './motion'
  import type { Drawn } from './drawn.svelte'
  let { picture, view, at, way = 'Morph', head = 0, playing = false, flush = false }: {
    picture: Drawn
    /** What it shows. The same view drawn again replaces itself without a change. */
    view: string
    /** Its left and top edge, or whatever else holds it in place. */
    at: string
    way?: Way
    /** How much of it is the row of tabs, which stays where it is while the rest changes. */
    head?: number
    playing?: boolean
    /** What leaves keeps to the same left edge, and not to the same middle. */
    flush?: boolean
  } = $props()
  const PACE = 24
  const [w, h] = $derived(picture.size ?? [0, 0]), strips = $derived(playing && picture.strips || [])
  let host = $state<HTMLElement>()
  let before = '', gone: HTMLElement | undefined, wide = 0
  $effect.pre(() => {
    if (before && before !== view) gone = host?.querySelector(':scope > .now')?.cloneNode(true) as HTMLElement | undefined
    before = view
  })
  $effect(() => {
    void view
    const now = host?.querySelector<HTMLElement>(':scope > .now')
    if (now && gone) {
      gone.style.left = (flush ? 0 : (w - wide) / 2) + 'px'
      turnView(now, gone, way)
    }
    gone = undefined; wide = w
  })
</script>

<div bind:this={host} class="host" style="{at};width:{w}px;height:{h}px" aria-hidden="true">
  {#if head}<div style="width:{w}px;height:{head}px"><img src={picture.url} alt="" draggable="false" style:width="{w}px"/></div>{/if}
  <div class="now" style="width:{w}px;height:{h}px;clip-path:{head ? `inset(${head}px 0 0)` : 'none'}">
    <!-- Where frames play, the picture under them makes way. -->
    <div class="still" style:clip-path={strips.length ? `inset(${strips[0].at[3]}px 0 ${strips[1]?.at[3] ?? 0}px)` : undefined}><img src={picture.url} alt="" draggable="false" style:width="{w}px"/></div>
    {#each strips as { at: [x, y, w, h], from }}
      <i style="left:{x}px;top:{y}px;width:{w}px;height:{h}px"><img src={picture.url} alt="" draggable="false" class="frames"
        style="width:{picture.size![0]}px;--from:{-from}px;--to:{-from - h * (picture.frames! - 1)}px;animation-duration:{picture.frames! / PACE}s;animation-timing-function:steps({picture.frames!},jump-none)"/></i>
    {/each}
  </div>
</div>

<style>
  div,i {position:absolute;overflow:hidden}
  .host {overflow:visible}
  .still {inset:0}
  img {position:absolute;left:0;top:0;max-width:none;user-select:none;pointer-events:none}
  .frames {animation:frames 1s infinite alternate}
  @keyframes frames {from {transform:translateY(var(--from))} to {transform:translateY(var(--to))}}
</style>
