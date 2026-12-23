/** What the Settings window's own glass is laid over in the Sable style: the theme's place,
 *  reduced to a few soft patches of light. The picture is made once, a few dozen pixels wide,
 *  and scaled up by the page, so the blur costs nothing while it shows. */
const W = 56, H = 40

/** Three passes of a box blur, which is close to a Gaussian. Edges repeat. */
function blur(px: Float32Array, r: number) {
  const to = new Float32Array(px.length)
  for (let pass = 0; pass < 3; pass++) for (const across of [true, false]) {
    const n = across ? W : H, m = across ? H : W
    for (let line = 0; line < m; line++) for (let c = 0; c < 3; c++) {
      const at = (i: number) => { const k = Math.min(n - 1, Math.max(0, i)); return (across ? line * W + k : k * W + line) * 4 + c }
      let sum = 0
      for (let i = -r; i <= r; i++) sum += px[at(i)]
      for (let i = 0; i < n; i++) { to[at(i)] = sum / (2 * r + 1); sum += px[at(i + r + 1)] - px[at(i - r)] }
    }
    px.set(to)
  }
}
const linear = (v: number) => (v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4
const lightness = (r: number, g: number, b: number) => .2126 * linear(r) + .7152 * linear(g) + .0722 * linear(b)

/** The desktop's picture as a glass shows it: the middle of it in this shape, blurred and small
 *  enough to be scaled up for nothing. */
export function veil(source: string, aspect: number): Promise<string> {
  return new Promise(done => {
    const image = new Image()
    image.onerror = () => done('')
    image.onload = () => {
      const canvas = document.createElement('canvas')
      canvas.width = W; canvas.height = H
      const pen = canvas.getContext('2d', { willReadFrequently: true })
      if (!pen) return done('')
      const w = Math.min(image.width, image.height * aspect), h = Math.min(image.height, image.width / aspect)
      pen.imageSmoothingQuality = 'high'
      pen.drawImage(image, (image.width - w) / 2, (image.height - h) / 2, w, h, 0, 0, W, H)
      const data = pen.getImageData(0, 0, W, H), px = Float32Array.from(data.data)
      blur(px, 1)
      for (let i = 3; i < px.length; i += 4) px[i] = 255
      data.data.set(px)
      pen.putImageData(data, 0, 0)
      done(canvas.toDataURL('image/png'))
    }
    image.src = source
  })
}

export type Backdrop = { url: string; ground: string }
/** `vivid` keeps the picture's colour; otherwise it is held back. Either way every patch is kept
 *  dark enough for light text, or light enough for dark text, whatever the picture. */
export function soften(source: string, light: boolean, vivid: boolean): Promise<Backdrop | null> {
  return new Promise(done => {
    const image = new Image()
    image.onerror = () => done(null)
    image.onload = () => {
      const canvas = document.createElement('canvas')
      canvas.width = W; canvas.height = H
      const pen = canvas.getContext('2d', { willReadFrequently: true })
      if (!pen) return done(null)
      // Fill the canvas the way `cover` would.
      const k = Math.max(W / image.width, H / image.height), w = image.width * k, h = image.height * k
      pen.imageSmoothingQuality = 'high'
      pen.drawImage(image, (W - w) / 2, (H - h) / 2, w, h)
      const data = pen.getImageData(0, 0, W, H), px = Float32Array.from(data.data)
      blur(px, 4)
      const mean = [0, 0, 0], chroma = vivid ? 1.7 : 1.1
      for (let i = 0; i < px.length; i += 4) {
        const grey = .3 * px[i] + .59 * px[i + 1] + .11 * px[i + 2]
        let rgb = [0, 1, 2].map(c => Math.min(255, Math.max(0, grey + (px[i + c] - grey) * chroma)))
        if (light) {
          // Pull towards white until dark text reads on it.
          let keep = .34
          const pale = (v: number) => 255 - (255 - v) * keep
          while (lightness(pale(rgb[0]), pale(rgb[1]), pale(rgb[2])) < .76 && keep > .02) keep -= .02
          rgb = rgb.map(pale)
        } else {
          let keep = .5
          while ((lightness(rgb[0] * keep, rgb[1] * keep, rgb[2] * keep) > .034 || Math.max(...rgb) * keep > 104) && keep > .02) keep -= .02
          rgb = rgb.map(v => 11 + v * keep * .92)
        }
        for (let c = 0; c < 3; c++) { data.data[i + c] = rgb[c]; mean[c] += rgb[c] / (W * H) }
        data.data[i + 3] = 255
      }
      pen.putImageData(data, 0, 0)
      done({ url: canvas.toDataURL('image/png'), ground: mean.map(Math.round).join(' ') })
    }
    image.src = source
  })
}
