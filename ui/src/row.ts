/** The Dock's row as the shell measured it (`crates/host/src/dock_sample.rs`): where everything stands
 *  for a pointer, and the outlines of what the page draws round it. */
import type { WidgetKind } from './shell'

/** A layer on the sheet: its box there, where that box is from what holds it, and how large the tile
 *  it belongs to was then. */
export type Part = [x: number, y: number, w: number, h: number, dx: number, dy: number, size: number]
export type Row = {
  gap: number; top: number
  /** The instruments stand before the icons. */
  leading: boolean
  /** The panel's left edge, the line before the wing and the right edge, then the middle, the top
   *  edge and the size of each tile. */
  rest: number[]
  /** The same with the wave all the way up, for pointers `step` apart from `from` on. */
  up: number[][]; from: number; step: number
  /** A spacer has nothing to say of itself. `wide` is how wide its label is. */
  tiles: { wide?: number; tool?: boolean; windows?: number; hops?: boolean; loops?: boolean }[]
  /** Each instrument: how far it is from the wing's start, how wide, and whether it moves. */
  cells: [kind: WidgetKind, x: number, w: number, moves: boolean][]
  /** The upper edge of the labels. */
  label: number
  /** What a click does, sixty times a second: how high a tile hops, and how far it gives. */
  launch: [number, number][]; switch: [number, number][]
}
/** Where everything stands for a pointer at `x`, with the wave `rise` of the way up. It rises in a
 *  straight line, so the ends are all there is to know. */
export function place({ rest, up, from, step }: Row, x: number, rise: number) {
  if (!rise) return rest
  const at = Math.min(up.length - 1, Math.max(0, (x - from) / step)), k = Math.min(up.length - 2, Math.floor(at))
  const a = up[k], b = up[k + 1]
  return rest.map((v, i) => v + (a[i] + (b[i] - a[i]) * (at - k) - v) * rise)
}
/** Where a value of a list is at a moment between two of them. */
export function between(list: [number, number][], at: number): [number, number] {
  const k = Math.floor(at), a = list[k], b = list[k + 1] ?? [0, 0]
  return a ? [a[0] + (b[0] - a[0]) * (at - k), a[1] + (b[1] - a[1]) * (at - k)] : [0, 0]
}

/** `Dock::figure`: how round the panel's corners are, and its outline. */
export const corner = (shape: string, tall: number) => shape === 'Nook' ? 18 : shape === 'Pill' ? tall / 2 : Math.min(20, Math.max(11, tall * .245))
export function panel(shape: string, l: number, r: number, t: number, b: number) {
  const q = corner(shape, b - t)
  if (shape !== 'Nook') return `M${l + q} ${t}L${r - q} ${t}A${q} ${q} 0 0 1 ${r} ${t + q}L${r} ${b - q}A${q} ${q} 0 0 1 ${r - q} ${b}L${l + q} ${b}A${q} ${q} 0 0 1 ${l} ${b - q}L${l} ${t + q}A${q} ${q} 0 0 1 ${l + q} ${t}Z`
  const k = 20
  return `M${l - k} ${b}C${l - k * .38} ${b} ${l} ${b - k * .38} ${l} ${b - k}L${l} ${t + q}C${l} ${t + q * .38} ${l + q * .38} ${t} ${l + q} ${t}L${r - q} ${t}C${r - q * .38} ${t} ${r} ${t + q * .38} ${r} ${t + q}L${r} ${b - k}C${r} ${b - k * .38} ${r + k * .38} ${b} ${r + k} ${b}Z`
}
/** `Dock::bubble` and `window_preview::outline`: a rounded body with a point under it at `at`,
 *  `half` as wide as it is where it leaves the body and `tail` deep. */
export function balloon(w: number, h: number, at: number, r: number, half: number, tail: number) {
  const q = r * .42, foot = h + tail
  return `M${r} 0L${w - r} 0C${w - q} 0 ${w} ${q} ${w} ${r}L${w} ${h - r}C${w} ${h - q} ${w - q} ${h} ${w - r} ${h}L${at + half} ${h}`
    + `C${at + half * .5} ${h} ${at + half * .3} ${foot} ${at} ${foot}C${at - half * .3} ${foot} ${at - half * .5} ${h} ${at - half} ${h}`
    + `L${r} ${h}C${q} ${h} 0 ${h - q} 0 ${h - r}L0 ${r}C0 ${q} ${q} 0 ${r} 0Z`
}
