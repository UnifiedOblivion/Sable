<script lang="ts" module>
  /** The box the Dock is drawn in. The stage scales it to fit. */
  export const W = 748, H = 204
</script>
<script lang="ts">
  /** The Dock, drawn from the same numbers as the native one: icon size, spacing, the raised
   *  cosine wave and its reach, the three-arc launch hop, the return time and the three shapes,
   *  with the real icons of the pinned apps. It moves only while the pointer is over it, a state
   *  chip is playing, or a setting is easing to a new value. */
  import Sheet from './Sheet.svelte'
  import { paths } from './Icon.svelte'
  import Optic from './Optic.svelte'
  import { motionRate, dockTools, temperature, type Weather } from './shell'
  import type { Pin, Prefs } from './shell'
  type Skin = { style: string; light: boolean; glass: boolean }
  let { prefs, pins, weather, icons, look, tip, time, scene = 'Rest', calm = false }: {
    prefs: Prefs; pins: Pin[]; weather: Weather | null; icons: Record<string, string>; look: Skin; tip: Skin
    time: string; scene?: string; calm?: boolean
  } = $props()

  const BASE = 152, FLOOR = 172, WEATHER = 83
  const SIZE: Record<string, number> = { Compact: 40, Standard: 46, Large: 54 }
  const GAP: Record<string, number> = { Tight: 8, Balanced: 12, Airy: 17 }
  const TINT: Record<string, number> = { Whisper: .5, Balanced: 1, Defined: 1.7 }
  const HOPS: Record<string, number> = { Lively: 1, Subtle: .5, Off: 0 }
  const RETURN: Record<string, number> = { UltraGentle: 720, Gentle: 510, Balanced: 300, Crisp: 175 }
  const EDGE: Record<string, number> = { Compact: 100, Standard: 120, Large: 144 }
  const HOP = [.34, .56, .31], HOP_TIME = HOP[0] * (1 + HOP[1] + HOP[1] * HOP[1])
  const suite = ['Dictate', 'Capture', 'Search', 'Settings']
  const widgets: Record<string,number> = { 'widget:system':4, 'widget:volume':5, 'widget:media':6 }
  const previewAgents = $derived(scene === 'Agents' || scene === 'Ears')
  const tiles = $derived(previewAgents ? ['T3 Code', 'Cursor', 'Orca'].map(name =>
    ({key:name, name, windows:1, app:true, optic:0, weight:1, rule:false})) : [
    ...suite.flatMap((name, i) => prefs.dock_suite[dockTools[i]]
      ? [{ key: 'suite:' + i, name, windows: 0, app: false, optic: i, weight: 1, rule: false }] : []),
    ...pins.map(p => ({ key: p.id, name: p.name, windows: p.windows ?? 0, app: p.kind !== 'Spacer' && !(p.id in widgets),
      optic: widgets[p.id], weight: p.kind === 'Spacer' ? p.style === 'Divider' ? .36 : .5 : 1, rule: p.style === 'Divider' })),
  ])
  const span = $derived(Math.min(3, Math.max(1, prefs.hover_reach)) + 1)
  const bounce = $derived(calm ? 0 : HOPS[prefs.launch_bounce] ?? 1)

  const clockWidth = $derived(prefs.show_clock ? prefs.clock_format === 'Hour12' ? 88 : 65 : 0)
  const wing = $derived(clockWidth + (prefs.show_weather ? WEATHER : 0))
  const leading = $derived(prefs.clock_position === 'Left')
  let box = $state<HTMLDivElement>()
  let icon = $state(46), gap = $state(12), engage = $state(0), focus = $state(W / 2), wingWidth = $state(171), lead = $state(0)
  let hopAt = $state(-1), hopT = $state(0)
  let real = $state<number | null>(null)
  let raf = 0, last = 0, left = 0

  // A state chip stands in for the pointer: Hover rests it on a running app, Launch on the app
  // that is opening.
  const actor = $derived.by(() => {
    const running = tiles.findIndex(t => t.windows > 0)
    return running >= 0 ? running : Math.min(tiles.length - 1, 5)
  })
  const virtual = $derived(scene === 'Hover' || scene === 'Launch')
  const rest = $derived.by(() => {
    const n = tiles.reduce((sum, t) => sum + t.weight, 0), mag = prefs.magnification, clock = wingWidth
    const margin = prefs.dock_shape === 'Nook' ? 36 : 15
    const k = Math.min(1, (W - 2 * margin - 21 - clock) / (n * (icon + gap) + span * icon * mag))
    const s = icon * k, g = gap * k, step = s + g
    return { n, mag, clock, s, g, step, center: (i: number) => (W - clock) / 2 + lead +
      (tiles.slice(0, i).reduce((sum, t) => sum + t.weight, 0) + (tiles[i]?.weight ?? 1) / 2 - n / 2) * step }
  })
  const pointer = $derived(real ?? (virtual && actor >= 0 ? rest.center(actor) : null))

  function frame(now: number) {
    const dt = Math.min((now - last) / 1000, .05) * motionRate[prefs.animation_speed]; last = now
    let moving = false
    const ease = (v: number, to: number, rate: number, eps = .02) => {
      const next = to + (v - to) * Math.exp(-rate * dt)
      if (Math.abs(next - to) < eps) return to
      moving = true
      return next
    }
    icon = ease(icon, SIZE[prefs.dock_icon_size], 14)
    gap = ease(gap, GAP[prefs.dock_spacing], 14)
    wingWidth = ease(wingWidth, wing, 18)
    lead = ease(lead, leading ? wing : 0, 18)
    const over = pointer !== null && prefs.magnification > 0
    if (pointer !== null) { focus = engage === 0 ? pointer : ease(focus, pointer, 30, .05); left = 0 }
    if (over) engage = ease(engage, 1, 16, .004)
    else if (engage > 0) {
      // The return: a short hold, then 90% of the way home in the chosen time.
      const ms = prefs.exit_smoothness === 'Custom' ? Math.min(900, Math.max(120, prefs.return_ms)) : RETURN[prefs.exit_smoothness] ?? 300
      const hold = Math.min(.16, Math.max(.03, ms / 1000 * .215))
      left += dt
      if (left > hold) engage = ease(engage, 0, 2.303 / (ms / 1000 - hold), .004)
      moving = true
    }
    if (hopAt >= 0) { hopT += dt; if (hopT >= HOP_TIME) hopAt = -1; else moving = true }
    raf = moving ? requestAnimationFrame(frame) : 0
  }
  function kick() {
    if (calm) {
      icon = SIZE[prefs.dock_icon_size]; gap = GAP[prefs.dock_spacing]; wingWidth = wing; lead = leading ? wing : 0
      engage = pointer !== null && prefs.magnification > 0 ? 1 : 0; if (pointer !== null) focus = pointer; hopAt = -1
    } else if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) }
  }
  $effect(() => { void [prefs.dock_icon_size, prefs.dock_spacing, wing, leading, prefs.magnification, prefs.hover_reach, pointer, calm]; kick() })
  $effect(() => () => cancelAnimationFrame(raf))
  // Launch plays the hop again every few seconds for as long as its chip is on.
  $effect(() => {
    if (scene !== 'Launch' || bounce === 0) return
    const go = () => { hopAt = actor; hopT = 0; kick() }
    go()
    const id = setInterval(go, 2600)
    return () => clearInterval(id)
  })

  function hop(t: number) {
    let stretch = HOP[0], height = 1
    for (let i = 0; i < 3; i++) {
      if (t < stretch) { const u = t / stretch; return 4 * u * (1 - u) * height }
      t -= stretch; stretch *= HOP[1]; height *= HOP[2]
    }
    return 0
  }
  const layout = $derived.by(() => {
    const { mag, clock, s, g, step, center } = rest
    const wave = (d: number) => .5 * (1 + Math.cos(Math.min(Math.abs(d) / (span * step), 1) * Math.PI))
    let cursor = 0, growth = 0
    const slots = tiles.map(({ weight }, i) => {
      const zoom = mag * engage * wave(center(i) - focus), w = s * (1 + zoom) * weight
      const lift = i === hopAt ? hop(hopT) * s * .36 * bounce : 0
      const slot = { x: cursor + (w + g * weight) / 2, y: BASE - w - zoom * s * .26 - lift, w }
      cursor += w + g * weight; growth += s * zoom * weight
      return slot
    })
    const still = cursor - growth, origin = (W - still - 20 - clock) / 2
    let shift = 0
    if (growth > 0) {
      let before = 0
      for (let j = 1; j <= span + 2; j++) before += wave(center(0) - j * step - focus)
      shift = Math.max(-growth, Math.min(0, s * mag * engage * (before - span / 2)))
    }
    for (const slot of slots) slot.x += origin + 10 + shift + lead
    const l = origin + shift, right = l + still + 20 + growth + clock
    const divider = leading ? l + clock : right - clock
    return { slots, left: l, divider, right, start: leading ? l : divider, top: BASE - s - 10, s }
  })
  const hot = $derived(pointer === null ? -1 : layout.slots.findIndex((s,i) => tiles[i].weight === 1 && Math.abs(s.x - pointer!) <= (s.w + rest.g) / 2))
  const activeSky = $derived(prefs.icon_micro_animations && !calm && real !== null && real >= layout.start && real < layout.start + WEATHER)
  const plate = $derived.by(() => {
    const { left: l, right: r, top: t } = layout, b = FLOOR
    if (prefs.dock_shape === 'Nook') {
      const k = 20, q = 18
      return `M${l - k} ${b}C${l - k * .38} ${b} ${l} ${b - k * .38} ${l} ${b - k}L${l} ${t + q}C${l} ${t + q * .38} ${l + q * .38} ${t} ${l + q} ${t}L${r - q} ${t}C${r - q * .38} ${t} ${r} ${t + q * .38} ${r} ${t + q}L${r} ${b - k}C${r} ${b - k * .38} ${r + k * .38} ${b} ${r + k} ${b}Z`
    }
    const q = prefs.dock_shape === 'Pill' ? (b - t) / 2 : 10
    return `M${l + q} ${t}L${r - q} ${t}A${q} ${q} 0 0 1 ${r} ${t + q}L${r} ${b - q}A${q} ${q} 0 0 1 ${r - q} ${b}L${l + q} ${b}A${q} ${q} 0 0 1 ${l} ${b - q}L${l} ${t + q}A${q} ${q} 0 0 1 ${l + q} ${t}Z`
  })
  const tint = $derived(TINT[prefs.hover_tint] ?? 1)
  const floor = $derived(prefs.dock_shape === 'Nook' ? 0 : Math.min(prefs.bottom_offset, 24))
  // A running app shows its window instead of its name, when previews are on.
  const card = $derived(hot >= 0 && prefs.window_previews && tiles[hot].windows > 0 && hopAt < 0)
  const edge = $derived(EDGE[prefs.preview_size] ?? 120)
  const round = (x: number, y: number, w: number, h: number, r: number) =>
    `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a${r} ${r} 0 0 1 ${r} ${-r}Z`

  function move(e: PointerEvent) {
    const b = box!.getBoundingClientRect()
    const x = (e.clientX - b.left) * W / b.width, y = (e.clientY - b.top) * H / b.height
    real = x >= layout.left && x <= layout.right && y >= layout.top - 70 && y <= FLOOR ? x : null
  }
  function press() {
    if (hot >= 0 && tiles[hot].app && bounce > 0) { hopAt = hot; hopT = 0; kick() }
  }
</script>

<div bind:this={box} class="dock" style="{look.style};width:{W}px;height:{H}px;--lift:{-floor}px" role="img"
  aria-label="Dock preview. Move the pointer over it to try the magnification." onpointermove={move} onpointerleave={() => real = null} onpointerdown={press}>
  <div class="floating">
    <Sheet d={plate} w={W} h={H} {look}/>
    <svg viewBox="0 0 {W} {H}" aria-hidden="true">
      <defs>
        <linearGradient id="dp-suite" x2="0" y2="1"><stop stop-color="#e9e9ee"/><stop offset=".3" stop-color="#4b4d57"/><stop offset=".7" stop-color="#23232a"/><stop offset="1" stop-color="#55555e"/></linearGradient>
        <linearGradient id="dp-well" x2="0" y2="1"><stop stop-color="#1c1c21"/><stop offset="1" stop-color="#0f0f12"/></linearGradient>
        <radialGradient id="dp-halo"><stop stop-color="var(--live)"/><stop offset=".46" stop-color="var(--live)" stop-opacity=".46"/><stop offset="1" stop-color="var(--live)" stop-opacity="0"/></radialGradient>
        <radialGradient id="dp-shade"><stop stop-opacity=".9"/><stop offset=".5" stop-opacity=".4"/><stop offset="1" stop-opacity="0"/></radialGradient>
        <linearGradient id="dp-rim"><stop stop-color="var(--ink)" stop-opacity="0"/><stop offset=".5" stop-color="var(--ink)" stop-opacity=".7"/><stop offset="1" stop-color="var(--ink)" stop-opacity="0"/></linearGradient>
      </defs>
      <rect x={focus - 110} y={layout.top - .5} width="220" height="1" fill="url(#dp-rim)" opacity={engage * .9}/>
      {#if wing > 0}
        {@const mid = (layout.top + FLOOR) / 2 - 1}
        <g opacity={Math.max(0, 1 - (Math.abs(lead - (leading ? wing : 0)) + Math.abs(wingWidth - wing)) / 20)}>
          <line class="rule" x1={layout.divider} x2={layout.divider} y1={layout.top + 14} y2={FLOOR - 14}/>
          {#if prefs.show_weather}
            {#if weather}
              <g transform="translate({layout.start + 11} {mid - 12})"><Optic name={weather.sky} size={25} active={activeSky}/></g>
              <text class="clock" x={layout.start + 59} y={mid + 5}>{temperature(weather.c, prefs.temperature_unit)}</text>
            {:else}<text class="clock" x={layout.start + WEATHER / 2} y={mid + 5}>—°</text>{/if}
          {/if}
          {#if prefs.show_clock}<text class="clock" x={layout.start + wing - clockWidth / 2} y={mid + 5}>{time}</text>{/if}
        </g>
      {/if}
      {#each layout.slots as slot, i}
        {@const tile = tiles[i]}
        {@const url = icons[tile.key]}
        {@const x = slot.x - slot.w / 2}
        {#if i === hot}
          <ellipse cx={slot.x} cy={slot.y + slot.w * .5} rx={slot.w * .9} ry={slot.w * .9} fill="url(#dp-halo)" opacity={Math.min(.34 * tint * engage, .7)}/>
        {/if}
        {#if tile.app}
          <ellipse cx={slot.x} cy={BASE - 2} rx={slot.w * .58} ry={slot.w * .17} fill="url(#dp-shade)" opacity={(look.light ? .42 : 1) / (1 + Math.max(0, BASE - slot.y - slot.w) * .05)}/>
        {/if}
        {#if tile.weight !== 1}
          {#if tile.rule}<line class="rule" x1={slot.x} x2={slot.x} y1={layout.top + 17} y2={FLOOR - 17}/>{/if}
        {:else if !tile.app}
          <g transform="translate({x} {slot.y})">
            <Optic name={'suite' + tile.optic} size={slot.w} active={prefs.icon_micro_animations && !calm && i === hot}/>
          </g>
        {:else if previewAgents}
          <g transform="translate({x} {slot.y})" data-attention={prefs.agent_attention_style}>
            <Optic name={['T3Code','Cursor','Orca'][i]} size={slot.w}/>
            {#if prefs.monitor_agents && prefs.dock_agent_badges}
              <g transform="translate({slot.w * .68} {-slot.w * .08})">
                <Optic name={['AgentCompleted','AgentWorking','AgentWaiting'][i]} size={slot.w * .42} active={prefs.icon_micro_animations && !calm}/>
              </g>
            {/if}
          </g>
        {:else if !url}
          <rect {x} y={slot.y} width={slot.w} height={slot.w} rx={slot.w * .25} fill="url(#dp-well)" stroke="#fff" stroke-opacity=".16"/>
          <path d={paths.app} transform="translate({slot.x - slot.w * .26} {slot.y + slot.w * .24}) scale({slot.w * .52 / 24})" fill="none" stroke="#dcdce2" stroke-width="1.7" stroke-linejoin="round"/>
        {:else if prefs.icon_style === 'SquircleGlass'}
          <rect {x} y={slot.y} width={slot.w} height={slot.w} rx={slot.w * .27} fill="url(#dp-suite)"/>
          <rect x={x + slot.w * .028} y={slot.y + slot.w * .028} width={slot.w * .944} height={slot.w * .944} rx={slot.w * .25} fill="url(#dp-well)"/>
          <image href={url} x={x + slot.w * .15} y={slot.y + slot.w * .15} width={slot.w * .7} height={slot.w * .7}/>
        {:else}
          <image href={url} {x} y={slot.y} width={slot.w} height={slot.w} class:mono={prefs.icon_style === 'Monochrome'}/>
        {/if}
        {#if tile.windows > 0 || (scene === 'Launch' && i === actor)}
          {@const twin = tile.windows > 1}
          {#if prefs.running_indicator === 'LuminousBar'}
            <rect class="mark glow" x={slot.x - (twin ? 9 : 7)} y={FLOOR - 11.25} width={twin ? 18 : 14} height="2.5" rx="1.25"/>
          {:else if prefs.running_indicator === 'SubtleDot'}
            {#each twin ? [-3.6, 3.6] : [0] as dx}<circle class="mark" cx={slot.x + dx} cy={FLOOR - 10} r="1.7"/>{/each}
          {:else}
            {#each twin ? [[-8, 6.4], [1.6, 6.4]] : [[-6, 12]] as [dx, w]}<rect class="mark" x={slot.x + dx} y={FLOOR - 10} width={w} height="1"/>{/each}
          {/if}
        {/if}
      {/each}
    </svg>
    {#if hot >= 0}
      {@const slot = layout.slots[hot]}
      {@const name = tiles[hot].name}
      {@const label = name.length > 21 ? name.slice(0, 21) + '…' : name}
      {@const above = BASE - layout.s * (1 + prefs.magnification * 1.26)}
      {#if card}
        {@const w = edge}
        {@const h = edge * 9 / 16 + 30}
        <div class="tip peek" style="{tip.style};width:{w}px;height:{h}px;opacity:{engage};transform:translate({Math.min(Math.max(slot.x, w / 2 + 8), W - w / 2 - 8) - w / 2}px,{above - h - 12}px)">
          <Sheet d={round(0, 0, w, h, 11)} {w} {h} look={tip}/>
          <b>{label}</b><i class="x" aria-hidden="true"></i>
          <span class="shot" style:height="{edge * 9 / 16 - 6}px">
            {#if icons[tiles[hot].key]}<img src={icons[tiles[hot].key]} alt=""/>{/if}
          </span>
        </div>
      {:else}
        {@const w = Math.max(58, label.length * 7.1 + 26)}
        <div class="tip" style="{tip.style};width:{w}px;height:28px;opacity:{engage};transform:translate({Math.min(Math.max(slot.x, w / 2 + 8), W - w / 2 - 8) - w / 2}px,{above - 36}px)">
          <Sheet d={round(0, 0, w, 28, 8)} {w} h={28} look={tip}/>
          <b>{label}</b>
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .dock {position:relative;flex:none;touch-action:none;cursor:default;color:var(--ink)}
  .floating {position:absolute;inset:0;transform:translateY(var(--lift));transition:transform 240ms var(--ease-out)}
  svg {position:absolute;inset:0;width:100%;height:100%;overflow:visible}
  .rule {stroke:var(--ink);stroke-opacity:.18}
  .clock {fill:var(--ink);font:500 13px var(--face-mono);font-variant-numeric:tabular-nums;text-anchor:middle}
  .mono {filter:grayscale(1) brightness(1.14) contrast(1.05)}
  .mark {fill:var(--ink)}
  .glow {filter:drop-shadow(0 0 3px rgb(var(--ink-rgb) / .55))}
  .tip {position:absolute;left:0;top:0;display:grid;place-items:center;color:var(--ink);transition:transform 130ms var(--ease-out)}
  .tip b {position:relative;font:600 13px var(--face-ui);white-space:nowrap}
  .peek {grid-template:24px 1fr / 1fr 20px;padding:3px 6px 6px;place-items:center start}
  .peek b {font-size:11px;padding-left:4px;max-width:100%;overflow:hidden;text-overflow:ellipsis}
  .x {position:relative;width:14px;height:14px;border-radius:4px;background:
    linear-gradient(45deg,transparent 44%,#f0a3b0 44% 56%,transparent 56%),linear-gradient(-45deg,transparent 44%,#f0a3b0 44% 56%,transparent 56%),rgb(240 113 124 / .22)}
  .shot {position:relative;grid-column:1/-1;width:100%;border-radius:7px;display:grid;place-items:center;
    background:linear-gradient(#f2f2f5 0 13%,#dfdfe6 13%);box-shadow:inset 0 0 0 1px rgb(0 0 0 / .3)}
  .shot img {width:34%;aspect-ratio:1}
</style>
