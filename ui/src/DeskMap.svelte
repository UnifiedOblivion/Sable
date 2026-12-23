<script lang="ts">
  /** The user's displays, small, with their widgets standing where they stand. A widget is dragged
   *  to a new place, or walks there with the arrow keys, by the rule the desktop itself uses
   *  (`place.ts`). It moves on the desktop as soon as it is put down here. */
  import Vista from './Vista.svelte'
  import Worn from './Worn.svelte'
  import { veil } from './backdrop'
  import { picture } from './print'
  import { INSET, extent, nearest, part, seated, snap, standsOn, type Box, type Guide, type Pair } from './place'
  import { settings } from './settings'
  import { WIDGET_FACES, WIDGET_NAMES, lookOf, tintAlpha, tone as toneOf, type DeskWidget } from './shell'
  let { widgets, ghosts = [], picked = $bindable(), target = $bindable(), wallpaper, tone, high, locked, hidden, onland, onremove }: {
    widgets: DeskWidget[]
    /** What would stand there if the user went on with what they point at. */
    ghosts?: DeskWidget[]
    /** The id of the chosen widget, and the display the next one is added to. */
    picked: number; target: number
    wallpaper?: string | null; tone: number
    /** The most this may be in height. */
    high: number
    locked: boolean; hidden: boolean
    onland: (id: number, on: number, at: Pair) => void
    onremove: (id: number) => void
  } = $props()
  const s = settings()
  const displays = $derived(s.snapshot.displays)
  let room = $state(0), map = $state<HTMLElement>()
  const aspect = $derived(displays[0]?.aspect || 16 / 9)
  const wide = $derived(Math.max(1, Math.min(room, high * aspect))), tall = $derived(wide / aspect)
  /** A seam between two displays, so that each keeps its own corners. */
  const SEAM = 3
  /** Each display on the map, and how many of the map's pixels its own unit takes. */
  const spots = $derived(displays.map(d => {
    const x = d.x * wide, y = d.y * tall, w = d.w * wide, h = d.h * tall
    return { x, y, w, h, k: w / d.size[0] }
  }))
  const places = $derived(seated([...widgets, ...ghosts], displays))
  const at = (id: number) => places.get(id)

  type Drag = { id: number; grab: Pair; from: Pair; on: number; at: Pair; guides: Guide[]; moved: boolean }
  let drag = $state.raw<Drag | null>(null)
  const boxOf = (w: DeskWidget) => {
    const place = drag?.moved && drag.id === w.id ? { on: drag.on, box: [...drag.at, ...extent(w.size)] as Box } : at(w.id)
    if (!place || !spots[place.on]) return
    const { x, y, k } = spots[place.on], d = displays[place.on], [bx, by, bw, bh] = place.box
    return { left: x + (d.at[0] + bx) * k, top: y + (d.at[1] + by) * k, w: bw * k, h: bh * k, r: 24 * k, on: place.on }
  }
  const others = (id: number, on: number) => widgets.filter(w => w.id !== id && at(w.id)?.on === on).map(w => at(w.id)!.box)

  /** Where the pointer is on the map, and which display is under it. */
  function under(e: PointerEvent, last: number) {
    const b = map!.getBoundingClientRect(), z = map!.currentCSSZoom ?? 1
    const x = (e.clientX - b.left) / z, y = (e.clientY - b.top) / z
    const on = spots.findIndex(p => x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h)
    return { x, y, on: on < 0 ? last : on }
  }
  const units = (x: number, y: number, on: number): Pair => [(x - spots[on].x) / spots[on].k - displays[on].at[0], (y - spots[on].y) / spots[on].k - displays[on].at[1]]
  function down(e: PointerEvent, w: DeskWidget) {
    if (e.button !== 0) return
    picked = w.id
    const place = at(w.id)
    if (locked || hidden || !place) return
    const p = under(e, place.on), [x, y] = units(p.x, p.y, place.on)
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    drag = { id: w.id, grab: [x - place.box[0], y - place.box[1]], from: [e.clientX, e.clientY], on: place.on, at: [place.box[0], place.box[1]], guides: [], moved: false }
  }
  function move(e: PointerEvent, w: DeskWidget) {
    if (!drag || drag.id !== w.id) return
    if (!drag.moved && Math.hypot(e.clientX - drag.from[0], e.clientY - drag.from[1]) < 4) return
    const { x, y, on } = under(e, drag.on), [ux, uy] = units(x, y, on)
    // On a small map a pixel is several of the desktop's, so it draws a widget in from as many.
    const near = Math.max(8, 5 / spots[on].k)
    const held = snap([ux - drag.grab[0], uy - drag.grab[1], ...extent(w.size)], others(w.id, on), displays[on].room, near)
    drag = { ...drag, on, at: held.at, guides: held.guides, moved: true }
  }
  function drop(w: DeskWidget) {
    if (drag?.moved) land(w, drag.on, drag.at)
    drag = null
  }
  /** Put a widget down. It gives way to the ones that stand. */
  function land(w: DeskWidget, on: number, to: Pair) {
    const box = part([...others(w.id, on), [...to, ...extent(w.size)] as Box], displays[on].room).at(-1)!
    onland(w.id, on, [box[0], box[1]])
    target = on
    tell(w, on, box)
  }
  const tell = (w: DeskWidget, on: number, [x, y]: Box | Pair) =>
    s.say(`${WIDGET_NAMES[w.kind]}, ${Math.round(x)} from the left, ${Math.round(y)} from the top${displays.length > 1 ? ', ' + displays[on].name : ''}`)

  const WAYS: Record<string, Pair> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }
  function key(e: KeyboardEvent, w: DeskWidget) {
    if (e.key === 'Escape' && drag) { e.preventDefault(); drag = null; return }
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); onremove(w.id); return }
    const way = WAYS[e.key], place = at(w.id)
    if (!way || e.altKey || e.metaKey || !place) return
    e.preventDefault()
    picked = w.id
    if (hidden) return s.say('Widgets are hidden. Show them to move.')
    if (locked) return s.say('Widgets are locked. Unlock them to move.')
    step(w, place, way, e.ctrlKey ? Infinity : e.shiftKey ? 4 : 16)
  }
  /** One step this way: past whatever stands there, to the edge, and then onto the next display. */
  function step(w: DeskWidget, { on, box }: { on: number; box: Box }, [dx, dy]: Pair, by: number) {
    const size = extent(w.size), { room } = displays[on], across = dx ? 0 : 1, sign = dx || dy
    const last = sign < 0 ? INSET : Math.max(INSET, room[across] - size[across] - INSET)
    const rest = others(w.id, on), here = box[across], to: Pair = [box[0], box[1]]
    if (Math.abs(last - here) > .5) {
      const free = (v: number) => { to[across] = v; const found = nearest(to, size, rest, room); return !!found && Math.abs(found[0] - to[0]) < .5 && Math.abs(found[1] - to[1]) < .5 }
      const tries = by === Infinity ? [last] : Array.from({ length: Math.ceil(Math.abs(last - here) / by) }, (_, i) => sign < 0 ? Math.max(last, here - by * (i + 1)) : Math.min(last, here + by * (i + 1)))
      const open = tries.find(free)
      if (open !== undefined) { to[across] = open; return land(w, on, to) }
    }
    const next = beside(on, [dx, dy])
    if (next < 0) return s.say('No more room that way')
    const far = displays[next].room, onto: Pair = [box[0], box[1]]
    onto[across] = sign > 0 ? INSET : far[across]
    land(w, next, nearest(onto, size, others(w.id, next), far) ?? onto)
  }
  /** The display that lies this way, or -1. */
  function beside(on: number, [dx, dy]: Pair) {
    const a = displays[on], mid = (d: typeof a): Pair => [d.x + d.w / 2, d.y + d.h / 2], [ax, ay] = mid(a)
    let best = -1, away = Infinity
    displays.forEach((d, i) => {
      const [bx, by] = mid(d), along = (bx - ax) * dx + (by - ay) * dy, off = Math.abs((bx - ax) * dy) + Math.abs((by - ay) * dx)
      if (i !== on && along > .01 && along + off * 2 < away) { best = i; away = along + off * 2 }
    })
    return best
  }

  // The picture behind the desktop, sharp under the widgets and soft inside their glass.
  let soft = $state('')
  const skin = $derived(lookOf({ ...s.prefs, reduce_transparency: s.opaque }, 'popups'))
  const material = $derived(s.snapshot.materials.find(m => m.id === skin.material) ?? s.snapshot.materials[0])
  $effect(() => {
    // Contour lines have nothing to blur, so there the glass lies on the lines themselves.
    if (!material.glass || !wallpaper && s.prefs.interface_style === 'Focus') { soft = ''; return }
    let gone = false
    veil(wallpaper || picture(tone), displays[0] ? displays[0].size[0] / displays[0].size[1] : 16 / 9).then(made => { if (!gone) soft = made })
    return () => { gone = true }
  })
  // The compositor dims or lifts the desktop under a glass before it is tinted.
  const cast = $derived.by(() => {
    const [amount] = toneOf(material, tintAlpha(material, skin.glass_intensity, skin.frost))
    return `rgb(${material.light ? '255 255 255' : '0 0 0'} / ${(1 - amount).toFixed(3)})`
  })
  const glass = $derived(material.glass && soft ? `linear-gradient(${cast},${cast}),url(${soft})` : '')
  const behind = (b: { left: number; top: number; on: number }) => {
    const p = spots[b.on]
    return `background-size:100% 100%,${p.w}px ${p.h}px;background-position:0 0,${p.x - b.left}px ${p.y - b.top}px`
  }
  const words = (w: DeskWidget) => {
    const on = standsOn(w, displays), face = WIDGET_FACES[w.kind][w.face ?? s.prefs.widget_faces?.[w.kind] ?? 0]
    return [WIDGET_NAMES[w.kind], face, w.size.toLowerCase(), displays.length > 1 ? displays[on]?.name : ''].filter(Boolean).join(', ')
  }
  const lines = $derived(drag?.moved ? drag.guides.map(g => {
    const { x, y, k } = spots[drag!.on], d = displays[drag!.on]
    const put = (v: number, i: 0 | 1) => (i ? y : x) + (d.at[i] + v) * k
    return g.upright ? { left: put(g.at, 0), top: put(g.from, 1), w: 1, h: (g.to - g.from) * k } : { left: put(g.from, 0), top: put(g.at, 1), w: (g.to - g.from) * k, h: 1 }
  }) : [])
</script>

<div class="frame" bind:clientWidth={room}>
  <div class="map" class:dragging={drag?.moved} class:hidden class:locked bind:this={map} style:width="{wide}px" style:height="{tall}px" role="group" aria-label="Your desktop" aria-describedby="map-keys">
    {#each displays as d, i (d.key.path + d.name + i)}
      {@const p = spots[i]}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="display" class:chosen={displays.length > 1 && target === i} style="left:{p.x + (p.x > 1 ? SEAM / 2 : 0)}px;top:{p.y + (p.y > 1 ? SEAM / 2 : 0)}px;width:{p.w - (displays.length > 1 ? SEAM : 0)}px;height:{p.h}px;--u:{p.k}px"
        onclick={() => target = i}>
        {#if wallpaper}<div class="paper" style:background-image="url({wallpaper})"></div>
        {:else}<Vista {tone} as={s.prefs.interface_style} pattern={s.prefs.print_pattern} strength={s.prefs.increase_contrast ? 0 : s.prefs.dither_strength} paper={s.light} calm/>{/if}
        {#if d.notch}<i class="notch"></i>{/if}
        {#if d.dock}<i class="dock"></i>{/if}
        {#if displays.length > 1}<span class="name">{d.name}</span>{/if}
      </div>
    {/each}
    {#each lines as g}<i class="guide" style="left:{g.left}px;top:{g.top}px;width:{g.w}px;height:{g.h}px"></i>{/each}
    {#each widgets as w, i (w.id)}
      {@const b = boxOf(w)}
      {#if b}
        <button type="button" class="stand" class:picked={picked === w.id} class:lifted={drag?.moved && drag.id === w.id} data-widget={w.id}
          style="transform:translate({b.left}px,{b.top}px);width:{b.w}px;height:{b.h}px;--r:{b.r}px;--i:{i}" aria-pressed={picked === w.id} aria-label={words(w)} aria-roledescription="widget"
          onpointerdown={e => down(e, w)} onpointermove={e => move(e, w)} onpointerup={() => drop(w)} onpointercancel={() => drag = null}
          onclick={() => picked = w.id} onfocus={() => { if (!drag) picked = w.id }} onkeydown={e => key(e, w)}>
          <span class="pane"><Worn kind={w.kind} size={w.size} face={w.face} half clocked veil={glass} veilAt={behind(b)}/></span>
        </button>
      {/if}
    {/each}
    {#each ghosts as w (w.id)}
      {@const b = boxOf(w)}
      {#if b}<span class="stand ghost" style="transform:translate({b.left}px,{b.top}px);width:{b.w}px;height:{b.h}px;--r:{b.r}px"><span class="pane"><Worn kind={w.kind} size={w.size} face={w.face} half veil={glass} veilAt={behind(b)}/></span></span>{/if}
    {/each}
  </div>
  <p class="hint" aria-hidden="true">{!widgets.length ? 'Point at a set to see it here.' : hidden ? 'Hidden on your desktop' : locked ? 'Locked in place' : 'Drag a widget to move it. The arrow keys work too.'}</p>
  <p id="map-keys" class="unseen">Drag a widget, or press the arrow keys to move it. Hold Shift for small steps, or Ctrl to go to the edge. Press Delete to remove it.</p>
</div>

<style>
  .frame {min-width:0;display:grid;justify-items:center}
  .map {position:relative;touch-action:none;user-select:none}
  .display {position:absolute;overflow:hidden;border-radius:10px;background:#08080a;box-shadow:0 0 0 1px var(--border-strong),0 14px 30px -20px #000a}
  .display::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .1);pointer-events:none}
  .paper {position:absolute;inset:0;background-size:cover;background-position:center}
  /* Where Sable's own surfaces are, so a widget is not put behind them. */
  .notch,.dock {position:absolute;left:50%;translate:-50% 0;background:#0b0b0ee0;box-shadow:0 0 0 .5px #ffffff38}
  .notch {top:0;width:calc(var(--u) * 250);height:calc(var(--u) * 34);border-radius:0 0 calc(var(--u) * 14) calc(var(--u) * 14)}
  .dock {bottom:calc(var(--u) * 8);width:min(60%,calc(var(--u) * 760));height:calc(var(--u) * 64);border-radius:calc(var(--u) * 20)}
  .name {position:absolute;left:8px;bottom:8px;max-width:calc(50% - 30px);padding:2px 7px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font:560 11px/16px var(--face-ui);color:#fff;background:#0c0c10d9;border-radius:var(--c-xs,5px)}
  .chosen .name {color:var(--action-ink);background:var(--action)}
  .stand {position:absolute;left:0;top:0;display:block;padding:0;background:none;border-radius:var(--r);cursor:grab;touch-action:none;transition:transform var(--tempo) var(--ease-out),width var(--tempo) var(--ease-out),height var(--tempo) var(--ease-out)}
  .stand:hover:not(:disabled) {background:none}
  /* A widget on a crowded map is still something a finger can find. */
  .stand::before {content:"";position:absolute;inset:min(0px,calc((100% - 24px) / 2))}
  .locked .stand,.hidden .stand {cursor:default}
  .pane {display:block;border-radius:var(--r);transition:scale var(--dur-std) var(--ease-out),filter var(--dur-std),opacity var(--dur-std)}
  .stand:hover .pane {box-shadow:0 0 0 1px #ffffff80}
  .picked .pane,.stand.picked:hover .pane {box-shadow:0 0 0 1.5px #000000b0,0 0 0 3.5px var(--map-ring,var(--live-2))}
  .stand:active:not(:disabled) {transform:none}
  .stand:focus-visible {outline:none}
  .stand:focus-visible .pane {outline:2px solid #fff;outline-offset:4px}
  .lifted {z-index:3;cursor:grabbing;transition:none}
  .lifted .pane {scale:1.05;filter:drop-shadow(0 8px 10px #0009)}
  .dragging .stand:not(.lifted) .pane {opacity:.75}
  .hidden .pane {opacity:.28}
  .ghost {pointer-events:none;z-index:2}
  .ghost .pane {opacity:.72;outline:1px dashed #fff;outline-offset:2px;animation:come var(--dur-std) var(--ease-out)}
  .guide {position:absolute;z-index:2;background:var(--live-2);pointer-events:none}
  @keyframes come {from {opacity:0;scale:.94}}
  /* On the way in each lands after the one before it. */
  .stand:not(.ghost) .pane {animation:come var(--tempo) var(--ease-out) backwards;animation-delay:calc(var(--i) * 28ms)}
  :global(.window.dither) .stand {transition-timing-function:steps(6)}
  :global(.window.dither) .stand:not(.ghost) .pane {animation-timing-function:steps(4)}
  :global(.window.still) .stand,:global(.window.still) .pane {transition:none;animation:none!important}
  .hint {margin:10px 0 0;font-size:12px;line-height:16px;color:var(--text-3)}
  .unseen {position:absolute;clip-path:inset(50%);width:1px;height:1px;margin:0;overflow:hidden}
  @media (forced-colors:active) {
    .display {outline:1px solid CanvasText}
    .pane {forced-color-adjust:none;outline:1px solid CanvasText}
    .picked .pane {outline:3px solid Highlight;outline-offset:1px}
    .stand:focus-visible .pane {outline:3px solid CanvasText;outline-offset:4px}
    .guide {background:Highlight}
  }
</style>
