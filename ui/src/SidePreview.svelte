<script lang="ts" module>
  /** What each view of the Side Notch is for, and the glyph on its tab. */
  export const VIEWS = [
    ['Live', 'agents', 'Agents and timers at work, with what each is doing. Answer one that waits, or stop a timer, without leaving the panel.'],
    ['Ask', 'reply', 'Your latest questions with their answers, and a field to ask the next one. Only saved exchanges appear.'],
    ['Notes', 'memo', 'Reminders that are due next, then your newest notes. Write a new one at the bottom.'],
    ['Tools', 'grid', 'Search, the Shelf, dictation history, memory and voice settings, and a timer in one click.'],
  ] as const

  /** `side/figure.rs`: how far the shoulders run along the edge, closed and open. */
  const SHOULDERS = { Tight: [4, 7], Natural: [9, 14], Broad: [15, 22] }
  /** A body that grows out of the screen edge. Two concave shoulders of `shoulder` lead into it, and
   *  `belly` bows its far side while it is on its way. */
  function figure(y: number, w: number, h: number, corner: number, shoulder: number, belly: number, mirror?: number) {
    const r = Math.max(1, Math.min(corner, w - 2, h / 2)), s = Math.max(0, Math.min(shoulder, w - r))
    const far = w, foot = y + h, reach = Math.max(r, Math.min(1.528 * r, w - s, h / 2)), near = reach * (2.343 * r / reach - 1) / 3
    const mid = y + h / 2, out = far + belly, run = (h / 2 - reach) * .45
    const at = (x: number, y: number) => `${(mirror === undefined ? x : mirror - x).toFixed(2)} ${y.toFixed(2)}`
    return `M${at(0, y - s)}C${at(0, y - s * .36)} ${at(s * .27, y)} ${at(s, y)}L${at(far - reach, y)}C${at(far - near, y)} ${at(far, y + near)} ${at(far, y + reach)}`
      + `C${at(far, y + reach + run)} ${at(out, mid - run)} ${at(out, mid)}C${at(out, mid + run)} ${at(far, foot - reach - run)} ${at(far, foot - reach)}`
      + `C${at(far, foot - near)} ${at(far - near, foot)} ${at(far - reach, foot)}L${at(s, foot)}C${at(s * .27, foot)} ${at(0, foot + s * .36)} ${at(0, foot + s)}Z`
  }
</script>
<script lang="ts">
  /** The Side Notch at the edge of a screen. What is on it is drawn by the shell's own code, with
   *  sample work in it. The body is drawn here, so that the tab can be pulled out into the panel
   *  as `side.rs` pulls it: width first. */
  import { untrack } from 'svelte'
  import Content from './Content.svelte'
  import Sheet from './Sheet.svelte'
  import { coming, sway, wayOf } from './motion'
  import { drawn, type Drawn } from './drawn.svelte'
  import { settings } from './settings'
  import { motionRate, sideScale, type Prefs, type Snapshot, type sheet } from './shell'
  let { prefs, snapshot, look, scene, width, height, calm, real = false }: {
    prefs: Prefs; snapshot: Snapshot; look: ReturnType<typeof sheet>; scene: string; width: number; height: number; calm: boolean
    /** As large as it is on the desktop, where the stage has the room. */
    real?: boolean
  } = $props()
  const SPARE = 34, TAB = 14, RAIL = 28, HEAD = 52
  /** How tall the panel gets with all of the samples in it, and with the few of a small stage. */
  const TALLEST = 440, FEW = 332
  const s = settings()

  const right = $derived(prefs.side_notch_edge === 'Right')
  const view = $derived(prefs.side_notch ? VIEWS.find(([v]) => v === scene)?.[0] ?? null : null)
  const source = () => ({ text: s.look, snapshot, opaque: s.opaque })
  const rail = drawn(() => ({ side: { view: null, few: !real } }), source)
  const page = drawn(() => view ? { side: { view, few: !real } } : undefined, source)
  // A picture stays until the next one has come, and the panel opens with the first.
  let tab = $state.raw<Drawn>(), panel = $state.raw<{ picture: Drawn; view: string }>()
  $effect(() => { if (rail.now) tab = rail.now })
  $effect(() => { if (page.now && view) panel = { picture: page.now, view } })
  const open = $derived(!!view && !!panel)
  // The sizes the body is on its way to: the tab's and the panel's.
  const [narrow, low] = $derived(tab?.size ?? [TAB, 48]), [wide, deep] = $derived(panel?.picture.size ?? [prefs.side_notch_width, FEW])

  // As large as the screen allows, and still larger or smaller by the scale that is set.
  const k = $derived(Math.min((height - 20) / ((real ? TALLEST : FEW) + 16), (width - 24) / (prefs.side_notch_width + SPARE), real ? sideScale[prefs.side_notch_scale] : .62 * Math.sqrt(sideScale[prefs.side_notch_scale])))
  const room = $derived(height / k), W = $derived(prefs.side_notch_width + SPARE)
  const middle = $derived(16 + (room - 32 - low) * prefs.side_notch_place + low / 2)

  // Width leads and height follows, each on a spring of its own. `Side::move_body`.
  let g = $state(0), u = $state(0), gv = $state(0), depth = $state(FEW)
  let uv = 0, raf = 0, last = 0, lead = 1, was = false
  $effect(() => {
    const to = open ? 1 : 0, tall = deep
    if (calm) { cancelAnimationFrame(raf); g = u = to; depth = tall; gv = uv = 0; was = open; return }
    if (was !== open) { was = open; lead = 0 }
    const zeta = prefs.balanced_motion ? .999 : .84, rate = motionRate[prefs.animation_speed]
    last = performance.now()
    const tick = (now: number) => {
      const dt = Math.min((now - last) / 1000, .04) * rate; last = now
      lead = Math.min(1, lead + dt)
      const q = Math.min(1, lead / .14), hold = .5 + .5 * q * q * (3 - 2 * q)
      ;[g, gv] = sway(g, gv, to, to ? 23 : 20 * hold, zeta, dt)
      ;[u, uv] = sway(u, uv, to, to ? 20 * hold : 24, zeta, dt)
      // A shut panel takes its height before it opens.
      depth = u < .02 ? tall : tall + (depth - tall) * Math.exp(-24 * dt)
      if (Math.abs(g - to) + Math.abs(u - to) < .002 && Math.abs(gv) + Math.abs(uv) < .02 && Math.abs(depth - tall) < .1) { g = u = to; depth = tall; gv = uv = 0 } else raf = requestAnimationFrame(tick)
    }
    untrack(() => { cancelAnimationFrame(raf); raf = requestAnimationFrame(tick) })
    return () => cancelAnimationFrame(raf)
  })
  const mix = (a: number, b: number, t: number) => a + (b - a) * t
  const ease = (a: number, b: number, x: number) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t) }
  const span = $derived(Math.max(0, Math.min(1, g)))
  const h = $derived(mix(low, depth, u)), w = $derived(mix(narrow, wide, g))
  // The panel hangs about the middle of the tab, and stays on the screen.
  const y = $derived(mix(middle - low / 2, Math.max(15, Math.min(room - 15 - depth, middle - depth / 2)), u))
  const shoulders = $derived(SHOULDERS[prefs.notch_shoulder])
  const body = $derived(figure(y, w, h, mix(narrow > TAB ? 12 : 7, 20, span), Math.min(mix(shoulders[0], shoulders[1], span), y, room - y - h), prefs.balanced_motion ? 0 : Math.max(-3.5, Math.min(5, gv * wide * .0035)), right ? W : undefined))
  /** It is true black where it leaves the display, and its own material further out. */
  const root = $derived(look.contrast ? undefined : look.light ? { reach: 7, stops: [[0, .9], [.25, .34], [1, 0]] } : { reach: mix(RAIL, 72, span), stops: [[0, 1], [.3, 1 - .12 * span], [1, .72 * (1 - span)]] })
  const uid = $props.id(), edge = $derived(right ? W : 0)
  // The words come up once the body has room for them, in the way one view becomes the next.
  const way = $derived(wayOf(prefs)), clear = $derived(ease(.12, .9, Math.min(g, u)))
  const seen = $derived(clear < 1 ? coming(way, clear) : {})
  const side = $derived(right ? 'right' : 'left')
  // On the way the signs leave the tab for their rows, or come back. `Side::carry`. Each is cut out
  // of the picture of the tab, and is left out of both pictures until it has arrived.
  const FOOT = 40
  const signs = $derived.by(() => {
    const from = tab?.spots, to = panel?.view === 'Live' && panel.picture.spots
    if (calm || g <= 0 || g >= 1 || !from || !to) return []
    const t = ease(0, .8, g), down = ease(0, .62, u), foot = y + h - FOOT * clear
    const out = right ? W - narrow : 0, row = right ? W - w : 0, top = middle - low / 2
    return Object.keys(to).filter(name => from[name]).map(name => {
      const [a, b, small] = from[name], [c, d, large] = to[name]
      const cy = mix(top + b + small / 2, y + d + large / 2, down)
      return {
        a, b, small, cx: mix(out + a + small / 2, row + c + large / 2, t), cy, grow: mix(1, large / small, t),
        // One the body has no room for yet comes up as it gets there.
        part: Math.max(0, Math.min(1, mix(1, (foot - cy) / 22, down))),
        left: [out + a, top + b, small], taken: [row + c, y + d, large],
      }
    })
  })
  const without = (holes: number[][]) => holes.length ? `path(evenodd, "M0 0H${W}V${room}H0Z${holes.map(([x, y, s]) => `M${x} ${y}h${s}v${s}h${-s}Z`).join('')}")` : undefined
</script>

<div class="edge" class:right class:off={!prefs.side_notch} style="{look.style};width:{W}px;height:{room}px;transform:scale({k})" aria-hidden="true">
  <Sheet d={body} w={W} h={room} {look} box={[right ? W - w : 0, y, w, h]}/>
  {#if root}
    <svg viewBox="0 0 {W} {room}">
      <linearGradient id="{uid}root" gradientUnits="userSpaceOnUse" x1={edge} x2={right ? W - root.reach : root.reach} y1="0" y2="0">
        {#each root.stops as [offset, strength]}<stop {offset} stop-opacity={strength}/>{/each}
      </linearGradient>
      <path d={body} fill="url(#{uid}root)"/>
    </svg>
  {/if}
  <div class="content" style:clip-path="path('{body}')">
    {#if tab && g < .35}<div class="layer" style:opacity={1 - ease(0, .35, g)} style:clip-path={without(signs.map(s => s.left))}><Content picture={tab} view="tab" {way} at="{side}:0;top:{middle - low / 2}px"/></div>{/if}
    {#if panel && clear > 0}<div class="layer" style:opacity={seen.opacity as number} style:filter={seen.filter as string} style:mask={seen.mask as string} style:clip-path={without(signs.map(s => s.taken))}><Content picture={panel.picture} view={panel.view} {way} head={HEAD} at="{right ? `left:${W - w}px` : 'left:0'};top:{y}px"/></div>{/if}
    {#each signs as { a, b, small, cx, cy, grow, part }}
      <i style="left:{cx - small / 2}px;top:{cy - small / 2}px;width:{small}px;height:{small}px;transform:scale({grow});opacity:{part}"><img src={tab!.url} alt="" style="left:{-a}px;top:{-b}px;width:{narrow}px"/></i>
    {/each}
  </div>
</div>

<style>
  .edge {position:absolute;left:0;top:0;pointer-events:none;transform-origin:0 0;transition:opacity var(--dur-panel)}
  .edge.right {left:auto;right:0;transform-origin:100% 0}
  .off {opacity:.32}
  svg,.content,.layer {position:absolute;inset:0;overflow:visible;pointer-events:none}
  i {position:absolute;overflow:hidden}
  i img {position:absolute;max-width:none}
</style>
