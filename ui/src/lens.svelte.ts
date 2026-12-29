/** How near a picture in the large view is, and which part of it is seen. Nearness is counted in
 *  pixels of the screen for one of the picture, so 1 shows it as it was taken. */
const STEPS = [.1, .25, .5, .75, 1, 1.5, 2, 3, 4, 6, 8]

export type Box = { w: number; x: number; y: number }
const between = (v: number, most: number) => Math.max(-most, Math.min(most, v))

export class Lens {
  /** The picture in its own pixels, the room for it, and how many pixels of the screen are one of the page. */
  w = $state(0)
  h = $state(0)
  room = $state.raw<[w: number, h: number]>([0, 0])
  unit = $state(1)
  /** 0 fits the room, whatever size that has. */
  #scale = $state(0)
  #x = $state(0)
  #y = $state(0)

  /** As large as there is room, and never larger than it was taken unless it could hardly be seen. */
  readonly fit = $derived(this.w && this.h ? Math.min(this.room[0] * this.unit / this.w, this.room[1] * this.unit / this.h, Math.max(1, 120 * this.unit / this.w)) : 1)
  readonly now = $derived(this.#scale || this.fit)
  readonly percent = $derived(Math.max(1, Math.round(this.now * 100)))
  readonly zoomed = $derived(this.#scale > 0)
  readonly #reach = $derived([Math.max(0, (this.w * this.now / this.unit - this.room[0]) / 2), Math.max(0, (this.h * this.now / this.unit - this.room[1]) / 2)])
  /** Where the picture stands: how wide, and how far from the middle. */
  readonly box: Box = $derived({ w: this.w * this.now / this.unit, x: between(this.#x, this.#reach[0]), y: between(this.#y, this.#reach[1]) })
  /** Whether there is more of it to either side, and above or below. */
  readonly wide = $derived(this.zoomed && this.#reach[0] > .5)
  readonly high = $derived(this.zoomed && this.#reach[1] > .5)
  readonly most = $derived(this.now >= STEPS.at(-1)!)

  /** Go to a nearness and keep the point under the pointer where it is, counted from the middle of the room. */
  to(scale: number, px = 0, py = 0) {
    if (!this.w || !this.h) return
    const next = Math.min(STEPS.at(-1)!, scale), { x, y } = this.box, k = next / this.now
    if (next < Math.min(1, this.fit) || Math.abs(next / this.fit - 1) < .005) return this.reset()
    this.#scale = next
    this.#x = px - (px - x) * k
    this.#y = py - (py - y) * k
    // What was cut off at an edge is forgotten, so going back starts at once.
    ;({ x: this.#x, y: this.#y } = this.box)
  }
  step(way: number) {
    const now = this.now * (way > 0 ? 1.01 : .99)
    this.to((way > 0 ? STEPS.find(s => s > now) : STEPS.filter(s => s < now).at(-1)) ?? (way > 0 ? STEPS.at(-1)! : 0))
  }
  /** Between the whole picture and its true size, or twice that when the whole picture is at its true size. */
  toggle(px = 0, py = 0) { if (this.zoomed) this.reset(); else this.to(this.fit > .99 ? 2 : 1, px, py) }
  pan(dx: number, dy: number) {
    const { x, y } = this.box
    this.#x = between(x + dx, this.#reach[0])
    this.#y = between(y + dy, this.#reach[1])
  }
  reset() { this.#scale = this.#x = this.#y = 0 }
}
