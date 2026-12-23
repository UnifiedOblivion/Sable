<script lang="ts">
  /** The seven animation speeds as seven lines through the same movement, drawn with the spring
   *  the desktop opens its panels on. Point at a line to watch it and click to choose it. The
   *  names below hold the same choice for the keyboard, so the drawing stays out of the tab order. */
  import Segmented from './Segmented.svelte'
  import { settings } from './settings'
  import { motionRate, type Prefs } from './shell'
  type Speed = Prefs['animation_speed']
  const s = settings()
  const names = Object.keys(motionRate) as Speed[]
  const H = 172, TOP = 44, FLOOR = 134, LEFT = 18, SPAN = .5, RATE = 19, ZETA = .94
  let w = $state(640), aimed = $state<Speed | null>(null)
  const chosen = $derived(s.prefs.animation_speed)
  const shown = $derived(aimed ?? chosen)
  const plotted = $derived(Math.max(200, w - LEFT - 92))
  /** render::Spring::sway from rest, `t` seconds in. */
  function sway(t: number) {
    const wd = RATE * Math.sqrt(1 - ZETA * ZETA), e = Math.exp(-ZETA * RATE * t)
    return 1 - e * (Math.cos(wd * t) + ZETA * RATE / wd * Math.sin(wd * t))
  }
  // Within a hundredth of open, at the designed pace.
  const settle = (() => { let t = .6; while (t > 0 && Math.abs(sway(t) - 1) < .01) t -= .001; return t })()
  const time = (name: Speed) => Math.round(settle / motionRate[name] * 1000)
  const at = (name: Speed, t: number) => FLOOR - sway(t * motionRate[name]) * (FLOOR - TOP)
  const line = (name: Speed) => Array.from({ length: 97 }, (_, i) => (i ? 'L' : 'M') + (LEFT + i / 96 * plotted).toFixed(1) + ' ' + at(name, i / 96 * SPAN).toFixed(1)).join('')

  // The light runs along the line once, and the tile beside it rises with it.
  let t = $state(SPAN), frame = 0, wait = 0, first = true
  function play() {
    cancelAnimationFrame(frame)
    if (s.still) { t = SPAN; return }
    const began = performance.now()
    const tick = (now: number) => {
      t = Math.min(SPAN, Math.max(0, now - began) / 1000)
      if (t < SPAN) frame = requestAnimationFrame(tick)
    }
    frame = requestAnimationFrame(tick)
  }
  $effect(() => {
    void shown
    if (first) { first = false; return }
    clearTimeout(wait)
    wait = window.setTimeout(play, 90)
  })
  $effect(() => () => { cancelAnimationFrame(frame); clearTimeout(wait) })

  function nearest(e: PointerEvent | MouseEvent): Speed | null {
    // The plot is drawn in its own pixels. Text size may show them larger or smaller.
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect(), k = w / box.width
    const x = ((e.clientX - box.left) * k - LEFT) / plotted * SPAN, y = (e.clientY - box.top) * k
    if (x < .02 || x > SPAN || y < TOP - 16 || y > FLOOR + 10) return null
    return names.reduce((best, name) => Math.abs(at(name, x) - y) < Math.abs(at(best, x) - y) ? name : best)
  }
  const height = $derived(at(shown, t))
</script>

<div class="pace" id="s-animation_speed" class:found={s.found === 'animation_speed'}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="plot" class:aimed={!!aimed} role="presentation" bind:clientWidth={w} onpointermove={e => aimed = nearest(e)} onpointerleave={() => aimed = null}
    onclick={e => { const to = nearest(e); if (to) s.change({ animation_speed: to }) }}>
    <svg width={w} height={H} aria-hidden="true">
      <defs><linearGradient id="pace-fill" x2="0" y2="1"><stop stop-color="var(--live)" stop-opacity=".3"/><stop offset="1" stop-color="var(--live)" stop-opacity="0"/></linearGradient>
        <pattern id="pace-dots" width="4" height="4" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r="1.1" fill="var(--live)"/></pattern></defs>
      {#each Array(6) as _, i}<path class="grid" d="M{LEFT + i / 5 * plotted} {TOP - 14}V{FLOOR}"/>{/each}
      <path class="goal" d="M{LEFT} {TOP}H{w - LEFT}"/><path class="grid" d="M{LEFT} {FLOOR}H{w - LEFT}"/>
      <path class="area" d="{line(shown)}L{LEFT + plotted} {FLOOR}L{LEFT} {FLOOR}Z"/>
      {#each names as name}<path class="ghost" class:chosen={name === chosen} d={line(name)}/>{/each}
      <path class="lit" d={line(shown)}/>
      {#if t < SPAN}<path class="thread" d="M{LEFT + t / SPAN * plotted} {height}H{w - 58}"/><circle class="spark" cx={LEFT + t / SPAN * plotted} cy={height} r="4.5"/>{/if}
      <text x={LEFT} y={H - 14}>0</text><text x={LEFT + plotted} y={H - 14} text-anchor="end">{SPAN * 1000} ms</text>
      <text x={LEFT} y={TOP - 24} class="read"><tspan class="name">{shown}</tspan><tspan dx="10">{motionRate[shown]}× · settles in {time(shown)} ms</tspan></text>
    </svg>
    <i class="tile" aria-hidden="true" style:translate="0 {height - 17}px"></i>
  </div>
  <div class="names"><Segmented label="Animation speed" value={chosen} onchange={v => s.change({ animation_speed: v })} options={names.map(value => ({ value, label: value }))}/></div>
</div>

<style>
  .plot {position:relative;height:172px;background:var(--instrument,transparent)}
  .aimed {cursor:pointer}
  svg {display:block}
  path {fill:none;stroke-width:1}
  .grid {stroke:var(--border-subtle)}
  .goal {stroke:var(--border-strong);stroke-dasharray:2 4}
  .area {fill:url(#pace-fill);stroke:none}
  :global(.dither) .area {fill:url(#pace-dots);opacity:.42}
  :global(.focus) .area {display:none}
  .ghost {stroke:var(--text-3);stroke-opacity:.34;stroke-width:1.1}
  .ghost.chosen {stroke:var(--live-2);stroke-opacity:.62}
  .lit {stroke:var(--live-2);stroke-width:2.2;stroke-linejoin:round}
  .thread {stroke:var(--live-2);stroke-opacity:.5;stroke-dasharray:1.5 4}
  .spark {fill:var(--text);stroke:var(--live-2);stroke-width:2.5}
  text {fill:var(--text-3);font:500 10.5px var(--face-mono)}
  .read {fill:var(--text-2);font-size:11.5px}
  .name {fill:var(--text);font:600 13px var(--face-ui)}
  .tile {position:absolute;right:22px;top:0;width:34px;height:34px;border-radius:var(--c-lg);background:linear-gradient(155deg,var(--live-2),var(--live));
    box-shadow:inset 0 .75px 0 rgb(255 255 255 / .5),0 7px 14px -7px rgb(0 0 0 / .6)}
  :global(.focus) .tile {background:var(--bg-raised);box-shadow:inset 0 0 0 1px var(--border-strong)}
  .names {padding:0 var(--row-x) 13px}
  .names :global(.seg) {display:flex}
  .names :global(.seg button) {flex:1}
</style>
