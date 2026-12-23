<script lang="ts">
  /** The three interface styles. Each card is made of what it offers: a sheet of glass over the
   *  theme's place, a black screen of points, a page of lines. The ball on it turns to the light
   *  under the pointer. */
  import Icon from './Icon.svelte'
  import Orb from './Orb.svelte'
  import Vista from './Vista.svelte'
  import type { Prefs } from './shell'

  type Style = Prefs['interface_style']
  let { value, tone, pattern, animate, balanced, duration, pale, onchange }: {
    value: Style; tone: number; pattern: Prefs['print_pattern']; animate: boolean; balanced: boolean; duration: number
    /** The page is light, so points and lines are ink on it. */
    pale: boolean
    onchange: (style: Style) => void
  } = $props()
  const styles: [Style, string][] = [['Sable', 'Polished glass'], ['Dither', 'Halftone light'], ['Focus', 'Quiet edges']]
  let group: HTMLDivElement
  let over = $state<Style | null>(null)
  function key(e: KeyboardEvent) {
    const i = styles.findIndex(([s]) => s === value), n = styles.length
    const step = ['ArrowRight', 'ArrowDown'].includes(e.key) ? 1 : ['ArrowLeft', 'ArrowUp'].includes(e.key) ? -1 : 0
    const next = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : step ? (i + step + n) % n : -1
    if (next < 0 || e.altKey || e.ctrlKey || e.metaKey) return
    e.preventDefault()
    group.querySelectorAll('button')[next].focus()
    onchange(styles[next][0])
  }
</script>

<div class="styles" role="radiogroup" aria-label="Interface style" tabindex="-1" bind:this={group} onkeydown={key}>
  {#each styles as [style, desc] (style)}
    <button class={style} class:pale role="radio" aria-label="{style}, {desc.toLowerCase()}" aria-checked={value === style} tabindex={value === style ? 0 : -1}
      onclick={() => onchange(style)} onpointerenter={() => over = style} onpointerleave={() => over = null} onfocus={() => over = style} onblur={() => over = null}>
      <span class="ground" aria-hidden="true">
        {#if style === 'Sable'}<Vista {tone} as="Sable" calm/>{:else if style === 'Dither'}<Vista {tone} as="Dither" {pattern} paper={pale} calm/>{/if}
      </span>
      <span class="ball" aria-hidden="true"><Orb {style} {tone} size={104} active={over === style} calm={!animate} {balanced} speed={duration} {pale}/></span>
      <span class="words"><b>{style}</b><small>{desc}</small></span>
      <span class="state" aria-hidden="true">{#if value === style}<Icon name="check" size={12}/>{/if}</span>
    </button>
  {/each}
</div>

<style>
  .styles {display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:12px;container-type:inline-size}
  button {position:relative;display:block;isolation:isolate;height:136px;padding:0;text-align:left;overflow:hidden;color:#f6f6f8;
    border-radius:var(--r-card);background:#0b0b0e;box-shadow:0 0 0 1px var(--border-control);transition:box-shadow var(--dur-std),transform var(--dur-std) var(--ease-out)}
  button:hover:not(:disabled) {color:#f6f6f8;background-color:#0b0b0e;box-shadow:0 0 0 1px var(--border-strong)}
  button:active:not(:disabled) {transform:scale(.985)}
  button[aria-checked=true],button[aria-checked=true]:hover:not(:disabled) {box-shadow:0 0 0 2px var(--bg-canvas),0 0 0 4px var(--selection)}
  button:focus-visible {outline-offset:6px}
  .pale:not(.Sable),.pale:not(.Sable):hover:not(:disabled) {color:#17171c;background-color:#fbfbfc}
  .ground {position:absolute;z-index:-2;inset:0}
  /* The place stands behind the ball and leaves the words a plain ground. */
  .Sable .ground {mask:linear-gradient(100deg,transparent 22%,#000 72%)}
  .Dither .ground {opacity:.5;mask:linear-gradient(100deg,transparent 40%,#000)}
  .Sable::after {content:"";position:absolute;inset:0;border-radius:inherit;pointer-events:none;box-shadow:inset 0 1px 0 #ffffff52,inset 0 0 0 .5px #ffffff2e,inset 6px 0 9px -8px #9ae8ff,inset -6px 0 9px -8px #ffb3e6}
  .ball {position:absolute;z-index:-1;right:16px;top:16px;filter:none}
  .Sable .ball {border-radius:50%;box-shadow:0 14px 22px -12px #000c}
  .Dither .ball {border-radius:50%;background:radial-gradient(closest-side,#050507 84%,transparent)}
  .Dither.pale .ball {background:radial-gradient(closest-side,#fbfbfc 84%,transparent)}
  .words {position:absolute;left:16px;top:16px;display:grid}
  b {font-size:16px;line-height:20px;letter-spacing:-.02em;font-weight:615}
  small {margin:0;font-size:12.5px;line-height:18px;color:inherit;opacity:.78}
  .state {position:absolute;left:16px;bottom:16px;width:20px;height:20px;border-radius:50%;display:grid;place-items:center;box-shadow:inset 0 0 0 1.5px rgb(255 255 255 / .42)}
  .pale:not(.Sable) .state {box-shadow:inset 0 0 0 1.5px rgb(0 0 0 / .36)}
  [aria-checked=true] .state,.pale[aria-checked=true] .state {color:var(--action-ink);background:var(--action);box-shadow:none}
  .state :global(svg) {stroke-width:2.6;animation:tick var(--dur-panel) var(--ease-snap)}
  @container(max-width:640px) {
    button {height:120px}
    .ball {right:-20px;top:auto;bottom:-20px}
    .words,.state {left:12px}
    .words {top:12px}
    .state {bottom:12px}
  }
  /* On a small card the ball sinks clear of the words. */
  @container(max-width:500px) {.ball {scale:.8;transform-origin:100% 100%}}
  @media(forced-colors:active) {
    button {border:1px solid CanvasText;forced-color-adjust:none}
    button[aria-checked=true] {outline:3px solid Highlight;outline-offset:2px}
  }
</style>
