<script lang="ts">
  /** A theme's place, drawn the way the interface style draws: as it is for Sable, printed for
   *  Dither, in contour lines for Focus. A print is made once. It moves only while a light passes
   *  over it, and `follow` lets that light sit under the pointer. */
  import { SCENES } from './scenes'
  import { print, type Ink } from './print'
  import type { Prefs } from './shell'
  let { tone, as = 'Sable', pattern = 'Dots', strength = 1, paper = false, calm = false, lit = false, follow = false, speed = 340 }: {
    tone: number; as?: Prefs['interface_style']; pattern?: Prefs['dither_pattern']; strength?: number; paper?: boolean
    calm?: boolean
    /** Send one light across the print each time this turns on. */
    lit?: boolean
    follow?: boolean; speed?: number
  } = $props()
  const id = $props.id()
  const ink = $derived<Ink | null>(as === 'Focus' ? 'Contour' : as === 'Dither' && strength > .02 ? pattern : null)
  const scene = $derived(SCENES[tone] ?? SCENES[0])
  let canvas = $state<HTMLCanvasElement>()
  let w = $state(0), h = $state(0), made = $state(false)
  let frame = 0, sweep: { x: number; y?: number; r: number; power: number } | undefined, shown = 1

  const order = () => ({ tone, ink: ink!, w, h, scale: Math.min(2, devicePixelRatio || 1), strength: ink === 'Contour' ? 1 : .35 + .65 * strength, sweep, shown, paper })
  async function draw() {
    if (canvas && ink && w > 1 && h > 1) made = await print(canvas, order())
  }
  $effect(() => {
    if (!ink) { made = false; return }
    void [tone, w, h, strength, paper]
    draw()
  })
  /** Run a short animation and stop. `step` gets how far along it is. */
  function play(ms: number, step: (u: number) => void) {
    cancelAnimationFrame(frame)
    const began = performance.now()
    let last = 0
    const tick = (now: number) => {
      const u = Math.min(1, (now - began) / ms)
      if (now - last > 30 || u === 1) { last = now; step(u); draw() }
      if (u < 1) frame = requestAnimationFrame(tick)
    }
    frame = requestAnimationFrame(tick)
  }
  $effect(() => {
    if (!lit || calm || !ink || ink === 'Contour') return
    play(speed * 2.4, u => sweep = u === 1 ? undefined : { x: -.3 + 1.6 * u, r: Math.max(40, w * .2), power: 1.15 * Math.sin(Math.PI * u) })
    return () => { cancelAnimationFrame(frame); sweep = undefined; draw() }
  })
  function point(e: PointerEvent) {
    if (!follow || calm || !ink || ink === 'Contour' || !canvas) return
    const b = canvas.getBoundingClientRect()
    if (!b.width) return
    sweep = { x: (e.clientX - b.left) / b.width, y: (e.clientY - b.top) / b.height, r: 92, power: .95 }
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(draw)
  }
  function leave() {
    if (!sweep || !follow) return
    const from = sweep
    play(speed, u => sweep = u === 1 ? undefined : { ...from, power: from.power * (1 - u) ** 2 })
  }
  $effect(() => {
    const host = canvas?.parentElement?.parentElement
    if (!follow || !host) return
    host.addEventListener('pointermove', point)
    host.addEventListener('pointerleave', leave)
    return () => { host.removeEventListener('pointermove', point); host.removeEventListener('pointerleave', leave) }
  })
  $effect(() => () => cancelAnimationFrame(frame))
</script>

<div class="vista" bind:clientWidth={w} bind:clientHeight={h} aria-hidden="true">
  {#if !ink || !made}
    <svg viewBox="0 0 800 260" preserveAspectRatio={scene.fit === 'slice' ? 'xMidYMid slice' : 'none'}>{@html scene.body(id)}</svg>
  {/if}
  {#if ink}<canvas bind:this={canvas} class:square={ink === 'Bayer'} class:made></canvas>{/if}
</div>

<style>
  .vista,svg,canvas {position:absolute;inset:0;display:block;width:100%;height:100%;pointer-events:none}
  .vista {overflow:hidden;border-radius:inherit}
  canvas:not(.made) {visibility:hidden}
  .square {image-rendering:pixelated}
</style>
