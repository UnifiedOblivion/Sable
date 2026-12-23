<script lang="ts" module>
  const glyphs:Record<string,string>={
    Volume:'sound',OutputDevice:'headphones','Output device':'headphones',MicMute:'mic','Mic mute':'mic',Brightness:'sun',
    DarkMode:'moon','Dark mode':'moon',Ethernet:'ethernet',Media:'play',WiFi:'wifi','Wi-Fi':'wifi',Bluetooth:'bluetooth',
    Lock:'lock',DisplayOff:'displayoff','Display off':'displayoff'}
  /** The glyph for a quick control, by its id or its name. */
  export const glyphFor=(name:string)=>glyphs[name]??'control'
  /** The way each of these points, so that a change between two is a turn. */
  const ways:Record<string,number>={right:0,down:90,previous:180,up:270}
  /** How far `to` stands turned from its rest when it takes over from `from`. */
  const turn=(from:string,to:string)=>
    from==='plus'&&to==='close'?-45:from==='close'&&to==='plus'?45
    :from in ways&&to in ways?((ways[from]-ways[to]+540)%360)-180:0
</script>
<script lang="ts">
  import { devicePixelRatio } from 'svelte/reactivity/window'
  import VoiceOrb from './VoiceOrb.svelte'
  import Optic from './Optic.svelte'
  import ToolTile from './ToolTile.svelte'
  import { SMALL, drawingOf, stands } from './marks'
  /** `plain` keeps the colour of the text for a mark that would wear the accent. `live` is on while there is sound. */
  let {name,size=17,plain=false,live=false}:{name:string;size?:number;plain?:boolean;live?:boolean}=$props()
  const ratio=$derived(devicePixelRatio.current??1)
  const optical=$derived(!plain&&name in stands)
  const mark=$derived(optical||plain?stands[name]??name:name)
  const drawing=$derived(drawingOf(mark,size,ratio))
  // The mark this one took over from. A first drawing has none, and does not move.
  let last:string|undefined
  const from=$derived.by(()=>{const was=last??mark;last=mark;return was===mark?'':was})
  const angle=$derived(turn(from,mark))
</script>
{#if name==='brand'}
  <VoiceOrb {size}/>
{:else if name.startsWith('suite')}
  <ToolTile {name} {size}/>
{:else if name==='badge'||(optical&&mark==='record'&&size>=SMALL)}
  <Optic {name} {size}/>
{:else if optical&&size>=SMALL}
  <ToolTile name={mark} {size}/>
{:else}
  {#key mark}
    <svg class="glyph" class:tint={optical} class:playing={live} class:turned={angle} class:came={from&&!angle} data-mark={mark} style:--from={angle?angle+'deg':undefined}
      width={size} height={size} viewBox="{-drawing.shift} {-drawing.shift} {drawing.box} {drawing.box}" aria-hidden="true">
      {#each drawing.parts as part,i}<path class={part.kind} data-n={i} d={part.d} stroke-width={part.kind==='f'?undefined:drawing.pen} pathLength={part.kind==='f'?undefined:1}/>{/each}
    </svg>
  {/key}
{/if}

<style>
  .glyph {display:block;flex:none;overflow:visible;fill:none;stroke:currentColor;stroke-linecap:round;stroke-linejoin:round}
  .b {fill:currentColor;fill-opacity:var(--tone,.15)}
  .f {fill:currentColor;stroke:none}
  :global(:where(.contrast)) .glyph {--tone:0}
  /* Lighter than the accent on a dark sheet and deeper on a pale one. */
  .tint {color:color-mix(in srgb,var(--live) 62%,var(--ink,var(--text)))}
  .tint[data-mark=record] {color:color-mix(in srgb,#ff4d5e 78%,var(--ink,var(--text)))}

  /* What moves, moves once: on a change of state, and under the pointer unless icon motion is
     Subtle. Sable gives a little at the end, Balanced and Focus settle without it, and Dither
     goes in steps, as its cells do. Nothing here repeats, and nothing runs at rest. */
  .glyph {--give:var(--ease-tactile);--sway:var(--ease-in-out)}
  :global(:is(.balanced,.focus)) .glyph {--give:var(--ease-out)}
  :global(.dither) .glyph {--give:steps(5,end);--sway:steps(3,end)}
  .glyph,.glyph path {transform-origin:center}
  .glyph path {transform-box:fill-box}

  :global(.animated-icons) {
    .turned {animation:turned calc(1.1 * var(--tempo)) var(--give)}
    .came {animation:came calc(.9 * var(--tempo)) var(--give)}
    .came:is([data-mark=check],[data-mark=lock],[data-mark=unlock],[data-mark=micoff]) {animation:none}
    .came[data-mark=check] path,.came[data-mark=micoff] path:last-child {animation:drawn calc(1.5 * var(--tempo)) var(--sway)}
    .came[data-mark=unlock] [data-n="0"] {transform-origin:0 100%;animation:lifted calc(1.2 * var(--tempo)) var(--give)}
    .came[data-mark=lock] [data-n="0"] {animation:closed calc(1.2 * var(--tempo)) var(--give)}
  }
  :global(.animated-icons.focus) .came:not([data-mark=lock],[data-mark=unlock],[data-mark=micoff]) {
    animation:none;
    & path:not(.f) {animation:drawn calc(1.5 * var(--tempo)) var(--sway)}
    & .f {animation:grown calc(.9 * var(--tempo)) var(--give)}
  }
  @keyframes turned {from {rotate:var(--from)}}
  @keyframes came {from {scale:.72;opacity:0}}
  @keyframes drawn {from {stroke-dasharray:1 2;stroke-dashoffset:1;fill-opacity:0} to {stroke-dasharray:1 2;stroke-dashoffset:0}}
  @keyframes grown {from {scale:1 0}}
  @keyframes lifted {from {translate:0 12%;rotate:9deg}}
  @keyframes closed {from {translate:0 -22%}}

  :global(.animated-icons:not(.steady) :is(:is(button,a,summary):is(:hover,:focus-visible):not(:disabled),.held)) {
    [data-mark=gear] {animation:tooth calc(1.8 * var(--tempo)) var(--give)}
    [data-mark=search] {animation:sweep calc(2.3 * var(--tempo)) var(--sway)}
    [data-mark=pin] {animation:press calc(1.6 * var(--tempo)) var(--sway)}
    [data-mark=cloud] {animation:drift calc(2.3 * var(--tempo)) var(--sway)}
    [data-mark=bell] {
      transform-origin:50% 8%;animation:swing calc(2.8 * var(--tempo)) var(--sway);
      & [data-n="1"] {animation:clapper calc(2.8 * var(--tempo)) var(--sway)}
    }
    [data-mark=wave] path {animation:voice calc(1.9 * var(--tempo)) var(--sway)}
    [data-mark=wave] path:nth-child(2) {animation-delay:calc(.12 * var(--tempo))}
    [data-mark=wave] path:nth-child(3) {animation-delay:calc(.24 * var(--tempo))}
    [data-mark=wave] path:nth-child(4) {animation-delay:calc(.36 * var(--tempo))}
    [data-mark=wave] path:nth-child(5) {animation-delay:calc(.48 * var(--tempo))}
    [data-mark=camera] {
      & [data-n="0"] {--in:1px 1px} & [data-n="1"] {--in:-1px 1px}
      & [data-n="2"] {--in:-1px -1px} & [data-n="3"] {--in:1px -1px}
      & path {animation:frame calc(1.5 * var(--tempo)) var(--sway)}
      & .f {animation:shutter calc(1.5 * var(--tempo)) var(--sway)}
    }
    [data-mark=calendar] path:last-child {animation:day calc(1.6 * var(--tempo)) var(--give)}
    [data-mark=calendar] [data-n="1"] {transform-origin:0 0;animation:page calc(1.3 * var(--tempo)) var(--sway)}
    [data-mark=timer] [data-n="3"] {transform-origin:0 100%;animation:hand calc(2.4 * var(--tempo)) var(--sway)}
    [data-mark=battery] .f {transform-origin:0 50%;animation:fill calc(2.2 * var(--tempo)) var(--sway)}
    :is([data-mark=trash],[data-mark=bin]) :is([data-n="0"],[data-n="1"]) {
      transform-box:view-box;transform-origin:14% 30%;animation:lid calc(1.7 * var(--tempo)) var(--sway)
    }
    [data-mark=download] :is([data-n="0"],[data-n="1"]) {animation:fall calc(1.7 * var(--tempo)) var(--sway)}
  }
  /* The bars of what is playing move for as long as it plays. */
  .playing path {animation:voice calc(3.2 * var(--tempo)) var(--sway) infinite}
  .playing path:nth-child(2) {animation-delay:calc(-.7 * var(--tempo))}
  .playing path:nth-child(3) {animation-delay:calc(-1.9 * var(--tempo))}
  .playing path:nth-child(4) {animation-delay:calc(-1.2 * var(--tempo))}
  .playing path:nth-child(5) {animation-delay:calc(-2.6 * var(--tempo))}
  @keyframes tooth {to {rotate:60deg}}
  @keyframes sweep {25% {translate:7% -3%} 50% {translate:1% -9%} 75% {translate:-7% -2%}}
  @keyframes press {35% {translate:4% -10%} 65% {translate:-2% 5%}}
  @keyframes drift {35% {translate:9% 0} 75% {translate:-5% 0}}
  @keyframes swing {20% {rotate:15deg} 45% {rotate:-11deg} 70% {rotate:6deg}}
  @keyframes clapper {28% {translate:35% 0} 53% {translate:-28% 0} 78% {translate:14% 0}}
  @keyframes voice {30% {scale:1 .4} 62% {scale:1 1.18}}
  @keyframes frame {45% {translate:var(--in)}}
  @keyframes shutter {45% {scale:.6}}
  @keyframes day {from {scale:0}}
  @keyframes page {from {scale:0 1}}
  @keyframes hand {to {rotate:360deg}}
  @keyframes fill {from {scale:.12 1}}
  @keyframes lid {40% {rotate:-16deg;translate:0 -4%} 70% {rotate:2deg}}
  @keyframes fall {35% {translate:0 -14%} 68% {translate:0 10%}}
</style>
