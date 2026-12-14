<script lang="ts" module>
  /** The box the Notch is drawn in. The stage scales it to fit. */
  export const W = 500, H = 266
</script>
<script lang="ts">
  /** The Notch, drawn with the native outline and sizes: hanging from the screen edge, floating
   *  as a pill, or resting as a hairline. Width leads and height follows on each change of
   *  state, and the content of two states cross-fades while the shape travels. */
  import VoiceOrb from './VoiceOrb.svelte'
  import Preview from './Preview.svelte'
  import Sheet from './Sheet.svelte'
  import Icon, { glyphFor } from './Icon.svelte'
  let { mood, style, visual, animate, peek, look, hover = false, calm = false, quick = [] }: {
    mood: string; style: string; visual: string; animate: boolean; peek: boolean
    look: { style: string; light: boolean; glass: boolean }
    hover?: boolean; calm?: boolean; quick?: [string, string][]
  } = $props()

  const GAP = 6
  const phase = $derived(mood === 'Rest' || mood === 'Glance' || mood === 'Expanded' ? mood : 'Active')
  const label = $derived(({ Listening: 'Listening', Thinking: 'Thinking', Speaking: 'Speaking', 'Searching Web': 'Searching web' } as Record<string, string>)[mood] ?? '')
  let over = $state(false)
  const peeking = $derived((over || hover) && peek && phase === 'Rest')
  const goal = $derived.by(() => {
    if (phase === 'Glance') return [244, 36]
    if (phase === 'Active') return [372, 64]
    if (phase === 'Expanded') return [452, 244]
    return style === 'MinimalHairline' ? (peeking ? [124, 24] : [64, 5]) : [peeking ? 124 : 112, 24]
  })
  let w = $state(112), h = $state(24), float = $state(0)
  let vw = 0, vh = 0, raf = 0, last = 0

  // An underdamped spring per axis. Width is the stiffer of the two.
  function sway(x: number, v: number, to: number, rate: number, zeta: number, dt: number) {
    const d = x - to, wd = rate * Math.sqrt(1 - zeta * zeta), b = (v + zeta * rate * d) / wd
    const e = Math.exp(-zeta * rate * dt), s = Math.sin(wd * dt), c = Math.cos(wd * dt)
    return [to + e * (d * c + b * s), e * ((b * wd - zeta * rate * d) * c - (d * wd + zeta * rate * b) * s)]
  }
  function frame(now: number) {
    const dt = Math.min((now - last) / 1000, .05); last = now
    const [tw, th] = goal, grow = w < tw, to = style === 'HardwareNotch' ? 0 : 1
    ;[w, vw] = sway(w, vw, tw, grow ? 19 : 15, .8, dt)
    ;[h, vh] = sway(h, vh, th, grow ? 16.5 : 14, .88, dt)
    float = to + (float - to) * Math.exp(-15 * dt)
    const still = Math.abs(w - tw) < .05 && Math.abs(h - th) < .05 && Math.abs(vw) < .5 && Math.abs(vh) < .5 && Math.abs(float - to) < .004
    if (still) { w = tw; h = th; vw = vh = 0; float = to; raf = 0 } else raf = requestAnimationFrame(frame)
  }
  $effect(() => {
    const [tw, th] = goal, to = style === 'HardwareNotch' ? 0 : 1
    if (calm) { w = tw; h = th; float = to; vw = vh = 0 }
    else if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) }
  })
  $effect(() => () => cancelAnimationFrame(raf))

  const outline = $derived.by(() => {
    const f = float, l = 250 - w / 2, r = 250 + w / 2, top = GAP * f, bottom = GAP * f + h
    const b = Math.min(Math.min(h * (.54 - .04 * f), 26), h / 2, w / 2)
    const e = Math.max(b - h, Math.min(h - b, 11 * Math.max(0, 1 - 2 * f) - b * Math.max(0, 2 * f - 1)))
    const [k, j] = e >= 0 ? [.36, .27] : [.4, .4], rise = Math.abs(e)
    return `M${l - e} ${top}L${r + e} ${top}C${r + e * k} ${top} ${r} ${top + rise * j} ${r} ${top + rise}L${r} ${bottom - b}C${r} ${bottom - b * .4} ${r - b * .4} ${bottom} ${r - b} ${bottom}L${l + b} ${bottom}C${l + b * .4} ${bottom} ${l} ${bottom - b * .4} ${l} ${bottom - b}L${l} ${top + rise}C${l} ${top + rise * j} ${l - e * k} ${top} ${l - e} ${top}Z`
  })
  // Content keeps its native size and scales down while the shape is still smaller than it.
  const fit = (sw: number, sh: number) => Math.min(w / sw, h / sh, 1)
  const orb = $derived(mood === 'Searching Web' ? 'searching' : mood === 'Thinking' ? 'thinking' : mood === 'Speaking' ? 'speaking' : 'listening')
</script>

<div class="native" class:calm class:light={look.light} style="{look.style};width:{W}px;height:{H}px" role="img" aria-label="Notch preview, {mood}" onpointerenter={() => over = true} onpointerleave={() => over = false}>
  <Sheet d={outline} w={W} h={H} {look}/>
  <svg viewBox="0 0 {W} {H}" aria-hidden="true"><path class="peek" class:on={peeking} d={outline}/></svg>
  <div class="layer" class:on={phase === 'Rest'} style:transform="translateY({GAP * float + (h - 24 * fit(112, 24)) / 2}px) scale({fit(112, 24)})" style:height="24px">
    <i class="grip" class:wide={peeking}></i>
  </div>
  <div class="layer glance" class:on={phase === 'Glance'} style:transform="translateY({GAP * float + (h - 36 * fit(244, 36)) / 2}px) scale({fit(244, 36)})" style:height="36px">
    <i class="art"></i><b>Afterglow</b>
    <span class="bars" class:live={phase === 'Glance' && !calm}>{#each Array(9) as _, i}<i style:--i={i} style:height="{4 + 12 * Math.abs(Math.sin(i * .9 + .6))}px"></i>{/each}</span>
  </div>
  <div class="layer active" class:on={phase === 'Active'} style:transform="translateY({GAP * float + (h - 64 * fit(372, 64)) / 2}px) scale({fit(372, 64)})" style:height="64px">
    <span class="orb"><VoiceOrb size={52} state={phase === 'Active' ? orb : 'idle'} level={.78} light={look.light} animate={phase === 'Active' && animate}/></span>
    <div class="voice"><b>{label}</b><time>0:18</time>
      <Preview kind={visual} live={phase === 'Active' && animate} {calm} box="0 11 192 30"/>
    </div>
    <span class="ghost"><Icon name="close" size={16}/></span>
    <span class="accept"><Icon name="check" size={18}/></span>
  </div>
  <div class="layer hub" class:on={phase === 'Expanded'} style:transform="translateY({GAP * float + (h - 244 * fit(452, 244)) / 2}px) scale({fit(452, 244)})" style:height="244px">
    <div class="tabs"><b><Icon name="dock" size={14}/>Hub</b><span><Icon name="folder" size={14}/>Shelf</span><span><Icon name="control" size={14}/>Controls</span><Icon name="close" size={15}/></div>
    <div class="now">
      <i class="art big"></i>
      <div><b>Afterglow</b><span>Mira Vale</span>
        <i class="scrub"><i></i></i>
        <p><time>1:24</time><Icon name="prev" size={18}/><Icon name="pause" size={22}/><Icon name="next" size={18}/><time>3:44</time></p>
      </div>
    </div>
    <div class="strip">
      {#each quick.slice(0, 3) as [name, status]}
        <!-- The device cell names the device, as the Notch does. -->
        <span><Icon name={glyphFor(name)} size={14}/>{#if name === 'Output device'}<b>{status}</b>{:else}{name}<em>{status}</em>{/if}</span>
      {:else}<span class="none">Choose quick controls in Control Visibility</span>{/each}
    </div>
    <div class="shelf"><Icon name="folder" size={15}/><b>File Shelf</b><span>Drop files here</span></div>
  </div>
</div>

<style>
  .native {position:relative;flex:none;color:var(--ink);--paper:#09090b}
  .light {--paper:#f8f8fc}
  svg {position:absolute;inset:0;overflow:visible}
  .peek {fill:var(--live);fill-opacity:.1;stroke:var(--ink);stroke-opacity:.34;opacity:0;transition:opacity 240ms var(--ease-out)}
  .peek.on {opacity:1;animation:breathe 2.4s ease-in-out infinite}
  @keyframes breathe {50% {fill-opacity:.17}}
  .layer {position:absolute;left:0;top:0;width:500px;transform-origin:250px 0;display:flex;align-items:center;opacity:0;visibility:hidden;transition:opacity 235ms var(--ease-std),visibility 0s 235ms}
  .layer.on {opacity:1;visibility:visible;transition:opacity 235ms var(--ease-std)}
  .grip {margin:9px auto 0;width:14px;height:2.5px;border-radius:2px;background:var(--ink);opacity:.16;transition:width 240ms var(--ease-out),opacity 240ms}
  .grip.wide {width:22px;opacity:.62}
  .art {flex:none;width:24px;height:24px;border-radius:6px;background:radial-gradient(circle at 59% 43%,#fff1c9 0 16%,#ffb38a 17%,#b8508f 46%,#4e2b99 78%);box-shadow:inset 0 1px 0 #ffffff55,0 2px 6px #0009}
  .glance {padding:0 140px;gap:10px;font-size:13px;font-weight:600}
  .glance b {flex:1}
  .bars {display:flex;align-items:center;gap:1.5px;height:17px}
  .bars i {width:2.5px;border-radius:1.25px;background:linear-gradient(var(--ink),var(--ink-2));transform-origin:50% 50%}
  .bars.live i {animation:bar 1.1s ease-in-out calc(var(--i)*-.13s) infinite alternate}
  @keyframes bar {to {transform:scaleY(.3)}}
  .active {padding:0 80px 0 74px;gap:4px}
  .orb {flex:none;width:52px;height:52px;display:grid;place-items:center}
  .voice {flex:1;min-width:0;display:grid;grid-template-columns:1fr auto;align-items:center;font-size:13px;font-weight:600;line-height:20px;margin-top:-2px}
  .voice time,.now time {font:500 11.5px var(--face-mono);color:var(--ink-2)}
  .voice :global(svg) {grid-column:1/-1;width:194px!important;height:30px!important;margin-top:-2px;overflow:visible}
  .ghost,.accept {flex:none;width:34px;height:34px;border-radius:8px;display:grid;place-items:center}
  .ghost {background:rgb(var(--ink-rgb) / .08);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .07);margin-left:6px}
  .accept {background:var(--ink);color:var(--paper);margin-left:17px}
  .hub {flex-direction:column;align-items:stretch;padding:13px 44px 0;font-size:12px}
  .tabs {display:flex;align-items:center;gap:6px;height:33px;color:var(--ink-2);border-bottom:1px solid rgb(var(--ink-rgb) / .11)}
  .tabs b,.tabs span {display:flex;align-items:center;gap:7px;padding:0 12px;height:27px;font-weight:600}
  .tabs b {color:var(--ink);box-shadow:0 5px 0 -3px var(--ink)}
  .tabs > :global(svg) {margin-left:auto}
  .now {display:flex;gap:19px;padding:7px 2px 9px;align-items:center}
  .art.big {width:96px;height:96px;border-radius:15px;box-shadow:inset 0 1px 0 #ffffff55,0 8px 22px -6px #b8508f99}
  .now div {flex:1;display:grid;gap:1px}
  .now b {font-size:19px;letter-spacing:-.02em;line-height:24px}
  .now span {color:var(--ink-2);font-size:13px}
  .scrub {display:block;height:4px;border-radius:2px;background:rgb(var(--ink-rgb) / .15);margin:11px 0 7px}
  .scrub i {display:block;width:38%;height:100%;border-radius:2px;background:linear-gradient(90deg,var(--line),var(--ink))}
  .now p {margin:0;display:flex;align-items:center;justify-content:center;gap:19px}
  .now p time:first-child {margin-right:auto}
  .now p time:last-child {margin-left:auto}
  .strip,.shelf {display:flex;align-items:center;border-radius:8px;background:rgb(var(--ink-rgb) / .05);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .08)}
  .strip {height:35px}
  .strip span {flex:1;display:flex;align-items:center;gap:7px;padding:0 11px;font-weight:600;min-width:0;white-space:nowrap;overflow:hidden}
  .strip span :global(svg) {flex:none}
  .strip b {min-width:0;overflow:hidden;text-overflow:ellipsis;font-weight:600}
  .strip span+span {box-shadow:-1px 0 0 rgb(var(--ink-rgb) / .12)}
  .strip em {margin-left:auto;padding-left:4px;min-width:0;overflow:hidden;text-overflow:ellipsis;font:500 11px var(--face-mono);color:var(--ink-2);font-style:normal}
  .strip .none {justify-content:center;color:var(--ink-2);font-weight:450}
  .shelf {height:30px;margin-top:6px;gap:9px;padding:0 14px;font-weight:600;background:none;box-shadow:none;border:1px dashed rgb(var(--ink-rgb) / .24)}
  .shelf span {margin-left:auto;color:var(--ink-2);font-weight:450}
  .calm * {animation:none!important;transition:none!important}
</style>
