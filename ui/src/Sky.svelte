<script lang="ts">
  /** The weather as lit dots: a small still of the scenes `render/src/skies.rs` moves on the desktop. */
  import type { WeatherSky } from './shell'
  let { sky, width, height, pitch = 2.5 }: { sky: WeatherSky; width: number; height: number; pitch?: number } = $props()
  let canvas = $state<HTMLCanvasElement>()
  type Rgb = [number, number, number]
  const SUN: Rgb = [255, 176, 52], HOT: Rgb = [255, 236, 158], CLOUD: Rgb = [222, 230, 248], NIGHT: Rgb = [176, 182, 236], RAIN: Rgb = [92, 160, 240], BOLT: Rgb = [255, 226, 128], HAZE: Rgb = [206, 212, 224]
  const blend = (a: Rgb, b: Rgb, t: number): Rgb => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
  const unit = (v: number) => Math.max(0, Math.min(1, v))
  const noise = (i: number, j: number) => { const n = Math.sin(i * 127.1 + j * 311.7) * 43758.5453; return n - Math.floor(n) }
  // The scene is laid out on a field 2 wide and 1 high, with its middle at nought.
  const LOBES = [[-.42, .1, .15], [-.2, -.04, .2], [.06, -.16, .26], [.3, -.01, .2], [.46, .13, .13]]
  /** A cloud with its light above and to the right: tone where it is, nothing where it is not. */
  function cloud(x: number, y: number, cx: number, cy: number, size: number) {
    const u = (x - cx) / size, v = (y - cy) / size
    if (v > .25) return 0
    let lit = v > .02 && Math.abs(u) < .54 ? .2 : 0
    for (const [a, b, r] of LOBES) {
      const d = Math.hypot(u - a, v - b) / r
      if (d < 1) lit = Math.max(lit, .16 + .84 * unit((b + r * .1 - v) / r * .75 + (u - a) / r * .2 + .1))
    }
    return lit
  }
  function disc(x: number, y: number, cx: number, cy: number, r: number): [number, Rgb] {
    const d = Math.hypot(x - cx, y - cy) / r
    const ray = 1.32 + .12 * Math.cos(Math.atan2(y - cy, x - cx) * 12)
    return d < ray ? [d < .55 ? 1 : unit(1.12 - d * .72), blend(HOT, SUN, unit(d * 1.5 - .3))] : [0, SUN]
  }
  function crescent(x: number, y: number, cx: number, cy: number, r: number): [number, Rgb] {
    const d = Math.hypot(x - cx, y - cy) / r
    if (d >= 1) return [0, NIGHT]
    const cut = Math.hypot(x - cx - r * .5, y - cy + r * .12) / r
    return cut < .98 ? [.1, NIGHT] : [.5 + .5 * unit((cut - .98) * 4), [236, 240, 255]]
  }
  function at(x: number, y: number, i: number, j: number): [number, Rgb] {
    const star = (): [number, Rgb] => noise(i, j) > .975 ? [.25 + .7 * noise(j, i), NIGHT] : [0, NIGHT]
    const over = (tone: number, ink: Rgb, back: () => [number, Rgb]): [number, Rgb] => tone > 0 ? [tone, ink] : back()
    const drops = (): [number, Rgb] => {
      const lane = Math.round(x * 9), fall = (y * 3.1 + noise(lane, 3) * 2) % 1
      return y > .16 && Math.abs(x) < .56 && noise(lane, 7) > .4 && fall < .34 && Math.abs(x * 9 - lane) < .3 ? [.35 + .5 * fall * 2, RAIN] : [0, RAIN]
    }
    switch (sky) {
      case 'ClearDay': return disc(x, y, 0, 0, .33)
      case 'ClearNight': { const moon = crescent(x, y, 0, 0, .38); return moon[0] ? moon : star() }
      case 'PartlyCloudy': return over(cloud(x, y, -.08, .1, 1), CLOUD, () => disc(x, y, .3, -.16, .25))
      case 'PartlyCloudyNight': return over(cloud(x, y, -.08, .12, 1) * .8, NIGHT, () => { const moon = crescent(x, y, .24, -.14, .3); return moon[0] ? moon : star() })
      case 'Cloudy': return over(cloud(x, y, -.14, .12, 1), CLOUD, () => [cloud(x, y, .34, -.04, .8) * .5, NIGHT])
      case 'Rain': return over(cloud(x, y, 0, -.1, .95), CLOUD, drops)
      case 'Snow': return over(cloud(x, y, 0, -.1, .95), CLOUD, () => y > .4 ? [.3 + .4 * noise(i, 1), CLOUD] : y > .15 && Math.abs(x) < .5 && noise(i, j) > .93 ? [.8, CLOUD] : [0, CLOUD])
      case 'Storm': {
        const path = .04 - (y - .1) * .28 + (Math.floor(y * 9) % 2 ? .05 : -.03)
        return y > .06 && Math.abs(x - path) < .035 ? [1, BOLT] : over(cloud(x, y, 0, -.1, .95) * .72, CLOUD, drops)
      }
      default: {
        const band = Math.floor((y + .5) * 6), run = .75 - .5 * Math.abs(noise(band, 2) - .5), mid = (noise(band, 5) - .5) * .5
        const strip = unit(1 - Math.abs((y + .5) * 6 - band - .5) * 1.7) * unit(1 - ((x - mid) / run) ** 2) * (.35 + .6 * noise(band, 9))
        return Math.hypot(x, y + .12) < .24 ? [Math.max(strip, .26), HAZE] : [strip, HAZE]
      }
    }
  }
  $effect(() => {
    const g = canvas?.getContext('2d')
    if (!g || !canvas) return
    const scale = Math.max(2, devicePixelRatio), cols = Math.floor(width / pitch), rows = Math.floor(height / pitch)
    canvas.width = width * scale; canvas.height = height * scale
    g.scale(scale, scale)
    const left = (width - (cols - 1) * pitch) / 2, top = (height - (rows - 1) * pitch) / 2
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
      const x = left + i * pitch, y = top + j * pitch
      const [tone, ink] = at((x - width / 2) / height, y / height - .5, i, j)
      if (tone < .06) continue
      const [r, gr, b] = blend(ink, [255, 255, 255], Math.max(0, tone - .8) * 2)
      g.fillStyle = `rgb(${r | 0} ${gr | 0} ${b | 0} / ${(.34 + .66 * tone).toFixed(2)})`
      g.beginPath(); g.arc(x, y, pitch * (.17 + .3 * Math.sqrt(tone)), 0, 7); g.fill()
    }
  })
</script>

<canvas bind:this={canvas} style:width="{width}px" style:height="{height}px" aria-hidden="true"></canvas>

<style>
  canvas {display:block;flex:none;border-radius:var(--c-md,8px);background:#050607;box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb,255 255 255) / .08)}
</style>
