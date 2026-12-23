/** Pictures the shell's own code has drawn for this window (`crates/host/src/widgets/pictures.rs`):
 *  the widgets, both Notches, Search and the Dock as they really look, one at a time. */
import { untrack } from 'svelte'
import { SvelteMap } from 'svelte/reactivity'
import { devicePixelRatio } from 'svelte/reactivity/window'
import { send, web, type Prefs, type Snapshot } from './shell'
import type { Part, Row } from './row'

type Box = [x: number, y: number, w: number, h: number]
export type Drawn = {
  url: string
  /** How large it is, where the page does not know. */
  size?: [number, number]
  /** Where a click does something, by name. */
  spots?: Record<string, Box>
  /** Frames of what moves, stacked under the picture from `from` down. */
  frames?: number; strips?: { at: Box; from: number }[]
  /** The Dock comes in layers, each `frames` times over, with where its row stands. */
  parts?: Record<string, Part>; row?: Row; image?: HTMLImageElement
}
/** What a picture is to look like. `beside` is a second look next to the page's own. */
export type Look = { text: string; snapshot: Snapshot; opaque: boolean; beside?: boolean }

/** What the look of a picture does not depend on: where widgets stand, and what an order names. */
const APART = new Set<string>(['desk_widgets', 'desk_widgets_locked', 'desk_widgets_hidden', 'dock_widgets', 'hub_widgets', 'widget_faces', 'saved_themes', 'connectors', 'hub_items', 'dictionary', 'snippets', 'search_roots'])
/** Everything the pictures depend on, written out. */
export const describe = (prefs: Prefs, weather: Snapshot['weather'], opaque: boolean) =>
  JSON.stringify([Object.entries(prefs).filter(([k]) => !APART.has(k)), weather, opaque])

const MOST = 160
const kept = new SvelteMap<string, Drawn | null>()
const asked = new Set<string>()
/** The newest picture of each thing with a clock in it. */
const minutes = new Map<string, string>()
/** The looks of late, each with its number, and the number each place on the page wears. */
const looks = new Map<string, number>()
const worn: [number, number] = [0, 0]
let last = 0
const batch = new Map<number, { look: Look; orders: object[]; scale: number }>()

// The clock's picture is due each minute, but not in a window nobody can see.
let seen = $state(!document.hidden)
document.addEventListener('visibilitychange', () => seen = !document.hidden)
if (web) web.addEventListener('message', ({ data }) => {
  const picture = data.widget_picture
  if (!picture || !asked.has(picture.key)) return
  const { key, url, ...more } = picture
  const keep = (image?: HTMLImageElement) => {
    kept.set(key, url ? { url, ...more, image: more.parts && image } : null)
    // The minute before is over, and its picture with it.
    const plain = key.replace(/"moment":"[^"]*"/, ''), old = minutes.get(plain)
    if (old && old !== key) drop(old)
    if (plain !== key) minutes.set(plain, key)
  }
  if (!more.size || !url) return keep()
  // A Notch takes the size of what it shows, so it waits until that can be painted.
  const image = new Image()
  image.src = url
  image.decode().then(() => keep(image), () => keep(image))
})
/** The number of a look. One seen lately keeps its number, and with it its pictures. */
function numberOf(text: string) {
  let n = looks.get(text)
  if (n === undefined) {
    looks.set(text, n = ++last)
    if (looks.size > 5) looks.delete(looks.keys().next().value!)
  }
  return n
}
const lookOf = (key: string) => parseInt(key)
const drop = (key: string) => { kept.delete(key); asked.delete(key); minutes.delete(key.replace(/"moment":"[^"]*"/, '')) }

/** Ask for everything wanted in this turn at once. */
function ask(key: string, order: object, look: Look, scale: number) {
  if (asked.has(key)) return
  asked.add(key)
  const n = lookOf(key)
  if (!batch.size) queueMicrotask(post)
  if (!batch.has(n)) batch.set(n, { look, orders: [], scale })
  batch.get(n)!.orders.push({ key, ...order })
}
function post() {
  for (const [look, { look: { snapshot, opaque, beside = false }, orders, scale }] of batch) {
    const place = beside ? 1 : 0, was = worn[place]
    // The shell's thread leaves an older look unfinished, so what is missing is asked for again.
    if (was !== look) for (const key of asked) if (lookOf(key) === was && !kept.has(key)) asked.delete(key)
    worn[place] = look
    const { weather, glass, writable, preferences } = snapshot
    send('widget_pictures', { ask: { look, beside, scale, orders, glass: glass.available, fixed: writable === false,
      preferences: { ...$state.snapshot(preferences), reduce_transparency: opaque },
      weather: weather && { sky: weather.sky, c: weather.c, city: weather.city } } })
  }
  batch.clear()
  // Pictures of a look nobody can see any more, and the oldest where there are too many.
  const current = new Set(looks.values())
  for (const key of [...kept.keys()]) if (!current.has(lookOf(key)) || kept.size > MOST) drop(key)
}
/** The picture an order gives, once it has come. Null says there is none to be had. */
export function drawn(order: () => object | undefined, look: () => Look) {
  const scale = $derived(Math.round(Math.min(3, Math.max(1, (devicePixelRatio.current ?? 1) * look().snapshot.preferences.settings_text / 100)) * 100) / 100)
  // An icon is told by the name it comes with.
  const key = $derived.by(() => {
    const wanted = order()
    return wanted && numberOf(scale + look().text) + JSON.stringify(wanted, (k, v) => k === 'icon' ? !!v : v)
  })
  $effect(() => { if (seen && key) untrack(() => ask(key, order()!, look(), scale)) })
  return { get now() { return key ? kept.get(key) : undefined } }
}
