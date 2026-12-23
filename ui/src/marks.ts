/** The generated drawings in `glyphs.ts`, picked for a size and turned into outlines the page can draw. */
import { PENS, SIGN_PENS, SIGN_SIZES, SIZES, marks, signs } from './glyphs'

/** `b` a body with a little tone, `l` a line, `f` a solid. */
export type Part = { kind: string; d: string }

const round = (left: number, top: number, w: number, h: number, r: number) => {
  const turn = (x: number, y: number) => `a${r} ${r} 0 0 1 ${x} ${y}`
  return `M${left + r} ${top}h${w - 2 * r}${turn(r, r)}v${h - 2 * r}${turn(-r, r)}h${2 * r - w}${turn(-r, -r)}v${2 * r - h}${turn(r, -r)}z`
}
const oval = (x: number, y: number, rx: number, ry: number) =>
  `M${x - rx} ${y}a${rx} ${ry} 0 1 0 ${2 * rx} 0a${rx} ${ry} 0 1 0 ${-2 * rx} 0z`
/** Rectangles and ovals are written short. Spell them out. */
const spell = (d: string) => d.replace(/([RO])([^A-Za-z]+)/g, (_, kind: string, list: string) => {
  const [a, b, c, e, r] = list.trim().split(/\s+/).map(Number)
  return kind === 'R' ? round(a, b, c, e, r) : oval(a, b, c, e)
})
const kept = new Map<string, Part[]>()
const parts = (text: string) => {
  let known = kept.get(text)
  if (!known) kept.set(text, known = text.split(';').map(part => ({ kind: part[0], d: spell(part.slice(1)) })))
  return known
}

/** The weight of a line on the free grid of 24, as `fit::weight` has it. */
const weight = (px: number) => Math.min(2.1, Math.max(1.4, 1.8 * (px / 20) ** -.15))
/** Which drawing serves a box of this many device pixels, and how it lies in it. `at` is past the end for the free
 *  drawing: one far from any fitted size, or one that is growing and so passes between pixels. */
const fit = (sizes: number[], pens: number[], size: number, ratio: number) => {
  const px = size * ratio, at = sizes.filter(n => n <= px + .01).length - 1
  return at < 0 || px >= sizes[at] + 4 || !Number.isInteger(size)
    ? { at: sizes.length, box: 24, shift: 0, pen: weight(px) }
    : { at, box: px, shift: Math.floor((px - sizes[at]) / 2 + .01), pen: pens[at] }
}
export const drawingOf = (name: string, size: number, ratio: number) => {
  const { at, ...lies } = fit(SIZES, PENS, size, ratio)
  return { ...lies, parts: parts((marks[name] ?? marks.more)[at]) }
}

/** The glyph that says the same as an optical mark. It wears the accent among text, as `small.rs` has it, and stands
 *  on a tile where there is room for one. */
export const stands: Record<string, string> = {
  film: 'film', record: 'record', web: 'globe', ask: 'sparkle', jewel: 'sparkle', waveMark: 'wave', ears: 'wave',
  quill: 'pen', guard: 'shield', onDevice: 'chip', cloudEngine: 'cloud', focusEye: 'eye'
}
/** The width in pixels below which a status sign or a sky is drawn in flat colour. `Canvas::is_small` has the same. */
export const SMALL = 25.5
export const isSign = (name: string) => name in signs
export const signOf = (name: string, size: number, ratio: number) => {
  const { inks, at: all } = signs[name], { at, ...lies } = fit(SIGN_SIZES, SIGN_PENS, size, ratio)
  return { ...lies, layers: all[at].map((text, i) => ({ night: inks[i][0], day: inks[i][1], parts: parts(text) })) }
}
