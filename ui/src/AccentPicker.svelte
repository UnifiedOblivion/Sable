<script lang="ts" module>
  import { PRESETS, hex, normalized, ramp } from './accent'
  const READY_PRESETS = PRESETS.map(p => ({ ...p, norm: normalized(p.pick), swatch: hex(ramp(p.pick).live) }))
</script>
<script lang="ts">
  /** The accent picker: a tone pad for lightness and richness, a hue track round the whole wheel,
   *  starting points, a hex field, and the five tokens built from the pick with the step each
   *  surface uses as text. Every colour comes from `accent.ts`, the shell's own arithmetic, so
   *  nothing here can be picked that the shell would draw differently. */
  import { L_MAX, L_MIN, SURFACES, cmax, contrast, fillTonePad, fromRgb, on, parseHex, rgb, type Accent } from './accent'
  let { value, onchange }: { value: Accent; onchange: (a: Accent) => void } = $props()

  const pick = $derived(normalized(value))
  const tokens = $derived(ramp(pick))
  const most = $derived(cmax(pick.lightness, pick.hue))
  const at = $derived({ x: most > 0 ? Math.min(1, pick.chroma / most) : 0, y: (L_MAX - pick.lightness) / (L_MAX - L_MIN) })
  const steps = $derived([['Deep', tokens.deep], ['Live', tokens.live], ['Live 2', tokens.live2], ['Pale', tokens.pale], ['Ink', tokens.ink]] as [string, number][])
  const checks = $derived(SURFACES.map(([name, surface]) => {
    const [step, colour] = on(pick, surface)
    return { name, surface, step, colour, ratio: contrast(colour, surface) }
  }))
  const track = $derived(`linear-gradient(90deg,${Array.from({ length: 37 }, (_, i) => hex(rgb(pick.lightness, Math.max(pick.chroma, .05), i * 10))).join(',')})`)
  const preset = $derived(READY_PRESETS.find(p => Math.abs(p.norm.hue - pick.hue) < .5 && Math.abs(p.norm.chroma - pick.chroma) < .004 && Math.abs(p.norm.lightness - pick.lightness) < .004)?.name)

  let pad = $state<HTMLCanvasElement>()
  let padImg: ImageData | null = null
  let typed = $state<string | null>(null)
  const set = (a: Accent) => onchange(normalized(a))

  // The pad is repainted only when the hue moves: every cell is the colour that cell picks.
  const hue = $derived(pick.hue)
  $effect(() => {
    const g = pad?.getContext('2d')
    if (!g || !pad) return
    const w = pad.width, h = pad.height
    if (!padImg || padImg.width !== w || padImg.height !== h) padImg = g.createImageData(w, h)
    fillTonePad(padImg.data, w, h, hue)
    g.putImageData(padImg, 0, 0)
  })
  function tone(x: number, y: number) {
    const lightness = L_MAX - (L_MAX - L_MIN) * Math.min(1, Math.max(0, y))
    set({ hue: pick.hue, lightness, chroma: cmax(lightness, pick.hue) * Math.min(1, Math.max(0, x)) })
  }
  function drag(e: PointerEvent) {
    if (e.type === 'pointerdown') pad!.setPointerCapture(e.pointerId)
    else if (!pad!.hasPointerCapture(e.pointerId)) return
    const b = pad!.getBoundingClientRect()
    tone((e.clientX - b.left) / b.width, (e.clientY - b.top) / b.height)
  }
  function nudge(e: KeyboardEvent) {
    const step = e.shiftKey ? .1 : .02
    const move: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }
    const d = move[e.key]
    if (!d) return
    e.preventDefault()
    tone(at.x + d[0], at.y + d[1])
  }
  function commit() {
    const n = typed === null ? null : parseHex(typed)
    if (n !== null) set(fromRgb(n))
    typed = null
  }
  function walk(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const all = Array.from((e.currentTarget as HTMLElement).querySelectorAll('button')), n = all.length, at = all.indexOf(e.target as HTMLButtonElement)
    const to = ({ ArrowRight: (at + 1) % n, ArrowDown: (at + 1) % n, ArrowLeft: (at + n - 1) % n, ArrowUp: (at + n - 1) % n, Home: 0, End: n - 1 } as Record<string, number>)[e.key]
    if (at < 0 || to === undefined) return
    e.preventDefault()
    set(READY_PRESETS[to].pick)
    all[to].focus()
  }
</script>

<div class="picker">
  <div class="pad">
    <canvas bind:this={pad} width="96" height="60" role="slider" tabindex="0" aria-label="Tone: lightness and richness"
      aria-valuenow={Math.round(pick.lightness * 100)} aria-valuemin={L_MIN * 100} aria-valuemax={L_MAX * 100}
      aria-valuetext="Lightness {Math.round(pick.lightness * 100)}%, richness {Math.round(at.x * 100)}%"
      onpointerdown={drag} onpointermove={drag} onkeydown={nudge}></canvas>
    <i style:left="{at.x * 100}%" style:top="{at.y * 100}%" style:background={hex(tokens.live)}></i>
    <small>Up is lighter<span>Right is richer</span></small>
  </div>
  <div class="side">
    <label class="hue">
      <span>Hue<output>{Math.round(pick.hue)}°</output></span>
      <input type="range" min="0" max="360" step="1" value={pick.hue} aria-label="Hue" aria-valuetext="{Math.round(pick.hue)} degrees"
        style:--track={track} style:--c={hex(tokens.live)} oninput={e => set({ ...pick, hue: +e.currentTarget.value % 360 })}/>
    </label>
    <!-- One stop for Tab. With a color of your own on, that is the first of them. -->
    <div class="presets" role="radiogroup" aria-label="Starting colors" tabindex="-1" onkeydown={walk}>
      {#each READY_PRESETS as p, i (p.name)}
        <button role="radio" aria-checked={preset === p.name} aria-label={p.name} data-tip={p.name} tabindex={(READY_PRESETS.some(x => x.name === preset) ? preset === p.name : i === 0) ? 0 : -1} style:--c={p.swatch} onclick={() => set(p.pick)}></button>
      {/each}
    </div>
    <div class="tokens">
      <label class="hex">
        <span>Hex</span>
        <input type="text" spellcheck="false" maxlength="7" aria-label="Accent as a hex color" aria-invalid={typed !== null && parseHex(typed) === null}
          value={typed ?? hex(tokens.live).toUpperCase()} oninput={e => { typed = e.currentTarget.value; const n = parseHex(typed); if (n !== null) set(fromRgb(n)) }}
          onblur={commit} onkeydown={e => { if (e.key === 'Enter') e.currentTarget.blur() }}/>
      </label>
      <ol class="ramp" aria-label="Accent tokens">
        {#each steps as [name, colour]}
          <li><i style:background={hex(colour)}></i><b>{name}</b><code>{hex(colour).toUpperCase()}</code></li>
        {/each}
      </ol>
    </div>
  </div>
  <ul class="checks" aria-label="Accent as text on each material">
    {#each checks as c}
      <li style:background={hex(c.surface)} style:color={hex(c.colour)} class:pale={c.step === 'Deep'}>
        <b>{c.name}</b>
        <span>{c.step} <strong>{c.ratio.toFixed(1)}:1</strong></span>
        <em>AA</em>
      </li>
    {/each}
  </ul>
  <p>Every color you can pick here stays readable. A dark material uses a paler step of it for text, and Light Liquid Glass uses the deepest.</p>
</div>

<style>
  .picker {display:grid;grid-template-columns:236px minmax(0,1fr);gap:16px 22px;padding:18px}
  .pad {position:relative;align-self:start}
  canvas {display:block;width:100%;height:148px;border-radius:10px;cursor:crosshair;touch-action:none;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .14)}
  canvas:focus-visible {outline:2px solid var(--focus-ring);outline-offset:3px}
  .pad i {position:absolute;width:16px;height:16px;margin:-8px;border-radius:50%;border:2.5px solid #fff;box-shadow:0 1px 5px rgb(0 0 0 / .7),inset 0 0 0 1px rgb(0 0 0 / .25);pointer-events:none}
  .pad small {display:flex;justify-content:space-between;margin-top:7px;font-size:11.5px;color:var(--text-3)}
  .side {display:grid;gap:14px;align-content:start;min-width:0}
  .hue span {display:flex;justify-content:space-between;font-size:12.5px;color:var(--text-2);margin-bottom:5px}
  output {font:500 12px var(--face-mono);color:var(--text);min-width:0}
  .hue input {appearance:none;display:block;width:100%;height:24px;margin:0;background:transparent;cursor:pointer;border-radius:var(--c-xs)}
  .hue input::-webkit-slider-runnable-track {height:10px;border-radius:5px;background:var(--track);box-shadow:inset 0 0 0 1px rgb(255 255 255 / .12),inset 0 1px 2px rgb(0 0 0 / .4)}
  .hue input::-webkit-slider-thumb {appearance:none;width:18px;height:18px;margin-top:-4px;border-radius:50%;background:var(--c);border:2.5px solid #fff;box-shadow:0 2px 6px rgb(0 0 0 / .6)}
  .hue input:focus-visible {outline:2px solid var(--focus-ring);outline-offset:3px}
  .presets {display:flex;flex-wrap:wrap;gap:8px}
  .presets button {width:24px;height:24px;border-radius:7px;background:var(--c);box-shadow:inset 0 1px 0 rgb(255 255 255 / .3),inset 0 0 0 1px rgb(0 0 0 / .25)}
  .presets button:hover:not(:disabled) {background:var(--c);transform:scale(1.12)}
  .presets [aria-checked=true] {box-shadow:inset 0 1px 0 rgb(255 255 255 / .3),0 0 0 2px #121215,0 0 0 3.5px var(--primary-bg)}
  .tokens {display:flex;gap:14px;align-items:stretch;min-width:0}
  .hex {display:grid;gap:5px;align-content:start;font-size:12.5px;color:var(--text-2)}
  .hex input {width:92px;height:32px;padding:0 10px;font:500 13px var(--face-mono);color:var(--text);background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--r-md);box-shadow:var(--recess);user-select:text;text-transform:uppercase}
  .hex input:focus-visible {outline:none;border-color:var(--live-2)}
  .hex input[aria-invalid=true] {border-color:var(--danger)}
  .ramp {flex:1;display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:6px;margin:0;padding:0;list-style:none;min-width:0}
  .ramp li {display:grid;gap:2px;font-size:11.5px;min-width:0}
  .ramp i {height:26px;border-radius:6px;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .16)}
  .ramp b {font-weight:560;margin-top:3px}
  code {font:500 10.5px var(--face-mono);color:var(--text-3)}
  .checks {grid-column:1/-1;display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:8px;margin:0;padding:0;list-style:none}
  .checks li {display:grid;grid-template-columns:1fr auto;gap:1px 8px;align-items:center;padding:10px 12px;border-radius:9px;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .1);font-size:12.5px}
  .checks .pale {box-shadow:inset 0 0 0 1px rgb(0 0 0 / .14)}
  .checks b {font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .checks span {grid-column:1;display:flex;flex-wrap:wrap;gap:2px 9px;font-size:11px}
  .checks strong {font:500 11px var(--face-mono)}
  .checks em {grid-area:1/2/3/3;font:600 10.5px var(--face-mono);font-style:normal;padding:2px 6px;border-radius:5px;border:1px solid currentColor}
  p {grid-column:1/-1;margin:0;font-size:12.5px;line-height:18px;color:var(--text-2);max-width:72ch}
  @media(max-width:760px) {
    .picker {grid-template-columns:minmax(0,1fr)}
    .checks {grid-template-columns:repeat(2,minmax(0,1fr))}
    .tokens {flex-wrap:wrap}
    .ramp {flex:1 1 280px}
  }
</style>
