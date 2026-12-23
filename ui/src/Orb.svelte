<script lang="ts" module>
  /* One ball in three hands: polished glass that bends the theme's place, a globe in lit points,
     and the same form in contour lines. Each is worked out on the CPU at the size it is shown. */
  type Light = { x: number; y: number }
  const REST: Light = { x: -.5, y: -.62 }
  const ramp = (u: number) => { const v = Math.max(0, Math.min(1, u)); return v * v * (3 - 2 * v) }

  // The coastlines are in longitude and latitude, so points near the limb narrow as the earth turns.
  const LANDS = [
    [-168,67,-145,71,-125,69,-106,73,-83,70,-79,57,-61,55,-53,46,-75,39,-81,25,-91,30,-98,22,-80,8,-102,16,-119,33,-126,49,-146,60],
    [-74,13,-49,3,-34,-6,-49,-25,-64,-46,-70,-55,-75,-23,-82,-6],
    [-73,79,-29,84,-17,74,-46,59,-56,69],
    [-17,15,-6,35,12,37,33,30,45,12,51,11,41,-6,35,-24,22,-35,14,-27,11,-3,3,5,-12,6],
    [-10,36,-9,44,6,51,11,60,25,71,48,65,69,73,114,75,145,70,175,66,154,56,131,44,120,25,108,20,105,8,90,23,79,7,69,22,57,26,48,16,36,31,26,39,17,44,11,42],
    [112,-22,133,-12,146,-15,154,-29,144,-39,128,-31,114,-35],
    [-8,50,-6,59,1,53],
    [45,-24,49,-13,50,-21],
  ]
  // Whether each two-degree square is land, worked out once: each row is filled between the coasts it
  // crosses.
  let map: Uint8Array | undefined
  function land() {
    if (map) return map
    map = new Uint8Array(180 * 90)
    for (let j = 0; j < 90; j++) for (const pts of LANDS) {
      const y = 89 - j * 2, coasts: number[] = []
      for (let k = 0, x1 = pts[pts.length - 2], y1 = pts[pts.length - 1]; k < pts.length; k += 2) {
        const x2 = pts[k], y2 = pts[k + 1]
        if (y1 <= y !== y2 <= y) coasts.push(x1 + (y - y1) / (y2 - y1) * (x2 - x1))
        x1 = x2; y1 = y2
      }
      coasts.sort((a, b) => a - b)
      for (let k = 0; k < coasts.length; k += 2) map.fill(1, j * 180 + Math.ceil((coasts[k] + 179) / 2), j * 180 + Math.floor((coasts[k + 1] + 179) / 2) + 1)
    }
    return map
  }

  /** Glass: what stands behind it, upside down and drawn in, with the rim splitting its light. */
  function glass(g: CanvasRenderingContext2D, n: number, place: ImageData, light: Light, split: number, pale: boolean) {
    const out = g.createImageData(n, n), px = out.data, src = place.data, pw = place.width, ph = place.height
    const l = Math.hypot(light.x, light.y, .72), lx = light.x / l, ly = light.y / l, lz = .72 / l
    const hx = lx, hy = ly, hz = lz + 1, hl = Math.hypot(hx, hy, hz)
    const read = (u: number, v: number, c: number) => {
      const x = Math.max(0, Math.min(pw - 1, (u * .5 + .5) * (pw - 1))) | 0, y = Math.max(0, Math.min(ph - 1, (v * .5 + .5) * (ph - 1))) | 0
      return src[(y * pw + x) * 4 + c]
    }
    const R = n / 2 - 1
    for (let j = 0, k = 0; j < n; j++) for (let i = 0; i < n; i++, k += 4) {
      const x = (i + .5 - n / 2) / R, y = (j + .5 - n / 2) / R, r2 = x * x + y * y
      if (r2 > 1.03) continue
      const r = Math.sqrt(r2), z = Math.sqrt(Math.max(0, 1 - r2))
      // Straight through at the middle, thrown right round at the rim.
      const bend = 1.02 - 1.9 * r2 * r2, part = .05 * split * r2
      const lit = Math.max(0, (x * hx + y * hy + z * hz) / hl)
      const spark = lit ** 90 * 235 + lit ** 14 * 26
      const rim = (1 - z) ** 3, face = Math.max(0, x * lx + y * ly + z * lz), foot = Math.max(0, -(x * lx + y * ly)) ** 2
      const shade = .5 + .42 * face + .5 * foot * ramp(r)
      const edge = rim * (52 + 170 * Math.max(0, x * lx + y * ly) ** 2 + 90 * foot)
      px[k] = read(x * (bend - part), y * (bend - part), 0) * shade + spark + edge
      px[k + 1] = read(x * bend, y * bend, 1) * shade + spark + edge
      px[k + 2] = read(x * (bend + part), y * (bend + part), 2) * shade + spark + edge
      px[k + 3] = 255 * Math.max(0, Math.min(1, (1 - r) * R + .8)) * (pale ? 1 : .97)
    }
    g.putImageData(out, 0, 0)
  }

  /** Points on a fixed screen. Each grows with the light that falls on it, and land shines more. */
  function points(g: CanvasRenderingContext2D, n: number, light: Light, turn: number, ink: string) {
    const pitch = n / 34, R = n / 2 - pitch * .6, soil = land()
    const l = Math.hypot(light.x, light.y, .62), lx = light.x / l, ly = light.y / l, lz = .62 / l
    g.clearRect(0, 0, n, n)
    g.fillStyle = ink
    for (let j = 0; j < 34; j++) for (let i = 0; i < 34; i++) {
      const cx = (i + .5) * pitch, cy = (j + .5) * pitch, x = (cx - n / 2) / R, y = (cy - n / 2) / R, r2 = x * x + y * y
      if (r2 >= 1) continue
      const z = Math.sqrt(1 - r2), face = ramp((x * lx + y * ly + z * lz + .28) / 1.12)
      const lat = Math.asin(-y * .96 + z * .28) * 180 / Math.PI, lon = Math.atan2(x, z * .96 + y * .28) * 180 / Math.PI + turn
      const at = soil[Math.min(89, Math.max(0, Math.round((89 - lat) / 2))) * 180 + ((Math.round((lon + 179) / 2) % 180) + 180) % 180]
      const size = pitch * .47 * (at ? .34 + .66 * face : .2 + .26 * face) * (.6 + .4 * z)
      g.globalAlpha = at ? .3 + .7 * face : .16 + .34 * face
      g.beginPath(); g.arc(cx, cy, size, 0, Math.PI * 2); g.fill()
    }
    g.globalAlpha = 1
  }

  /** Lines of equal height, seen from where the light stands. */
  function lines(g: CanvasRenderingContext2D, n: number, light: Light, ink: string) {
    const R = n / 2 - 1.5, scale = n / 92
    const l = Math.hypot(light.x, light.y, .78), ax = light.x / l, ay = light.y / l, az = .78 / l
    g.clearRect(0, 0, n, n)
    g.strokeStyle = ink; g.lineWidth = .95 * scale
    g.globalAlpha = .5
    g.beginPath(); g.arc(n / 2, n / 2, R, 0, Math.PI * 2); g.stroke()
    // Two directions across the axis, to walk round each ring.
    const flat = Math.hypot(ax, ay) || 1e-6, ux = -ay / flat, uy = ax / flat, vx = -az * uy, vy = az * ux, vz = ax * uy - ay * ux
    for (let i = 1; i < 15; i++) {
      const polar = i / 15 * Math.PI, h = Math.cos(polar), w = Math.sin(polar)
      g.globalAlpha = .94 - i * .045
      g.beginPath()
      let down = false
      for (let s = 0; s <= 90; s++) {
        const a = s / 90 * Math.PI * 2, c = Math.cos(a) * w, d = Math.sin(a) * w
        const z = az * h + vz * d
        if (z < -.02) { down = false; continue }
        const x = n / 2 + R * (ax * h + ux * c + vx * d), y = n / 2 + R * (ay * h + uy * c + vy * d)
        if (down) g.lineTo(x, y); else g.moveTo(x, y)
        down = true
      }
      g.stroke()
    }
    g.globalAlpha = 1
  }
</script>
<script lang="ts">
  import { raster } from './print'
  import type { Prefs } from './shell'
  let { style, tone = 0, size = 92, active = false, calm = false, balanced = false, speed = 340, split = .5, pale = false }: {
    style: Prefs['interface_style']; tone?: number; size?: number
    /** The light follows the pointer while this is on, and goes home when it ends. */
    active?: boolean
    calm?: boolean; balanced?: boolean; speed?: number; split?: number
    /** On a pale page, points and lines are ink. */
    pale?: boolean
  } = $props()
  let canvas = $state<HTMLCanvasElement>()
  let place = $state.raw<ImageData | null>(null)
  const n = $derived(Math.round(size * Math.min(2, Math.max(1.5, devicePixelRatio || 1))))
  let light = { ...REST }, goal = { ...REST }, turn = -16, goalTurn = -16, frame = 0

  $effect(() => {
    if (style !== 'Sable') return
    let gone = false
    raster(tone, 200, 130).then(made => { if (!gone) place = made })
    return () => { gone = true }
  })
  function draw() {
    const g = canvas?.getContext('2d')
    if (!g) return
    const ink = pale ? '#17171c' : '#fff'
    if (style === 'Sable') { if (place) glass(g, n, place, light, split, pale) }
    else if (style === 'Dither') points(g, n, light, turn, ink)
    else lines(g, n, light, ink)
  }
  /** Bring the light to where it is wanted, then stop. */
  function go() {
    cancelAnimationFrame(frame)
    let last = performance.now()
    const gap = balanced ? 60 : 28
    frame = requestAnimationFrame(function step(now) {
      if (now - last >= gap) {
        const k = 1 - Math.exp(-(now - last) / speed * 4)
        last = now
        light = { x: light.x + (goal.x - light.x) * k, y: light.y + (goal.y - light.y) * k }
        turn += (goalTurn - turn) * k * .6
        const left = Math.hypot(goal.x - light.x, goal.y - light.y) + Math.abs(goalTurn - turn) / 90
        if (left < .012) { light = { ...goal }; turn = goalTurn; draw(); return }
        draw()
      }
      frame = requestAnimationFrame(step)
    })
  }
  function follow(e: PointerEvent) {
    const b = canvas!.getBoundingClientRect(), r = Math.max(90, b.width)
    goal = { x: Math.max(-1, Math.min(1, (e.clientX - b.left - b.width / 2) / r)), y: Math.max(-1, Math.min(1, (e.clientY - b.top - b.height / 2) / r)) }
    go()
  }
  $effect(() => { void [n, place, tone, style, split, pale]; draw() })
  $effect(() => {
    if (!active || calm || !canvas) return
    const over: HTMLElement = canvas.closest('button') ?? canvas
    goalTurn = 58
    go()
    over.addEventListener('pointermove', follow)
    return () => { over.removeEventListener('pointermove', follow); goal = { ...REST }; goalTurn = -16; if (canvas) go() }
  })
  $effect(() => () => cancelAnimationFrame(frame))
</script>

<canvas width={n} height={n} bind:this={canvas} style:width="{size}px" style:height="{size}px" aria-hidden="true"></canvas>

<style>
  canvas {display:block;pointer-events:none}
</style>
