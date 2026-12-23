// Films Settings as it changes from Sable to Dither to Focus and back.
//   node scripts/settings-film.cjs <harness folder> <out.mkv> [ffmpeg]
// The harness opens the built page (ui/dist) in a browser without a window
// and feeds it made-up settings. Here its clock is moved on by hand, a
// thirtieth of a second for each picture, so nothing is missed.
const { spawn } = require('node:child_process')
const path = require('node:path')
const [folder, out, ffmpeg = 'ffmpeg'] = process.argv.slice(2)
process.env.ROOT ??= path.join(__dirname, '..')
const { open } = require(path.resolve(folder, 'harness.cjs'))
const pins = require(path.resolve(folder, 'pins.json'))

const PACE = 30
const LONG = 6
/** When a card is pressed, and which. */
const PRESSES = [[1, 'Dither'], [2.75, 'Focus'], [4.55, 'Sable']]
const MOVES = 0.6

/** Runs in the page: its clocks stand still until `step` moves them on. */
function hold() {
  const real = { raf: requestAnimationFrame.bind(window), cancel: cancelAnimationFrame.bind(window), now: performance.now.bind(performance) }
  let on = false, clock = 0, id = 1e7
  const waiting = new Map(), since = new Map()
  window.requestAnimationFrame = f => on ? (waiting.set(++id, f), id) : real.raf(f)
  window.cancelAnimationFrame = i => waiting.delete(i) || real.cancel(i)
  performance.now = () => on ? clock : real.now()
  const meet = from => {
    for (const a of document.getAnimations()) if (!since.has(a)) { since.set(a, from); a.pause(); a.currentTime = 0 }
  }
  window.film = {
    start() {
      clock = real.now(); on = true
      for (const a of document.getAnimations()) { a.pause(); since.set(a, clock - (a.currentTime ?? 0)) }
    },
    meet: () => meet(clock),
    step(by) {
      clock += by
      meet(clock - by)
      for (const [a, from] of since) {
        if (a.playState === 'finished' || a.playState === 'idle') continue
        const at = clock - from, end = a.effect?.getComputedTiming().endTime ?? 0
        if (at >= end) a.finish(); else a.currentTime = at
      }
      const due = [...waiting.values()]
      waiting.clear()
      for (const f of due) f(clock)
    },
    point(x, y) {
      let arrow = document.getElementById('film-pointer')
      if (!arrow) {
        arrow = document.createElement('div')
        arrow.id = 'film-pointer'
        arrow.style.cssText = 'position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;filter:drop-shadow(0 1px 1.5px rgb(0 0 0/.35))'
        arrow.innerHTML = '<svg width="16" height="24" viewBox="-1.5 -1.5 16 24" style="display:block"><path d="M0 0V17.2L4.1 13.5 6.8 19.8 9.7 18.6 7 12.4 12.4 12.1Z" fill="#101014" stroke="#fff" stroke-width="1.3" stroke-linejoin="round"/></svg>'
        document.body.append(arrow)
      }
      arrow.style.transform = `translate(${x - 1.5}px,${y - 1.5}px)`
    },
  }
}
const ease = t => t ** 3 * (10 - 15 * t + 6 * t * t)

;(async () => {
  const { browser, tab, errors } = await open()
  const t = await tab(1040, 640)
  const screen = await t.page.context().newCDPSession(t.page)
  await screen.send('Emulation.setDeviceMetricsOverride', { width: 1040, height: 640, deviceScaleFactor: 1.2, mobile: false })
  await t.page.clock.setFixedTime(new Date(2026, 11, 17, 16, 41))
  await t.page.addInitScript(hold)
  await t.start({ interface_style: 'Sable', settings_theme: 'Dark', material: 'LiquidGlass' }, { clock: '4:41 PM', dock_pins: pins, weather: { sky: 'PartlyCloudy', city: 'Lucerne', c: 5.2, metrics: [] } })
  await t.go(0)
  await t.pause(1500)
  const card = async name => {
    const box = await t.page.locator('button', { hasText: name }).filter({ hasText: /Polished glass|Halftone light|Quiet edges/ }).first().boundingBox()
    return [box.x + box.width * 0.44, box.y + box.height * 0.62]
  }
  const film = spawn(ffmpeg, ['-v', 'error', '-y', '-f', 'image2pipe', '-framerate', String(PACE), '-c:v', 'png', '-i', '-', '-c:v', 'libx264rgb', '-qp', '0', '-preset', 'ultrafast', '-pix_fmt', 'bgr24', out], { stdio: ['pipe', 'inherit', 'inherit'] })
  let at = await card('Sable'), from = at, to = at
  await t.page.mouse.move(...at)
  await t.pause(900)
  await t.page.evaluate(() => film.start())
  for (let n = 0; n < LONG * PACE; n++) {
    const now = n / PACE
    for (const [when, name] of PRESSES) {
      const frame = v => Math.round(v * PACE)
      // The page may have moved since the last press.
      if (n === frame(when - MOVES - 0.1)) { from = at; to = await card(name) }
      const share = (now - (when - MOVES - 0.1)) / MOVES
      if (share >= 0 && share <= 1.01) at = [0, 1].map(k => from[k] + (to[k] - from[k]) * ease(Math.min(share, 1)))
      if (n === frame(when)) { await t.page.mouse.down(); await t.page.mouse.up() }
    }
    await t.page.mouse.move(...at)
    await t.page.evaluate(([x, y]) => { film.point(x, y); film.meet() }, at)
    if (!film.stdin.write(await t.page.screenshot())) await new Promise(done => film.stdin.once('drain', done))
    await t.page.evaluate(by => film.step(by), 1000 / PACE)
    await t.pause(12)
  }
  film.stdin.end()
  await new Promise(done => film.once('close', done))
  await browser.close()
  if (errors.length) { console.error(errors); process.exit(1) }
})().catch(e => { console.error(e); process.exit(1) })
