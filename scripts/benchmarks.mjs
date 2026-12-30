// Draw the two GitHub charts from the same measurements.
// node scripts/benchmarks.mjs [output folder]
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'

const root = fileURLToPath(new URL('..', import.meta.url))
const table = JSON.parse(readFileSync(join(root, 'docs/perf/benchmarks.json'), 'utf8'))
const out = process.argv[2] ?? join(root, 'docs/media')
const styles = {
  'benchmarks': { sheet: '#09090b', line: '#2c2c35', ink: '#f4f4f6', soft: '#b1b1be', bar: '#b4a5ff', print: true },
  'benchmarks-light': { sheet: '#fafafd', line: '#d6d6df', ink: '#17171c', soft: '#565663', bar: '#5f45c4', print: false },
}
const safe = text => String(text).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])
const median = ({ samples, digits }) => {
  assert.equal(samples.length, 5)
  assert(samples.every(n => Number.isFinite(n) && n >= 0))
  return [...samples].sort((a, b) => a - b)[2].toFixed(digits)
}

function draw(style) {
  const { figures, chart } = table
  const { sheet, line, ink, soft, bar } = style
  const width = 760, edge = 30, right = width - edge
  const top = 317, step = 55, height = top + chart.rows.length * step - 4
  const text = (x, y, size, color, words, attrs = '') =>
    `<text x="${x}" y="${y}" font-size="${size}" fill="${color}" ${attrs}>${safe(words)}</text>`
  const rule = y => `<path d="M${edge} ${y}H${right}" stroke="${line}"/>`
  const end = 'text-anchor="end"'
  const stats = figures.map((f, i) => {
    const x = edge + (i % 2) * 372
    const y = 147 + Math.floor(i / 2) * 59
    return [
      text(x, y - 2, 21, soft, f.label),
      `<text x="${x + 328}" y="${y}" ${end} font-weight="600" font-size="32" fill="${ink}">${median(f)}<tspan dx="6" font-size="19" font-weight="500" fill="${soft}">${safe(f.unit)}</tspan></text>`,
    ].join('')
  })
  // Dither prints the measured intervals in points. Focus uses parallel lines.
  // Both start at zero. The lighter end extends from the median to p95.
  const plot = 287, span = 212
  const rows = chart.rows.map(({ label, p50, p95 }, i) => {
    assert(Number.isFinite(p50) && Number.isFinite(p95) && p50 > 0 && p50 <= p95 && p95 <= chart.max)
    const y = top + step * i
    const length = n => (span * n / chart.max).toFixed(2)
    const measure = (n, opacity) =>
      `<rect x="${plot}" y="${y - 12}" width="${length(n)}" height="20" opacity="${opacity}" fill="url(#measure)"/>`
    return [
      text(edge, y + 5, 21, ink, label),
      measure(p95, 0.58), measure(p50, 1),
      text(611, y + 6, 24, bar, p50.toFixed(3), end + ' font-weight="600"'),
      text(right, y + 6, 24, ink, p95.toFixed(3), end + ' font-weight="500"'),
    ].join('')
  })
  const description = [
    ...figures.map(f => `${f.label} ${median(f)} ${f.unit}.`),
    chart.title,
    ...chart.rows.map(r => `${r.label}, ${chart.median} ${r.p50.toFixed(3)} ms, ${chart.tail} ${r.p95.toFixed(3)} ms.`),
  ].join(' ')
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}" role="img" aria-labelledby="title desc" font-family="'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif">
<title id="title">${safe(table.title)}</title>
<desc id="desc">${safe(description)}</desc>
<style>text { font-variant-numeric: tabular-nums }</style>
<defs><pattern id="measure" patternUnits="userSpaceOnUse" x="${plot}" y="0" width="5" height="5" fill="${bar}">${style.print
    ? '<circle cx="2.5" cy="2.5" r="2"/>'
    : '<rect y="1" width="5" height="3"/>'}</pattern></defs>
<rect x=".5" y=".5" width="${width - 1}" height="${height - 1}" rx="16" fill="${sheet}" stroke="${line}"/>
${text(edge, 46, 30, ink, table.title, 'font-weight="600" letter-spacing="-0.6"')}
${text(right, 45, 21, soft, `${figures[0].samples.length} × ${table.seconds} s`, end)}
${text(edge, 80, 20, soft, table.about)}
${rule(102)}
<path d="M380 119v96" stroke="${line}"/>
${stats.join('\n')}
${rule(235)}
${text(edge, 273, 24, ink, chart.title, 'font-weight="600"')}
${text(611, 273, 21, soft, chart.median, end)}
${text(right, 273, 21, soft, chart.tail, end)}
${rows.join('\n')}
</svg>
`
}
mkdirSync(out, { recursive: true })
for (const [name, style] of Object.entries(styles)) writeFileSync(join(out, `${name}.svg`), draw(style))
