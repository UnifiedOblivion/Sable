<script lang="ts" module>
  /** Pictures wait until they are about to be seen. One observer serves them all. */
  const waiting = new WeakMap<Element, () => void>()
  let watch: IntersectionObserver | undefined
  function whenNear(node: Element, then: () => void) {
    watch ??= new IntersectionObserver(seen => {
      for (const s of seen) if (s.isIntersecting) { waiting.get(s.target)?.(); watch!.unobserve(s.target) }
    }, { rootMargin: '160px' })
    waiting.set(node, then)
    watch.observe(node)
    return () => watch!.unobserve(node)
  }
</script>
<script lang="ts">
  /** A theme's place, drawn the way the interface style draws: as it is for Sable, printed for
   *  Dither, in contour lines for Focus. A picture is made once and kept. A print moves only while
   *  a light passes over it or while one print gives way to another, and `follow` lets that light
   *  sit under the pointer. */
  import { SCENES } from './scenes'
  import { between, lay, pitchOf, print, type Ink } from './print'
  import type { Prefs } from './shell'
  let { tone, as = 'Sable', pattern = 'Dots', strength = 1, paper = false, calm = false, lit = false, follow = false, turns = false, speed = 340 }: {
    tone: number; as?: Prefs['interface_style']; pattern?: Prefs['print_pattern']; strength?: number; paper?: boolean
    calm?: boolean
    /** Send one light across the picture each time this turns on. */
    lit?: boolean
    follow?: boolean
    /** A new place or pattern arrives over the last one: mark by mark in a print, else melting. */
    turns?: boolean
    speed?: number
  } = $props()
  const ink = $derived<Ink>(as === 'Focus' ? 'Contour' : as === 'Dither' && strength > .02 ? pattern : 'Plain')
  const printed = $derived(ink !== 'Plain' && ink !== 'Contour')
  const scene = $derived(SCENES[tone] ?? SCENES[0])
  // What stands here until the picture is made: the scene's own dark, so nothing flashes.
  const ground = $derived(ink === 'Contour' ? paper ? '#f3f3f4' : '#131314' : printed && !scene.paper ? scene.mood[0] : `linear-gradient(${scene.mood[0]},${scene.mood[1]})`)
  let host = $state<HTMLElement>(), canvas = $state<HTMLCanvasElement>()
  let w = $state(0), h = $state(0), near = $state(false), made = $state(false)
  let frame = 0, settle = 0, job = 0, last: ImageData | undefined, key = ''
  let sweep: { x: number; y?: number; r: number; power: number } | undefined

  $effect(() => host && whenNear(host, () => near = true))
  // Settings text size zooms the page, which gives a page pixel more of the screen.
  const sharp = () => Math.min(2, (devicePixelRatio || 1) * (canvas?.currentCSSZoom ?? 1))
  const make = (passing: boolean) => print({ tone, ink, w, h, scale: sharp(), strength: ink === 'Contour' ? 1 : .35 + .65 * strength, sweep, paper }, passing)
  async function draw(arriving = false, passing = false) {
    const mine = ++job, next = await make(passing)
    if (mine !== job || !canvas || !next) return
    const from = last
    last = next
    if (!arriving || !from || from.width !== next.width || from.height !== next.height) { lay(canvas, next); made = true; return }
    const cell = !printed ? 0 : ink === 'Bayer' ? 1 : pitchOf(ink) * sharp()
    play(speed * .9, u => { if (canvas && mine === job) lay(canvas, u === 1 ? next : between(from, next, u, cell)) })
  }
  $effect(() => {
    if (!near || w < 2 || h < 2) return
    const look = [tone, ink, strength, paper].join(), resized = made && look === key
    const turned = turns && !calm && !resized && made
    key = look
    // A picture without marks may stretch while its place changes size. It is made again once that ends.
    if (resized && !printed) { clearTimeout(settle); settle = window.setTimeout(() => draw(), 140); return }
    cancelAnimationFrame(frame)
    draw(turned, resized)
  })
  /** Run a short animation and stop. `step` gets how far along it is. */
  function play(ms: number, step: (u: number) => void) {
    cancelAnimationFrame(frame)
    const began = performance.now()
    let last = 0
    const tick = (now: number) => {
      const u = Math.min(1, (now - began) / ms)
      if (now - last > 30 || u === 1) { last = now; step(u) }
      if (u < 1) frame = requestAnimationFrame(tick)
    }
    frame = requestAnimationFrame(tick)
  }
  $effect(() => {
    if (!lit || calm || !printed) return
    play(speed * 2.4, u => { sweep = u === 1 ? undefined : { x: -.3 + 1.6 * u, r: Math.max(40, w * .2), power: 1.15 * Math.sin(Math.PI * u) }; draw() })
    return () => { cancelAnimationFrame(frame); sweep = undefined; draw() }
  })
  function point(e: PointerEvent) {
    if (!follow || calm || !printed || !canvas) return
    const b = canvas.getBoundingClientRect()
    if (!b.width) return
    sweep = { x: (e.clientX - b.left) / b.width, y: (e.clientY - b.top) / b.height, r: 92, power: .95 }
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(() => draw())
  }
  function leave() {
    if (!sweep || !follow) return
    const from = sweep
    play(speed, u => { sweep = u === 1 ? undefined : { ...from, power: from.power * (1 - u) ** 2 }; draw() })
  }
  $effect(() => {
    const over = host?.parentElement
    if (!follow || !over) return
    over.addEventListener('pointermove', point)
    over.addEventListener('pointerleave', leave)
    return () => { over.removeEventListener('pointermove', point); over.removeEventListener('pointerleave', leave) }
  })
  $effect(() => () => { job++; cancelAnimationFrame(frame); clearTimeout(settle) })
</script>

<div class="vista" bind:this={host} bind:clientWidth={w} bind:clientHeight={h} style:background={ground} aria-hidden="true">
  <canvas bind:this={canvas} class:square={ink === 'Bayer'} class:made></canvas>
  {#if lit && !calm && ink === 'Plain'}<i class="gleam"></i>{/if}
</div>

<style>
  .vista,canvas {position:absolute;inset:0;display:block;width:100%;height:100%;pointer-events:none}
  .vista {overflow:hidden;border-radius:inherit}
  canvas:not(.made) {visibility:hidden}
  .square {image-rendering:pixelated}
  /* Light crossing glass: one soft band, once. */
  .gleam {position:absolute;inset:-20% auto -20% -60%;width:60%;background:linear-gradient(90deg,transparent,rgb(255 255 255 / .3) 52%,transparent);
    transform:skewX(-14deg);animation:gleam calc(var(--tempo) * 2.4) var(--ease-in-out) both}
  @keyframes gleam {to {transform:translateX(300%) skewX(-14deg)}}
</style>
