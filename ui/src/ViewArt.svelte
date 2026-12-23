<script lang="ts">
  /** How one view gives way to the next, in small: a disc becomes a card by changing its shape, by
   *  coming apart into points, or by fading. It plays once while it is pointed at and otherwise
   *  stands half way, where the three are easiest to tell apart. */
  import type { Prefs } from './shell'
  let { kind, style, active = false, still = false }: { kind: Prefs['view_change']; style: Prefs['interface_style']; active?: boolean; still?: boolean } = $props()
  const way = $derived(kind === 'Theme' ? ({ Sable: 'Morph', Dither: 'Points', Focus: 'Fade' } as const)[style] : kind)
  // A disc and a card on one grid of points, matched one to one from left to right.
  const disc: [number, number][] = [], card: [number, number][] = []
  for (let y = -3; y <= 3; y++) for (let x = -3; x <= 3; x++) if (Math.hypot(x, y) < 3.4) disc.push([x * 5, y * 5])
  for (let y = -2; y <= 2; y++) for (let x = -4; x <= 4; x++) if (card.length < disc.length) card.push([x * 6, y * 6.4])
  const order = (a: [number, number], b: [number, number]) => a[0] - b[0] || a[1] - b[1]
  disc.sort(order); card.sort(order)
</script>

<svg viewBox="-44 -30 88 60" aria-hidden="true" class={way} class:play={active && !still}>
  {#if way === 'Morph'}
    <rect class="shape" x="-26" y="-17" width="52" height="34" rx="8"/>
  {:else if way === 'Points'}
    {#each disc as [x, y], i}<circle cx={x} cy={y} r="1.7" style:--dx="{(card[i]?.[0] ?? x) - x}px" style:--dy="{(card[i]?.[1] ?? y) - y}px" style:--i={(i * 7) % disc.length / disc.length}/>{/each}
  {:else}
    <circle class="a" r="17"/><rect class="b" x="-26" y="-17" width="52" height="34" rx="8"/>
  {/if}
</svg>

<style>
  svg {display:block;width:100%;height:100%;fill:var(--live-2)}
  .shape {transform-box:fill-box;transform-origin:center;transform:scale(.84,.98);rx:13px}
  .play .shape {animation:morph 1100ms cubic-bezier(.3,0,.1,1)}
  @keyframes morph {0%,14% {transform:scale(.654,1);rx:26px} 52% {transform:scale(1.04,.94);rx:9px} 74%,to {transform:none;rx:8px}}
  .Points circle {transform:translate(calc(var(--dx) * .5),calc(var(--dy) * .5))}
  .Points.play circle {animation:points 1100ms cubic-bezier(.3,0,.1,1);animation-delay:calc(var(--i) * 160ms);animation-fill-mode:backwards}
  @keyframes points {0%,10% {transform:none} 40% {opacity:.55} 70%,to {transform:translate(var(--dx),var(--dy))}}
  .a {opacity:.42}
  .b {opacity:.6}
  .play .a {animation:leave 1100ms both}
  .play .b {animation:come 1100ms both}
  @keyframes leave {0%,18% {opacity:1} 58%,to {opacity:0}}
  @keyframes come {0%,30% {opacity:0} 74%,to {opacity:1}}
</style>
