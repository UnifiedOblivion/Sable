<script lang="ts" module>
  /** The box the Dock is drawn in. The stage scales it to fit. */
  export const W = 748, H = 204
</script>
<script lang="ts">
  /** The Dock, drawn from the same numbers as the native one: icon size, spacing, the pointer-centred
   *  wave and its reach, the launch hop, the return time and the three shapes,
   *  with the real icons of the pinned apps. It moves only while the pointer is over it, a state
   *  chip is playing, or a setting is easing to a new value. */
  import {untrack} from 'svelte'
  import Sheet from './Sheet.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
  import Optic from './Optic.svelte'
  import SignalLight, { type State } from './SignalLight.svelte'
  import Points from './Points.svelte'
  import Sky from './Sky.svelte'
  import { dockTools, halftoneWeather, matrixNumerals, temperature, type Weather } from './shell'
  import type { Behind, Pin, Prefs } from './shell'
  type Skin = { style: string; light: boolean; glass: boolean; contrast?: boolean; back: Behind }
  let { prefs, pins, weather, icons, look, tip, time, scene = 'Rest', calm = false }: {
    prefs: Prefs; pins: Pin[]; weather: Weather | null; icons: Record<string, string>; look: Skin; tip: Skin
    time: string; scene?: string; calm?: boolean
  } = $props()

  const BASE = 152, FLOOR = 172, MARK = BASE + 6, WEATHER = 83, WELL_INSET = 8, WELL_GAP = 6
  // The plate the pointer lays under an instrument that has no well, and the Dial's own spacing:
  // dock::PLATE_INSET, PLATE_GAP, DIAL_PAD, DIAL_GAP and DIAL_READING.
  const PLATE_INSET = 6, PLATE_GAP = 4, DIAL_PAD = 11, DIAL_GAP = 8, DIAL_READING = [40, 58]
  const SIZE: Record<string, number> = { Compact: 40, Standard: 46, Large: 54 }
  const GAP: Record<string, number> = { Tight: 8, Balanced: 12, Airy: 17 }
  const TINT: Record<string, number> = { Whisper: .5, Balanced: 1, Defined: 1.7 }
  const HOPS: Record<string, number> = { Lively: 1, Subtle: .5, Off: 0 }
  const EXIT:Record<string,[number,number]> = { Gentle:[.11,6.2*1.56], Balanced:[.07,10.5*1.56], Crisp:[.035,18*1.56] }
  // Native render::Spring::step, including velocity across reversals.
  const velocity={focus:0,engage:0,icon:0,gap:0,wing:0,lead:0}
  function step(k:keyof typeof velocity,x:number,to:number,w:number,dt:number){
    const delta=x-to, b=velocity[k]+w*delta, e=Math.exp(-w*dt)
    velocity[k]=(velocity[k]-w*b*dt)*e
    const next=to+(delta+b*dt)*e
    if(Math.abs(next-to)<.002 && Math.abs(velocity[k])<.1){velocity[k]=0;return to}
    return next
  }
  const EDGE: Record<string, number> = { Compact: 100, Standard: 120, Large: 144 }
  const HOP = [.34, .56, .31]
  const hops = $derived(prefs.balanced_motion ? 1 : prefs.bounce_count)
  const hopTime = $derived(HOP[0] * (1 - HOP[1] ** hops) / (1 - HOP[1]))
  const suite = ['Dictate', 'Capture', 'Search', 'Settings']
  const widgets: Record<string,number> = { 'widget:system':4, 'widget:volume':5, 'widget:media':6 }
  const previewAgents = $derived(scene === 'Agents' || scene === 'Ears')
  // The three agents the scene shows: one done, one at work, one waiting. Each has its emblem,
  // its status light, and whether the Dock's clock runs for it. A finished agent holds its still glyph.
  const AGENTS: [emblem: string, light: State, live: boolean][] =
    [['AgentCompleted', 'Done', false], ['AgentWorking', 'Coding', true], ['AgentWaiting', 'Attention', true]]
  // The LED tile stands in for the emblem, as dock::Dock::signal decides: Quiet and Classic keep the emblem.
  const lights = $derived(prefs.signal_mode !== 'Classic' && prefs.agent_attention_style !== 'Quiet')
  // How strong the Dither halftone is. Zero leaves it out, as increased contrast always does.
  const dither = $derived(prefs.interface_style === 'Dither' && !prefs.increase_contrast && !look.contrast
    ? Math.min(1, Math.max(0, prefs.dither_strength)) : 0)
  // render::Canvas::halftone: the same columns, crests and end fades. Each dot is its place in
  // the box, its radius and its share of the strength.
  function halftone(w: number, h: number) {
    const dots: [number, number, number, number][] = []
    if (w < 3 || h < 3) return dots
    const pitch = Math.min(Math.max(4.5, w / 86, h / 10), w, h), cols = Math.floor(w / pitch)
    for (let i = 0; i < cols; i++) {
      const t = (i + .5) / cols
      const crest = .49 + .2 * Math.sin(t * 2 * Math.PI - 1) + .18 * Math.cos(t * 4 * Math.PI + 1)
      const count = Math.max(1, Math.round(h / pitch * crest)), fade = Math.min(1, Math.min(t, 1 - t) * 7)
      for (let j = 0; j < count; j++) {
        const a = (j + 1) / count
        dots.push([pitch * (i + .5), h - pitch * (j + .5), Math.min(.46 + a * .76, pitch * .38), a * a * fade * .53])
      }
    }
    return dots
  }
  // render::Canvas::dither_fade: square points on a 3 px grid, each lit when the light there
  // passes its place in a 4 × 4 threshold matrix. Full along the foot at the middle, thinning
  // upward and toward both ends.
  const bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]
  function ditherFade(w: number, h: number) {
    const points: [number, number, number][] = []
    if (w < 6 || h < 3) return points
    const pitch = 3, cols = Math.floor(w / pitch), rows = Math.min(6, Math.max(1, Math.floor(h / pitch)))
    const left = Math.round((w - cols * pitch) / 2)
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
      const across = (i + .5) / cols * 2 - 1
      const light = (1 - j / rows) * Math.max(0, 1 - across * across) ** .7
      if (light >= .14 && light * 16 > bayer[j % 4 * 4 + i % 4] + .5) points.push([left + i * pitch, Math.round(h) - (j + 1) * pitch, .3 + .7 * light])
    }
    return points
  }
  const tiles = $derived(previewAgents ? ['T3 Code', 'Cursor', 'Orca'].map(name =>
    ({key:name, name, windows:1, app:true, optic:0, weight:1, rule:false})) : [
    ...suite.flatMap((name, i) => prefs.dock_suite[dockTools[i]]
      ? [{ key: 'suite:' + i, name, windows: 0, app: false, optic: i, weight: 1, rule: false }] : []),
    ...pins.map(p => ({ key: p.id, name: p.name, windows: p.windows ?? 0, app: p.kind !== 'Spacer' && !(p.id in widgets),
      optic: widgets[p.id], weight: p.kind === 'Spacer' ? p.style === 'Divider' ? .36 : .5 : 1, rule: p.style === 'Divider' })),
  ])
  const span = $derived(Math.min(4, Math.max(0, prefs.hover_reach)) + 1)
  const bounce = $derived(calm ? 0 : Math.min(prefs.balanced_motion ? .5 : 1, HOPS[prefs.launch_bounce] ?? 1))

  const conditions = {ClearDay:'Clear',ClearNight:'Clear',PartlyCloudy:'Mixed',PartlyCloudyNight:'Mixed',Cloudy:'Cloudy',Rain:'Rain',Storm:'Storm',Snow:'Snow',Fog:'Fog'}
  const date = $derived.by(()=>{ void time; const d=new Date();return d.toLocaleDateString('en-US',{weekday:'short'})+' '+d.getDate() })
  // Widths the weather and the clock take from the row, as dock::Dock::cells has them. Integrated
  // sits on the panel, Separate adds a well's margins, Compact is one line scaled to the icons, and
  // Dial gives each a face and a reading.
  const compactScale = $derived(.5 + .5 * SIZE[prefs.dock_icon_size] / 46)
  const dialSize = $derived(Math.round(SIZE[prefs.dock_icon_size] * .5 + 15))
  const cells = $derived.by(() => {
    const twelve = prefs.clock_format === 'Hour12', style = prefs.dock_widget_style
    const margins = (paired: boolean) => WELL_INSET + (paired ? WELL_GAP / 2 : WELL_INSET)
    const own = dialSize + 2 * DIAL_PAD + DIAL_GAP
    const [weather, clock] = style === 'Separate' ? [80 + margins(prefs.show_clock), (twelve ? 76 : 64) + margins(prefs.show_weather)]
      : style === 'Compact' ? [Math.round(62 * compactScale), Math.round((twelve ? 68 : 52) * compactScale)]
      : style === 'Dial' ? [own + DIAL_READING[0], own + DIAL_READING[twelve ? 1 : 0]]
      : [WEATHER, twelve ? 88 : 65]
    return { weather: prefs.show_weather ? weather : 0, clock: prefs.show_clock ? clock : 0 }
  })
  const wing = $derived(cells.weather + cells.clock)
  // Two rounded boxes set into the wing, the weather's then the clock's: left edge and width from
  // the start of the wing. Separate's wells are always there. The other styles lay a plate inside
  // each cell while the pointer is on it.
  const insets = (inset: number, gap: number): ([number, number] | null)[] => {
    const lead = (paired: boolean) => paired ? gap / 2 : inset
    const x = cells.weather + lead(prefs.show_weather)
    return [prefs.show_weather ? [inset, cells.weather - inset - lead(prefs.show_clock)] : null,
      prefs.show_clock ? [x, wing - inset - x] : null]
  }
  const separate = $derived(prefs.dock_widget_style === 'Separate')
  const wells = $derived(separate ? insets(WELL_INSET, WELL_GAP) : [null, null])
  const plates = $derived(separate ? wells : insets(PLATE_INSET, PLATE_GAP))
  // Where the Dial's hands point, read from the time as written.
  const hands = $derived.by(() => {
    const m = time.match(/(\d+):(\d+)/)
    return !m || +m[1] > 23 || +m[2] > 59 ? null : { hour: +m[1] % 12 * 30 + +m[2] * .5, minute: +m[2] * 6 }
  })
  const phrases = {...conditions, PartlyCloudy:'Partly cloudy',PartlyCloudyNight:'Partly cloudy',Storm:'Thunderstorm'}
  const light = {ClearDay:'#ffad37', PartlyCloudy:'#ffad37', ClearNight:'#9691ff', PartlyCloudyNight:'#9691ff', Storm:'#9691ff', Rain:'#49b4ff', Cloudy:'#9dcbea', Snow:'#9dcbea', Fog:'#9dcbea'}
  const week=$derived.by(()=>{
    void time
    const today=new Date(), first=prefs.measurement_system==='Metric'?1:0
    const offset=(today.getDay()-first+7)%7
    const days=Array.from({length:7},(_,i)=>{
      const d=new Date(today.getFullYear(),today.getMonth(),today.getDate()+i-offset)
      return {day:['Su','Mo','Tu','We','Th','Fr','Sa'][d.getDay()],date:d.getDate(),today:i===offset}
    })
    return {title:today.toLocaleDateString('en-US',{month:'long',year:'numeric'}),days}
  })
  // Focus keeps one quiet edge on a well, as the native Dock does.
  const quiet = $derived(prefs.interface_style === 'Focus' && prefs.focus_desktop)
  const leading = $derived(prefs.clock_position === 'Left')
  const points = $derived(matrixNumerals(prefs)), printed = $derived(halftoneWeather(prefs))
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
  const dividerAtRest=$derived((W + rest.n * rest.step + 20 - rest.clock)/2)
  const instrument=$derived(wing>0 && real!==null && (leading?real<=W-dividerAtRest:real>=dividerAtRest))
  const pointer = $derived(instrument?null:real ?? (virtual && actor >= 0 ? rest.center(actor) : null))

  function frame(now: number) {
    const dt = Math.min((now - last) / 1000, .05); last = now
    icon=step('icon',icon,SIZE[prefs.dock_icon_size],20,dt)
    gap=step('gap',gap,GAP[prefs.dock_spacing],20,dt)
    wingWidth=step('wing',wingWidth,wing,22,dt)
    lead=step('lead',lead,leading?wing:0,22,dt)
    const rise=3890/prefs.hover_ms
    if (pointer !== null) {
      left=0
      if (!prefs.dock_tracking_ms || !engage){focus=pointer;velocity.focus=0}
      else focus=step('focus',focus,pointer,3890/prefs.dock_tracking_ms,dt)
    }
    if (!prefs.magnification){engage=0;velocity.engage=0}
    else if (instrument) {left=1;engage=step('engage',engage,0,rise,dt)}
    else if (pointer!==null) engage=step('engage',engage,1,rise,dt)
    else if (engage>0){
      const seconds=prefs.exit_smoothness==='UltraGentle' ? .72 : prefs.return_ms/1000
      const delay=Math.min(.16,Math.max(.03,seconds*.215))
      const [hold,rate]=EXIT[prefs.exit_smoothness]??[delay,3.89/(seconds-delay)]
      const held=Math.min(dt,Math.max(0,hold-left))
      left+=dt
      if(held>0)engage=step('engage',engage,1,rise,held)
      if(dt>held)engage=step('engage',engage,0,rate,dt-held)
    }
    const end=pointer!==null && prefs.magnification>0?1:0
    const travel=rest.s*rest.mag*Math.max(span/2,1+prefs.hover_lift/100)
    if(Math.abs(engage-end)*travel<.16 && Math.abs(velocity.engage)<.35){engage=end;velocity.engage=0}
    let moving=engage!==end || (pointer!==null && focus!==pointer) || icon!==SIZE[prefs.dock_icon_size] || gap!==GAP[prefs.dock_spacing] || wingWidth!==wing || lead!==(leading?wing:0)
    if (hopAt >= 0) { hopT += dt; if (hopT >= hopTime) hopAt = -1; else moving = true }
    raf = moving ? requestAnimationFrame(frame) : 0
  }
  function kick() {
    if (calm) {
      cancelAnimationFrame(raf); raf=0; left=0
      for(const k of Object.keys(velocity) as (keyof typeof velocity)[])velocity[k]=0
      icon = SIZE[prefs.dock_icon_size]; gap = GAP[prefs.dock_spacing]; wingWidth = wing; lead = leading ? wing : 0
      engage = pointer !== null && prefs.magnification > 0 ? 1 : 0; if (pointer !== null) focus = pointer; hopAt = -1
    } else if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) }
  }
  $effect(() => { void [prefs.dock_icon_size, prefs.dock_spacing, wing, leading, prefs.magnification, prefs.hover_reach, prefs.hover_ms, prefs.dock_tracking_ms, prefs.exit_smoothness, prefs.return_ms, pointer, calm]; untrack(kick) })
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
    for (let i = 0; i < hops; i++) {
      if (t < stretch) { const u = t / stretch; return 4 * u * (1 - u) * height }
      t -= stretch; stretch *= HOP[1]; height *= HOP[2]
    }
    return 0
  }
  const layout = $derived.by(() => {
    const { mag, clock, s, g, step, center } = rest
    const wave = (d: number) => {
      const t = Math.min(Math.abs(d) / (span * step), 1)
      if (prefs.hover_curve === 'Linear') return 1 - t
      const u = .5 * (1 + Math.cos(t * Math.PI))
      return prefs.hover_curve === 'Steep' ? u*u*(3-2*u) : u
    }
    const boundary=(cells:number)=>span*.5*Math.sin(Math.max(-Math.PI/2,Math.min(Math.PI/2,cells*2*Math.asin(1/span))))
    let cursor = 0, growth = 0
    const slots = tiles.map(({ weight }, i) => {
      const d=(center(i)-focus)/step
      const amount=prefs.hover_curve==='Dock'?(boundary(d+weight/2)-boundary(d-weight/2))/weight:wave(d*step)
      const zoom=mag*engage*amount, w=s*(1+zoom)*weight
      const lift = i === hopAt ? hop(hopT) * s * .36 * bounce * (scene!=='Launch' && tiles[i].windows ? .45 : 1) : 0
      const slot = { x: cursor + (w + g * weight) / 2, y: BASE - w - zoom * s * prefs.hover_lift / 100 - lift, w }
      cursor += w + g * weight; growth += s * zoom * weight
      return slot
    })
    const still = cursor - growth, origin = (W - still - 20 - clock) / 2
    let shift = 0
    if (growth>0 && prefs.hover_curve==='Dock'){
      const start=(center(0)-focus)/step-tiles[0].weight/2
      shift=Math.max(-growth,Math.min(0,s*mag*engage*boundary(start)))
    }else if (growth > 0) {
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
  // Where the foot of the panel is clear of its corners, a dot's height above the edge, as
  // dock::Dock::contents has it. A Nook's foot flares outward instead.
  const clear = $derived.by(() => {
    if (prefs.dock_shape === 'Nook') return 0
    const h = FLOOR - layout.top, q = prefs.dock_shape === 'Pill' ? h / 2 : Math.min(20, Math.max(11, h * .245))
    return q - 2 * Math.sqrt(Math.max(0, q - 1)) + 1
  })
  // The instrument under the pointer, as dock::Dock::utility_at finds it: 0 the weather, 1 the
  // clock. Off lights neither, and then the sky keeps still too.
  const instrumentIndex = $derived.by(() => {
    if (!wing) return -1
    if (real === null) return scene==='Clock'&&prefs.show_clock?1:scene==='Weather'&&prefs.show_weather?0:-1
    const x = real - layout.start
    return x < 0 || x > wing ? -1 : prefs.show_weather && (x < cells.weather || !prefs.show_clock) ? 0 : 1
  })
  const over=$derived(prefs.dock_widget_hover==='Off'?-1:instrumentIndex)
  const hasPointer=$derived(real!==null)
  let held = $state(-1), detail=$state(-1)
  $effect(()=>{
    const index=instrumentIndex, wait=prefs.dock_widget_delay_ms
    detail=-1
    if(index<0||prefs.dock_widget_hover!=='Detail')return
    if(!hasPointer||!wait){detail=index;return}
    const timer=setTimeout(()=>detail=index,wait)
    return ()=>clearTimeout(timer)
  })
  function release(){
    if(held>=0 && held===instrumentIndex)detail=held
    held=-1
  }
  const activeSky = $derived(prefs.icon_micro_animations && !calm && over === 0)
  const plate = $derived.by(() => {
    const { left: l, right: r, top: t } = layout, b = FLOOR
    if (prefs.dock_shape === 'Nook') {
      const k = 20, q = 18
      return `M${l - k} ${b}C${l - k * .38} ${b} ${l} ${b - k * .38} ${l} ${b - k}L${l} ${t + q}C${l} ${t + q * .38} ${l + q * .38} ${t} ${l + q} ${t}L${r - q} ${t}C${r - q * .38} ${t} ${r} ${t + q * .38} ${r} ${t + q}L${r} ${b - k}C${r} ${b - k * .38} ${r + k * .38} ${b} ${r + k} ${b}Z`
    }
    const q = prefs.dock_shape === 'Pill' ? (b - t) / 2 : Math.min(20,Math.max(11,(b-t)*.245))
    return `M${l + q} ${t}L${r - q} ${t}A${q} ${q} 0 0 1 ${r} ${t + q}L${r} ${b - q}A${q} ${q} 0 0 1 ${r - q} ${b}L${l + q} ${b}A${q} ${q} 0 0 1 ${l} ${b - q}L${l} ${t + q}A${q} ${q} 0 0 1 ${l + q} ${t}Z`
  })
  const tint = $derived(TINT[prefs.hover_tint] ?? 1)
  const floor = $derived(prefs.dock_shape === 'Nook' ? 0 : Math.min(prefs.bottom_offset, 24))
  // A running app shows its window instead of its name, when previews are on.
  const direct=$derived(real!==null)
  const target=$derived(hot>=0 && prefs.window_previews && tiles[hot]?.windows>0 && hopAt<0?hot:-1)
  let showing=$state(-1)
  $effect(()=>{
    const next=target
    // The Hover pose is already at rest. A real pointer tries the selected delay.
    if(next<0 || !direct){showing=next;return}
    const first=prefs.preview_delay_ms
    const wait=untrack(()=>showing)<0||prefs.preview_switch==='Full'?first:
      prefs.preview_switch==='Instant'?0:Math.max(90,Math.min(180,first/2))
    if(!wait){showing=next;return}
    const timer=setTimeout(()=>showing=next,wait)
    return ()=>clearTimeout(timer)
  })
  const card=$derived(target>=0 && showing>=0 && !!tiles[showing]?.windows)
  const index=$derived(card?showing:hot)
  const edge = $derived(EDGE[prefs.preview_size] ?? 120)
  const round = (x: number, y: number, w: number, h: number, r: number) =>
    `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a${r} ${r} 0 0 1 ${r} ${-r}Z`

  function move(e: PointerEvent) {
    const b = box!.getBoundingClientRect()
    const x = (e.clientX - b.left) * W / b.width, y = (e.clientY - b.top) * H / b.height
    const over=layout.slots.some(slot=>Math.abs(slot.x-x)<=(slot.w+rest.g)/2 && y+floor>=slot.y)
    real=x>=layout.left && x<=layout.right && (y+floor>=layout.top || over) && y<=FLOOR?x:null
  }
  function press() {
    held = instrumentIndex
    if (hot >= 0 && tiles[hot].app && bounce > 0) { hopAt = hot; hopT = 0; kick() }
  }
</script>

<div bind:this={box} class="dock" class:calm={calm || !prefs.fades} style="{look.style};width:{W}px;height:{H}px;--lift:{-floor}px;--dither:{dither}" role="img"
  aria-label="Dock preview. Move the pointer over it to try the magnification." onpointermove={move} onpointerleave={() => { real = null; held = -1 }}
  onpointerdown={press} onpointerup={release} onpointercancel={()=>held=-1}>
  <div class="floating">
    <Sheet d={plate} w={W} h={H} {look} box={[layout.left, layout.top, layout.right - layout.left, FLOOR - layout.top]}/>
    <svg viewBox="0 0 {W} {H}" aria-hidden="true">
      <defs>
        <linearGradient id="dp-suite" x2="0" y2="1"><stop stop-color="#e9e9ee"/><stop offset=".3" stop-color="#4b4d57"/><stop offset=".7" stop-color="#23232a"/><stop offset="1" stop-color="#55555e"/></linearGradient>
        <linearGradient id="dp-well" x2="0" y2="1"><stop stop-color="#1c1c21"/><stop offset="1" stop-color="#0f0f12"/></linearGradient>
        <radialGradient id="dp-halo"><stop stop-color="var(--live)"/><stop offset=".46" stop-color="var(--live)" stop-opacity=".46"/><stop offset="1" stop-color="var(--live)" stop-opacity="0"/></radialGradient>
        <radialGradient id="dp-shade"><stop stop-opacity=".9"/><stop offset=".5" stop-opacity=".4"/><stop offset="1" stop-opacity="0"/></radialGradient>
        <linearGradient id="dp-rim"><stop stop-color="var(--ink)" stop-opacity="0"/><stop offset=".5" stop-color="var(--ink)" stop-opacity=".7"/><stop offset="1" stop-color="var(--ink)" stop-opacity="0"/></linearGradient>
        <!-- An instrument well: shaded under its upper lip, lit along the lower one. -->
        <linearGradient id="dp-inset-shade" x2="0" y2="1"><stop stop-opacity={look.light ? .09 : .5}/><stop offset=".3" stop-opacity="0"/></linearGradient>
        <linearGradient id="dp-inset-edge" x2="0" y2="1"><stop stop-color="var(--ink)" stop-opacity={look.contrast ? .3 : .035}/><stop offset="1" stop-color="var(--ink)" stop-opacity={look.contrast ? .42 : .12}/></linearGradient>
        <!-- Drawn at its lit strength. At rest the lip shows five eighths of it. -->
        <linearGradient id="dp-inset-lip"><stop stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="#fff" stop-opacity={look.light ? .96 : .224}/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>
        <!-- Under the pointer: the lit edge of a well or a plate, and the accent pooled at its foot. -->
        <linearGradient id="dp-lit-edge" x2="0" y2="1"><stop stop-color="var(--ink)" stop-opacity={look.contrast ? .46 : quiet ? .13 : .2}/><stop offset="1" stop-color="var(--ink)" stop-opacity={look.contrast ? .3 : quiet ? .13 : .06}/></linearGradient>
        <linearGradient id="dp-foot"><stop stop-color="var(--live)" stop-opacity="0"/><stop offset=".5" style="stop-color:color-mix(in srgb,var(--live),#f4f4f6 56%)"/><stop offset="1" stop-color="var(--live)" stop-opacity="0"/></linearGradient>
        <!-- The Dial's face: an instrument well cut round. -->
        <radialGradient id="dp-face-shade" cx=".5" cy=".05" r=".65"><stop stop-opacity={look.light ? .1 : .44}/><stop offset=".45" stop-opacity={look.light ? .035 : .154}/><stop offset=".8" stop-opacity="0"/></radialGradient>
        <linearGradient id="dp-face-rim" x2="0" y2="1"><stop stop-color="var(--ink)" stop-opacity={look.contrast ? .4 : quiet ? .16 : .1}/><stop offset="1" stop-color="var(--ink)" stop-opacity={look.contrast ? .52 : quiet ? .16 : .26}/></linearGradient>
      </defs>
      <!-- Dither: one field in a box w by h, as the native Dock draws it: a dithered fade of square
           points, the earlier row of dots, or nothing. -->
      {#snippet ridge(w: number, h: number)}
        {#if prefs.dither_accent === 'Dots'}
          {#each halftone(w, h) as [cx, cy, r, a]}<circle {cx} {cy} {r} opacity={a}/>{/each}
        {:else if prefs.dither_accent !== 'Off'}
          {#each ditherFade(w, h) as [x, y, a]}<rect {x} {y} width="1.5" height="1.5" opacity={a}/>{/each}
        {/if}
      {/snippet}
      <rect x={focus - 110} y={layout.top - .5} width="220" height="1" fill="url(#dp-rim)" opacity={engage * .9}/>
      {#if wing > 0}
        {@const h = FLOOR - layout.top}
        {@const mid = (layout.top + FLOOR) / 2 - 1}
        {@const style = prefs.dock_widget_style}
        {@const compact = style === 'Compact'}
        {@const dial = style === 'Dial'}
        {@const k = compact ? compactScale : 1}
        <!-- Compact is one line whatever the setting says. -->
        {@const split = prefs.dock_details && !compact && h >= 48}
        {@const line = split ? mid - 1 : mid + 5 * k}
        <!-- A face never outgrows a panel that a full row has scaled down. -->
        {@const face = Math.max(12, Math.min(dialSize, h - 24))}
        <!-- Dither sets a halftone ridge at the foot of each instrument, in the room left under its
             reading: this far below the middle line. A row scaled down until the reading fills its
             cell has none. -->
        {@const reach = dial ? Math.max(face / 2 + 1.5, split ? 16 : 8) : split ? 16 : compact ? 9.5 * k : 13.5}
        {@const strip = Math.min(10, (h - 2 * (separate ? WELL_INSET : PLATE_INSET)) / 2 - reach - 2)}
        <g opacity={Math.max(0, 1 - (Math.abs(lead - (leading ? wing : 0)) + Math.abs(wingWidth - wing)) / 20)}>
          <!-- The ground under each instrument. A well is always there and rises under the pointer.
               A plate is laid only under the pointer. Nothing changes place or size. -->
          {#each plates as plate, i}
            {#if plate}
              {@const inset = separate ? WELL_INSET : PLATE_INSET}
              {@const tall = h - 2 * inset}
              <!-- Corners concentric with the panel's. -->
              {@const r = Math.min(prefs.dock_shape === 'Pill' ? tall / 2 : prefs.dock_shape === 'Nook' ? 18 - inset : Math.min(20, Math.max(11, h * .245)) - inset, tall / 2, plate[1] / 2)}
              {@const half = Math.min(plate[1] * .32, Math.max(8, plate[1] * .5 - r * .6))}
              <g class="ground" class:well={separate} class:hot={over === i} class:held={held===i && over===i} transform="translate({layout.start + plate[0]} {layout.top + inset})">
                <rect class="wash" width={plate[1]} height={tall} rx={r}/>
                {#if separate}
                  {#if !quiet}<rect class="shade" width={plate[1]} height={tall} rx={r} fill="url(#dp-inset-shade)"/>{/if}
                  <rect width={plate[1]} height={tall} rx={r} fill="none" stroke="url(#dp-inset-edge)"/>
                  {#if !quiet && plate[1] > 2 * r + 1}<rect class="lip" x={r} y={tall} width={plate[1] - 2 * r} height="1" fill="url(#dp-inset-lip)"/>{/if}
                {/if}
                <rect class="lit" width={plate[1]} height={tall} rx={r} fill="none" stroke="url(#dp-lit-edge)"/>
                <!-- The accent pools at the foot, as under an icon. Dial carries it on its instruments, and Focus stays neutral. -->
                {#if !dial && !quiet}
                  <svg class="foot" x={plate[1] / 2 - half} width={2 * half} height={tall}>
                    <ellipse cx={half} cy={tall} rx={half} ry="9" fill="url(#dp-halo)" opacity={Math.min(.3 * tint, .6)}/>
                    <rect y={tall - 1.5} width={2 * half} height="1.5" rx=".75" fill="url(#dp-foot)" opacity={Math.min(.55 * tint, .9)}/>
                  </svg>
                {/if}
                <!-- The ridge keeps to the straight run between the corners. It is ink at rest and
                     takes the accent under the pointer, as the foot does. Dial stays ink. -->
                {#if dither > 0 && strip >= 5}
                  <g class="ridge" transform="translate({plate[1] / 2 - half} {tall - 2 - strip})" style:--take={dial ? 0 : Math.min(tint, 1)}>
                    <g class="ink">{@render ridge(2 * half, strip)}</g>
                    {#if !dial}<g class="live" class:paper={look.light}>{@render ridge(2 * half, strip)}</g>{/if}
                  </g>
                {/if}
              </g>
            {/if}
          {/each}
          <!-- Wells set the instruments apart on their own. The other styles share the panel across a hairline. -->
          {#if !separate}<line class="rule" x1={layout.divider} x2={layout.divider} y1={layout.top + 14} y2={FLOOR - 14}/>{/if}
          {#if prefs.show_weather}
            {@const cell = wells[0] ?? [0, cells.weather]}
            <!-- How large the sky is drawn, and how far its reading stands from it. -->
            {@const [sky, gap] = dial ? [face, DIAL_GAP] : separate ? [23, 6] : compact ? [17 * k, 5 * k] : [25, 7]}
            {#if weather}
              {@const reading = temperature(weather.c, prefs.temperature_unit)}
              {@const shown = compact ? reading.replace(/[A-Za-z]+$/, '') : reading}
              <!-- The sky and its reading are one block, with both lines on one left edge. Dial starts
                   it at the cell's edge, in step with the clock. The others centre it, on widths
                   close to the ones the native Dock measures. -->
              {@const text = Math.max(shown.length * 7.8 * k, split ? conditions[weather.sky].length * 5.6 : 0)}
              {@const from = layout.start + cell[0] + (dial ? DIAL_PAD : Math.max(4, (cell[1] - sky - gap - text) / 2))}
              {#if dial && !quiet}<circle class="halo" class:hot={over === 0} cx={from + sky / 2} cy={mid + .5} r={sky * .74} fill="url(#dp-halo)" style:--glow={Math.min(.34 * tint, .6)}/>{/if}
              <g transform="translate({from} {mid + .5 - sky / 2})"><Optic name={weather.sky} size={sky} active={activeSky} {dither} paper={look.light}/></g>
              <text class="clock start" style:font-size="{13 * k}px" x={from + sky + gap} y={line}>{shown}</text>
              {#if split}<text class="clock detail start" class:lifted={over === 0} x={from + sky + gap} y={mid + 13}>{conditions[weather.sky]}</text>{/if}
            {:else}<text class="clock" style:font-size="{13 * k}px" x={layout.start + cell[0] + cell[1] / 2} y={mid + 5 * k}>—°</text>{/if}
          {/if}
          {#if prefs.show_clock}
            {@const cell = wells[1] ?? [cells.weather, cells.clock]}
            {@const x = layout.start + cell[0]}
            <!-- The digits carry the time. AM or PM is set small beside them. -->
            {@const parts = time.match(/^(.+) ([A-Za-z]{1,3})$/)}
            <!-- Dial sets the time beside its face, on one left edge with the day. The other styles centre both. -->
            {@const at = dial ? x + DIAL_PAD + face + DIAL_GAP : x + cell[1] / 2}
            {#if dial}
              {@const r = face / 2}
              <!-- A tick at each hour and two hands. Under the pointer the rim lights, and the accent
                   traces the hour so far round to the minute hand. -->
              <g class="face" class:hot={over === 1} class:quiet transform="translate({x + DIAL_PAD + r} {mid + .5})"
                style:--turn={hands?.minute ?? 0} style:--arc={quiet ? .85 : Math.min(.55 + .4 * tint, 1)}>
                <circle class="dish" {r}/>
                {#if !quiet}<circle class="shade" {r} fill="url(#dp-face-shade)"/>{/if}
                <circle {r} fill="none" stroke="url(#dp-face-rim)"/>
                <circle class="rim" {r}/>
                {#each { length: 12 } as _, hour}
                  {@const quarter = hour % 3 === 0}
                  <line class="tick" class:quarter y1={2.5 - r} y2={2.5 - r + (quarter ? Math.max(2, r * .17) : Math.max(1.25, r * .09))} transform="rotate({hour * 30})"/>
                {/each}
                {#if hands}
                  <rect class="hand" x="-1" y={-r * .5} width="2" height={r * .64} rx="1" transform="rotate({hands.hour})"/>
                  <rect class="hand" x="-.75" y={-r * .76} width="1.5" height={r * .9} rx=".75" transform="rotate({hands.minute})"/>
                  <circle class="hand" r="2.2"/><circle r=".9" fill={look.light ? '#f6f6f4' : '#09090b'}/>
                  {#if hands.minute > 0}<circle class="arc" {r} pathLength="360" transform="rotate(-90)"/>{/if}
                {:else}<circle class="hand" r="1.6" opacity=".6"/>{/if}
              </g>
            {/if}
            <text class="clock" class:start={dial} style:font-size="{13 * k}px" x={at} y={line}>{parts ? parts[1] : time}{#if parts}<tspan class="half" class:lifted={over === 1} dx={3 * k} style:font-size="{9.5 * k}px">{parts[2]}</tspan>{/if}</text>
            {#if split}<text class="clock detail" class:start={dial} class:lifted={over === 1} x={at} y={mid + 13}>{date}</text>{/if}
          {/if}
        </g>
      {/if}
      {#each layout.slots as slot, i}
        {@const tile = tiles[i]}
        {@const url = icons[tile.key]}
        {@const x = slot.x - slot.w / 2}
        {#if i === hot}
          {#if prefs.dock_hover_light !== 'Off'}<ellipse cx={slot.x} cy={slot.y + slot.w * .5} rx={slot.w * .9} ry={slot.w * .9} fill="url(#dp-halo)" opacity={Math.min(.34 * tint * engage, .7)}/>{/if}
          <!-- Dither sets one row of halftone at the foot of the panel, under the icon and clear of
               its running mark. It comes and goes with the light above it. -->
          {#if dither > 0}
            {@const from = Math.max(slot.x - slot.w * .6, layout.left + clear)}
            {@const to = Math.min(slot.x + slot.w * .6, layout.right - clear)}
            <g class="spill" class:paper={look.light} transform="translate({from} {FLOOR - 8})" opacity={dither * Math.min(tint * engage, 1)}>{@render ridge(to - from, 7)}</g>
          {/if}
        {/if}
        {#if tile.app}
          <ellipse cx={slot.x} cy={BASE - 2} rx={slot.w * .58} ry={slot.w * .17} fill="url(#dp-shade)" opacity={(look.light ? .42 : 1) / (1 + Math.max(0, BASE - slot.y - slot.w) * .05)}/>
        {/if}
        {#if tile.weight !== 1}
          {#if tile.rule}<line class="rule" x1={slot.x} x2={slot.x} y1={layout.top + 17} y2={FLOOR - 17}/>{/if}
        {:else if !tile.app}
          <foreignObject {x} y={slot.y} width={slot.w} height={slot.w} overflow="visible">
            <Optic name={'suite'+tile.optic} size={slot.w} active={prefs.icon_micro_animations && !calm && i === hot}/>
          </foreignObject>
        {:else if previewAgents}
          <g transform="translate({x} {slot.y})" data-attention={prefs.agent_attention_style}>
            <Optic name={['T3Code','Cursor','Orca'][i]} size={slot.w}/>
            {#if prefs.monitor_agents && prefs.dock_agent_badges && !lights}
              <g transform="translate({slot.w * .68} {-slot.w * .08})">
                <Optic name={AGENTS[i][0]} size={slot.w * .42} active={prefs.icon_micro_animations && !calm && prefs.signal_mode!=='Still' && AGENTS[i][2] && (i!==2 || prefs.agent_attention_style!=='Quiet')}/>
              </g>
            {/if}
          </g>
        {:else if !url}
          {@const kind=pins.find(p=>p.id===tile.key)?.kind}
          <foreignObject {x} y={slot.y} width={slot.w} height={slot.w} overflow="visible">
            <WidgetIcon name={kind==='Folder'?'folder':kind==='Shortcut'?'external':'app'} size={slot.w}/>
          </foreignObject>
        {:else if prefs.icon_style === 'Porcelain' || prefs.icon_style === 'Carbon'}
          <rect {x} y={slot.y} width={slot.w} height={slot.w} rx={slot.w*.24} fill={prefs.icon_style==='Carbon'?'#222327':'#dde1e7'} stroke="#ffffff40"/>
          <image href={url} x={x+slot.w*.105} y={slot.y+slot.w*.105} width={slot.w*.79} height={slot.w*.79}/>
        {:else if prefs.icon_style === 'SquircleGlass'}
          <rect {x} y={slot.y} width={slot.w} height={slot.w} rx={slot.w * .27} fill="url(#dp-suite)"/>
          <rect x={x + slot.w * .028} y={slot.y + slot.w * .028} width={slot.w * .944} height={slot.w * .944} rx={slot.w * .25} fill="url(#dp-well)"/>
          <image href={url} x={x + slot.w * .15} y={slot.y + slot.w * .15} width={slot.w * .7} height={slot.w * .7}/>
        {:else}
          <image href={url} {x} y={slot.y} width={slot.w} height={slot.w} class:mono={prefs.icon_style === 'Monochrome'}/>
        {/if}
        {#if tile.windows > 0 || (scene === 'Launch' && i === actor)}
          {@const twin = tile.windows > 1}
          <!-- dock::Dock::mark: a short bar for an app that runs, a long bright one for the app in use,
               and a second piece for more windows. The first running app stands for the one in use. -->
          {@const front = i === actor && scene !== 'Launch'}
          {@const near = i === hot ? engage : 0}
          {@const first = (front ? twin ? 13 : 18 : 7) + 2 * near}
          {@const second = twin ? front ? 5 : 7 : 0}
          {@const from = slot.x - (first + second + (twin ? 3 : 0)) / 2}
          {@const pieces = [[from, first, front ? 1 : near], ...twin ? [[from + first + 3, second, near]] : []]}
          <g opacity={Math.min(1,prefs.indicator_intensity/100)} style:filter={!quiet&&!prefs.increase_contrast&&prefs.indicator_intensity>100?'drop-shadow(0 0 '+(prefs.indicator_intensity-100)/18+'px white)':'none'}>
          {#if prefs.running_indicator === 'LuminousBar'}
            {#each pieces as [x, w, t]}
              {@const tall = 2.5 + .7 * t}
              <rect class="mark" class:glow={!quiet&&!prefs.increase_contrast&&!dither} {x} y={MARK - tall / 2} width={w} height={tall} rx={dither ? 0 : tall / 2} opacity={prefs.increase_contrast ? 1 : .6 + .4 * t}/>
            {/each}
          {:else if prefs.running_indicator === 'SubtleDot'}
            <g class="window-tabs" transform="translate({slot.x-(twin?5.5:4)} {MARK-(twin?1.5:2.5)})" fill="none" stroke="var(--ink)" stroke-width={prefs.increase_contrast?1.55:1.18} stroke-linejoin="round" opacity={prefs.increase_contrast || front ? 1 : .72 + .28 * near}>
              {#if twin}<path d="M3-2h7v4"/>{/if}
              <rect width="7.6" height="4.8" rx="1.25" fill={front ? 'var(--ink)' : 'none'}/><path d="M.4.6h6.8"/>
            </g>
          {:else}
            {@const tall = front || near > .5 ? 2 : 1}
            {#each pieces as [x, w, t]}<rect class="mark" {x} y={MARK - tall / 2 + .5} width={w} height={tall} opacity={.6 + .4 * t}/>{/each}
          {/if}
          </g>
        {/if}
      {/each}
    </svg>
    <!-- Status lights: the LED tile the Dock sets in place of an agent's emblem, in the emblem's
         place and at its size, played from the frames the native renderer sends. -->
    {#if previewAgents && lights && prefs.monitor_agents && prefs.dock_agent_badges}
      {#each layout.slots as slot, i}
        {@const badge = Math.min(22, Math.max(14, slot.w * .42))}
        <div class="light" style:transform="translate({slot.x + slot.w / 2 - badge * .76}px,{slot.y - badge * .2}px)">
          <SignalLight state={AGENTS[i][1]} size={badge} active={!calm && AGENTS[i][2]} preview/>
        </div>
      {/each}
    {/if}
    <!-- The short stage fits this week of the calendar. The desktop has the full month. -->
    {#if detail >= 0 && detail===instrumentIndex && plates[detail]}
      {@const [x, span] = plates[detail]!}
      {@const w = detail===1 ? 216 : 272}
      {@const height=detail===1?86:96}
      <div class="tip detail" style="{tip.style};width:{w}px;height:{height}px;transform:translate({Math.min(Math.max(layout.start + x + span / 2, w / 2 + 8), W - w / 2 - 8) - w / 2}px,{layout.top-height-10}px)">
        <Sheet d={round(0,0,w,height,13)} {w} h={height} look={tip}/>
        {#if detail===1}
          <div class="day-head"><b>{week.title}</b>{#if points}<b class="set"><Points text={time.split(' ')[0]} height={11}/>{time.split(' ')[1] ?? ''}</b>{:else}<b>{time}</b>{/if}</div>
          <div class="week">
            {#each week.days as day}
              <div><span>{day.day}</span><b class:today={day.today} class:square={points}>{day.date}</b></div>
            {/each}
          </div>
        {:else if weather}
          {#if !quiet && !tip.contrast && !printed}<div class="weather-light" style:--sky={light[weather.sky]}></div>{/if}
          <div class="sky-head">
            {#if points}<Points text={temperature(weather.c,prefs.temperature_unit).slice(0,-1)} height={20}/>{:else}<strong>{temperature(weather.c,prefs.temperature_unit)}</strong>{/if}
            <div><b>{weather.city}</b><span>{phrases[weather.sky]}</span></div>
            {#if printed}<Sky sky={weather.sky} width={82} height={40}/>{:else}<Optic name={weather.sky} size={36} active={activeSky} {dither} paper={tip.light}/>{/if}
          </div>
          <div class="conditions">
            {#each weather.metrics?.slice(0,4)??[] as [label,value]}<div><span>{label}</span><b>{value}</b></div>{/each}
          </div>
        {:else}<b>Weather</b><span>No reading yet</span>{/if}
      </div>
    {/if}
    {#if hot >= 0}
      {@const slot = layout.slots[index]}
      {@const name = tiles[index].name}
      {@const label = name.length > 21 ? name.slice(0, 21) + '…' : name}
      {@const above = BASE - layout.s * (1 + prefs.magnification * (1 + prefs.hover_lift / 100))}
      {#if card}
        {@const w = edge}
        {@const h = Math.min(edge * 9 / 16 + 30,Math.max(68,above + 20))}
        <div class="tip peek" style="{tip.style};width:{w}px;height:{h}px;opacity:{prefs.magnification?engage:1};transform:translate({Math.min(Math.max(slot.x, w / 2 + 8), W - w / 2 - 8) - w / 2}px,{Math.max(-36,above - h - 12)}px)">
          <Sheet d={round(0, 0, w, h, 11)} {w} {h} look={tip}/>
          <b>{prefs.preview_private?'Window 1':label}</b><i class="x" aria-hidden="true"></i>
          <span class="shot" class:private={prefs.preview_private} style:height="{h-34}px">
            {#if icons[tiles[index].key]}<img src={icons[tiles[index].key]} alt=""/>{/if}
          </span>
        </div>
      {:else}
        {@const w = Math.max(58, label.length * 7.1 + 26)}
        <div class="tip" style="{tip.style};width:{w}px;height:28px;opacity:{prefs.magnification?engage:1};transform:translate({Math.min(Math.max(slot.x, w / 2 + 8), W - w / 2 - 8) - w / 2}px,{above - 36}px)">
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
  .floating > svg {position:absolute;inset:0;width:100%;height:100%;overflow:visible}
  .rule {stroke:var(--ink);stroke-opacity:.18}
  /* What the pointer lights comes up in an eighth of a second and leaves in a fifth, as
     render::Hover fades it on the desktop. */
  .ground .wash {fill:var(--ink);fill-opacity:0;transition:fill-opacity 195ms ease-in-out}
  .ground.well .wash {fill-opacity:.05}
  .ground.hot .wash {fill-opacity:.07}
  .ground.hot.held .wash {fill-opacity:.105}
  .ground.well.hot .wash {fill-opacity:.1}
  .ground.well.hot.held .wash {fill-opacity:.135}
  .ground :is(.lit,.foot,.lip,.shade) {transition:opacity 195ms ease-in-out}
  .ground :is(.lit,.foot) {opacity:0}
  .ground .lip {opacity:.625}
  .ground.hot :is(.lit,.foot,.lip) {opacity:1}
  .ground.hot .shade {opacity:.28}
  .halo {opacity:0;transition:opacity 195ms ease-in-out}
  .halo.hot {opacity:var(--glow)}
  .face .dish {fill:var(--ink);fill-opacity:.07}
  .face .rim {fill:none;stroke:var(--ink);stroke-opacity:0}
  .face .tick {stroke:var(--ink);stroke-opacity:.36}
  .face .tick.quarter {stroke-width:1.25;stroke-opacity:.74}
  .face .hand {fill:var(--ink)}
  .face .arc {fill:none;stroke:color-mix(in srgb,var(--live),#f4f4f6 30%);stroke-width:1.75;stroke-linecap:round;stroke-dasharray:0 360;opacity:0}
  .face.quiet .arc {stroke:var(--ink)}
  .face :is(.dish,.rim,.tick,.shade,.arc) {transition:fill-opacity 195ms ease-in-out,stroke-opacity 195ms ease-in-out,opacity 195ms ease-in-out,stroke-dasharray 195ms ease-in-out}
  .face.hot .dish {fill-opacity:.105}
  .face.hot .rim {stroke-opacity:.3}
  .face.hot .tick:not(.quarter) {stroke-opacity:.5}
  .face.hot .shade {opacity:.5}
  .face.hot .arc {stroke-dasharray:var(--turn) 360;opacity:var(--arc)}
  /* Dither. A ridge is ink at rest, at three fifths of its strength. Under the pointer it comes
     up to full and gives the accent the share its tint asks for. */
  .ridge :is(.ink,.live) {transition:opacity 195ms ease-in-out}
  .ridge .ink {fill:var(--ink);opacity:calc(var(--dither) * .6)}
  .ridge .live, .spill {fill:color-mix(in srgb,var(--live),#f4f4f6 35%)}
  .ridge .live.paper, .spill.paper {fill:var(--live)}
  .ridge .live {opacity:0}
  .ground.hot .ridge .ink {opacity:calc(var(--dither) * (1 - var(--take)))}
  .ground.hot .ridge .live {opacity:calc(var(--dither) * var(--take))}
  .light {position:absolute;left:0;top:0;pointer-events:none}
  .ground.hot *, .halo.hot, .face.hot *, .clock.detail.lifted, .half.lifted {transition-duration:125ms}
  .clock {fill:var(--ink);font:600 13px var(--face-ui);font-variant-numeric:tabular-nums;text-anchor:middle}
  .clock.start {text-anchor:start}
  .clock.detail {font:500 10.5px var(--face-ui);opacity:.81;transition:opacity 195ms ease-in-out}
  .clock.detail.lifted {opacity:1}
  .half {font-family:var(--face-ui);font-weight:600;fill-opacity:.78;transition:fill-opacity 195ms ease-in-out}
  .half.lifted {fill-opacity:1}
  /* Reduced motion and fades turned off show the same light with no fade. */
  .calm :is(.ground *,.halo,.face *,.clock,.half) {transition:none}
  .calm .tip.detail {animation:none}
  .mono {filter:grayscale(1) brightness(1.14) contrast(1.05)}
  .mark {fill:var(--ink)}
  .glow {filter:drop-shadow(0 0 3px rgb(var(--ink-rgb) / .55))}
  .tip {position:absolute;left:0;top:0;display:grid;place-items:center;color:var(--ink);transition:transform 56ms var(--ease-out)}
  .tip.peek {transition-duration:130ms}
  .tip b {position:relative;font:600 13px var(--face-ui);white-space:nowrap}
  .tip.detail {grid-template-columns:minmax(0,1fr);align-content:center;gap:1px;transition:none;pointer-events:none;animation:dp-detail 125ms ease-out}
  .detail b {font-size:12px}
  .tip.detail {padding:8px 12px;font-variant-numeric:tabular-nums}
  .week,.day-head,.sky-head,.conditions{position:relative;width:100%;display:flex;align-items:center;justify-content:space-between}
  .day-head{border-bottom:1px solid rgb(var(--ink-rgb) / .12);padding-bottom:6px}
  .weather-light{position:absolute;inset:0;border-radius:13px;background:radial-gradient(ellipse 48% 100% at 88% 12%,var(--sky),transparent);opacity:.28}
  .sky-head{gap:10px}
  .sky-head>div{flex:1;min-width:0}
  .sky-head strong{font-size:23px;font-weight:550}
  .sky-head b,.sky-head span,.conditions b{display:block;text-overflow:ellipsis;overflow:hidden}
  .week{padding-top:5px}
  .week>div{text-align:center;flex:1}
  .week b{display:grid;place-items:center;width:20px;height:20px;margin:2px auto 0;font-size:11px;border-radius:50%}
  .day-head .set{display:flex;align-items:center;gap:4px;font-size:9.5px}
  .week .today{background:var(--live);color:var(--live-ink,#fff)}
  .week .today.square{border-radius:5px}
  .conditions{padding-top:9px;gap:8px}
  .conditions>div{min-width:0}
  .conditions b{font-size:11.5px;margin-top:1px}
  .detail span {position:relative;font:500 10.5px var(--face-ui);opacity:.74;white-space:nowrap}
  @keyframes dp-detail {from {opacity:0}}
  .peek {grid-template:22px 1fr / minmax(0,1fr) 16px;padding:2px 6px 6px;place-items:center start}
  .peek b {font-size:10.75px;font-weight:550;padding-left:3px;max-width:100%;overflow:hidden;text-overflow:ellipsis}
  .x {position:relative;width:14px;height:14px;border-radius:var(--c-xs);background:rgb(var(--ink-rgb) / .065);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .1)}
  .x::before,.x::after {content:'';position:absolute;left:3px;top:6.5px;width:8px;height:1px;background:var(--ink);opacity:.84;transform:rotate(45deg)}
  .x::after {transform:rotate(-45deg)}
  .shot {position:relative;grid-column:1/-1;width:100%;border-radius:6px;display:grid;place-items:center;overflow:hidden;
    background:linear-gradient(180deg,#3e424c 0 13%,transparent 13%),linear-gradient(90deg,#282a31 0 20%,#202126 20%);box-shadow:inset 0 0 0 1px #ffffff18}
  .shot:not(.private)::before {content:'';position:absolute;top:24%;left:4%;width:11%;height:3px;border-radius:2px;background:#a4a7b650;box-shadow:0 6px #a4a7b630,0 12px #a4a7b630}
  .shot img {position:absolute;left:60%;top:56%;transform:translate(-50%,-50%);height:58%;width:auto;aspect-ratio:1}
  .shot.private {background:rgb(var(--ink-rgb) / .055);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .08)}
  .shot.private img {left:50%;top:50%}
</style>
