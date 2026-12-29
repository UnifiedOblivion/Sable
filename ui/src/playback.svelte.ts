/** One recording played in the large view. Nothing is asked for before someone presses Play, and the
 *  file is let go of as soon as another capture is shown or the view is closed. The page hears where
 *  to play from and never where the file is. */
import { gallery } from './captures.svelte'

/** How loud, for as long as the window is open. */
let volume = $state(1), muted = $state(false)
/** How often the time moves on while it plays, in ms, and how long to wait for the first picture. */
const PACE = 80, PATIENCE = 15_000

export class Playback {
  state = $state<'idle' | 'loading' | 'ready' | 'failed'>('idle')
  src = $state('')
  time = $state(0)
  length = $state(0)
  ended = $state(false)
  #paused = $state(true)
  /** Being dragged along, and whether it goes on after that. */
  #held = $state(false)
  #resume = $state(false)
  #id = ''
  #film: HTMLVideoElement | undefined
  /** Where to go once the last jump has landed. */
  #aim: number | undefined
  #late = 0
  #last = 0
  /** The one call that waits for the next picture. */
  #next = 0
  #failed: () => void
  /** `failed` hears that it cannot be played here. */
  constructor(failed: () => void) { this.#failed = failed }

  get playing() { return !this.#paused || (this.#held && this.#resume) }
  get volume() { return muted ? 0 : volume }
  get muted() { return muted || !volume }

  /** Play it from the start of the visit, go on, or hold it. */
  toggle(id: string) {
    const film = this.#film
    if (this.state === 'loading') return
    if (this.state !== 'ready' || !film) {
      this.#id = id
      this.state = 'loading'
      this.#late = window.setTimeout(() => this.#fail(), PATIENCE)
      gallery.play(id, src => { if (src) this.src = src; else this.#fail() })
    } else if (film.paused) void film.play().catch(() => {})
    else film.pause()
  }
  /** The element has come into the page, because someone pressed Play. */
  hold = (film: HTMLVideoElement) => {
    this.#film = film
    this.#loud()
    void film.play().catch(() => {})
  }
  /** Whatever the element says. */
  hear = (e: Event) => {
    const film = e.currentTarget as HTMLVideoElement
    if (film !== this.#film) return
    if (e.type === 'error') return this.#fail()
    if (e.type === 'loadeddata') { clearTimeout(this.#late); this.state = 'ready' }
    if (e.type === 'seeked' && this.#aim !== undefined) return this.#jump()
    this.#paused = film.paused
    this.ended = film.ended
    if (Number.isFinite(film.duration)) this.length = film.duration
    if (!this.#held && !film.seeking) this.time = film.currentTime
    if (film.paused) this.#rest(); else this.#follow()
  }
  #follow() { this.#next ||= this.#film?.requestVideoFrameCallback(this.#frame) ?? 0 }
  #rest() { if (this.#next) this.#film?.cancelVideoFrameCallback(this.#next); this.#next = 0 }
  /** The time follows the pictures, so nothing runs once they stand still. */
  #frame = (now: number) => {
    const film = this.#film
    this.#next = 0
    if (!film || film.paused) return
    if (now - this.#last > PACE && !this.#held && !film.seeking) { this.#last = now; this.time = film.currentTime }
    this.#follow()
  }

  /** One jump at a time. While it is dragged along only the last place counts. */
  seek(to: number) {
    if (this.state !== 'ready') return
    this.time = this.#aim = Math.max(0, Math.min(this.length, to))
    if (!this.#film!.seeking) this.#jump()
  }
  #jump() {
    this.#film!.currentTime = this.#aim!
    this.#aim = undefined
  }
  step(by: number) { this.seek(this.time + by) }
  /** It holds still while it is dragged along, and goes on from there. */
  grab() {
    if (this.state !== 'ready' || this.#held) return
    this.#resume = !this.#paused && !this.ended
    this.#held = true
    this.#film!.pause()
  }
  release() {
    if (!this.#held) return
    this.#held = false
    if (this.#resume) void this.#film?.play().catch(() => {})
  }

  mute() { muted = !this.muted; if (!muted && !volume) volume = .5; this.#loud() }
  loud(to: number) { volume = to; muted = false; this.#loud() }
  #loud() { if (this.#film) { this.#film.volume = volume; this.#film.muted = muted } }

  pause() { this.#film?.pause() }
  /** Another capture is shown, or none. */
  leave() {
    if (this.state !== 'idle') this.#unload()
    this.state = 'idle'
  }
  #fail() {
    this.#unload()
    this.state = 'failed'
    this.#failed()
  }
  #unload() {
    const film = this.#film
    clearTimeout(this.#late)
    this.#rest()
    this.#film = this.#aim = undefined
    if (film) { film.pause(); film.removeAttribute('src'); film.load() }
    this.src = ''
    this.time = this.length = 0
    this.#paused = true
    this.#held = this.ended = false
    gallery.stop(this.#id)
  }
}
