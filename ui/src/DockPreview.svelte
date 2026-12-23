<script lang="ts" module>
  /** The window the Dock is drawn in, and how far down in it the Dock stands: `dock::WIDTH`, `HEIGHT`
   *  and `FLOOR`. The stage scales it to fit. */
  export const W = 1180, H = 240, FLOOR = 216
  /** What the tiles stand on: `dock::SHELF`. */
  const SHELF = 196
  /** When the window of an app that was launched is there, when it is closed again, and when a state
   *  of the stage launches it once more. */
  const OPENS = 1.7, SHUTS = 3.9, AGAIN = 4.6
  const PACE = 24
</script>
<script lang="ts">
  /** The Dock: the layers the shell drew of it, where the shell's own row puts them for the pointer
   *  (`crates/host/src/dock_sample.rs`). The panel is drawn here, so that it can widen with the wave.
   *  It moves only while the pointer is over it, a state is playing or a setting eases to a new value. */
  import { onDestroy, untrack } from 'svelte'
  import Sheet from './Sheet.svelte'
  import Worn from './Worn.svelte'
  import { drawn, type Drawn, type Look } from './drawn.svelte'
  import { fade, step, sway, type Spring } from './motion'
  import { balloon, between, corner, panel, place, type Row } from './row'
  import { LONG, SIDE } from './place'
  import { restOf } from './rest'
  import { CARD_WIDTH, type sheet as sheetOf, type WidgetKind } from './shell'
  type Skin = ReturnType<typeof sheetOf>
  let { source, icons, look, tip, card, time, scene = 'Rest', visible = true, calm = false, wide = $bindable(0), view = [W, H] }: {
    source: Look; icons: Record<string, string>; look: Skin; tip: Skin
    /** What a window preview is laid on: a sheet that carries its titles over anything. */
    card: Skin
    time: string; scene?: string; visible?: boolean; calm?: boolean
    /** Set to the width of the Dock with its wave up, for a stage to know how large it may be drawn. */
    wide?: number
    /** How much of the desktop is in sight round it, from the floor up, in the Dock's own units. */
    view?: [number, number]
  } = $props()
  const snapshot = $derived(source.snapshot), prefs = $derived(snapshot.preferences)
  const agents = $derived(scene === 'Agents' || scene === 'Ears')
  const pins = $derived(agents ? [] : snapshot.dock_pins.filter(p => !p.open_only || prefs.show_open_apps))
  const clocked = $derived(prefs.show_clock && prefs.dock_widgets.includes('Clock'))

  // ---- What is asked for ----
  const shot = $derived({
    agents, widgets: prefs.dock_widgets.map(kind => [kind, prefs.widget_faces?.[kind] ?? 0]),
    tiles: pins.map(p => ({ id: p.id, name: p.name, windows: p.windows ?? 0, kind: p.kind ?? 'App', style: p.style ?? null, open_only: !!p.open_only, icon: icons[p.id] ?? null })),
  })
  const bare = $derived({ ...shot, tiles: shot.tiles.map(t => ({ ...t, icon: null })) })
  // The time is a part of the order, so that a new minute is a new picture.
  const still = drawn(() => visible ? { dock: { ...shot, moment: clocked ? time : '' } } : undefined, () => source)
  const rest = restOf()
  const playing = $derived(visible && !calm && !rest.on)
  /** The tile or the instrument under the pointer, by its place in the row or by its kind. */
  let under = $state('')
  /** A launch that is under way. */
  let opening = $state(false)
  const lively = $derived.by(() => {
    const tile = row?.tiles[+under], cell = row?.cells.find(([kind]) => kind === under)
    if (!playing || !prefs.icon_micro_animations || !under) return
    return cell?.[3] ? { Cell: under } : tile && (tile.tool || tile.loops) ? { Tile: +under } : undefined
  })
  const film = drawn(() => lively && { dock: { ...bare, film: lively } }, () => source)
  const long = drawn(() => playing && (agents ? prefs.icon_micro_animations : opening || scene === 'Launch') ? { dock: { ...bare, film: agents ? 'Agents' : 'Launch' } } : undefined, () => source)

  let sheet: Drawn | undefined
  let row = $state.raw<Row>()
  /** Frames that play in place of a layer, by its name, and for how long they have. */
  const reels = new Map<string, { of: Drawn; at: number; loops: boolean; round: boolean }>()
  $effect(() => {
    for (const of of [film.now, long.now]) if (of?.parts) for (const name in of.parts) if (reels.get(name)?.of !== of)
      reels.set(name, { of, at: 0, loops: !name.startsWith('lit') || !!untrack(() => row)?.tiles[+name.slice(3)]?.loops, round: name === 'wait' })
    untrack(kick)
  })
  // The last pictures stay until the next have come.
  $effect(() => {
    const now = still.now
    if (now?.row && now !== sheet) untrack(() => {
      // A size or a spacing that changed goes over to its new value.
      if (row && row.rest.length === now.row!.rest.length) { was = at.map((v, i) => v - place(now.row!, focus.x, engage.x)[i]); morph.x = 1; morph.v = 0 }
      sheet = now; row = now.row
      wide = Math.max(...row!.up.map(([l, , r]) => r - l)) + (prefs.dock_shape === 'Nook' ? 40 : 0)
      for (const [name, { of }] of reels) if (of !== film.now && of !== long.now) reels.delete(name)
      kick()
    })
  })

  // ---- The pointer ----
  const tools = $derived(row?.tiles.filter(t => t.tool).length ?? 0)
  const wing = $derived(row?.cells.reduce((sum, [, , w]) => sum + w, 0) ?? 0)
  const start = (p: number[]) => row!.leading ? p[0] : p[1]
  /** The app a state of the stage is about: for a launch one that does not run, else one that does. */
  const actor = $derived.by(() => {
    const apps = (row?.tiles ?? []).map((t, i) => ({ ...t, i })).filter(t => t.hops)
    return (apps.find(t => scene === 'Launch' ? !t.windows : t.windows) ?? apps[0])?.i ?? (tools ? 0 : -1)
  })
  let real = $state<number | null>(null)
  const pointer = $derived.by(() => {
    if (!row || real !== null) return real
    if (['Hover', 'Launch', 'Preview'].includes(scene) && actor >= 0) return row.rest[3 + 3 * actor]
    const cell = row.cells.find(([kind]) => kind === scene)
    return cell ? start(row.rest) + cell[1] + cell[2] / 2 : null
  })
  function find(p: number[], x: number) {
    const d = x - start(p)
    if (wing && d >= 0 && d <= wing) return (row!.cells.find(([, from, w]) => d < from + w) ?? row!.cells.at(-1)!)[0]
    const i = row!.tiles.findIndex((t, i) => t.wide && Math.abs(p[3 + 3 * i] - x) <= (p[5 + 3 * i] + row!.gap) / 2)
    return i < 0 ? '' : '' + i
  }

  // ---- How it moves: `Dock::update` ----
  const EXIT: Record<string, [number, number]> = { Gentle: [.11, 6.2 * 1.56], Balanced: [.07, 10.5 * 1.56], Crisp: [.035, 18 * 1.56] }
  const spring = (x = 0): Spring => ({ x, v: 0 })
  const focus = spring(W / 2), engage = spring(), caught = spring(), over = spring(), morph = spring(), light = spring()
  const hot = new Map<string, Spring>(), press = new Map<number, Spring>()
  const label = { x: spring(), w: spring(), alpha: spring(), pass: spring(1), now: -1, was: -1, way: 1 }
  /** The tile that was clicked, how long ago, and whether it was launched by that. */
  let click: { i: number; at: number; fresh: boolean } | undefined
  let held = -1, tracked = false, left = 0, was: number[] = []
  let raf = 0, last = 0
  /** Where everything stands now. */
  let at = $state.raw<number[]>([0, 0, 0])
  let bubble = $state.raw({ x: 0, w: 60, alpha: 0 })
  /** Where the light on its glass stands, and how long it has waited to move. */
  let lean = $state(0), waited = 0

  function advance(dt: number) {
    const x = pointer, r = row!, onWing = x !== null && wing > 0 && (r.leading ? x <= r.rest[1] : x >= r.rest[1])
    let moving = step(morph, 0, 20, dt)
    moving = fade(over, x !== null, .19, .38, dt) || moving
    // `Dock::follow_light`: measured on the row at rest, so the wave does not move it. Balanced takes every other frame.
    const lit = x === null || calm || !look.glass || !prefs.glass_follow_light ? 0 : clamp((x - r.rest[0]) / (r.rest[2] - r.rest[0]), 0, 1)
    waited += dt
    if (prefs.balanced_motion && waited === dt) moving ||= light.x !== lit || !!light.v
    else { moving = step(light, lit, 13, waited) || moving; lean = light.x; waited = 0 }
    if (x !== null) {
      const from = focus.x, smooth = prefs.dock_tracking_ms
      if (!smooth || !engage.x) { focus.x = x; focus.v = 0 } else moving = step(focus, x, 3890 / smooth, dt) || moving
      // Come back while the row is up and the wave travels to the pointer.
      if (!smooth && !tracked && engage.x > 0) { caught.x = from - x; caught.v = 0 }
      moving = step(caught, 0, 26, dt) || moving
      focus.x += caught.x
    } else caught.x = caught.v = 0
    tracked = x !== null
    const rise = 3890 / prefs.hover_ms
    if (!prefs.magnification) engage.x = engage.v = 0
    else if (onWing) { left = 1; step(engage, 0, rise, dt) }
    else if (x !== null) { left = 0; step(engage, 1, rise, dt) }
    else if (engage.x > 0) {
      const seconds = prefs.exit_smoothness === 'UltraGentle' ? .72 : prefs.return_ms / 1000, delay = Math.min(.16, Math.max(.03, seconds * .215))
      const [hold, rate] = EXIT[prefs.exit_smoothness] ?? [delay, 3.89 / (seconds - delay)]
      const wait = Math.min(dt, Math.max(0, hold - left))
      left += dt
      if (wait > 0) step(engage, 1, rise, wait)
      if (dt > wait) step(engage, 0, rate, dt - wait)
    }
    const end = x !== null && !onWing && prefs.magnification ? 1 : 0
    if (Math.abs(engage.x - end) < .003 && Math.abs(engage.v) < .35) { engage.x = end; engage.v = 0 } else moving = true
    const stands = place(r, focus.x, engage.x)
    at = morph.x ? stands.map((v, i) => v + was[i] * morph.x) : stands

    under = x === null ? '' : find(at, x)
    const target = r.cells.some(([kind]) => kind === under) && prefs.dock_widget_hover === 'Off' ? '' : under
    if (target && !hot.has(target)) hot.set(target, spring())
    for (const [key, s] of hot) {
      if (fade(s, key === target, .125, .195, dt)) moving = true
      else if (!s.x) hot.delete(key)
    }
    for (const [i, s] of press) {
      if (i === held) moving = step(s, 1, 52, dt) || moving
      else {
        if (prefs.balanced_motion) step(s, 0, 30, dt)
        else [s.x, s.v] = sway(s.x, s.v, 0, 27, .45, dt)
        if (Math.abs(s.x) < .002 && Math.abs(s.v) < .1) press.delete(i); else moving = true
      }
    }
    if (click) {
      click.at += dt
      const over = click.fresh ? scene === 'Launch' && real === null ? AGAIN : SHUTS + .3 : r.switch.length / 60
      if (click.at >= over) { click = undefined; opening = false }
      moving = true
    }
    for (const [name, reel] of reels) {
      // What the pointer has left keeps its last frame until its light is out.
      if (name.startsWith('lit') ? !hot.has(name.slice(3)) : r.cells.some(([kind]) => kind === name) && !hot.has(name)) { reels.delete(name); continue }
      if (!playing) continue
      reel.at += dt
      if (reel.loops || reel.at * PACE < reel.of.frames!) moving = true
    }
    // The label of the tile under the pointer, unless its windows are shown there.
    const named = showing < 0 && /\d/.test(under) ? +under : -1
    if (named >= 0) {
      const to = at[3 + 3 * named], w = Math.max(44, r.tiles[named].wide!), fresh = !label.alpha.x
      if (named !== label.now) {
        label.was = label.now; label.now = named; label.way = Math.sign(to - label.x.x) || 1
        label.pass = spring(fresh ? 1 : 0)
      }
      const jump = fresh || Math.abs(to - label.x.x) > (at[5 + 3 * named] + r.gap) * 1.8
      if (jump) { label.x = spring(to); label.w = spring(w) }
      else moving = [step(label.x, to, 78, dt), step(label.w, w, 46, dt)].includes(true) || moving
      moving = step(label.pass, 1, 24, dt) || moving
    }
    moving = fade(label.alpha, named >= 0, .15, .22, dt) || moving
    if (!label.alpha.x) label.now = label.was = -1
    const w = label.w.x, mid = Math.min(Math.max(label.x.x, (W - view[0] + w) / 2 + 8), (W + view[0] - w) / 2 - 8)
    if (bubble.x !== mid - w / 2 || bubble.w !== w || bubble.alpha !== label.alpha.x) bubble = { x: mid - w / 2, w, alpha: label.alpha.x }
    return moving
  }
  function frame(now: number) {
    const dt = Math.min((now - last) / 1000, .05)
    last = now
    const moving = advance(dt)
    paint()
    raf = moving ? requestAnimationFrame(frame) : 0
  }
  /** Set it going, or straight to its end where nothing should move. */
  function kick() {
    if (!row || !canvas) return
    if (calm || !visible) { cancelAnimationFrame(raf); raf = 0; click = undefined; opening = false; advance(9); advance(9); paint() }
    else if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) }
  }
  $effect(() => { void [canvas, pointer, showing, calm, playing, view, shot]; untrack(kick) })
  onDestroy(() => cancelAnimationFrame(raf))
  /** A click on a tile. One that does not run is launched. */
  function tap(i: number) {
    const tile = row?.tiles[i]
    if (!tile?.hops || calm) return
    // A pointer has been there for a moment before it clicks.
    click = { i, at: engage.x < 1 && prefs.magnification ? -.3 : 0, fresh: !tile.windows }
    opening = click.fresh
    press.delete(i)
    kick()
  }
  // The state goes on launching for as long as someone may be watching.
  $effect(() => {
    if (scene !== 'Launch' || !playing || real !== null || actor < 0 || opening) return
    untrack(() => tap(actor))
  })

  // ---- How it is drawn: `Dock::contents`, layer by layer ----
  let canvas = $state<HTMLCanvasElement>(), words = $state<HTMLCanvasElement>()
  let g: CanvasRenderingContext2D
  const clamp = (v: number, a: number, b: number) => Math.min(Math.max(v, a), b)
  /** Lay a part of the sheet in a box. */
  function lay(name: string, box: (part: number[]) => number[], alpha = 1) {
    const reel = reels.get(name), from = reel?.of ?? sheet!, part = from.parts?.[name]
    if (!part || alpha <= 0) return
    const [sx, sy, w, h] = part, k = from.image!.naturalWidth / W, count = from.frames!
    let n = reel ? Math.floor(reel.at * PACE) : 0
    if (n >= count) {
      const back = Math.floor(count / 3), span = count - 1 - back
      if (reel!.round) n %= count
      else if (!reel!.loops) n = count - 1
      // To and fro between the last frame and the one where it had come up.
      else n = count - 1 - Math.abs((n - back) % (2 * span) - span)
    }
    const [x, y, wide, tall] = box(part)
    g.globalAlpha = Math.min(1, alpha)
    g.drawImage(from.image!, sx * k, (sy + n * h) * k, w * k, h * k, x, y, wide, tall)
  }
  /** At its own size, held at a point. */
  const put = (name: string, x: number, y: number, alpha = 1, k = 1) => lay(name, ([, , w, h, dx, dy]) => [x + dx * k, y + dy * k, w * k, h * k], alpha)
  function paint() {
    if (!sheet?.image || !row || !canvas) return
    const k = sheet.image.naturalWidth / W, wide = sheet.image.naturalWidth, tall = Math.round(H * k)
    if (canvas.width !== wide || canvas.height !== tall) { canvas.width = wide; canvas.height = tall }
    g = canvas.getContext('2d')!
    g.setTransform(k, 0, 0, k, 0, 0)
    g.clearRect(0, 0, W, H)
    g.imageSmoothingQuality = 'high'
    const slots = row.tiles.map((t, i) => ({ ...t, i, x: at[3 + 3 * i], y: at[4 + 3 * i], size: at[5 + 3 * i], hot: hot.get('' + i)?.x ?? 0 }))
    const badge = (s: { i: number; x: number; y: number; size: number }) => put('badge' + s.i, s.x + s.size / 2, s.y)
    if (!engage.x && !over.x && !morph.x && !hot.size && !press.size && !click) {
      put('row', 0, 0)
      slots.forEach(badge)
      return write()
    }
    const [l, , r] = at, top = row.top, lights = [...hot]
    lay('glow', ([, , , h, , y]) => [l, y, r - l, h], over.x)
    // Near an end the light on the rim draws in.
    const inset = corner(prefs.dock_shape, FLOOR - top), a = l + inset, b = r - inset, x = clamp(focus.x, Math.min(a, b), Math.max(a, b))
    const reach = clamp(Math.min(x - a, b - x), 48, 126), mid = clamp(x, Math.min(a + reach, b - reach), Math.max(a + reach, b - reach))
    lay('spot', ([, , w, h, , y]) => [mid - w * reach / 252, y, w * reach / 126, h], over.x)
    // Two pictures of one thing are added up in their shares, so nothing dims on the way.
    const sum = lights.reduce((sum, [, s]) => sum + s.x, 0)
    g.globalCompositeOperation = 'lighter'
    put('shelf', 0, 0, 1 - sum)
    for (const [key, s] of lights) put('shelf' + key, 0, 0, s.x / Math.max(1, sum))
    const from = start(at), lit = row.cells.filter(([kind]) => hot.has(kind))
    const within = (boxes: [number, number][], draw: () => void) => {
      g.save(); g.beginPath()
      for (const [x, w] of boxes) g.rect(from + x, top - 1, w, FLOOR - top + 2)
      g.clip('evenodd'); draw(); g.restore()
    }
    within([[-2, wing + 4], ...lit.map(([, x, w]): [number, number] => [x, w])], () => put('wing', from, 0))
    for (const [kind, x, w] of lit) { const h = hot.get(kind)!.x; within([[x, w]], () => { put('wing', from, 0, 1 - h); put(kind, from, 0, h) }) }
    g.globalCompositeOperation = 'source-over'
    for (const s of slots) {
      const { i, hot: h } = s, name = (part: string) => part + i
      if (!s.wide) { put(name('icon'), s.x, 0); continue }
      const own = (part: string) => sheet!.parts![part]?.[6] || 1, clicked = click?.i === i ? click : undefined
      const [lift, give] = clicked ? between(clicked.fresh ? row.launch : row.switch, clicked.at * 60) : [0, 0]
      const foot = s.y + s.size - lift, pressed = clamp((press.get(i)?.x ?? 0) + give, -.6, 1.2)
      put('light', s.x, foot, h, s.size / own('light'))
      // The shadow stays on the shelf, and draws in as the icon rises.
      const up = (SHELF - foot) / s.size, near = 1 / (1 + 14 * up * up + 1.6 * up), full = s.size / own(name('shadow'))
      const kx = full * (.3 + .32 * near) / .62, ky = full * (.45 + .55 * near)
      lay(name('shadow'), ([, , w, h]) => [s.x - w * kx / 2, SHELF - 2 - h * ky / 2, w * kx, h * ky], near)
      g.save()
      g.translate(s.x, foot); g.scale(1 + .045 * pressed, 1 - .1 * pressed)
      put(name('icon'), 0, 0, 1, s.size / own(name('icon')))
      put(name('lit'), 0, 0, h, s.size / own(name('lit')))
      g.restore()
      badge({ ...s, y: s.y - lift })
      if (!clicked?.fresh) { put(name('mark'), s.x, 0, h < 1 ? 1 : 0); put(name('hot'), s.x, 0, h); continue }
      // Its place glows until the window is there.
      const open = clamp((clicked.at - OPENS) / .22, 0, 1) * clamp((SHUTS + .3 - clicked.at) / .3, 0, 1)
      if (clicked.at < OPENS + .22) put('wait', s.x, 0, Math.min(1, clicked.at / .2) * (1 - open))
      put('open', s.x, 0, h < 1 ? open : 0); put('openhot', s.x, 0, h * open)
    }
    write()
  }
  /** The names on the label: one leaves as the next arrives. */
  function write() {
    const image = sheet?.image
    if (!words || !image || label.now < 0) return
    const k = image.naturalWidth / W, w = Math.ceil(bubble.w * k), h = Math.ceil(28 * k)
    if (words.width !== w || words.height !== h) { words.width = w; words.height = h }
    g = words.getContext('2d')!
    g.setTransform(k, 0, 0, k, 0, 0)
    g.clearRect(0, 0, bubble.w, 28)
    const p = label.pass.x, name = (i: number, dx: number, alpha: number) => lay('name' + i, ([, , w, h]) => [(bubble.w - w) / 2 + dx * label.way, 0, w, h], alpha)
    g.save(); g.beginPath(); g.rect(5, 0, bubble.w - 10, 28); g.clip()
    name(label.was, -16 * p, 1 - 2.6 * p)
    name(label.now, 16 * (1 - p), (p - .38) / .62)
    g.restore()
  }
  $effect(() => { if (words) untrack(write) })

  // ---- What hangs above it ----
  // A running app shows its windows in place of its name, when previews are on.
  const target = $derived(prefs.window_previews && (real !== null || scene === 'Preview') && row?.tiles[+under]?.windows && under && !opening ? +under : -1)
  let showing = $state(-1)
  $effect(() => {
    const next = target
    // A state of the stage is at rest already. A real pointer tries the selected delay.
    if (next < 0 || real === null) { showing = next; return }
    const first = prefs.preview_delay_ms
    const wait = untrack(() => showing) < 0 || prefs.preview_switch === 'Full' ? first : prefs.preview_switch === 'Instant' ? 0 : clamp(first / 2, 90, 180)
    const timer = setTimeout(() => showing = next, wait)
    return () => clearTimeout(timer)
  })
  const windows = drawn(() => visible && showing >= 0 ? { dock: { ...shot, card: showing - tools, tiles: shot.tiles.map((t, i) => i === showing - tools ? t : { ...t, icon: null }) } } : undefined, () => source)
  let peek = $state.raw<{ of: Drawn; i: number }>()
  $effect(() => { const of = windows.now; if (showing < 0) peek = undefined; else if (of) peek = { of, i: showing } })
  /** The most of the desktop above the Dock that is in sight, up from a height on it. */
  const above = (y: number) => y - (FLOOR - view[1]) - floor - 8
  const hung = $derived.by(() => {
    if (!peek || !row) return
    const [w, h] = peek.of.size!, foot = row.label + 26, k = Math.min(1, above(foot) / h), icon = at[3 + 3 * peek.i]
    const left = clamp(icon - w * k / 2, (W - view[0]) / 2 + 8, (W + view[0]) / 2 - 8 - w * k)
    return { w, h, k, left, top: foot - h * k, at: clamp((icon - left) / k, 24, w - 24) }
  })
  // The card of an instrument, once the pointer has been on it for as long as the setting says.
  const instrument = $derived(row?.cells.find(([kind]) => kind === under))
  let detail = $state<WidgetKind>(), down = $state('')
  $effect(() => {
    const kind = instrument?.[0], wait = prefs.dock_widget_delay_ms
    detail = undefined
    if (!kind || prefs.dock_widget_hover !== 'Detail') return
    if (real === null || !wait) { detail = kind; return }
    const timer = setTimeout(() => detail = kind, wait)
    return () => clearTimeout(timer)
  })

  const floor = $derived(prefs.dock_shape === 'Nook' ? 0 : Math.min(prefs.bottom_offset, 24))
  let box = $state<HTMLDivElement>()
  function move(e: PointerEvent) {
    if (!row) return
    const b = box!.getBoundingClientRect(), x = (e.clientX - b.left) * W / b.width, y = (e.clientY - b.top) * H / b.height + floor
    const raised = row.tiles.some((t, i) => t.wide && Math.abs(at[3 + 3 * i] - x) <= (at[5 + 3 * i] + row!.gap) / 2 && y >= at[4 + 3 * i])
    real = x >= at[0] && x <= at[2] && (y >= row.top || raised) && y <= FLOOR + floor ? x : null
  }
  function hold() {
    down = instrument?.[0] ?? ''
    if (!prefs.dock_press || calm || !/\d/.test(under)) return
    held = +under
    if (!press.has(held)) press.set(held, spring())
    kick()
  }
  function release() {
    if (down && down === instrument?.[0]) detail = instrument[0]
    if (held >= 0 && under === '' + held) {
      const s = press.get(held)
      // A quick click is over before the icon has gone in. It still gives.
      if (s) s.x = Math.max(s.x, .7)
      tap(held)
    }
    let_go()
  }
  function let_go() { down = ''; held = -1; kick() }
</script>

<div bind:this={box} class="dock" class:calm={calm || !prefs.fades} style="{look.style};width:{W}px;height:{H}px;--lift:{-floor}px" role="img"
  aria-label="Dock preview. Move the pointer over it to try the magnification." onpointermove={move} onpointerleave={() => { real = null; let_go() }}
  onpointerdown={hold} onpointerup={release} onpointercancel={let_go}>
  {#if row}
    <div class="floating">
      <Sheet d={panel(prefs.dock_shape, at[0], at[2], row.top, FLOOR)} w={W} h={H} {look} {lean} box={[at[0], row.top, at[2] - at[0], FLOOR - row.top]}/>
      <canvas bind:this={canvas} aria-hidden="true"></canvas>
      <!-- The card the shell hangs there, drawn by the shell. Where the stage is too short for it the
           same face stands in at the size it has on the desktop. -->
      {#if detail && instrument && detail === instrument[0]}
        {@const kind = detail === 'Clock' ? 'Calendar' : detail}
        {@const over = view[1] - (FLOOR - row.top) - 18}
        {@const whole = over >= 330}
        {@const w = whole ? CARD_WIDTH : Math.min(LONG, over * LONG / SIDE)}
        <div class="detail" style="{tip.style};width:{w}px;left:{clamp(start(at) + instrument[1] + instrument[2] / 2, (W - view[0] + w) / 2 + 8, (W + view[0] - w) / 2 - 8) - w / 2}px;bottom:{H - row.top + 10}px"><Worn {kind} card={whole} clocked blurred={tip.glass}/></div>
      {/if}
      {#if hung && peek}
        <div class="peek" style="{card.style};width:{hung.w}px;height:{hung.h}px;transform:translate({hung.left}px,{hung.top}px) scale({hung.k})">
          <Sheet d={balloon(hung.w, hung.h, hung.at, 14, 10, 6)} w={hung.w} h={hung.h + 6} look={card} box={[0, 0, hung.w, hung.h + 6]}/>
          <img src={peek.of.url} alt="" draggable="false" style="width:{hung.w}px;height:{hung.h}px"/>
        </div>
      {/if}
      {#if bubble.alpha > 0}
        {@const point = clamp(label.x.x - bubble.x, 17, bubble.w - 17)}
        <div class="tip" style="{look.style};width:{bubble.w}px;opacity:{bubble.alpha};transform-origin:{point}px 33.5px;transform:translate({bubble.x}px,{row.label}px) scale({.9 + .1 * bubble.alpha})">
          <Sheet d={balloon(bubble.w, 28, point, 9, 7.5, 5.5)} w={bubble.w} h={34} {look} box={[0, 0, bubble.w, 33.5]}/>
          <canvas bind:this={words} aria-hidden="true"></canvas>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .dock {position:relative;flex:none;touch-action:none;cursor:default}
  .floating {position:absolute;inset:0;transform:translateY(var(--lift));transition:transform 240ms var(--ease-out)}
  .floating > canvas {position:absolute;left:0;top:0;width:100%;height:100%}
  .tip,.peek {position:absolute;left:0;top:0;pointer-events:none}
  .tip {height:28px}
  .tip canvas {position:absolute;left:0;top:0;width:100%;height:100%}
  .peek {transform-origin:0 0;transition:transform 180ms var(--ease-out);animation:hang 160ms ease-out}
  .peek img {position:absolute;left:0;top:0}
  .detail {position:absolute;pointer-events:none;animation:hang 125ms ease-out}
  @keyframes hang {from {opacity:0}}
  .calm :is(.peek,.detail) {animation:none;transition:none}
</style>
