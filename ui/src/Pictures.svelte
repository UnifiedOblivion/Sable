<script lang="ts" generics="T extends string">
  /** A choice made by its picture: one small drawing of the result for each option, its name under
   *  it and a ring round the one in use. `art` draws a picture and is told when its option is
   *  pointed at, so a picture of motion can play then and rest otherwise. */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  let { value, options, label, art, onchange, onpeek, width = 76, height = 48, disabled = false }: {
    value: T
    options: { value: T; label: string; desc?: string }[]
    label: string
    art: Snippet<[value: T, active: boolean]>
    onchange?: (v: T) => void
    /** The option under the pointer or the keyboard, and null once it leaves. */
    onpeek?: (v: T | null) => void
    width?: number; height?: number; disabled?: boolean
  } = $props()
  let group = $state<HTMLElement>()
  let over = $state<T | null>(null)
  const stop = $derived(Math.max(0, options.findIndex(o => o.value === value)))
  function peek(v: T | null) { over = v; onpeek?.(v) }
  function key(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const n = options.length
    const next = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? (stop + 1) % n : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? (stop + n - 1) % n
      : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1
    if (next < 0) return
    e.preventDefault()
    onchange?.(options[next].value)
    group?.querySelectorAll<HTMLButtonElement>('button')[next]?.focus()
  }
</script>

<div class="pictures" class:many={options.length > 4} role="radiogroup" aria-label={label} tabindex="-1" bind:this={group} onkeydown={key} style:--n={options.length} style:--pw="{width}px" style:--shape={width / height}>
  {#each options as o, i (o.value)}
    <button type="button" role="radio" aria-checked={o.value === value} tabindex={i === stop ? 0 : -1} {disabled} data-tip={o.desc}
      onpointerenter={() => peek(o.value)} onpointerleave={() => peek(null)} onfocus={() => peek(o.value)} onblur={() => peek(null)} onclick={() => onchange?.(o.value)}>
      <span class="picture" aria-hidden="true">{@render art(o.value, over === o.value)}</span>
      <span class="label">{#if o.value === value}<Icon name="check" size={11}/>{/if}{o.label}</span>
    </button>
  {/each}
</div>

<style>
  /* The ring keeps a constant gap from the picture, so its corner is the picture's plus that gap. */
  .pictures {--pr:min(var(--c-lg),12px);display:flex;flex-wrap:wrap;gap:12px;outline:none}
  button {display:grid;grid-template-columns:100%;justify-items:center;align-content:start;gap:8px;width:var(--pw);padding:0;font-size:12px;line-height:16px;font-weight:480;color:var(--text-2);background:none;border-radius:var(--pr)}
  /* A longer set shares one row and gives up size before it leaves one picture behind. */
  .many {display:grid;grid-template-columns:repeat(var(--n),minmax(0,var(--pw)))}
  .many button {width:auto}
  @media(max-width:760px) {.many {grid-template-columns:repeat(3,minmax(0,var(--pw)))}}
  button:hover:not(:disabled) {background:none;color:var(--text)}
  button:active:not(:disabled) {transform:none}
  .picture {position:relative;display:block;overflow:hidden;width:100%;aspect-ratio:var(--shape);border-radius:var(--pr);isolation:isolate;color:#f1f2f7;background:#08080a;
    box-shadow:0 0 0 1px var(--border-control);transition:box-shadow var(--dur-std),scale var(--dur-std) var(--ease-out)}
  button:hover:not(:disabled) .picture {box-shadow:0 0 0 1px var(--border-strong)}
  button:active:not(:disabled) .picture {scale:.97}
  [aria-checked=true] {color:var(--text)}
  [aria-checked=true] .picture,button[aria-checked=true]:hover:not(:disabled) .picture {box-shadow:0 0 0 2px var(--row-ground),0 0 0 4px var(--selection)}
  .label {display:inline-flex;align-items:center;gap:4px;white-space:nowrap}
  [aria-checked=true] .label {font-weight:560}
  .label :global(svg) {color:var(--live-2);stroke-width:2.6;animation:tick var(--dur-std) var(--ease-out)}
  button:focus-visible {outline:none}
  button:focus-visible .picture {outline:2px solid var(--focus-ring);outline-offset:5px}
  @media (forced-colors:active) {
    .picture {forced-color-adjust:none;outline:1px solid CanvasText}
    [aria-checked=true] .picture {outline:3px solid Highlight;outline-offset:2px}
    button:focus-visible .picture {outline:3px solid CanvasText;outline-offset:4px}
  }
</style>
