<script lang="ts" module>
  /** The 5 × 7 face of `render/src/matrix.rs`: rows of five bits, and the width of each figure. */
  const FACE: Record<string, [rows: number[], width: number]> = {
    0: [[14, 17, 17, 17, 17, 17, 14], 5], 1: [[4, 12, 4, 4, 4, 4, 14], 5], 2: [[14, 17, 1, 2, 4, 8, 31], 5], 3: [[14, 17, 1, 6, 1, 17, 14], 5], 4: [[2, 6, 10, 18, 31, 2, 2], 5],
    5: [[31, 16, 30, 1, 1, 17, 14], 5], 6: [[6, 8, 16, 30, 17, 17, 14], 5], 7: [[31, 1, 2, 4, 4, 8, 8], 5], 8: [[14, 17, 17, 14, 17, 17, 14], 5], 9: [[14, 17, 17, 15, 1, 2, 12], 5],
    '-': [[0, 0, 0, 7, 0, 0, 0], 3], '°': [[6, 9, 6, 0, 0, 0, 0], 4], ':': [[0, 0, 1, 0, 1, 0, 0], 1], ' ': [[0, 0, 0, 0, 0, 0, 0], 2],
    C: [[14, 17, 16, 16, 16, 17, 14], 5], F: [[31, 16, 16, 30, 16, 16, 16], 5],
  }
  const BLANK: [number[], number] = [[0, 0, 0, 14, 0, 0, 0], 5]
</script>
<script lang="ts">
  /** A reading set in lit points, `height` tall. */
  let { text, height = 10 }: { text: string; height?: number } = $props()
  const set = $derived.by(() => {
    let left = 0, d = ''
    for (const c of text) {
      const [rows, width] = FACE[c] ?? BLANK
      rows.forEach((row, j) => { for (let i = 0; i < width; i++) if (row >> (width - 1 - i) & 1) d += `M${left + i} ${j}h0` })
      left += width + 1
    }
    return { d, wide: Math.max(1, left - 1) }
  })
</script>

<svg class="points" viewBox="-.5 -.5 {set.wide} 7" width={height * set.wide / 7} {height} aria-label={text} role="img"><path d={set.d}/></svg>

<style>
  .points {display:block;flex:none;overflow:visible;position:static}
  path {fill:none;stroke:currentColor;stroke-width:.86;stroke-linecap:round}
</style>
