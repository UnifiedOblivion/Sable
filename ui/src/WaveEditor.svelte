<script lang="ts">
  /** The Dock's wave, drawn large and shaped by hand. The tiles are sized with the Dock's own
   *  arithmetic. Pull the top handle to change how far icons grow, and either foot to change how
   *  many grow with them. Move the pointer along it and the wave follows, as it does on the Dock.
   *  The sliders below set the same two values, so the drawing stays out of the tab order. */
  import { untrack } from 'svelte'
  import { percent, settings } from './settings'
  import { tiles } from './shell'
  const s = settings()
  const prefs = $derived(s.prefs)
  const SIZE: Record<string, number> = { Compact: 40, Standard: 46, Large: 54 }
  const GAP: Record<string, number> = { Tight: 8, Balanced: 12, Airy: 17 }
  const H = 172, FOOT = 34, HEAD = 26
  let canvas = $state<HTMLCanvasElement>()
  let w = $state(0)
  let focus = $state<number | null>(null)
  let held = $state<'' | 'top' | 'side'>('')
  let frame = 0
  const span = $derived(Math.min(4, Math.max(0, prefs.hover_reach)) + 1)
  const size = $derived((SIZE[prefs.dock_icon_size] ?? 46) * .92)
  const gap = $derived((GAP[prefs.dock_spacing] ?? 12) * .92)
  const pitch = $derived(size + gap)
  const count = $derived(Math.max(5, Math.min(13, Math.floor((w - 110) / pitch) | 1)))
  /** dock::Dock::contents: how much of the full growth a tile takes, by its distance in cells. */
  function amount(d: number) {
    const edge = (c: number) => span * .5 * Math.sin(Math.max(-Math.PI / 2, Math.min(Math.PI / 2, c * 2 * Math.asin(1 / span))))
    if (prefs.hover_curve === 'Dock') return edge(d + .5) - edge(d - .5)
    const t = Math.min(Math.abs(d) / span, 1)
    if (prefs.hover_curve === 'Linear') return 1 - t
    const u = .5 * (1 + Math.cos(t * Math.PI))
    return prefs.hover_curve === 'Steep' ? u * u * (3 - 2 * u) : u
  }
  const layout = $derived.by(() => {
    const mid = w / 2, start = mid - count * pitch / 2, at = focus ?? mid
    const cells = Array.from({ length: count }, (_, i) => {
      const grown = size * (1 + prefs.magnification * Math.max(0, amount((start + (i + .5) * pitch - at) / pitch)))
      return { grown, x: 0 }
    })
    // Keep the tile under the pointer under it: what the ones before it gained pushes the row left.
    let before = 0, total = 0
    cells.forEach((c, i) => { const extra = c.grown - size, k = Math.max(0, Math.min(1, (at - (start + i * pitch)) / pitch)); before += extra * k; total += extra })
    let x = start - before
    for (const c of cells) { c.x = x + gap / 2 + c.grown / 2; x += c.grown + gap }
    const most = size * (1 + prefs.magnification)
    return { cells, at, top: H - FOOT - most - most * prefs.hover_lift / 100 * prefs.magnification / (1 + prefs.magnification), most, reach: span * pitch }
  })
  const pictures = new Map<string, HTMLImageElement>()
  const apps = $derived(tiles(s.snapshot.dock_pins).map(p => p.id).filter(id => s.icons[id]))
  function image(i: number) {
    const id = apps[i % Math.max(1, apps.length)]
    if (!id || prefs.interface_style === 'Dither') return
    let made = pictures.get(id)
    if (!made) { made = new Image(); made.onload = () => paint(); made.src = s.icons[id]; pictures.set(id, made) }
    return made.complete && made.naturalWidth ? made : undefined
  }
  function paint() {
    const g = canvas?.getContext('2d')
    if (!g || !canvas || w < 40) return
    const k = Math.min(2, devicePixelRatio || 1), W = Math.round(w * k)
    if (canvas.width !== W) { canvas.width = W; canvas.height = H * k }
    const style = getComputedStyle(canvas), ink = style.getPropertyValue('--text-rgb').trim().split(/\s+/).join(','), live = style.getPropertyValue('--live-2-rgb').trim().split(/\s+/).join(',')
    const deep = style.getPropertyValue('--live-rgb').trim().split(/\s+/).join(',')
    g.setTransform(k, 0, 0, k, 0, 0)
    g.clearRect(0, 0, w, H)
    const { cells, at } = layout, floor = H - FOOT, kind = prefs.interface_style
    const lift = (c: { grown: number }) => (c.grown - size) * prefs.hover_lift / 100
    if (kind === 'Dither') {
      // A field of points. Each tile is the part of it that is lit, brightest under the pointer.
      const step = 4
      for (let y = floor - 2; y > 8; y -= step) for (let x = 4; x < w; x += step) {
        const cell = cells.find(c => Math.abs(x - c.x) <= c.grown / 2)
        let a = .055, r = .72, lit = false
        if (cell) {
          const up = floor - lift(cell) - y, half = cell.grown / 2, dx = Math.abs(x - cell.x), round = cell.grown * .26
          const cx = Math.max(0, dx - half + round), cy = Math.max(0, Math.abs(up - half) - half + round)
          if (up >= 0 && up <= cell.grown && Math.hypot(cx, cy) <= round) {
            const near = (cell.grown - size) / Math.max(1, size * prefs.magnification || 1)
            lit = true
            a = .26 + .2 * (up / cell.grown) + .54 * near * (.45 + .55 * up / cell.grown)
            r = 1.05 + .55 * near
          }
        }
        g.fillStyle = lit ? `rgba(${live},${a})` : `rgba(${ink},${a})`
        g.beginPath(); g.arc(x, y, r, 0, 7); g.fill()
      }
    } else cells.forEach((c, i) => {
      const y = floor - lift(c) - c.grown, x = c.x - c.grown / 2, r = c.grown * .25, near = prefs.magnification ? (c.grown - size) / (size * prefs.magnification) : 0
      const picture = image(i)
      g.beginPath(); g.roundRect(x, y, c.grown, c.grown, r)
      if (kind === 'Sable') {
        const fill = g.createLinearGradient(0, y, 0, y + c.grown)
        fill.addColorStop(0, `rgba(${live},${.42 + .34 * near})`); fill.addColorStop(1, `rgba(${deep},${.2 + .3 * near})`)
        if (!picture) { g.fillStyle = fill; g.fill() }
        g.strokeStyle = `rgba(255,255,255,${picture ? 0 : .34})`; g.lineWidth = 1; g.stroke()
      } else if (!picture) { g.strokeStyle = `rgba(${ink},${.3 + .5 * near})`; g.lineWidth = 1.1; g.stroke() }
      if (picture) g.drawImage(picture, x, y, c.grown, c.grown)
    })
    g.fillStyle = `rgba(${ink},.2)`
    g.fillRect(0, floor + 4, w, 1)
    // The reach, as a bracket on the floor.
    g.strokeStyle = `rgba(${live},.8)`; g.lineWidth = 1.5
    g.beginPath(); g.moveTo(Math.max(6, at - layout.reach), floor + 15); g.lineTo(Math.min(w - 6, at + layout.reach), floor + 15); g.stroke()
  }
  $effect(() => { void [layout, prefs.interface_style, prefs.accent, prefs.settings_theme, s.icons, w]; paint() })
  $effect(() => () => cancelAnimationFrame(frame))

  // In the drawing's own pixels, whatever the text size makes of them on screen.
  const spot = (e: PointerEvent) => { const b = canvas!.getBoundingClientRect(), k = canvas!.offsetWidth / b.width; return { x: (e.clientX - b.left) * k, y: (e.clientY - b.top) * k } }
  function grab(e: PointerEvent, part: 'top' | 'side') {
    if (e.button) return
    e.preventDefault(); e.stopPropagation()
    held = part
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }
  function pull(e: PointerEvent) {
    if (!held) return
    const { x, y } = spot(e)
    if (held === 'top') {
      const tall = H - FOOT - y, up = 1 + prefs.hover_lift / 100
      const magnification = Math.round(Math.max(0, Math.min(80, (tall / size - 1) / up * 100))) / 100
      if (magnification !== prefs.magnification) s.change({ magnification })
    } else {
      const hover_reach = Math.max(0, Math.min(4, Math.round(Math.abs(x - layout.at) / pitch - 1)))
      if (hover_reach !== prefs.hover_reach) s.change({ hover_reach })
    }
  }
  function move(e: PointerEvent) { if (!held) focus = Math.max(size, Math.min(w - size, spot(e).x)) }
  /** The wave drifts back to the middle once the pointer has gone. */
  function leave() {
    if (held || focus === null) return
    const from = focus, mid = w / 2, began = performance.now()
    if (s.still) { focus = null; return }
    cancelAnimationFrame(frame)
    const tick = (now: number) => {
      const u = Math.min(1, (now - began) / 380)
      focus = u === 1 ? null : untrack(() => mid + (from - mid) * (1 - u) ** 3)
      if (u < 1) frame = requestAnimationFrame(tick)
    }
    frame = requestAnimationFrame(tick)
  }
</script>

<div class="wave" class:held={!!held} role="presentation" onpointermove={e => { cancelAnimationFrame(frame); held ? pull(e) : move(e) }} onpointerup={() => held = ''} onpointercancel={() => held = ''} onpointerleave={leave} bind:clientWidth={w}>
  <canvas bind:this={canvas} style:height="{H}px" aria-hidden="true"></canvas>
  <div class="guide" style:top="{Math.max(HEAD - 12, layout.top)}px" aria-hidden="true"></div>
  <div class="grip top" style:left="{layout.at}px" style:top="{Math.max(HEAD - 12, layout.top)}px" role="presentation" title="Pull up or down to change the size" onpointerdown={e => grab(e, 'top')}><b>{prefs.magnification ? '+' + percent(prefs.magnification) + '%' : 'Off'}</b></div>
  {#each [-1, 1] as d}
    <div class="grip side" style:left="{Math.max(8, Math.min(w - 8, layout.at + d * layout.reach))}px" style:top="{H - FOOT + 15}px" role="presentation" title="Pull to change how many icons grow" onpointerdown={e => grab(e, 'side')}></div>
  {/each}
</div>

<style>
  .wave {position:relative;overflow:hidden;touch-action:none;cursor:crosshair;background:var(--instrument,transparent)}
  canvas {display:block;width:100%}
  .guide {position:absolute;left:16px;right:16px;border-top:1px dashed rgb(var(--live-2-rgb) / .3);pointer-events:none}
  .grip {position:absolute;translate:-50% -50%;display:grid;place-items:center;cursor:ns-resize;touch-action:none}
  .grip::before {content:"";position:absolute;inset:-9px}
  .top b {padding:2px 8px;border-radius:var(--c-xs);background:var(--action);color:var(--action-ink);font:600 11px/15px var(--face-mono);
    box-shadow:0 2px 8px -2px #000a;transition:scale var(--dur-std) var(--ease-snap)}
  .side {width:9px;height:9px;border-radius:50%;background:var(--live-2);box-shadow:0 0 0 3px var(--panel);cursor:ew-resize;transition:scale var(--dur-std) var(--ease-snap)}
  :global(.dither) .side {border-radius:1.5px;width:5px;height:13px}
  .top:hover b,.side:hover {scale:1.14}
  .held {cursor:grabbing}
</style>
