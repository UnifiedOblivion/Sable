<script lang="ts" generics="T extends string">
  /** A drop-down on the browser's own <select>, so typeahead, arrow keys, Escape, scrolling and
   *  placement above every pane come with it. Each choice can carry a glyph or a picture and a
   *  line that says what it does, and the closed control repeats the chosen one. */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import Optic from './Optic.svelte'
  let { value, options, label, id, onchange, disabled = false, wide = false, art }: {
    value: T
    /** `mark` is a logo or drawn sign, in place of a glyph. */
    options: { value: T; label: string; desc?: string; icon?: string; mark?: string; keys?: string; disabled?: boolean }[]
    /** Leave out when a <label for> names it. */
    label?: string
    id?: string
    onchange?: (v: T) => void
    disabled?: boolean
    wide?: boolean
    /** Draws a choice as it will look. Shown in the list, and small in the closed control. */
    art?: Snippet<[value: T]>
  } = $props()
  const rich = $derived(options.some(o => o.desc))
</script>

<select {id} aria-label={label} {disabled} {value} class="pick" class:rich class:wide class:pictured={!!art} onchange={e => onchange?.(e.currentTarget.value as T)}>
  <button type="button"><selectedcontent></selectedcontent></button>
  {#each options as o (o.value)}
    <option value={o.value} disabled={o.disabled} aria-label={o.label}>
      {#if art}<span class="art">{@render art(o.value)}</span>{:else if o.mark}<span class="glyph"><Optic name={o.mark} size={20}/></span>{:else if o.icon}<span class="glyph"><Icon name={o.icon} size={16}/></span>{/if}<span class="copy"><b>{o.label}</b>{#if o.desc}<small>{o.desc}</small>{/if}</span>{#if o.keys}<kbd>{o.keys}</kbd>{/if}
    </option>
  {/each}
</select>

<style>
  .pick {min-width:148px}
  .wide {width:100%}
  .pick>button {display:flex;flex:1;min-width:0;background:none;color:inherit;font:inherit;text-align:left;justify-content:flex-start}
  .pick>button:hover:not(:disabled) {background:none}
  selectedcontent {display:flex;align-items:center;gap:8px;min-width:0}
  selectedcontent :is(small,kbd) {display:none}
  selectedcontent b {font-weight:520;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .glyph {display:grid;place-items:center;flex:none;color:var(--text-2)}
  .copy {min-width:0;display:grid}
  option .copy {flex:1}
  option b {font-weight:520}
  option small {margin:0;white-space:normal;text-wrap:pretty;line-height:16px;font-size:12px;color:var(--text-3);max-width:36ch}
  option kbd {margin-left:12px;min-width:0;padding:1px 6px;font-size:11px}
  option:checked .glyph {color:var(--live-2)}
  option:is(:hover,:focus-visible) :is(small,.glyph,kbd) {color:inherit}
  option:is(:hover,:focus-visible) small {opacity:.86}
  /* A picture stands on its own dark or pale plate, so a lit row never changes its colours. */
  .art {display:grid;place-items:center;flex:none;border-radius:min(var(--c-md),8px);background:var(--bg-canvas);box-shadow:inset 0 0 0 1px var(--border-control);overflow:hidden;--face-ground:var(--bg-canvas)}
  option .art {margin-block:4px}
  .pictured {min-width:164px}
  .pictured selectedcontent {gap:10px}
  selectedcontent .art {height:24px;width:36px;margin-left:-6px}
  selectedcontent .art :global(svg) {width:36px;height:24px;stroke-width:2}
  @media (forced-colors:active) {option:is(:hover,:focus-visible) {outline:2px solid Highlight;outline-offset:-2px}}
</style>
