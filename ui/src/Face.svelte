<script lang="ts">
  /** A small drawing of one widget face, for choosing between them. It shows how the face is laid
   *  out and never a real reading. The lit part takes the accent. */
  let { kind, face, width = 60 }: { kind: string; face: string; width?: number } = $props()
  const TAU = Math.PI * 2
  const at = (r: number, share: number, x = 30, y = 20) => [x + r * Math.sin(share * TAU), y - r * Math.cos(share * TAU)].map(v => v.toFixed(2)).join(' ')
  /** An arc clockwise from the top, or from `from` turns round. */
  const arc = (r: number, share: number, from = 0, x = 30, y = 20) => `M${at(r, from, x, y)}A${r} ${r} 0 ${share > .5 ? 1 : 0} 1 ${at(r, from + share, x, y)}`
  const spokes = (n: number, from: number, to: number, lit: number, sweep = 1, turn = 0) => Array.from({ length: n }, (_, i) => {
    const share = turn + i / (sweep < 1 ? n - 1 : n) * sweep
    return { d: `M${at(from, share)}L${at(to, share)}`, on: i < lit }
  })
  /** Rows of points, `#` lit and `.` not. */
  const points = (x: number, y: number, step: number, ...rows: string[]) => rows.flatMap((row, j) => [...row].flatMap((c, i) => c === ' ' ? [] : [{ x: x + i * step, y: y + j * step, on: c === '#' }]))
  const id = $derived(kind + face)
  const dots = $derived(
    id === 'ClockPoints' ? points(11, 12, 3.2, '.#...##...##', '##.....#...#', '.#...##...#.', '.#...#...#..', '###..###.#..') :
    id === 'TimerPoints' ? points(13.5, 9.5, 3, '############', '############', '############', '####........', '............', '............', '............', '............') :
    id === 'StorageMap' ? points(12, 8, 4, '#########.', '##########', '######....', '..........', '..........', '..........', '..........') :
    id === 'CalendarMonth' ? points(15, 13, 5, '  ....', '......', '...#..', '......') : [])
  const bars = $derived(
    id === 'SystemBars' ? [18, 12, 22, 9, 15, 20] : id === 'MediaWave' ? [5, 11, 18, 9, 22, 14, 7, 16, 10, 5] : id === 'WeatherHours' ? [8, 11, 15, 17, 14, 10] : [])
</script>

<svg {width} height={width * 2 / 3} viewBox="0 0 60 40" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if dots.length}
    <g stroke="none">{#each dots as p}<circle cx={p.x} cy={p.y} r="1.15" class={p.on ? 'lit' : 'dim'}/>{/each}</g>
  {:else if bars.length}
    {#each bars as h, i}
      {@const step = 40 / bars.length}
      <path d={kind === 'Media' ? `M${10 + step * (i + .5)} ${20 - h / 2}v${h}` : `M${10 + step * (i + .5)} 32v${-h}`} class={i < bars.length * .5 ? 'on' : 'off'} stroke-width={kind === 'Media' ? 2 : 3.4}/>
    {/each}
  {:else if id === 'ClockDigits'}
    <path d="M13 14l3-2.5v17M22 14q0-3 3.5-3t3.5 3.5q0 3-7 11.5h7.5" stroke-width="2.2"/><path class="on" d="M35 16.5v.1m0 8v.1M41 11.5h7l-4.5 17" stroke-width="2.2"/>
  {:else if id === 'ClockDial'}
    <circle cx="30" cy="20" r="14" class="off"/><path d="M30 20l-6-4" stroke-width="2.2"/><path class="on" d="M30 20l3.5-9.5"/>
  {:else if id === 'ClockFlip'}
    {#each [9, 32] as x}<rect {x} y="9" width="19" height="22" rx="4" class="off"/><path d="M{x} 20h19" class="off"/>{/each}
    <path d="M17 15.5l2.5-2v13" stroke-width="2"/><path class="on" d="M38 14h7l-4 12.5" stroke-width="2"/>
  {:else if id === 'WeatherScene'}
    <circle cx="36" cy="15" r="6.5" class="on"/><path d="M17 30h23a5.5 5.5 0 0 0 0-11 8.5 8.5 0 0 0-16-1.5A6.3 6.3 0 0 0 17 30Z" class="paper"/>
  {:else if id === 'WeatherGauge'}
    <path d={arc(14, .72, .64)} class="off" stroke-width="3"/><path d={arc(14, .44, .64)} class="on" stroke-width="3"/><path d="M27 21.5l1.6-1.4v7M33 23h.1" stroke-width="1.8"/>
  {:else if id === 'CalendarWeek'}
    {#each Array(7) as _, i}<rect x={8 + i * 6.4} y="13" width="4.6" height="14" rx="2.3" class={i === 3 ? 'lit' : 'dim'} stroke="none"/>{/each}
  {:else if id === 'CalendarAgenda'}
    <path class="on" d="M12 10v8" stroke-width="2.6"/><path class="off" d="M12 23v8" stroke-width="2.6"/><path d="M18 12h24M18 25h20"/><path class="off" d="M18 16.5h15M18 29.5h12"/>
  {:else if id === 'TimerRing' || id === 'BatteryRing'}
    <circle cx="30" cy="20" r="13.5" class="off" stroke-width="3.4"/><path d={arc(13.5, .66)} class="on" stroke-width="3.4"/>
    {#if kind === 'Timer'}<path d="M28 17v6M32 17v6"/>{:else}<path d="M31.5 13.5 27 21h6l-4.5 6.5"/>{/if}
  {:else if id === 'TimerTicks' || id === 'BatteryTicks'}
    {#each spokes(24, 10, 14.5, 15) as s}<path d={s.d} class={s.on ? 'on' : 'off'}/>{/each}
  {:else if id === 'MediaCover'}
    <rect x="8" y="9" width="22" height="22" rx="4" class="on"/><path d="M12 27l5-7 4 4 3-3 4 5" class="on"/><path d="M36 15h15"/><path class="off" d="M36 20h10M36 26h15"/>
  {:else if id === 'MediaRecord'}
    <circle cx="30" cy="20" r="14.5"/><circle cx="30" cy="20" r="10" class="off"/><circle cx="30" cy="20" r="4" class="on"/>
  {:else if id === 'SystemRings' || id === 'StorageRings'}
    {#each [[14.5, .72], [10, .48], [5.5, .3]] as [r, share], i}<circle cx="30" cy="20" {r} class="off" stroke-width="2.6"/><path d={arc(r, share)} class={i ? '' : 'on'} stroke-width="2.6"/>{/each}
  {:else if id === 'SystemTrace'}
    <path class="off" d="M8 31h44"/><path class="on" d="M8 26l6-3 5 3 5-12 6 9 6-5 5 3 5-10 6 7" stroke-width="1.9"/>
  {:else if id === 'BatteryCell'}
    <rect x="11" y="12" width="34" height="16" rx="4.5"/><path d="M48.5 17.5v5" stroke-width="2.4"/><rect x="14.5" y="15.5" width="19" height="9" rx="2" class="lit" stroke="none"/>
  {:else if id === 'StorageBars'}
    {#each [[11, 30], [20, 18], [29, 34]] as [y, w]}<path class="off" d="M10 {y}h40" stroke-width="3.4"/><path class="on" d="M10 {y}h{w}" stroke-width="3.4"/>{/each}
  {:else if id === 'AgentsList' || id === 'NotesList'}
    {#each [11, 20, 29] as y, i}<circle cx="12" cy={y} r="2.2" class={i ? 'off' : 'on'}/><path d="M19 {y}h{[29, 22, 26][i]}"/>{/each}
  {:else if id === 'AgentsGrid'}
    {#each [0, 1, 2, 3] as i}<rect x={12 + i % 2 * 19} y={7 + Math.floor(i / 2) * 14} width="17" height="12" rx="3" class={i ? 'off' : 'on'}/>{/each}
  {:else}
    <path d="M14 8h32v17l-7 7H14Z" /><path class="on" d="M46 25h-7v7"/><path class="off" d="M19 15h20M19 20h16M19 25h11"/>
  {/if}
</svg>

<style>
  svg {display:block;flex:none;color:var(--text)}
  .on {stroke:var(--live-2)}
  .off {stroke:rgb(var(--text-rgb) / .3)}
  .lit {fill:var(--live-2)}
  .dim {fill:rgb(var(--text-rgb) / .26)}
  .paper {fill:var(--face-ground,var(--bg-menu))}
  @media (forced-colors:active) {.off,.dim {opacity:.6;stroke:currentColor} .on {stroke:Highlight} .lit {fill:Highlight} .dim {fill:currentColor;stroke:none}}
</style>
