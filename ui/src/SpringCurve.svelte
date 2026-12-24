<script lang="ts">
  /** How the Notch opens and closes, as a line over time. It is worked out with the Notch's own
   *  spring, so the overshoot drawn is the overshoot seen. Drag across to change the pace and up
   *  to add bounce. A small Notch plays each change once. The sliders below hold the same values,
   *  so the drawing stays out of the tab order. */
  import { sway } from './motion'
  import { settings } from './settings'
  import { motionRate } from './shell'
  const s = settings()
  const prefs = $derived(s.prefs)
  const H = 148, TOP = 40, FLOOR = 116, SPAN = .62
  let w = $state(600), held = $state(false), from = { x: 0, y: 0, response: 0, bounce: 0 }
  const plotted = $derived(Math.max(200, w - 214))
  const bounce = $derived(prefs.balanced_motion ? 0 : prefs.notch_elasticity)
  const pace = $derived((motionRate[prefs.animation_speed] ?? 1) * prefs.notch_response / 100)
  /** How far the width and the height have come, step by step. The height is held softly to begin
   *  with, so it follows. `Island::grow`. */
  const STEP = .004
  const run = $derived.by(() => {
    const [across, down] = prefs.balanced_motion ? [.999, .999] : [.94 - .0031 * bounce, .97 - .002 * bounce], dt = STEP * pace
    const w = [0], h = [0]
    for (let i = 1, vw = 0, vh = 0; i <= SPAN * 2 / STEP; i++) {
      const q = Math.min(1, i * dt / .15), hold = .5 + .5 * q * q * (3 - 2 * q)
      ;[w[i], vw] = sway(w[i - 1], vw, 1, 20, across, dt)
      ;[h[i], vh] = sway(h[i - 1], vh, 1, 18.5 * hold, down, dt)
    }
    return { w, h }
  })
  const at = (list: number[], t: number) => list[Math.min(list.length - 1, Math.round(t / STEP))]
  const width = (t: number) => at(run.w, t), height = (t: number) => at(run.h, t)
  // Overshoot is small, so the part past the resting line is drawn four times as tall.
  const y = (v: number) => FLOOR - (v > 1 ? 1 + (v - 1) * 4 : v) * (FLOOR - TOP)
  const line = (f: (t: number) => number) => Array.from({ length: 121 }, (_, i) => (i ? 'L' : 'M') + (18 + i / 120 * plotted).toFixed(1) + ' ' + y(f(i / 120 * SPAN)).toFixed(1)).join('')
  const settled = $derived.by(() => { for (let t = SPAN * 2; t > 0; t -= .004) if (Math.abs(width(t) - 1) > .01) return Math.round((t + .004) * 1000); return 0 })
  const peak = $derived.by(() => { let most = 1; for (let t = 0; t < SPAN; t += .004) most = Math.max(most, width(t)); return (most - 1) * 100 })

  // The small Notch. It opens, waits and closes, then nothing runs.
  let open = $state(0), tall = $state(0), frame = 0
  function play() {
    cancelAnimationFrame(frame)
    if (s.still) { open = tall = 0; return }
    const began = performance.now()
    const tick = (now: number) => {
      const t = (now - began) / 1000, hold = SPAN + .35
      const back = Math.max(0, t - hold)
      open = back ? 1 - height(back) : width(t); tall = back ? 1 - width(back) : height(t)
      if (t < hold + SPAN) frame = requestAnimationFrame(tick); else open = tall = 0
    }
    frame = requestAnimationFrame(tick)
  }
  let wait = 0, first = true
  $effect(() => {
    void [bounce, pace]
    if (first) { first = false; return }
    clearTimeout(wait)
    wait = window.setTimeout(play, 160)
  })
  $effect(() => () => { cancelAnimationFrame(frame); clearTimeout(wait) })
  function grab(e: PointerEvent) {
    if (e.button) return
    e.preventDefault()
    held = true
    from = { x: e.clientX, y: e.clientY, response: prefs.notch_response, bounce: prefs.notch_elasticity }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }
  function drag(e: PointerEvent) {
    if (!held) return
    const five = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, Math.round(v / 5) * 5))
    const notch_response = five(from.response - (e.clientX - from.x) * .32, 55, 170), notch_elasticity = five(from.bounce - (e.clientY - from.y) * .8, 0, 100)
    if (notch_response !== prefs.notch_response || notch_elasticity !== prefs.notch_elasticity) s.change({ notch_response, notch_elasticity })
  }
  const nw = $derived(58 + 74 * open), nh = $derived(9 + 42 * tall)
</script>

<div class="spring" class:held role="presentation" bind:clientWidth={w} onpointerdown={grab} onpointermove={drag} onpointerup={() => held = false} onpointercancel={() => held = false}>
  <svg width={w} height={H} aria-hidden="true">
    <defs><linearGradient id="spring-fill" x2="0" y2="1"><stop stop-color="var(--live)" stop-opacity=".34"/><stop offset="1" stop-color="var(--live)" stop-opacity="0"/></linearGradient>
      <pattern id="spring-dots" width="4" height="4" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r="1.1" fill="var(--live)"/></pattern></defs>
    {#each Array(7) as _, i}<path class="grid" d="M{18 + i / 6 * plotted} {TOP - 18}V{FLOOR}"/>{/each}
    <path class="goal" d="M18 {TOP}H{18 + plotted}"/><path class="grid" d="M18 {FLOOR}H{18 + plotted}"/>
    <path class="area" d="{line(width)}L{18 + plotted} {FLOOR}L18 {FLOOR}Z"/>
    <path class="tall" d={line(height)}/><path class="wide" d={line(width)}/>
    <text x="18" y={H - 10}>0</text><text x={18 + plotted} y={H - 10} text-anchor="end">{Math.round(SPAN * 1000)} ms</text>
    <text x={18 + plotted} y={TOP - 25} text-anchor="end" class="read">Settles in {settled} ms{peak > .4 ? ' · ' + peak.toFixed(1) + '% past open' : ' · no overshoot'}</text>
  </svg>
  <div class="demo" aria-hidden="true"><i style:width="{nw}px" style:height="{nh}px"></i></div>
</div>

<style>
  .spring {position:relative;height:148px;cursor:move;touch-action:none;background:var(--instrument,transparent)}
  .held {cursor:grabbing}
  svg {display:block}
  path {fill:none;stroke-width:1}
  .grid {stroke:var(--border-subtle)}
  .goal {stroke:var(--border-strong);stroke-dasharray:2 4}
  .area {fill:url(#spring-fill);stroke:none}
  :global(.dither) .area {fill:url(#spring-dots);opacity:.5}
  :global(.focus) .area {display:none}
  .wide {stroke:var(--live-2);stroke-width:2.2;stroke-linejoin:round}
  .tall {stroke:var(--text-3);stroke-width:1.2;stroke-dasharray:3 3}
  text {fill:var(--text-3);font:500 10.5px var(--face-mono)}
  .read {fill:var(--text-2)}
  .demo {position:absolute;right:22px;top:22px;width:150px;height:98px;overflow:hidden;border-radius:var(--c-lg);border:1px solid var(--border);
    background:radial-gradient(120% 90% at 50% 120%,rgb(var(--live-rgb) / .22),transparent 70%),var(--bg-well)}
  .demo i {position:absolute;top:0;left:50%;translate:-50% 0;border-radius:0 0 11px 11px;background:#050506;box-shadow:inset 0 0 0 1px #ffffff26,0 5px 12px -5px #000}
</style>
