/** Where every card of the gallery stands. The places are worked out from the shapes alone, so only
 *  the cards near what can be seen have to be in the page, however many captures there are, and the
 *  arrows can go to one that is not. */
import type { Capture } from './shell'

/** Between two cards, between two lines, and the line of text under a picture. */
export const ACROSS = 10, DOWN = 12, CAPTION = 24
/** So many lines come and go together. */
export const BAND = 4

export type Place = { x: number; w: number; line: number }
/** The captures under one heading. `lines` holds the first capture of each line, and then how many there are. */
export type Shelf = { name: string; shots: Capture[]; places: Place[]; lines: number[]; height: number }

/** A very long or tall one keeps a width that can be pressed. */
export const shapeOf = (c: Capture) => Math.min(2.6, Math.max(.72, c.w && c.h ? c.w / c.h : 16 / 9))

/** Cards of one height fill a line and share what is left of it by their shapes. The last line keeps its cards as they are. */
function lay(name: string, shots: Capture[], width: number, tall: number): Shelf {
  const places: Place[] = [], lines = [0]
  if (width <= 0) return { name, shots, places, lines: [], height: 0 }
  const end = (from: number, to: number, last: boolean) => {
    const line = lines.length - 1, gaps = (to - from - 1) * ACROSS
    let sum = 0, wide = 0
    for (let i = from; i < to; i++) { const shape = shapeOf(shots[i]); sum += shape; wide += Math.min(width, shape * tall) }
    const more = last ? 0 : (width - gaps - wide) / sum
    // Every edge falls on a whole pixel.
    let x = 0
    for (let i = from; i < to; i++) {
      const shape = shapeOf(shots[i]), left = Math.round(x)
      x += Math.min(width, shape * tall) + shape * more
      places.push({ x: left, w: Math.round(x) - left, line })
      x += ACROSS
    }
  }
  let from = 0, wide = 0
  shots.forEach((shot, i) => {
    const w = Math.min(width, shapeOf(shot) * tall)
    if (i > from && wide + ACROSS + w > width) { end(from, i, false); lines.push(i); from = i; wide = w }
    else wide += (i > from ? ACROSS : 0) + w
  })
  end(from, shots.length, true)
  lines.push(shots.length)
  return { name, shots, places, lines, height: (lines.length - 1) * (tall + CAPTION + DOWN) - DOWN }
}

/** The whole gallery under its headings. */
export function arrange(rows: Capture[], heading: (at: number) => string, width: number, tall: number): Shelf[] {
  const made: { name: string; shots: Capture[] }[] = []
  for (const shot of rows) {
    const name = heading(shot.at)
    if (made.at(-1)?.name !== name) made.push({ name, shots: [] })
    made.at(-1)!.shots.push(shot)
  }
  return made.map(({ name, shots }) => lay(name, shots, width, tall))
}

/** The capture the arrows lead to from another: beside it, or the nearest one on the line above or below. */
export function neighbour(shelves: Shelf[], id: string, key: string): Capture | undefined {
  const on = shelves.findIndex(s => s.shots.some(c => c.id === id)), shelf = shelves[on]
  if (!shelf) return
  const at = shelf.shots.findIndex(c => c.id === id)
  if (key === 'Home') return shelves[0].shots[0]
  if (key === 'End') return shelves.at(-1)!.shots.at(-1)
  if (key === 'ArrowRight') return shelf.shots[at + 1] ?? shelves[on + 1]?.shots[0]
  if (key === 'ArrowLeft') return shelf.shots[at - 1] ?? shelves[on - 1]?.shots.at(-1)
  if (key !== 'ArrowDown' && key !== 'ArrowUp') return
  const way = key === 'ArrowDown' ? 1 : -1, here = shelf.places[at], middle = here.x + here.w / 2
  const inside = here.line + way >= 0 && here.line + way < shelf.lines.length - 1
  const to = inside ? shelf : shelves[on + way]
  if (!to) return
  const line = inside ? here.line + way : way > 0 ? 0 : to.lines.length - 2
  let best = to.lines[line], off = Infinity
  for (let i = to.lines[line]; i < to.lines[line + 1]; i++) {
    const far = Math.abs(to.places[i].x + to.places[i].w / 2 - middle)
    if (far < off) { off = far; best = i }
  }
  return to.shots[best]
}
