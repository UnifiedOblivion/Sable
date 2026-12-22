<script lang="ts">
  /** A voice visualizer at its native size. It fills the width it is given and holds still unless
   *  `live`. `tint` is anything that changes when the accent does, so a still one is drawn again. */
  import { drawVoice, inkOf } from './visualizers'
  let { kind, live = false, light = false, tint = '', height = 34, zoom = 1 }: {
    kind: string; live?: boolean; light?: boolean; tint?: string; height?: number; zoom?: number
  } = $props()
  let canvas: HTMLCanvasElement | undefined = $state()
  let width = $state(0)
  // The moment each looks most like itself, for a picture that does not move.
  const POSE: Record<string, number> = { Aurora: 1.9, Halftone: .62, StudioBars: .62, Horizon: .5, Ripple: .55 }
  $effect(() => {
    void tint
    const el = canvas
    if (!el || !width) return
    const scale = Math.max(2, devicePixelRatio) * zoom, start = POSE[kind] ?? .6
    const draw = (t: number) => drawVoice(el, kind, t, inkOf(el), light, width / zoom, height / zoom, scale)
    draw(start)
    if (!live) return
    let id = 0, first = 0, last = 0
    function frame(now: number) {
      first ||= now
      if (now - last >= 32) { draw(start + (now - first) / 1000); last = now }
      id = requestAnimationFrame(frame)
    }
    id = requestAnimationFrame(frame)
    return () => cancelAnimationFrame(id)
  })
</script>

<canvas class="lane" bind:this={canvas} bind:clientWidth={width} style:height="{height}px" aria-hidden="true"></canvas>

<style>
  .lane {display:block;width:100%;color:var(--live)}
</style>
