<script lang="ts">
  /** The captures under one heading. The room for all of them is there from the start, and only the
   *  cards near what can be seen stand in it, so thousands scroll like a few. */
  import CaptureTile from './CaptureTile.svelte'
  import { BAND, CAPTION, DOWN, type Shelf } from './captureShelves'
  import type { Capture } from './shell'
  let { shelf, tall, kept, watch, reach, move, open }: {
    shelf: Shelf
    /** The height of a picture. */
    tall: number
    /** Cards that stand here wherever the page is: the one Tab stops at, and one that holds the page in place. */
    kept: string[]
    /** Tells a card when it comes near what can be seen, and lines of them a little sooner. */
    watch: (node: Element, told: (near: boolean) => void) => () => void
    reach: (node: Element, told: (near: boolean) => void) => () => void
    move: (e: KeyboardEvent) => void
    open: (shot: Capture) => void
  } = $props()
  const lines = $derived(shelf.lines.length - 1), high = $derived(tall + CAPTION + DOWN)
  const near = $state<Record<number, boolean>>({})
  const shown = $derived.by(() => {
    if (!shelf.places.length) return []
    const all = new Set<number>()
    for (let line = 0; line < lines; line += BAND) if (near[line / BAND]) for (let i = shelf.lines[line]; i < shelf.lines[Math.min(lines, line + BAND)]; i++) all.add(i)
    for (const id of kept) { const i = id ? shelf.shots.findIndex(c => c.id === id) : -1; if (i >= 0) all.add(i) }
    return [...all].sort((a, b) => a - b)
  })
  const soon = $derived(shelf.name === 'Today' || shelf.name === 'Yesterday')
</script>

<h2>{shelf.name}</h2>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="tiles" role="list" aria-label={shelf.name} style:--tall="{tall}px" style:height="{shelf.height}px" onkeydown={move}>
  {#each { length: Math.max(0, Math.ceil(lines / BAND)) } as _, band}
    <i aria-hidden="true" style:top="{band * BAND * high}px" style:height="{Math.min(BAND, lines - band * BAND) * high - DOWN}px" {@attach node => reach(node, on => { near[band] = on })}></i>
  {/each}
  {#each shown as i (shelf.shots[i].id)}
    {@const shot = shelf.shots[i]}{@const { x, w, line } = shelf.places[i]}
    <CaptureTile {shot} {x} y={line * high} {w} nth={i + 1} of={shelf.shots.length} stop={shot.id === kept[0]} short={soon} {watch} open={() => open(shot)}/>
  {/each}
</div>

<style>
  :global(.filters)~h2 {margin-top:20px}
  .tiles {position:relative}
  i {position:absolute;left:0;width:1px;visibility:hidden}
</style>
