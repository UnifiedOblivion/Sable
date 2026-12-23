/** Where widgets stand on the desktop: the shell's own arithmetic, line for line, so the map in
 *  Settings and the desktop never disagree (`crates/host/src/widgets/place.rs`). Everything is in
 *  the display's own units from the left upper corner of its work area. */
import { displayOf, type DeskWidget, type Display, type MonitorKey } from './shell'

export type Size = DeskWidget['size']
export type Pair = [number, number]
export type Box = [x: number, y: number, w: number, h: number]
export type Guide = { upright: boolean; at: number; from: number; to: number }

export const SIDE = 164, LONG = 340, GAP = LONG - 2 * SIDE, SHEET = 24
/** What a widget keeps from the edge of the work area, the rhythm it moves in, and how near it has
 *  to come to something to be drawn to it. */
export const INSET = 12, STEP = 4
const NEAR = 8
export const extent = (size: Size): Pair => size === 'Small' ? [SIDE, SIDE] : size === 'Medium' ? [LONG, SIDE] : [LONG, LONG]

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
const free = (room: number, size: number) => Math.max(0, room - size - 2 * INSET)
/** Where a widget with this share of the free room stands. */
export const seat = (share: Pair, size: Pair, room: Pair): Pair =>
  [0, 1].map(i => Math.round(INSET + clamp(share[i], 0, 1) * free(room[i], size[i]))) as Pair
/** The share of the free room a place is at. */
export const share = (at: Pair, size: Pair, room: Pair): Pair =>
  [0, 1].map(i => { const f = free(room[i], size[i]); return f > 0 ? clamp((at[i] - INSET) / f, 0, 1) : 0 }) as Pair
const clear = (a: Box, b: Box) => a[0] + a[2] + GAP <= b[0] + .5 || b[0] + b[2] + GAP <= a[0] + .5 || a[1] + a[3] + GAP <= b[1] + .5 || b[1] + b[3] + GAP <= a[1] + .5
const meets = (a: Box, b: Box) => a[0] < b[0] + b[2] - .5 && b[0] < a[0] + a[2] - .5 && a[1] < b[1] + b[3] - .5 && b[1] < a[1] + a[3] - .5

/** Where a widget held at `moving` comes to rest, and what it is in line with. The desktop draws it
 *  in from eight units away. The map in Settings is small, so there it is from as many as a hand can
 *  hold still. */
export function snap([x, y, w, h]: Box, others: Box[], room: Pair, near = NEAR): { at: Pair; guides: Guide[] } {
  const pulled = (at: number, size: number, room: number, neighbours: [number, number, boolean][]) => {
    const far = room - INSET
    const pulls: Pair[] = [[INSET, INSET], [far - size, far], [(room - size) / 2, room / 2]]
    for (const [start, wide, beside] of neighbours) {
      const end = start + wide
      pulls.push([start, start], [end - size, end])
      if (beside) pulls.push([end + GAP, end + GAP / 2], [start - GAP - size, start - GAP / 2])
    }
    let best: Pair | undefined
    for (const p of pulls) if (Math.abs(p[0] - at) <= near &&(!best || Math.abs(p[0] - at) < Math.abs(best[0] - at))) best = p
    return best
  }
  const step = (v: number) => INSET + Math.round((v - INSET) / STEP) * STEP
  const hold = (v: number, size: number, room: number) => clamp(v, INSET, INSET + free(room, size))
  const row = (o: Box) => y < o[1] + o[3] + GAP * 2 && o[1] < y + h + GAP * 2
  const col = (o: Box) => x < o[0] + o[2] + GAP * 2 && o[0] < x + w + GAP * 2
  const across = pulled(x, w, room[0], others.map(o => [o[0], o[2], row(o)]))
  const down = pulled(y, h, room[1], others.map(o => [o[1], o[3], col(o)]))
  const at: Pair = [hold(across?.[0] ?? step(x), w, room[0]), hold(down?.[0] ?? step(y), h, room[1])]
  const guides: Guide[] = []
  for (const [upright, found] of [[true, across], [false, down]] as const) {
    if (!found) continue
    const line = found[1]
    let from = upright ? at[1] : at[0], to = from + (upright ? h : w)
    for (const o of others) {
      const [near, size, start, long] = upright ? [o[0], o[2], o[1], o[3]] : [o[1], o[3], o[0], o[2]]
      if ([near, near + size].some(v => Math.abs(v - line) <= GAP / 2 + .5)) { from = Math.min(from, start); to = Math.max(to, start + long) }
    }
    guides.push({ upright, at: line, from, to })
  }
  return { at, guides }
}
/** The free place nearest to `want`, or none where the display is full. */
export function nearest(want: Pair, size: Pair, others: Box[], room: Pair): Pair | undefined {
  const lines = (i: 0 | 1) => {
    const far = INSET + free(room[i], size[i])
    return [clamp(want[i], INSET, far), INSET, far, ...others.flatMap(o => [o[i], o[i] + o[i + 2] - size[i], o[i] + o[i + 2] + GAP, o[i] - GAP - size[i]])]
      .filter(v => v >= INSET - .5 && v <= far + .5)
  }
  let best: Pair | undefined, away = Infinity
  const down = lines(1)
  for (const x of lines(0)) for (const y of down) {
    const d = (x - want[0]) ** 2 + (y - want[1]) ** 2
    if (d < away && others.every(o => clear([x, y, ...size], o))) { best = [x, y]; away = d }
  }
  return best
}
/** Part widgets that lie on each other. The first keep their places. */
export function part(boxes: Box[], room: Pair): Box[] {
  const out: Box[] = []
  for (const one of boxes) {
    const at = out.some(b => meets(b, one)) ? nearest([one[0], one[1]], [one[2], one[3]], out, room) : undefined
    out.push(at ? [...at, one[2], one[3]] : one)
  }
  return out
}
/** The size whose corner is nearest to where the corner is held. */
export const sized = (w: number, h: number): Size =>
  (['Small', 'Medium', 'Large'] as const).reduce((best, size) => { const away = (s: Size) => (extent(s)[0] - w) ** 2 + (extent(s)[1] - h) ** 2; return away(size) < away(best) ? size : best }, 'Small' as Size)

const NOWHERE: MonitorKey = { edid: '', path: '', name: '' }
/** The display a widget stands on. One that was never given a display stands on the main one, and
 *  one whose display is unplugged waits for it: -1. */
export function standsOn(w: DeskWidget, displays: Display[]) {
  const { edid, path, name } = w.screen ?? NOWHERE
  return edid || path || name ? displayOf(w.screen, displays) : Math.max(0, displays.findIndex(d => d.primary))
}
/** Every widget with the display it stands on and its box there, as the shell seats them. */
export function seated(widgets: DeskWidget[], displays: Display[]): Map<number, { on: number; box: Box }> {
  const out = new Map<number, { on: number; box: Box }>()
  displays.forEach((d, on) => {
    const here = widgets.filter(w => standsOn(w, displays) === on)
    const boxes = part(here.map(w => { const size = extent(w.size); return [...seat([w.x, w.y], size, d.room), ...size] as Box }), d.room)
    here.forEach((w, i) => out.set(w.id, { on, box: boxes[i] }))
  })
  return out
}
