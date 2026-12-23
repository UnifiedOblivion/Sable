<script lang="ts">
  /** The faces of a kind of widget, each a small picture of the real thing, with a ring round the
   *  one it wears. Pointing at one tries it on wherever `onpeek` shows it. */
  import Worn from './Worn.svelte'
  import { WIDGET_FACES, type WidgetKind } from './shell'
  let { kind, value, label, width = 44, named = false, onpick, onpeek }: {
    kind: WidgetKind; value: number; label: string; width?: number
    /** Write each face's name under it. */
    named?: boolean
    onpick: (face: number) => void
    onpeek?: (face: number | null) => void
  } = $props()
  const faces = $derived(WIDGET_FACES[kind] as readonly string[])
  let group = $state<HTMLElement>()
  function key(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const n = faces.length
    const next = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? (value + 1) % n : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? (value + n - 1) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1
    if (next < 0) return
    e.preventDefault()
    onpick(next)
    group?.querySelectorAll<HTMLButtonElement>('button')[next]?.focus()
  }
</script>

<div class="faces" class:named role="radiogroup" aria-label={label} tabindex="-1" bind:this={group} onkeydown={key} style:--fw="{width}px">
  {#each faces as name, i (name)}
    <button type="button" role="radio" aria-checked={i === value} aria-label={name} tabindex={i === value ? 0 : -1} data-tip={named ? undefined : name}
      onpointerenter={() => onpeek?.(i)} onpointerleave={() => onpeek?.(null)} onfocus={() => onpeek?.(i)} onblur={() => onpeek?.(null)} onclick={() => onpick(i)}>
      <span class="frame"><Worn {kind} size="Small" face={i} half/></span>
      {#if named}<span class="name">{name}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .faces {display:flex;gap:8px;outline:none}
  button {display:grid;grid-template-columns:100%;justify-items:center;gap:6px;flex:none;width:var(--fw);padding:0;background:none;border-radius:calc(var(--fw) * .146);color:var(--text-2);font-size:12px;line-height:16px}
  button:hover:not(:disabled) {background:none;color:var(--text)}
  /* The corner is the sheet's own, so the ring runs round it at one distance. */
  .frame {display:block;width:100%;border-radius:calc(var(--fw) * .146);transition:box-shadow var(--dur-std),scale var(--dur-std) var(--ease-out)}
  button:hover:not(:disabled) .frame {box-shadow:0 0 0 1.5px var(--border-strong)}
  button:active:not(:disabled) .frame {scale:.95}
  [aria-checked=true] {color:var(--text)}
  [aria-checked=true] .frame,button[aria-checked=true]:hover:not(:disabled) .frame {box-shadow:0 0 0 2px var(--row-ground),0 0 0 4px var(--selection)}
  [aria-checked=true] .name {font-weight:560}
  .name {white-space:nowrap}
  button:focus-visible {outline:none}
  button:focus-visible .frame {outline:2px solid var(--focus-ring);outline-offset:5px}
  @media (forced-colors:active) {
    .frame {forced-color-adjust:none;outline:1px solid CanvasText}
    [aria-checked=true] .frame {outline:3px solid Highlight;outline-offset:2px}
    button:focus-visible .frame {outline:3px solid CanvasText;outline-offset:4px}
  }
</style>
