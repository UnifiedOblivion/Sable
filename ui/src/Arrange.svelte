<script lang="ts" generics="T">
  /** Things in an order, laid out the way the desktop shows them. Drag one to a new place, or pick
   *  it and use the buttons under the row. Arrow keys walk the row, Ctrl with an arrow carries the
   *  chosen one along, and Delete takes it out. */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  let { items, key, name, note, tile, label, onmove, onremove, least = 0, still = false, wrap = 0 }: {
    items: T[]
    key: (item: T) => string
    name: (item: T) => string
    /** A few words about the chosen one, beside its name. */
    note?: (item: T) => string
    tile: Snippet<[T, number]>
    label: string
    onmove: (from: number, to: number) => void
    onremove?: (item: T) => void
    /** How many must stay. */
    least?: number
    still?: boolean
    /** Break into rows of this many. */
    wrap?: number
  } = $props()
  let box = $state<HTMLDivElement>()
  let chosen = $state<string | null>(null)
  let said = $state('')
  const at = $derived(Math.max(0, items.findIndex(i => key(i) === chosen)))
  const picked = $derived(items[at])
  // The tile being carried: where it started, where it would land, and how far the pointer has it.
  let drag = $state<{ from: number; to: number; dx: number; dy: number; spots: { x: number; y: number }[] } | null>(null)
  let press: { x: number; y: number; i: number; id: number } | null = null

  const nodes = () => Array.from(box?.querySelectorAll<HTMLElement>('[role=option]') ?? [])
  function move(from: number, to: number, focus = false) {
    if (to < 0 || to >= items.length || from === to) return
    const who = name(items[from])
    chosen = key(items[from])
    onmove(from, to)
    said = `${who} is now ${to + 1} of ${items.length}`
    if (focus) requestAnimationFrame(() => nodes()[to]?.focus())
  }
  function remove(i: number) {
    if (!onremove || items.length <= least) return
    said = name(items[i]) + ' removed'
    const next = items[i + 1] ?? items[i - 1]
    onremove(items[i])
    chosen = next ? key(next) : null
  }
  function down(e: PointerEvent, i: number) {
    if (e.button) return
    chosen = key(items[i])
    press = { x: e.clientX, y: e.clientY, i, id: e.pointerId }
  }
  function carry(e: PointerEvent) {
    if (!press) return
    // Let go outside, before the drag had the pointer: nothing is held.
    if (!e.buttons) return drop()
    const k = box ? box.offsetWidth / box.getBoundingClientRect().width : 1, dx = (e.clientX - press.x) * k, dy = (e.clientY - press.y) * k
    if (!drag) {
      if (Math.hypot(dx, dy) < 5) return
      box?.setPointerCapture(press.id)
      const spots = nodes().map(n => ({ x: n.offsetLeft + n.offsetWidth / 2, y: n.offsetTop + n.offsetHeight / 2 }))
      drag = { from: press.i, to: press.i, dx, dy, spots }
    }
    const own = drag.spots[drag.from], x = own.x + dx, y = own.y + dy
    let to = drag.from, best = Infinity
    drag.spots.forEach((s, i) => { const d = Math.hypot(s.x - x, (s.y - y) * (wrap ? 1 : .2)); if (d < best) { best = d; to = i } })
    drag = { ...drag, dx, dy, to }
  }
  function drop() {
    if (drag && drag.to !== drag.from) move(drag.from, drag.to)
    drag = null; press = null
  }
  /** How far the others step aside for the one being carried. */
  function aside(i: number) {
    if (!drag) return ''
    if (i === drag.from) return `translate(${drag.dx}px,${wrap ? drag.dy : drag.dy * .25}px) scale(1.06)`
    const { from, to, spots } = drag
    const into = from < to && i > from && i <= to ? i - 1 : from > to && i >= to && i < from ? i + 1 : i
    return into === i ? '' : `translate(${spots[into].x - spots[i].x}px,${spots[into].y - spots[i].y}px)`
  }
  function keydown(e: KeyboardEvent, i: number) {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0
    if (e.altKey || e.metaKey) return
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); remove(i); requestAnimationFrame(() => nodes()[Math.min(i, items.length - 1)]?.focus()); return }
    const to = step ? i + step : e.key === 'Home' ? 0 : e.key === 'End' ? items.length - 1 : -2
    if (to === -2) return
    e.preventDefault()
    if (e.ctrlKey) move(i, to, true)
    else { const next = items[Math.max(0, Math.min(items.length - 1, to))]; chosen = key(next); nodes()[items.indexOf(next)]?.focus() }
  }
</script>

<div class="arrange" class:still>
  <div class="line" class:wrapped={!!wrap} class:carrying={!!drag} style:--wrap={wrap || undefined} role="listbox" aria-orientation="horizontal" aria-label={label} tabindex="-1" bind:this={box}
    onpointermove={carry} onpointerup={drop} onpointercancel={() => { drag = null; press = null }}>
    {#each items as item, i (key(item))}
      <button type="button" role="option" aria-selected={i === at} tabindex={i === at ? 0 : -1} class:lifted={drag?.from === i} title={name(item)} aria-label={name(item)}
        style:transform={aside(i)} onpointerdown={e => down(e, i)} onclick={() => chosen = key(item)} onkeydown={e => keydown(e, i)}>{@render tile(item, i)}</button>
    {/each}
  </div>
  {#if picked}
    <div class="acts">
      <span><b>{name(picked)}</b>{#if note?.(picked)}<small>{note(picked)}</small>{/if}</span>
      <div class="keys" role="group" aria-label="Move {name(picked)}">
        <button type="button" data-step="-1" aria-label="Move {name(picked)} left" title="Move left · Ctrl+←" disabled={!at} onclick={() => move(at, at - 1)}><Icon name="previous" size={15}/></button>
        <button type="button" data-step="1" aria-label="Move {name(picked)} right" title="Move right · Ctrl+→" disabled={at >= items.length - 1} onclick={() => move(at, at + 1)}><Icon name="right" size={15}/></button>
      </div>
      {#if onremove}<button type="button" class="out" aria-label="Remove {name(picked)}" title="Remove · Delete" disabled={items.length <= least} onclick={() => remove(at)}><Icon name="trash" size={15}/></button>{/if}
    </div>
  {/if}
  <span class="said" aria-live="polite">{said}</span>
</div>

<style>
  .arrange {position:relative}
  .line {position:relative;display:flex;align-items:center;gap:6px;padding:16px;overflow-x:auto;scrollbar-width:thin;outline:none;
    background:var(--instrument,transparent)}
  .wrapped {display:grid;grid-template-columns:repeat(var(--wrap),minmax(0,1fr));overflow:visible}
  .line button {position:relative;flex:none;padding:5px;border-radius:var(--c-lg);background:none;touch-action:none;cursor:grab;
    transition:transform var(--dur-panel) var(--ease-out),background-color var(--dur-fast),box-shadow var(--dur-fast)}
  .line button:hover:not(:disabled) {background:var(--rail-row-hover)}
  .line button:active:not(:disabled) {transform:none}
  .line button[aria-selected=true] {background:var(--rail-row-selected);box-shadow:inset 0 0 0 1px var(--live-border)}
  .line button.lifted {z-index:2;cursor:grabbing;transition:none;background:var(--bg-raised);box-shadow:0 0 0 1px var(--border-strong),0 14px 26px -10px #000b}
  .carrying {cursor:grabbing}
  .still .line button {transition:none}
  .acts {display:flex;align-items:center;gap:8px;min-height:44px;padding:6px 10px 6px 16px;border-top:1px solid var(--border-subtle);font-size:13px}
  .acts>span {flex:1;min-width:0;display:flex;align-items:baseline;gap:9px}
  .acts b {font-weight:560;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .acts small {margin:0;white-space:nowrap}
  .keys {display:flex;padding:2px;gap:1px;border:1px solid var(--border);border-radius:var(--c-md);background:var(--track)}
  .keys button {width:30px;height:24px;border-radius:calc(var(--c-md) - 2px);color:var(--text-2)}
  .out {width:32px;height:30px;color:var(--text-2);border-radius:var(--c-md)}
  .out:hover:not(:disabled) {color:var(--danger)}
  .said {position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
</style>
