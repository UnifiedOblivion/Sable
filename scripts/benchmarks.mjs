// Draws docs/media/benchmarks.svg and benchmarks-light.svg from the table in
// docs/perf/benchmarks.json. Run: node scripts/benchmarks.mjs [output folder]
// The dark one is printed in points, as Dither draws. The light one is drawn
// in lines, as Focus does.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const table = JSON.parse(readFileSync(join(root, 'docs/perf/benchmarks.json'), 'utf8'))
const out = process.argv[2] ?? join(root, 'docs/media')

const WIDE = 960
const EDGE = 40
/** Where the bars start, and how far the longest step of the scale reaches. */
const [BARS, FULL] = [330, 480]
const ROW = 38
const BAR = 13
const styles = {
  'benchmarks': { sheet: '#09090b', line: '#232329', ink: '#f4f4f6', soft: '#a8a8b4', bar: '#8d8d9b', ours: '#a99bff', print: true },
  'benchmarks-light': { sheet: '#f6f6f8', line: '#dcdce2', ink: '#17171c', soft: '#5c5c68', bar: '#6c6c78', ours: '#5f45c4', print: false },
}
const safe = text => String(text).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])

/** One bar: rows of points on a grid, or three lines side by side. */
function bar(style, x, y, long, ink) {
  // Even the smallest is there to be seen.
  const w = Math.max(long, 5)
  if (!style.print) {
    return [2, 6.5, 11].map(dy => `<line x1="${x}" y1="${y + dy}" x2="${(x + w).toFixed(1)}" y2="${y + dy}" stroke="${ink}" stroke-width="1.6"/>`).join('')
  }
  const points = []
  for (let i = 0; i * 4.6 < w; i++) {
    for (let j = 0; j < 3; j++) points.push(`<circle cx="${(x + 2 + i * 4.6).toFixed(1)}" cy="${(y + 1.9 + j * 4.6).toFixed(1)}" r="1.75"/>`)
  }
  return `<g fill="${ink}">${points.join('')}</g>`
}
function draw(style) {
  const { figures, chart } = table
  const top = 236
  const foot = top + 34 + chart.rows.length * ROW
  const high = foot + 74
  const most = chart.steps.at(-1)
  const to = v => (v / most) * FULL
  const column = (WIDE - 2 * EDGE) / figures.length
  const text = (x, y, size, ink, words, more = '') => `<text x="${x}" y="${y}" font-size="${size}" fill="${ink}" ${more}>${safe(words)}</text>`
  const kpis = figures.map((f, i) => {
    const x = EDGE + i * column
    return [
      i ? `<line x1="${x - 20}" y1="104" x2="${x - 20}" y2="180" stroke="${style.line}"/>` : '',
      `<text x="${x}" y="132" fill="${style.ink}" font-size="34" font-weight="600" letter-spacing="-0.8">${safe(f.value)}<tspan dx="5" font-size="16" font-weight="500" letter-spacing="0" fill="${style.soft}">${safe(f.unit)}</tspan></text>`,
      text(x, 158, 14, style.ink, f.label, 'font-weight="600"'),
      text(x, 177, 12.5, style.soft, f.note),
    ].join('')
  })
  const scale = chart.steps.map(v => {
    const x = BARS + to(v)
    return `<line x1="${x}" y1="${top + 18}" x2="${x}" y2="${foot}" stroke="${style.line}"/>` + text(x, foot + 18, 12, style.soft, v, 'text-anchor="middle" class="figure"')
  })
  const rows = chart.rows.map((row, i) => {
    const y = top + 30 + i * ROW
    const ink = row.ours ? style.ours : style.bar
    const end = BARS + Math.max(to(row.value), 5) + 12
    // The number stands on the sheet, so that no line of the scale cuts it.
    return [
      text(EDGE, y + 11.5, 14, row.ours ? style.ink : style.soft, row.label, row.ours ? 'font-weight="600"' : ''),
      bar(style, BARS, y, to(row.value), ink),
      `<rect x="${end - 5}" y="${y - 3}" width="50" height="${BAR + 6}" fill="${style.sheet}"/>`,
      text(end, y + 11.5, 14, style.ink, row.value.toFixed(chart.digits), 'font-weight="600" class="figure"'),
    ].join('')
  })
  const told = [
    ...figures.map(f => `${f.label}: ${f.value} ${f.unit}, ${f.note}.`),
    `${chart.title}, in ${chart.unit}: ${chart.rows.map(r => `${r.label} ${r.value}`).join('; ')}.`,
  ].join(' ')
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${WIDE} ${high}" width="${WIDE}" height="${high}" role="img" aria-labelledby="title desc" font-family="'Segoe UI Variable Text', 'Segoe UI', system-ui, -apple-system, sans-serif">
<title id="title">${safe(table.title)}</title>
<desc id="desc">${safe(told)}</desc>
<style>.figure { font-variant-numeric: tabular-nums }</style>
<rect x="0.5" y="0.5" width="${WIDE - 1}" height="${high - 1}" rx="16" fill="${style.sheet}" stroke="${style.line}"/>
${text(EDGE, 52, 20, style.ink, table.title, 'font-weight="600" letter-spacing="-0.3"')}
${text(EDGE, 74, 13, style.soft, table.about)}
${kpis.join('\n')}
<line x1="${EDGE}" y1="206" x2="${WIDE - EDGE}" y2="206" stroke="${style.line}"/>
${text(EDGE, top, 14, style.ink, chart.title, 'font-weight="600"')}
${text(WIDE - EDGE, top, 13, style.soft, chart.unit, 'text-anchor="end"')}
${scale.join('\n')}
${rows.join('\n')}
${text(EDGE, high - 24, 12.5, style.soft, table.foot)}
</svg>
`
}
mkdirSync(out, { recursive: true })
for (const [name, style] of Object.entries(styles)) writeFileSync(join(out, `${name}.svg`), draw(style))
