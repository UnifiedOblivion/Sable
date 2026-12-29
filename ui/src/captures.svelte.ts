/** The screenshots and recordings on this PC, as the shell lists them (`webview_settings/gallery.rs`).
 *  The shell has one thread for the list, the large pictures and whatever was pressed, and another for
 *  the small pictures, so an answer about a small one can overtake a list. It finds a picture only in
 *  the list it read last, so pictures wait while a list is on its way. Only a few are asked for at a
 *  time, and only those near what can be seen. What was seen last is kept until the window closes, so
 *  the page opens with its pictures. Nothing here runs on its own: every question comes from the page. */
import { SvelteMap } from 'svelte/reactivity'
import { clockText, send, web, type Capture, type CaptureList, type CaptureReply, type Prefs } from './shell'

export type Kind = 'All' | 'Shot' | 'Clip'
export type Span = 'All' | 'Today' | 'Week' | 'Month'
/** A picture that has come. Without a `url` there is none to be had, and `gone` says that the file is not there either. */
export type Shown = { url?: string; gone?: boolean }

/** When to stop waiting for a picture, and the list it was asked under. */
type Asked = { timer: number; under: number }

const PAGE = 60, MOST = 5000
/** Small pictures at a time, and how many stay. A large one weighs about as much as twenty small ones. */
const AT_ONCE = 3, SMALL = 120, LARGE = 5
/** After this long an answer is not coming, and the next question may go. */
const PATIENCE = 12_000

let rows = $state.raw<Capture[]>(), total = $state(0)
let folder = $state(''), custom = $state(false)
let kind = $state<Kind>('All'), span = $state<Span>('All')
let busy = $state(false), failed = $state(false)
/** What went wrong with a thing the person asked for, in the shell's own words. */
let trouble = $state('')
let limit = PAGE, request = 0, late = 0
/** Something else was chosen while a list was on its way, and whether all pictures are to be read again with the next one. */
let again = false, anew = false
let known = new Set<string>()

const thumbs = new SvelteMap<string, Shown>(), previews = new SvelteMap<string, Shown>()
/** What is near enough to be seen soon, what still has to be asked for, and what is on its way. */
const near = new Set<string>(), asked = new Map<string, Asked>()
let wanted = new Set<string>(), strip = new Set<string>()
let opened = '', ahead: string[] = [], loading: Asked & { id: string } | undefined
/** What was opened or shown in its folder. It may have been moved or deleted there, so it is looked at again. */
const doubted = new Set<string>()

/** Midnight, so many days back from today. */
export function midnight(back = 0, from = new Date()) {
  return new Date(from.getFullYear(), from.getMonth(), from.getDate() - back).getTime()
}
const since = () => ({ All: 0, Today: midnight(), Week: midnight(6), Month: midnight(29) })[span]

/** One list at a time. Whatever is chosen meanwhile is asked for after it, and only the last of it. */
function ask() {
  if (busy) { again = true; return }
  busy = true
  again = false
  late = window.setTimeout(() => { busy = false; if (again) ask(); else failed = true }, PATIENCE)
  send('captures', { kind, since: since(), limit, request: ++request })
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
/** Ask for what is wanted most. A large picture goes first, and small ones leave room for it. */
function pump() {
  if (busy || failed) return
  if (!loading) {
    const id = [opened, ...ahead].find(id => id && known.has(id) && !previews.has(id))
    if (id) {
      loading = { id, under: request, timer: window.setTimeout(() => { loading = undefined; put(previews, id, {}, LARGE, large); pump() }, PATIENCE) }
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
  const told = data as CaptureList | CaptureReply
  if (told.type === 'captures') {
    if (told.request !== request) return
    clearTimeout(late)
    busy = false
    if (told.folder) { folder = told.folder; custom = told.custom }
    if (again) return ask()
    failed = !!told.error
    if (failed) return
    known = new Set(told.rows.map(r => r.id))
    rows = told.rows; total = told.total
    // What could not be shown may be back since, and what was shown may be gone. A card that can be seen keeps its picture until then.
    for (const [id, shown] of [...previews]) if (!shown.url || !known.has(id) || anew && id !== opened) previews.delete(id)
    for (const [id, shown] of [...thumbs]) {
      if (known.has(id) && shown.url && !anew && !doubted.has(id)) continue
      if (known.has(id) && small(id)) wanted.add(id); else thumbs.delete(id)
    }
    doubted.clear()
    anew = false
    pump()
  } else if (told.type === 'capture') {
    const { action, id, image, error } = told
    if (action === 'thumb' || action === 'preview') {
      const waits = action === 'thumb' ? asked.get(id) : loading?.id === id ? loading : undefined
      // A picture is one however late it comes. That there is none counts only for a question that still waits.
      if (!waits && !image) return
      clearTimeout(waits?.timer)
      // Another list has been asked for since, so the shell may have looked for it in the wrong one.
      const unsure = !image && waits?.under !== request
      const shown: Shown = image ? { url: image } : { gone: !!error }
      // It is painted the moment it is put in, so it is made ready before that.
      if (image && action === 'preview') { const ready = new Image(); ready.src = image; await ready.decode().catch(() => {}) }
      if (action === 'thumb') {
        asked.delete(id)
        if (unsure) { if (small(id)) wanted.add(id) } else if (known.has(id)) put(thumbs, id, shown, SMALL, small)
      } else {
        if (loading === waits) loading = undefined
        if (!unsure && opened && known.has(id)) {
          put(previews, id, shown, LARGE, large)
          if (shown.gone) put(thumbs, id, shown, SMALL, small)
        }
      }
      pump()
      return
    }
    trouble = error ?? ''
    // Its card says so too, if the file is what is missing.
    if (error && known.has(id)) { wanted.add(id); pump() }
    if (!error && told.folder !== undefined) {
      folder = told.folder; custom = !!told.custom
      heard?.(action)
    }
  }
}
/** Told when a new folder has been set. */
let heard: ((action: CaptureReply['action']) => void) | undefined

export const gallery = {
  get rows() { return rows }, get total() { return total }, get busy() { return busy }, get failed() { return failed },
  get kind() { return kind }, get span() { return span }, get folder() { return folder }, get custom() { return custom },
  get trouble() { return trouble }, get more() { return !!rows && rows.length < total && limit < MOST },
  thumb: (id: string) => thumbs.get(id), preview: (id: string) => previews.get(id),
  /** Listen while the page is open. Returns the end of it. */
  open(changed: typeof heard) {
    web.addEventListener('message', hear)
    heard = changed
    trouble = ''
    ask()
    return () => {
      web.removeEventListener('message', hear)
      heard = undefined
      // Whatever is still on its way will not be heard.
      for (const { timer } of asked.values()) clearTimeout(timer)
      clearTimeout(loading?.timer); clearTimeout(late)
      asked.clear(); wanted.clear(); near.clear(); strip.clear()
      opened = ''; loading = undefined; ahead = []; busy = again = false
      previews.clear()
    }
  },
  /** Ask for the list once more. With `all`, every picture is looked at again as well. */
  refresh(all = false) { anew ||= all; ask() },
  /** Show other captures. The list begins again at its newest. */
  filter(to: { kind?: Kind; span?: Span }) {
    kind = to.kind ?? kind; span = to.span ?? span
    limit = PAGE
    ask()
  },
  /** The next ones down the list. Each answer holds the whole list, so it grows by more each time. */
  extend() {
    if (busy || !rows || rows.length >= total || limit >= MOST) return
    limit = Math.min(MOST, limit * 2)
    ask()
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
    if (!id) previews.clear()
    pump()
  },
  /** Something to do with a capture, or with the folder. */
  act(action: CaptureReply['action'], id?: string) {
    trouble = ''
    if (id && (action === 'open' || action === 'reveal')) doubted.add(id)
    send('capture', id === undefined ? { action } : { action, id })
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
/** The heading a capture stands under. */
export const headingOf = (at: number) => at >= midnight() ? 'Today' : at >= midnight(1) ? 'Yesterday' : at >= midnight(6) ? 'Last 7 days'
  : new Date(at).toLocaleDateString('en-US', { month: 'long', year: 'numeric' })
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
/** `230 captures`, `1 recording`. */
export const many = (n: number, of: Kind = kind) => n.toLocaleString('en-US') + ' ' + { All: 'capture', Shot: 'screenshot', Clip: 'recording' }[of] + (n === 1 ? '' : 's')
/** What a reader hears of a capture. */
export const describe = (c: Capture, format: Prefs['clock_format'], gone = false) => [kindOf(c), c.kind === 'Clip' && c.dur_ms ? spoken(c.dur_ms) : '', when(c.at, format), gone ? 'file missing' : c.kind === 'Shot' ? sizeOf(c) : ''].filter(Boolean).join(', ')
