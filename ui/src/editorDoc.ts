/** Sable Annotation Editor document model, Canvas 2D renderer,
 *  pixelation redaction, hit testing, and composited PNG export. */

export type Tool =
  | 'select'
  | 'arrow'
  | 'rect'
  | 'ellipse'
  | 'highlight'
  | 'pen'
  | 'redact'
  | 'text'
  | 'step'
  | 'crop'

export type Pt = { x: number; y: number }

export type CropBox = { x: number; y: number; w: number; h: number }

export type Annotation =
  | { id: number; kind: 'arrow'; x1: number; y1: number; x2: number; y2: number; color: string; width: number }
  | { id: number; kind: 'rect'; x: number; y: number; w: number; h: number; color: string; width: number }
  | { id: number; kind: 'ellipse'; x: number; y: number; w: number; h: number; color: string; width: number }
  | { id: number; kind: 'redact'; x: number; y: number; w: number; h: number; block: number }
  | { id: number; kind: 'pen'; points: Pt[]; color: string; width: number }
  | { id: number; kind: 'highlight'; points: Pt[]; color: string; width: number }
  | { id: number; kind: 'text'; x: number; y: number; text: string; color: string; size: number }
  | { id: number; kind: 'step'; x: number; y: number; n: number; color: string; radius: number }

export const SWATCHES: { name: string; hex: string }[] = [
  { name: 'Sable Violet', hex: '#8b7af0' },
  { name: 'Crimson', hex: '#f05365' },
  { name: 'Amber', hex: '#f0b44c' },
  { name: 'Emerald', hex: '#3cd08b' },
  { name: 'Cyan', hex: '#5ac8fa' },
  { name: 'Pearl', hex: '#f4f4f6' },
]

export const STROKE_WIDTHS: { label: string; px: number }[] = [
  { label: 'S', px: 2.5 },
  { label: 'M', px: 4.5 },
  { label: 'L', px: 7.5 },
]

export function normalizeRect(x1: number, y1: number, x2: number, y2: number): CropBox {
  const x = Math.min(x1, x2)
  const y = Math.min(y1, y2)
  return { x, y, w: Math.abs(x2 - x1), h: Math.abs(y2 - y1) }
}

export function boundsOf(a: Annotation): CropBox {
  switch (a.kind) {
    case 'arrow': {
      const r = normalizeRect(a.x1, a.y1, a.x2, a.y2)
      return { x: r.x - 10, y: r.y - 10, w: r.w + 20, h: r.h + 20 }
    }
    case 'rect':
    case 'ellipse':
    case 'redact':
      return { x: a.x, y: a.y, w: a.w, h: a.h }
    case 'pen':
    case 'highlight': {
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity
      for (const p of a.points) {
        if (p.x < x0) x0 = p.x
        if (p.y < y0) y0 = p.y
        if (p.x > x1) x1 = p.x
        if (p.y > y1) y1 = p.y
      }
      if (!Number.isFinite(x0)) return { x: 0, y: 0, w: 0, h: 0 }
      const pad = a.kind === 'highlight' ? a.width * 2.5 : a.width + 6
      return { x: x0 - pad, y: y0 - pad, w: x1 - x0 + pad * 2, h: y1 - y0 + pad * 2 }
    }
    case 'text': {
      const w = Math.max(72, a.text.length * (a.size * 0.62) + 22)
      const h = a.size + 16
      return { x: a.x, y: a.y, w, h }
    }
    case 'step': {
      const r = a.radius
      return { x: a.x - r, y: a.y - r, w: r * 2, h: r * 2 }
    }
  }
}

export function hitAnnotation(items: Annotation[], px: number, py: number): number | null {
  for (let i = items.length - 1; i >= 0; i--) {
    const b = boundsOf(items[i])
    const pad = 6
    if (px >= b.x - pad && px <= b.x + b.w + pad && py >= b.y - pad && py <= b.y + b.h + pad) {
      return items[i].id
    }
  }
  return null
}

export function translateAnnotation(a: Annotation, dx: number, dy: number): Annotation {
  switch (a.kind) {
    case 'arrow':
      return { ...a, x1: a.x1 + dx, y1: a.y1 + dy, x2: a.x2 + dx, y2: a.y2 + dy }
    case 'rect':
    case 'ellipse':
    case 'redact':
      return { ...a, x: a.x + dx, y: a.y + dy }
    case 'pen':
    case 'highlight':
      return { ...a, points: a.points.map(p => ({ x: p.x + dx, y: p.y + dy })) }
    case 'text':
    case 'step':
      return { ...a, x: a.x + dx, y: a.y + dy }
  }
}

function drawPixelate(
  ctx: CanvasRenderingContext2D,
  source: HTMLImageElement,
  x: number,
  y: number,
  w: number,
  h: number,
  block: number,
) {
  const sx = Math.max(0, Math.floor(x))
  const sy = Math.max(0, Math.floor(y))
  const sw = Math.min(source.naturalWidth - sx, Math.ceil(w))
  const sh = Math.min(source.naturalHeight - sy, Math.ceil(h))
  if (sw < 2 || sh < 2) return
  const cell = Math.max(6, Math.round(block))
  const dw = Math.max(1, Math.ceil(sw / cell))
  const dh = Math.max(1, Math.ceil(sh / cell))
  const tmp = document.createElement('canvas')
  tmp.width = dw
  tmp.height = dh
  const tctx = tmp.getContext('2d')
  if (!tctx) return
  tctx.imageSmoothingEnabled = true
  tctx.drawImage(source, sx, sy, sw, sh, 0, 0, dw, dh)
  ctx.save()
  ctx.imageSmoothingEnabled = false
  ctx.drawImage(tmp, 0, 0, dw, dh, sx, sy, sw, sh)
  ctx.strokeStyle = 'rgba(255,255,255,0.22)'
  ctx.lineWidth = 1
  ctx.strokeRect(sx + 0.5, sy + 0.5, sw - 1, sh - 1)
  ctx.restore()
}

function drawArrow(
  ctx: CanvasRenderingContext2D,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  color: string,
  width: number,
) {
  const dx = x2 - x1
  const dy = y2 - y1
  const len = Math.hypot(dx, dy)
  if (len < 2) return
  const angle = Math.atan2(dy, dx)
  const head = Math.max(13, width * 3.8)
  ctx.save()
  ctx.lineCap = 'round'
  ctx.lineJoin = 'round'
  ctx.shadowColor = 'rgba(0,0,0,0.48)'
  ctx.shadowBlur = 6
  ctx.shadowOffsetY = 2
  ctx.strokeStyle = color
  ctx.fillStyle = color
  ctx.lineWidth = width
  ctx.beginPath()
  ctx.moveTo(x1, y1)
  ctx.lineTo(x2 - Math.cos(angle) * (head * 0.65), y2 - Math.sin(angle) * (head * 0.65))
  ctx.stroke()
  ctx.beginPath()
  ctx.moveTo(x2, y2)
  ctx.lineTo(x2 - head * Math.cos(angle - Math.PI / 6.5), y2 - head * Math.sin(angle - Math.PI / 6.5))
  ctx.lineTo(x2 - head * Math.cos(angle + Math.PI / 6.5), y2 - head * Math.sin(angle + Math.PI / 6.5))
  ctx.closePath()
  ctx.fill()
  ctx.restore()
}

function drawPath(ctx: CanvasRenderingContext2D, points: Pt[], color: string, width: number, alpha: number) {
  if (points.length < 2) return
  ctx.save()
  ctx.globalAlpha = alpha
  ctx.strokeStyle = color
  ctx.lineWidth = width
  ctx.lineCap = 'round'
  ctx.lineJoin = 'round'
  ctx.beginPath()
  ctx.moveTo(points[0].x, points[0].y)
  for (let i = 1; i < points.length; i++) {
    ctx.lineTo(points[i].x, points[i].y)
  }
  ctx.stroke()
  ctx.restore()
}

export function drawAnnotation(ctx: CanvasRenderingContext2D, source: HTMLImageElement, a: Annotation) {
  switch (a.kind) {
    case 'redact':
      drawPixelate(ctx, source, a.x, a.y, a.w, a.h, a.block)
      break
    case 'arrow':
      drawArrow(ctx, a.x1, a.y1, a.x2, a.y2, a.color, a.width)
      break
    case 'rect':
      ctx.save()
      ctx.shadowColor = 'rgba(0,0,0,0.42)'
      ctx.shadowBlur = 5
      ctx.strokeStyle = a.color
      ctx.lineWidth = a.width
      ctx.lineJoin = 'round'
      ctx.strokeRect(a.x, a.y, a.w, a.h)
      ctx.restore()
      break
    case 'ellipse':
      ctx.save()
      ctx.shadowColor = 'rgba(0,0,0,0.42)'
      ctx.shadowBlur = 5
      ctx.strokeStyle = a.color
      ctx.lineWidth = a.width
      ctx.beginPath()
      ctx.ellipse(a.x + a.w / 2, a.y + a.h / 2, Math.max(1, a.w / 2), Math.max(1, a.h / 2), 0, 0, Math.PI * 2)
      ctx.stroke()
      ctx.restore()
      break
    case 'pen':
      drawPath(ctx, a.points, a.color, a.width, 1)
      break
    case 'highlight':
      drawPath(ctx, a.points, a.color, a.width * 4.4, 0.34)
      break
    case 'text': {
      ctx.save()
      ctx.font = `600 ${a.size}px "Geist Variable", "Segoe UI", system-ui, sans-serif`
      const text = a.text || 'Note'
      const metrics = ctx.measureText(text)
      const padX = 11
      const padY = 7
      const bw = Math.max(48, metrics.width + padX * 2)
      const bh = a.size + padY * 2
      ctx.shadowColor = 'rgba(0,0,0,0.55)'
      ctx.shadowBlur = 10
      ctx.shadowOffsetY = 3
      ctx.fillStyle = 'rgba(10, 10, 14, 0.88)'
      ctx.beginPath()
      ctx.roundRect(a.x, a.y, bw, bh, 8)
      ctx.fill()
      ctx.shadowBlur = 0
      ctx.strokeStyle = a.color
      ctx.lineWidth = 1.6
      ctx.stroke()
      ctx.fillStyle = '#f4f4f6'
      ctx.textBaseline = 'middle'
      ctx.fillText(text, a.x + padX, a.y + bh / 2 + 0.5)
      ctx.restore()
      break
    }
    case 'step': {
      ctx.save()
      ctx.shadowColor = 'rgba(0,0,0,0.52)'
      ctx.shadowBlur = 8
      ctx.shadowOffsetY = 2
      ctx.fillStyle = a.color
      ctx.beginPath()
      ctx.arc(a.x, a.y, a.radius, 0, Math.PI * 2)
      ctx.fill()
      ctx.shadowBlur = 0
      ctx.strokeStyle = 'rgba(255,255,255,0.88)'
      ctx.lineWidth = 2
      ctx.stroke()
      ctx.fillStyle = a.color.toLowerCase() === '#f4f4f6' ? '#09090b' : '#ffffff'
      ctx.font = `700 ${Math.round(a.radius * 1.05)}px "Geist Variable", "Segoe UI", sans-serif`
      ctx.textAlign = 'center'
      ctx.textBaseline = 'middle'
      ctx.fillText(String(a.n), a.x, a.y + 0.5)
      ctx.restore()
      break
    }
  }
}

export function renderScene(
  ctx: CanvasRenderingContext2D,
  source: HTMLImageElement,
  items: Annotation[],
  draft: Annotation | null,
  selectedId: number | null,
  crop: CropBox | null,
  cropDraft: CropBox | null,
) {
  const w = source.naturalWidth
  const h = source.naturalHeight
  ctx.clearRect(0, 0, w, h)
  ctx.drawImage(source, 0, 0, w, h)

  for (const a of items) {
    drawAnnotation(ctx, source, a)
  }
  if (draft) {
    drawAnnotation(ctx, source, draft)
  }
  if (selectedId !== null) {
    const sel = items.find(i => i.id === selectedId)
    if (sel) {
      const b = boundsOf(sel)
      ctx.save()
      ctx.strokeStyle = '#b4a7ff'
      ctx.lineWidth = 1.5
      ctx.setLineDash([5, 4])
      ctx.strokeRect(b.x - 4, b.y - 4, b.w + 8, b.h + 8)
      ctx.restore()
    }
  }
  const activeCrop = cropDraft ?? crop
  if (activeCrop && activeCrop.w >= 4 && activeCrop.h >= 4) {
    ctx.save()
    ctx.fillStyle = 'rgba(5, 5, 8, 0.58)'
    ctx.beginPath()
    ctx.rect(0, 0, w, h)
    ctx.rect(activeCrop.x, activeCrop.y, activeCrop.w, activeCrop.h)
    ctx.fill('evenodd')
    ctx.strokeStyle = '#f4f4f6'
    ctx.lineWidth = 2
    ctx.strokeRect(activeCrop.x, activeCrop.y, activeCrop.w, activeCrop.h)
    ctx.restore()
  }
}

/** Composite the base image, all annotations, and optional crop into a PNG base64 string. */
export function exportCompositedPng(
  source: HTMLImageElement,
  items: Annotation[],
  crop: CropBox | null,
): string {
  const full = document.createElement('canvas')
  full.width = source.naturalWidth
  full.height = source.naturalHeight
  const fctx = full.getContext('2d')!
  fctx.drawImage(source, 0, 0)
  for (const a of items) {
    drawAnnotation(fctx, source, a)
  }

  let out = full
  if (crop && crop.w >= 8 && crop.h >= 8) {
    const sx = Math.max(0, Math.round(crop.x))
    const sy = Math.max(0, Math.round(crop.y))
    const sw = Math.min(full.width - sx, Math.round(crop.w))
    const sh = Math.min(full.height - sy, Math.round(crop.h))
    if (sw >= 8 && sh >= 8) {
      out = document.createElement('canvas')
      out.width = sw
      out.height = sh
      const octx = out.getContext('2d')!
      octx.drawImage(full, sx, sy, sw, sh, 0, 0, sw, sh)
    }
  }
  return out.toDataURL('image/png').replace(/^data:image\/png;base64,/, '')
}
