/** The screenshots and recordings on this PC, as the shell lists them (`webview_settings/gallery.rs`).
 *  The shell has one thread for the list and whatever was pressed, and others for pictures, so an
 *  answer about a small one can overtake a list. It finds a picture only in the list it read last, so
 *  pictures wait while a list is on its way. Only a few are asked for at a time, and only those near
 *  what can be seen. What was seen last is kept until the window closes, so the page opens with its
 *  pictures. Nothing here runs on its own: every question comes from the page, or from the shell
 *  saying that something has changed.
 *
 *  The list is a window on all there is. It begins at `offset`, grows as someone goes down it, and
 *  ends at 5,000. What lies past that is another window. A list that is only looked at again keeps
 *  its first and its last capture, so nothing moves under whoever is looking. */
import { SvelteMap } from 'svelte/reactivity'
import { clockText, send, web, type Capture, type CaptureList, type CaptureReply, type CapturesChanged, type Prefs } from './shell'

export type Kind = 'All' | 'Shot' | 'Clip'
export type Span = 'All' | 'Today' | 'Week' | 'Month' | 'Custom'
/** Days as `2026-12-29`, both of them included. An empty one is open. */
export type Range = { from: string; to: string }
/** A picture that has come. Without a `url` there is none to be had, and `gone` says that the file is not there either. */
export type Shown = { url?: string; gone?: boolean }
/** What the page is told: something it asked for is done, or so many captures are new. */
export type News = { did: CaptureReply['action']; id: string } | { fresh: number }

/** When to stop waiting for a picture, and the list it was asked under. */
type Asked = { timer: number; under: number }
/** A list to ask for. `same` is the one on the page, looked at again or made longer. `then` hears the
 *  rows as they are put in, before anything is drawn. */
type Want = { offset: number; limit: number; same?: 'steady' | 'longer'; then?: (rows: Capture[], offset: number) => void }

const PAGE = 60
/** The longer side of a large picture, as `gallery.rs` makes it. */
export const PREVIEW = 1440
/** As many as one window holds. */
export const MOST = 5000
/** Small pictures at a time, and how many stay. A large one weighs about as much as twenty small ones. */
const AT_ONCE = 3, SMALL = 120, LARGE = 5
/** After this long an answer is not coming, and the next question may go. */
const PATIENCE = 12_000
/** Several changes in a row are one question. */
const SETTLE = 150
/** How often a picture the shell was too busy for is asked for again, and how long after the first time. */
const TRIES = 3, REST = 400

let rows = $state.raw<Capture[]>(), total = $state(0), offset = $state(0)
let folder = $state(''), custom = $state(false)
let kind = $state<Kind>('All'), span = $state<Span>('All'), query = $state(''), range = $state.raw<Range>({ from: '', to: '' })
let busy = $state(false), failed = $state(false)
/** What went wrong with a thing the person asked for, in the shell's own words. */
let trouble = $state('')
let want: Want = { offset: 0, limit: PAGE }, request = 0, late = 0, soon = 0
/** Something else was chosen while a list was on its way, and whether all pictures are to be read again with the next one. */
let again: Want | 'steady' | undefined, anew = false
let known = new Set<string>()

const thumbs = new SvelteMap<string, Shown>(), previews = new SvelteMap<string, Shown>()
/** What is near enough to be seen soon, what still has to be asked for, and what is on its way. */
const near = new Set<string>(), asked = new Map<string, Asked>()
let wanted = new Set<string>(), strip = new Set<string>()
let opened = '', ahead: string[] = [], loading: Asked & { id: string } | undefined
/** What was opened, edited or shown in its folder. It may have been changed there, so it is looked at again. */
const doubted = new Set<string>()
/** Large pictures that are shown until a newer one of the same capture has come. */
const stale = new Set<string>()
/** Pictures the shell was too busy for: how often each was tried, and those that wait for their next turn. */
const tried = new Map<string, number>(), resting = new Map<string, number>()
/** What has been in the editor. Whenever something has changed, it may have been this. */
const edited = new Set<string>()
/** The file someone waits to play, or to see in full. The shell answers every question about one, also those that
 *  were given up since, so what is still to come is counted and only the last answer is taken. */
let awaited: { name: string; done: (src: string) => void; timer: number } | undefined
const owed = new Map<string, number>()
/** The only two addresses anything is ever read from. */
const address = { play: (id: string) => `https://sable-captures.invalid/v/${id}.mp4`, detail: (id: string) => `https://sable-captures.invalid/i/${id}.png` }
function grant(action: 'play' | 'detail', id: string, done: (src: string) => void) {
  const name = action + id
  clearTimeout(awaited?.timer)
  owed.set(name, (owed.get(name) ?? 0) + 1)
  awaited = { name, done, timer: window.setTimeout(() => { awaited = undefined; owed.delete(name); done('') }, PATIENCE) }
  send('capture', { action, id })
}
/** The first list of a visit is no news. */
let settled = false

/** Midnight, so many days back from today. */
export function midnight(back = 0, from = new Date()) {
  return new Date(from.getFullYear(), from.getMonth(), from.getDate() - back).getTime()
}
/** The first moment of a day, or of the one after it. Nothing for a day that is not one. */
export function dayOf(text: string, after = 0) {
  const [y, m, d] = text.split('-').map(Number), at = new Date(y, m - 1, d + after)
  return y >= 1970 && y <= 9999 ? at.getTime() : NaN
}
const since = () => ({ All: 0, Today: midnight(), Week: midnight(6), Month: midnight(29), Custom: range.from ? dayOf(range.from) : 0 })[span]
/** The day someone chose as the last is counted whole, so the end is the midnight after it. */
const until = () => span === 'Custom' && range.to ? dayOf(range.to, 1) : 0

/** The list runs from the newest to the oldest, and of two from the same moment the later number is newer. */
export const newer = (a: Capture, b: Capture) => a.at !== b.at ? a.at > b.at : a.id.length !== b.id.length ? a.id.length > b.id.length : a.id > b.id

/** One list at a time. Whatever is chosen meanwhile is asked for after it, and only the last of it. */
function ask(next: Want) {
  if (busy) { again = next; return }
  want = next
  busy = true
  again = undefined
  late = window.setTimeout(() => {
    const next = again
    busy = false
    if (next) next === 'steady' ? look() : ask(next); else failed = true
  }, PATIENCE)
  send('captures', { kind, since: since(), until: until(), query: query.trim(), offset: want.offset, limit: want.limit, request: ++request })
}
/** The same list once more. It asks for a little more than there is at both ends, for what may have come or gone there. */
function look() {
  if (busy) { again ??= 'steady'; return }
  if (!rows?.length) return ask({ offset: 0, limit: PAGE, same: rows && 'steady' })
  const from = Math.max(0, offset - PAGE)
  ask({ offset: from, limit: Math.min(MOST, offset - from + rows.length + PAGE), same: 'steady' })
}
/** Put a list in. False when it has to be asked for differently first. */
function take(told: CaptureList) {
  const start = told.offset ?? want.offset, was = rows
  let list = told.rows, first = start, fresh = 0
  if (want.same && was) {
    const head = was[0], tail = was.at(-1)
    if (head && tail && list.length) {
      const skip = list.findIndex(r => !newer(r, head)), above = offset ? Math.max(0, skip) : 0
      // The last one stands past the end of the answer. Without it the capture that is open would seem to be gone.
      const short = start + list.length < told.total && newer(list.at(-1)!, tail), needs = opened && newer(list.at(-1)!, was.find(r => r.id === opened) ?? list.at(-1)!)
      if (short && (want.limit < MOST || above || needs && skip > 0)) {
        ask({ ...want, offset: start + (want.limit < MOST ? above : Math.max(0, skip)), limit: Math.min(MOST, want.limit * 2) })
        return false
      }
      fresh = offset ? Math.max(0, start + above - offset) : list.filter(r => !known.has(r.id) && newer(r, head)).length
      first = start + above
      const past = want.same === 'steady' && offset + was.length < total ? list.findIndex(r => newer(tail, r)) : -1
      list = list.slice(above, past < 0 ? undefined : past)
    } else if (!head) fresh = Math.max(0, told.total - total)
  }
  // A list with nothing new in it stays the one that is drawn already.
  const alike = !!was && first === offset && list.length === was.length && list.every((r, i) => {
    const o = was[i]
    return r.id === o.id && r.at === o.at && r.title === o.title && r.w === o.w && r.h === o.h && r.dur_ms === o.dur_ms
  })
  if (!alike) { known = new Set(list.map(r => r.id)); rows = list }
  total = told.total; offset = first
  want.then?.(list, first)
  if (fresh && settled) tell?.({ fresh })
  settled = true
  return true
}
/** Put a picture in, and let the oldest go that nobody can see. */
function put(map: SvelteMap<string, Shown>, id: string, shown: Shown, most: number, stays: (id: string) => boolean) {
  map.delete(id)
  map.set(id, shown)
  if (map.size > most) for (const old of [...map.keys()]) {
    if (map.size <= most) break
    if (!stays(old)) map.delete(old)
  }
}
/** Whether a picture will be asked for once more, a little later each time. */
function rest(action: 'thumb' | 'preview', id: string) {
  const name = action + id, times = tried.get(name) ?? 0
  if (times >= TRIES) return false
  tried.set(name, times + 1)
  resting.set(name, window.setTimeout(() => { resting.delete(name); if (action === 'thumb' && small(id)) wanted.add(id); pump() }, REST * 2 ** times))
  return true
}
/** The file of a capture is not there. Its card says so, and nothing can be done with it until a list brings it back. */
function lose(id: string) {
  if (!known.has(id)) return
  put(thumbs, id, { gone: true }, SMALL, small)
  if (opened) put(previews, id, { gone: true }, LARGE, large)
}
/** Something could not be done. Only a file that is not there takes the rest away with it. */
function doubt({ id, error, gone }: CaptureReply) {
  if (!error || !known.has(id)) return
  if (gone) lose(id)
  // An older shell does not say which it was, so the picture is asked for again and tells.
  else if (gone === undefined) { wanted.add(id); pump() }
}
/** Ask for what is wanted most. A large picture goes first, and small ones leave room for it. */
function pump() {
  if (busy || failed) return
  if (!loading) {
    const id = [opened, ...ahead].find(id => id && known.has(id) && (!previews.has(id) || stale.has(id)) && !resting.has('preview' + id))
    if (id) {
      loading = { id, under: request, timer: window.setTimeout(() => { loading = undefined; stale.delete(id); if (!previews.has(id)) put(previews, id, {}, LARGE, large); pump() }, PATIENCE) }
      send('capture', { action: 'preview', id })
    }
  }
  for (const id of wanted) {
    if (asked.size >= (opened ? 1 : AT_ONCE)) return
    wanted.delete(id)
    if (asked.has(id) || !known.has(id)) continue
    asked.set(id, { under: request, timer: window.setTimeout(() => { asked.delete(id); put(thumbs, id, {}, SMALL, small); pump() }, PATIENCE) })
    send('capture', { action: 'thumb', id })
  }
}
const small = (id: string) => near.has(id) || strip.has(id), large = (id: string) => id === opened || ahead.includes(id)

async function hear({ data }: MessageEvent) {
  const told = data as CaptureList | CaptureReply | CapturesChanged
  if (told.type === 'captures_changed') {
    for (const id of edited) doubted.add(id)
    soon ||= window.setTimeout(() => { soon = 0; look() }, SETTLE)
  } else if (told.type === 'captures') {
    if (told.request !== request) return
    clearTimeout(late)
    busy = false
    if (told.folder) { folder = told.folder; custom = told.custom }
    // Something else was chosen since. A list that is only to be looked at again is put in first.
    const next = again
    if (next && next !== 'steady') return ask(next)
    failed = !!told.error
    if (failed) { again = undefined; return }
    if (!take(told)) return
    // What could not be shown may be back since, and what was shown may be gone. A card that can be seen keeps its picture until then.
    for (const [id, shown] of [...previews]) {
      if (!shown.url || !known.has(id) || (anew || doubted.has(id)) && id !== opened) previews.delete(id)
      else if (anew || doubted.has(id)) stale.add(id)
    }
    for (const [id, shown] of [...thumbs]) {
      if (known.has(id) && shown.url && !anew && !doubted.has(id)) continue
      if (known.has(id) && small(id)) wanted.add(id); else thumbs.delete(id)
    }
    doubted.clear(); tried.clear()
    anew = false
    if (next) return look()
    pump()
  } else if (told.type === 'capture') {
    const { action, id, image, error } = told
    if (action === 'stop') return
    if (action === 'play' || action === 'detail') {
      const name = action + id, left = Math.max(0, (owed.get(name) ?? 0) - 1)
      if (left) owed.set(name, left); else owed.delete(name)
      if (awaited?.name !== name || left) return
      const { done, timer } = awaited
      clearTimeout(timer)
      awaited = undefined
      done(!error && told.src === address[action](id) ? told.src : '')
      return doubt(told)
    }
    if (action === 'thumb' || action === 'preview') {
      const waits = action === 'thumb' ? asked.get(id) : loading?.id === id ? loading : undefined
      // A picture is one however late it comes. That there is none counts only for a question that still waits.
      if (!waits && !image) return
      clearTimeout(waits?.timer)
      // Another list has been asked for since, so the shell may have looked for it in the wrong one.
      const unsure = !image && waits?.under !== request
      const shown: Shown = image ? { url: image } : { gone: told.gone ?? !!error }, wait = !image && !!error && told.gone === false && known.has(id) && rest(action, id)
      // It is painted the moment it is put in, so it is made ready before that.
      if (image && action === 'preview') { const ready = new Image(); ready.src = image; await ready.decode().catch(() => {}) }
      if (action === 'thumb') {
        asked.delete(id)
        if (wait) {} else if (unsure) { if (small(id)) wanted.add(id) } else if (known.has(id)) put(thumbs, id, shown, SMALL, small)
      } else {
        if (loading === waits) loading = undefined
        if (!wait && !unsure && opened && known.has(id)) {
          stale.delete(id)
          put(previews, id, shown, LARGE, large)
          if (shown.gone) put(thumbs, id, shown, SMALL, small)
        }
      }
      pump()
      return
    }
    trouble = error ?? ''
    if (error) return doubt(told)
    if (told.folder !== undefined) { folder = told.folder; custom = !!told.custom } else if (action === 'choose' || action === 'reset') return
    tell?.({ did: action, id })
  }
}
let tell: ((news: News) => void) | undefined

export const gallery = {
  get rows() { return rows }, get total() { return total }, get offset() { return offset }, get busy() { return busy }, get failed() { return failed },
  get kind() { return kind }, get span() { return span }, get query() { return query }, get range() { return range },
  get folder() { return folder }, get custom() { return custom }, get trouble() { return trouble },
  /** This window holds more than has been read of it. */
  get more() { return !!rows && offset + rows.length < total && rows.length < MOST },
  thumb: (id: string) => thumbs.get(id), preview: (id: string) => previews.get(id),
  /** Listen while the page is open. Returns the end of it. */
  open(news: typeof tell) {
    web.addEventListener('message', hear)
    tell = news
    trouble = ''
    look()
    return () => {
      web.removeEventListener('message', hear)
      tell = undefined
      // Whatever is still on its way will not be heard.
      for (const { timer } of asked.values()) clearTimeout(timer)
      clearTimeout(loading?.timer); clearTimeout(late); clearTimeout(soon); clearTimeout(awaited?.timer)
      for (const timer of resting.values()) clearTimeout(timer)
      resting.clear(); tried.clear(); asked.clear(); wanted.clear(); near.clear(); strip.clear(); stale.clear(); owed.clear()
      opened = ''; loading = awaited = again = undefined; ahead = []; busy = settled = false; soon = 0
      previews.clear()
    }
  },
  /** Ask for the list once more. With `all`, every picture is looked at again as well. */
  refresh(all = false) { anew ||= all; look() },
  /** Show other captures. The list begins again at its newest. */
  filter(to: { kind?: Kind; span?: Span; query?: string; range?: Range }) {
    kind = to.kind ?? kind; span = to.span ?? span; query = to.query ?? query; range = to.range ?? range
    ask({ offset: 0, limit: PAGE })
  },
  /** The next ones down the list. Each answer holds the whole list, so it grows by more each time. */
  extend() {
    if (!busy && rows && gallery.more) ask({ offset, limit: Math.min(MOST, Math.max(PAGE, rows.length * 2)), same: 'longer' })
  },
  /** The window before this one or after it, or with 0 the newest. */
  turn(way: number, then?: Want['then']) {
    ask({ offset: way ? Math.max(0, (Math.floor(offset / MOST) + way) * MOST) : 0, limit: PAGE, then })
  },
  /** Read as far as the capture in this place, counted from the newest of all, and hand it over. */
  reach(place: number, then: (shot: Capture | undefined) => void) {
    const inside = !!rows?.length && place >= offset && place < offset + MOST, from = inside ? offset : Math.floor(place / MOST) * MOST
    ask({ offset: from, limit: Math.min(MOST, Math.max(rows && inside ? rows.length * 2 : PAGE, place - from + PAGE)), then: (list, first) => then(list[place - first] ?? list.at(-1)) })
  },
  /** A card came near what can be seen, or has left it. */
  pass(id: string, on: boolean) {
    if (on) { near.add(id); if (!thumbs.has(id)) wanted.add(id) } else { near.delete(id); wanted.delete(id) }
    pump()
  },
  /** The capture that is open, those to have ready next, and the row of small ones under it. None when it is closed. */
  view(id: string, next: string[] = [], row: string[] = []) {
    opened = id; ahead = next; strip = new Set(row)
    wanted = new Set([...row.filter(one => !thumbs.has(one)), ...wanted])
    if (!id) { previews.clear(); stale.clear() }
    pump()
  },
  /** Something to do with a capture, or with the folder. */
  act(action: CaptureReply['action'], id?: string) {
    trouble = ''
    if (id && (action === 'open' || action === 'reveal')) doubted.add(id)
    if (id && action === 'edit') edited.add(id)
    send('capture', id === undefined ? { action } : { action, id })
  },
  /** Ask where a recording can be played from. `done` gets nothing when it cannot. */
  play: (id: string, done: (src: string) => void) => grant('play', id, done),
  /** Ask where a screenshot can be read with every pixel it has. The large picture is made smaller than that. */
  detail: (id: string, done: (src: string) => void) => grant('detail', id, done),
  /** It is not played or read any more, so the shell lets go of the file. */
  stop(id: string) {
    if (awaited?.name === 'play' + id || awaited?.name === 'detail' + id) { clearTimeout(awaited.timer); awaited = undefined }
    send('capture', { action: 'stop', id })
  },
  settle() { trouble = '' },
}

// ---- In words ----
export const kindOf = (c: Capture) => c.kind === 'Clip' ? 'Recording' : 'Screenshot'
/** `Today, 2:14 PM`, `Dec 12, 2:14 PM`, and only the day once a year has passed. `short` leaves out the day a heading has said. */
export function when(at: number, format: Prefs['clock_format'], short = false) {
  const d = new Date(at), time = clockText(d, format), today = midnight()
  if (at >= today) return short ? time : 'Today, ' + time
  if (at >= midnight(1)) return short ? time : 'Yesterday, ' + time
  const day = d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
  return d.getFullYear() === new Date().getFullYear() ? day + ', ' + time : day + ', ' + d.getFullYear()
}
/** `Dec 1 – Dec 15`, `Dec 1, 2025 – Jan 5, 2026`, `From Dec 1`, `Through Dec 15`. The year is said once it is not this one. */
export function rangeOf({ from, to }: Range) {
  const years = [from, to].filter(Boolean).map(day => new Date(dayOf(day)).getFullYear()), far = years.some(y => y !== new Date().getFullYear())
  const day = (text: string) => new Date(dayOf(text)).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: far ? 'numeric' : undefined })
  return from && to ? from === to ? day(from) : day(from) + ' – ' + day(to) : from ? 'From ' + day(from) : 'Through ' + day(to)
}
/** The heading each capture stands under. A month is put into words once: that takes longer than all else about a
 *  card together, and there may be 5,000 of them. */
export function headings() {
  const today = midnight(), yesterday = midnight(1), week = midnight(6)
  return (at: number) => {
    if (at >= week) return at >= today ? 'Today' : at >= yesterday ? 'Yesterday' : 'Last 7 days'
    const d = new Date(at), month = d.getFullYear() * 12 + d.getMonth()
    let name = months.get(month)
    if (!name) months.set(month, name = d.toLocaleDateString('en-US', { month: 'long', year: 'numeric' }))
    return name
  }
}
const months = new Map<number, string>()
/** `0:42`, `1:03:05`. */
export function lengthOf(ms: number) {
  const s = Math.round(ms / 1000), two = (n: number) => String(n).padStart(2, '0')
  return s < 3600 ? Math.floor(s / 60) + ':' + two(s % 60) : Math.floor(s / 3600) + ':' + two(Math.floor(s / 60) % 60) + ':' + two(s % 60)
}
/** `42 s`, `3 min 5 s`, for a reader. */
export function spoken(ms: number) {
  const s = Math.max(1, Math.round(ms / 1000))
  return s < 60 ? s + ' s' : Math.floor(s / 60) + ' min' + (s % 60 ? ' ' + s % 60 + ' s' : '')
}
export const sizeOf = (c: Capture) => c.w && c.h ? c.w + ' × ' + c.h : ''
export const count = (n: number) => n.toLocaleString('en-US')
/** `230 captures`, `1 recording`. With `which`, `3 matching captures`. */
export const many = (n: number, of: Kind = kind, which = '') => count(n) + ' ' + (which && which + ' ') + { All: 'capture', Shot: 'screenshot', Clip: 'recording' }[of] + (n === 1 ? '' : 's')
/** What a reader hears of a capture. */
export const describe = (c: Capture, format: Prefs['clock_format'], gone = false) => [kindOf(c), c.kind === 'Clip' && c.dur_ms ? spoken(c.dur_ms) : '', when(c.at, format), gone ? 'file missing' : c.kind === 'Shot' ? sizeOf(c) : ''].filter(Boolean).join(', ')
