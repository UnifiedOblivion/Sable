/** Where everything stands on the window switcher: `layout` in `crates/host/src/switcher/face.rs`, line
 *  for line. Change both together. The shell's window has room for a shadow on every side, and the
 *  places here are counted from the panel itself. */
import type { Prefs } from './shell'

const SHADOW = 28, PAD = 8, GAP = 4, UNDER = 6, MOST = 12, NARROW = 232
/** On a card: the row of its title, the space beside and below its picture, and how much of that the
 *  mat round the picture takes. The foot has the keys and the position. */
export const HEAD = 36, SIDE = 11, MAT = 3, FOOT = 34, INSET = PAD + SIDE - MAT
/** The card or the row of one window. */
export type Slot = { x: number; y: number; w: number; h: number }
export type Layout = { kind: 'card' | 'private' | 'row'; w: number; h: number; columns: number; slots: Slot[] }
export type Choice = { layout: Prefs['switcher_layout']; size: Prefs['switcher_size']; hidden: boolean }
type Places = { columns: number; rows: number; w: number; h: number; gap: number }

/** Lay the panel out for `count` windows on a display with this much room. */
export function layoutOf(count: number, room: [number, number], { layout, size, hidden }: Choice): Layout {
  const most = [Math.max(room[0], 320), Math.max(room[1], 200)].map(v => Math.floor(Math.min(v * .94, v - 2 * SHADOW)))
  const space = [most[0] - 2 * PAD, most[1] - PAD - UNDER - FOOT], n = Math.min(count, MOST)
  const found = layout === 'List' ? undefined : cards(n, space, size, hidden, layout === 'Strip')
  // Where not even one card fits, rows still do.
  const p = found ?? rows(n, space, size)
  const span = (n: number, each: number) => n * (each + p.gap) - p.gap
  const wide = span(p.columns, p.w), panel = Math.min(most[0], Math.max(NARROW, wide + 2 * PAD)), left = Math.floor((panel - wide) / 2)
  return {
    kind: !found ? 'row' : hidden ? 'private' : 'card', w: panel, h: PAD + span(p.rows, p.h) + UNDER + FOOT, columns: p.columns,
    slots: Array.from({ length: Math.min(n, p.columns * p.rows) }, (_, i) => ({ x: left + i % p.columns * (p.w + p.gap), y: PAD + Math.floor(i / p.columns) * (p.h + p.gap), w: p.w, h: p.h })),
  }
}
/** The largest cards that show all of `n` windows at once. Where the smallest of the chosen size still
 *  do not, as many of those as fit make a page. */
function cards(n: number, space: number[], size: Choice['size'], hidden: boolean, strip: boolean): Places | undefined {
  // The width asked for, the least this size shrinks to so that all fit, and the least that is a card.
  const [want, least, floor] = (hidden ? { Compact: [112, 112, 96], Standard: [136, 136, 96], Large: [164, 164, 96] }
    : { Compact: [198, 158, 154], Standard: [254, 198, 154], Large: [326, 254, 154] })[size]
  // One row while the eye takes it in at once, then even blocks.
  const ideal = strip ? n : hidden ? n > 6 ? Math.ceil(n / 2) : n : n <= 4 ? n : n <= 6 ? 3 : n === 9 || n === 10 ? 5 : 4
  const fit = (space: number, each: number) => Math.max(0, Math.floor((space + GAP) / (each + GAP)))
  for (let w = want; ; w = Math.max(floor, w - 4)) {
    const h = hidden ? emblem(w) + 66 : HEAD + Math.round((w - 2 * SIDE) * .625) + SIDE
    const across = Math.min(n, fit(space[0], w)), down = Math.min(strip ? 1 : MOST, fit(space[1], h))
    let columns = 0
    for (let c = 1; c <= across; c++) if (Math.ceil(n / c) <= down && (!columns || Math.abs(c - ideal) < Math.abs(columns - ideal))) columns = c
    if (columns) return { columns, rows: Math.ceil(n / columns), w, h, gap: GAP }
    if (w <= least && across * down > 0) return { columns: across, rows: down, w, h, gap: GAP }
    if (w <= floor) return
  }
}
/** The icon on a private card, at a size icons are made in. */
export const emblem = (w: number) => Math.round(w * .35 / 8) * 8
function rows(n: number, space: number[], size: Choice['size']): Places {
  const [w, h] = { Compact: [480, 36], Standard: [580, 44], Large: [680, 56] }[size]
  return { columns: 1, rows: Math.min(n, Math.max(1, Math.floor(space[1] / h))), w: Math.min(w, space[0]), h, gap: 0 }
}
/** The part of a track that stands for the page shown: where it starts and how long it is. */
export function thumb(first: number, page: number, count: number, track: number) {
  const long = Math.min(track, Math.max(Math.min(track, 8), track * page / count)), last = Math.floor((count - 1) / page) * page
  return [(track - long) * Math.min(first, last) / Math.max(1, last), long]
}
