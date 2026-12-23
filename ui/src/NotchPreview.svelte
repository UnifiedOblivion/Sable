<script lang="ts" module>
  /** The box the Notch is drawn in. The stage scales it to fit. */
  export const W = 500, H = 266
  /** `body.rs`: how far the curve runs out along the edge of the screen, at rest and open. */
  export const SHOULDERS = { Tight: [4, 7], Natural: [8, 15], Broad: [14, 24] }
  const TABS = ['Hub', 'Shelf', 'Controls', 'Agents', 'Tray']
  const STYLES: Prefs['voice_cleanup_style'][] = ['Clean', 'Concise', 'Email', 'Code', 'Notes', 'Formal', 'Casual', 'Raw']
</script>
<script lang="ts">
  /** The Top Notch, opening and closing as it does on the desktop. What stands on it is drawn by
   *  the shell's own code. The body is drawn here, with the native outline, so that it can move:
   *  black hardware against the edge, and the sheet that comes out from under it. */
  import { untrack } from 'svelte'
  import Content from './Content.svelte'
  import Sheet from './Sheet.svelte'
  import { sway, wayOf } from './motion'
  import { describe, drawn, type Drawn } from './drawn.svelte'
  import { settings } from './settings'
  import { cornerRadius, hoverDelay, hubName, motionRate, type Prefs, type Snapshot } from './shell'
  let { mood, snapshot, icons, visible, look, hover = false, calm = false, beside = false, onchange }: {
    mood: string; snapshot: Snapshot; icons: Record<string, string>; visible: boolean
    look: { style: string; light: boolean; glass: boolean; contrast?: boolean }
    hover?: boolean; calm?: boolean
    /** It wears a second look, next to the desktop's own. */
    beside?: boolean
    onchange?: (patch: Partial<Prefs>) => void
  } = $props()
  const GAP = 6, HEAD = 38, FACE = 64
  const s = settings()
  const prefs = $derived(snapshot.preferences), player = $derived(snapshot.player?.title ? snapshot.player : undefined)
  let opened = $state(false), over = $state(false), turned = $state(false)
  let remembered = $state('Controls'), tab = $state('Controls')
  let hoverTimer: ReturnType<typeof setTimeout>
  const scene = $derived(['Agents', 'Hub', 'Expanded'].includes(mood) || opened && mood === 'Rest' ? 'Open' : mood === 'Searching Web' ? 'Searching' : mood)
  const resting = $derived(scene === 'Rest' || scene === 'Ears'), open = $derived(scene === 'Open')
  const voice = $derived(!resting && !open && scene !== 'Glance')
  $effect(() => {
    if (open) tab = mood === 'Agents' || mood === 'Hub' ? mood : prefs.default_expanded_tab === 'RememberLast' ? remembered : prefs.default_expanded_tab
    // The page about the favorites shows them first.
    turned = mood === 'Hub' && !!player && !prefs.hub_player_beside && !prefs.hub_prefer_shortcuts
  })
  const playing = $derived(prefs.hub_player_beside ? turned : prefs.hub_prefer_shortcuts === turned)
  function enter() {
    over = true
    if (prefs.notch_trigger === 'HoverAndClick') hoverTimer = setTimeout(() => opened = true, hoverDelay[prefs.hover_open_delay])
  }
  function leave() { clearTimeout(hoverTimer); over = false; opened = false }
  $effect(() => {
    void [prefs.notch_trigger, prefs.hover_open_delay, mood, visible]
    return () => leave()
  })
  // The timer that is due first. Its figures are a new picture each second, while it can be seen.
  const timer = $derived(prefs.notch_timer && resting ? snapshot.notebook?.filter(n => n.timer_ms && !n.done).sort((a, b) => a.due - b.due || a.id - b.id)[0] : undefined)
  let now = $state(Date.now())
  $effect(() => {
    if (!visible || !timer) return
    now = Date.now()
    const id = setInterval(() => now = Date.now(), 1000)
    return () => clearInterval(id)
  })
  const hub = $derived(open && tab === 'Hub')
  const shot = $derived({
    scene, tab: open ? TABS.indexOf(tab) : 0, turned: hub && turned, near: scene === 'Rest' && (over || hover) && prefs.notch_peek,
    player: resting || hub || scene === 'Glance' ? player : undefined,
    timer: timer && [Math.max(0, Math.ceil((timer.due - now) / 1000)), Math.round(timer.timer_ms! / 1000)],
    controls: open ? snapshot.controls.filter(c => c.status != null).map(c => [c.id, c.status]) : [],
    hub: hub ? prefs.hub_items : [], widgets: hub ? prefs.hub_widgets.map(k => [k, prefs.widget_faces?.[k] ?? 0]) : [],
    pins: hub ? prefs.hub_items.flatMap(i => 'Pin' in i ? [{ id: i.Pin, name: hubName(i, snapshot), icon: icons[i.Pin] ?? null }] : []) : [],
  })
  const source = () => ({ text: describe(prefs, snapshot.weather, s.opaque), snapshot, opaque: s.opaque, beside })
  const still = drawn(() => visible ? { notch: shot } : undefined, source)
  const film = drawn(() => visible && voice && !calm ? { notch: { ...shot, film: true } } : undefined, source)
  // The last picture stays until the next has come, and the body with it.
  let shown = $state.raw<{ picture: Drawn; view: string; open: boolean; voice: boolean }>()
  $effect(() => {
    const picture = film.now ?? still.now
    if (picture) shown = { picture, view: [scene, open && tab, turned].join(), open, voice }
  })

  const goal = $derived.by(() => {
    const [w, h] = shown?.picture.size ?? [prefs.notch_width, 24]
    return [w, h, shown?.open ? HEAD : shown?.voice ? Math.min(h, FACE) : h, prefs.notch_style === 'HardwareNotch' ? 0 : 1]
  })
  let w = $state(112), h = $state(24), bar = $state(24), float = $state(0)
  let vw = 0, vh = 0, raf = 0, last = 0, lead = 1
  // Width leads as it opens and height leads as it closes. The one that follows is held softly to
  // begin with. `Island::grow`.
  function frame(at: number) {
    const dt = Math.min((at - last) / 1000, .05) * motionRate[prefs.animation_speed] * prefs.notch_response / 100; last = at
    const [tw, th, tb, tf] = goal, grow = w < tw, give = prefs.balanced_motion ? 0 : prefs.notch_elasticity / 100
    lead = Math.min(1, lead + dt)
    const q = Math.min(1, lead / .15), hold = .5 + .5 * q * q * (3 - 2 * q)
    ;[w, vw] = sway(w, vw, tw, grow ? 20 : 17 * hold, prefs.balanced_motion ? .999 : .94 - .31 * give, dt)
    ;[h, vh] = sway(h, vh, th, grow ? 18.5 * hold : 17, prefs.balanced_motion ? .999 : .97 - .2 * give, dt)
    bar = tb + (bar - tb) * Math.exp(-20 * dt)
    float = tf + (float - tf) * Math.exp(-15 * dt)
    const calmed = Math.abs(w - tw) < .05 && Math.abs(h - th) < .05 && Math.abs(vw) < .5 && Math.abs(vh) < .5 && Math.abs(float - tf) < .004 && Math.abs(bar - tb) < .05
    if (calmed) { [w, h, bar, float] = goal; vw = vh = raf = 0 } else raf = requestAnimationFrame(frame)
  }
  let started = false
  $effect(() => {
    void goal
    if (calm || !visible || !started) { cancelAnimationFrame(raf); [w, h, bar, float] = goal; vw = vh = raf = 0; started = !!shown }
    else untrack(() => { if (Math.abs(w - goal[0]) > 24) lead = 0; if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } })
  })
  $effect(() => () => cancelAnimationFrame(raf))

  /** `body.rs`: the outline at a size, with lower corners of `b`. */
  function cut(w: number, h: number, b: number, shoulder: number, sag = 0) {
    const f = float, l = 250 - w / 2, r = 250 + w / 2, top = f * GAP, bottom = top + h
    const e = Math.max(b - h, Math.min(h - b, shoulder * Math.max(0, 1 - 2 * f) - b * Math.max(0, 2 * f - 1)))
    const [k, j] = e >= 0 ? [.36, .27] : [.4, .4], rise = Math.abs(e)
    const reach = Math.max(b, Math.min(1.528 * b, h - rise, w / 2)), near = reach * (2.343 * b / Math.max(.01, reach) - 1) / 3
    const low = bottom + sag, run = (250 - l - reach) * .45, n = (...v: number[]) => v.map(x => x.toFixed(2)).join(' ')
    return `M${n(l - e, top)}L${n(r + e, top)}C${n(r + e * k, top, r, top + rise * j, r, top + rise)}L${n(r, bottom - reach)}C${n(r, bottom - near, r - near, bottom, r - reach, bottom)}`
      + `C${n(r - reach - run, bottom, 250 + run, low, 250, low)}C${n(250 - run, low, l + reach + run, bottom, l + reach, bottom)}C${n(l + near, bottom, l, bottom - near, l, bottom - reach)}`
      + `L${n(l, top + rise)}C${n(l, top + rise * j, l - e * k, top, l - e, top)}Z`
  }
  const corner = $derived.by(() => { const docked = Math.min(28, Math.max(h * .36, Math.min(h * .5, 8))); return Math.min(docked + (Math.min(h * .5, 28) - docked) * float, w / 2) })
  const shoulder = $derived.by(() => { const [rest, wide] = SHOULDERS[prefs.notch_shoulder]; return rest + (wide - rest) * Math.max(0, Math.min(1, (h - 24) / 80)) })
  const outline = $derived(cut(w, h, corner, shoulder, prefs.balanced_motion ? 0 : Math.max(-3.5, Math.min(5.5, vh * .0075 * prefs.notch_elasticity / 100))))
  /** How far the sheet has come out from under the hardware. */
  const out = $derived(Math.max(0, Math.min(1, (h - Math.min(bar, h)) / 24)))
  const black = $derived(!out ? outline : look.light ? cut(w, bar, Math.min(bar / 2, corner + (16 - corner) * out), shoulder) : outline)
  const top = $derived(GAP * float)
  const uid = $props.id()
  const box = ([x, y, bw, bh]: number[]) => `left:${x + 250 - goal[0] / 2}px;top:${y + top}px;width:${bw}px;height:${bh}px`
  const spots = $derived(shown?.open ? shown.picture.spots ?? {} : {})
  const local = $derived(prefs.voice_mode === 'Local'), next = $derived(STYLES[(STYLES.indexOf(prefs.voice_cleanup_style) + 1) % STYLES.length])
</script>

<div class="native" class:light={look.light} style="{look.style};width:{W}px;height:{H}px;--tab:{cornerRadius(prefs.corner_style, 27)}px" role="group" aria-label="Notch preview, {mood}" onpointerleave={leave}>
  {#if out}<Sheet d={outline} w={W} h={H} {look} box={[250 - w / 2, top, w, h]} lift={18 * (1 - float)}/>{/if}
  <svg viewBox="0 0 {W} {H}" aria-hidden="true">
    <linearGradient id="{uid}fall" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1={top + bar * .62} y2={top + bar + 34}>
      <stop/><stop offset=".36" stop-opacity=".72"/><stop offset=".7" stop-opacity=".22"/><stop offset="1" stop-opacity="0"/>
    </linearGradient>
    <path d={black} class:loose={float > 0 && !out} fill={out && !look.light ? `url(#${uid}fall)` : '#000'}/>
    {#if look.contrast}<path d={outline} class="frame"/>{/if}
  </svg>
  {#if shown}
    <div class="content" style:clip-path="path('{outline}')"><Content picture={shown.picture} view={shown.view} at="left:{250 - shown.picture.size![0] / 2}px;top:{top}px" way={wayOf(prefs)} head={shown.open ? HEAD : 0} playing={!calm}/></div>
  {/if}
  {#if resting}
    <button class="rest" aria-label="Open Notch preview" style="left:{250 - w / 2}px;top:{top}px;width:{w}px;height:{h}px" onpointerenter={enter} onpointerleave={() => { clearTimeout(hoverTimer); over = false }} onclick={() => opened = true}></button>
  {/if}
  {#each TABS as title, i}
    {@const spot = spots['tab' + i]}
    {#if spot}<button aria-label={title} {title} aria-pressed={tab === title} style={box(spot)} onclick={() => { tab = title; remembered = title }}></button>{/if}
  {/each}
  {#if spots.turn}<button aria-label={playing ? 'Show favorites' : 'Show the full player'} style={box(spots.turn)} onclick={() => turned = !turned}></button>{/if}
  {#if onchange && spots.engine}<button aria-label={local ? 'Local, switch to Cloud' : 'Cloud, switch to Local'} title={local ? 'Switch to Cloud' : 'Switch to Local'} style={box(spots.engine)} onclick={() => onchange({ voice_mode: local ? 'Cloud' : 'Local' })}></button>{/if}
  {#if onchange && spots.style}<button aria-label="Next writing style, {next}" title="Next writing style" style={box(spots.style)} onclick={() => onchange({ voice_cleanup_style: next })}></button>{/if}
</div>

<style>
  .native {position:relative;flex:none}
  svg,.content {position:absolute;inset:0;overflow:visible;pointer-events:none}
  .loose {filter:drop-shadow(0 4px 7px #0007)}
  .frame {fill:none;stroke:#ffffffa6}
  .light .frame {stroke:#000000b3}
  button {position:absolute;padding:0;border-radius:var(--tab)}
  button:hover:not(:disabled) {background:#ffffff14}
  .rest:hover:not(:disabled) {background:none}
</style>
