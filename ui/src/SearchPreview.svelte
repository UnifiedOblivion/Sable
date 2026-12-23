<script lang="ts" module>
  /** The box Search is drawn in, with room for the preview pane. The stage scales it to fit. */
  export const W = 960
  /** `launcher.rs`: how wide the panel is without the pane, how tall it is, and how much of that
   *  are the field at its head and the commands at its foot. */
  export const NARROW = 700, TALL = 484
  const FIELD = 64, FOOT = 45, RADIUS = 24
  /** Whether a state of it stands with the preview pane open. */
  export const paned = (scene: string, prefs: Prefs) => scene === 'Preview' || prefs.preview_pane
</script>
<script lang="ts">
  /** Search as it opens, grows and makes room for the preview pane on the desktop. What stands on
   *  it is drawn by the shell's own code. The panel is drawn here, so that it can move. */
  import { untrack } from 'svelte'
  import Content from './Content.svelte'
  import Sheet from './Sheet.svelte'
  import { sway } from './motion'
  import { describe, drawn, type Drawn } from './drawn.svelte'
  import { settings } from './settings'
  import { motionRate, tiles, type Prefs, type Snapshot } from './shell'
  let { scene, snapshot, icons, look, visible, tall = TALL, calm = false }: {
    scene: string; snapshot: Snapshot; icons: Record<string, string>
    look: { style: string; light: boolean; glass: boolean; contrast?: boolean }
    visible: boolean
    /** How much of its height there is room for. A lower panel shows less of its list. */
    tall?: number
    calm?: boolean
  } = $props()
  const s = settings()
  const prefs = $derived(snapshot.preferences)
  let over = $state<number>()
  // The first apps of the Dock are the likeliest to be suggested.
  const shot = $derived({
    scene, over: scene === 'Rest' ? over : undefined,
    apps: tiles(snapshot.dock_pins).filter(p => icons[p.id]).slice(0, 7).map(p => ({ name: p.name, icon: icons[p.id], open: !!p.windows })),
    controls: scene === 'Rest' ? snapshot.controls.filter(c => c.status != null).map(c => [c.id, c.status]) : [],
  })
  const source = () => ({ text: describe(prefs, snapshot.weather, s.opaque), snapshot, opaque: s.opaque })
  const still = drawn(() => visible ? { search: shot } : undefined, source)
  // The light that says files are being looked through.
  const film = drawn(() => visible && scene === 'Files' && !calm ? { search: { ...shot, film: true } } : undefined, source)
  // The last picture stays until the next has come, and the panel with it.
  let shown = $state.raw<{ picture: Drawn; view: string }>()
  $effect(() => {
    const picture = film.now ?? still.now
    if (picture) shown = { picture, view: scene }
  })

  const goal = $derived.by(() => { const [w, h] = shown?.picture.size ?? [NARROW, FIELD]; return [w, Math.min(h, tall)] })
  let w = $state(NARROW), h = $state(FIELD)
  let vw = 0, vh = 0, raf = 0, last = 0
  // `Launcher::open_to_fit`, and the slide of the pane.
  function frame(at: number) {
    const dt = Math.min((at - last) / 1000, .05) * motionRate[prefs.animation_speed], [tw, th] = goal; last = at
    ;[w, vw] = sway(w, vw, tw, 24, .999, dt)
    ;[h, vh] = sway(h, vh, th, prefs.balanced_motion ? 38 : 25, prefs.balanced_motion ? .999 : .88, dt)
    if (Math.abs(w - tw) + Math.abs(h - th) < .1 && Math.abs(vw) + Math.abs(vh) < 1) { [w, h] = goal; vw = vh = raf = 0 } else raf = requestAnimationFrame(frame)
  }
  let started = false
  $effect(() => {
    void goal
    if (calm || !visible || !started) { cancelAnimationFrame(raf); [w, h] = goal; vw = vh = raf = 0; started = !!shown }
    else untrack(() => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } })
  })
  $effect(() => () => cancelAnimationFrame(raf))

  const left = $derived((W - w) / 2)
  const outline = $derived.by(() => {
    const r = RADIUS, a = `a${r} ${r} 0 0 1`
    return `M${left + r} 0h${w - 2 * r}${a} ${r} ${r}v${h - 2 * r}${a} ${-r} ${r}h${2 * r - w}${a} ${-r} ${-r}v${2 * r - h}${a} ${r} ${-r}Z`
  })
  /** The commands ride on the lower edge, and the list is uncovered down to them. */
  const list = $derived(Math.max(FIELD, h - FOOT)), full = $derived(shown?.picture.size?.[1] ?? FIELD)
  const cut = $derived(full - h > 1)
  const play = $derived(!calm && !!shown?.picture.strips?.length)
  function point(e: PointerEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect(), k = box.width / w
    const x = (e.clientX - box.left) / k, y = (e.clientY - box.top) / k
    const spot = Object.entries(shown?.picture.spots ?? {}).find(([, [l, t, bw, bh]]) => y < list && x >= l && x < l + bw && y >= t && y < t + bh)
    over = spot && +spot[0].slice(3)
  }
</script>

<div class="search" class:light={look.light} style="{look.style};width:{W}px;height:{h}px" role="img" aria-label="Search preview">
  <Sheet d={outline} w={W} {h} {look} box={[left, 0, w, h]}/>
  {#if shown}
    <div class="panel" role="presentation" style="left:{left}px;width:{w}px;height:{h}px" onpointermove={point} onpointerleave={() => over = undefined}>
      <div class:cut style:height="{list}px"><Content picture={shown.picture} view={shown.view} at="left:0;top:0" way="Fade" head={play ? 0 : FIELD} playing={play} flush/></div>
      {#if h > list}<div style="top:{list}px;height:{h - list}px"><Content picture={shown.picture} view={shown.view} at="left:0;top:{h - full - list}px" head={full}/></div>{/if}
    </div>
  {/if}
</div>

<style>
  .search {position:relative;flex:none}
  .panel {position:absolute;top:0;overflow:hidden;border-radius:24px}
  .panel div {position:absolute;left:0;top:0;width:100%;overflow:hidden}
  /* Rows go under the commands as they do in a longer list. */
  .cut {mask-image:linear-gradient(#000 calc(100% - 22px),#0002)}
</style>
