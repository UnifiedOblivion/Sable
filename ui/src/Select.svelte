<script lang="ts" generics="T extends string">
  /** A drop-down on the browser's own <select>, so typeahead, arrow keys, Escape and placement
   *  above the page come with it. Each choice can carry a glyph and a line that says what it does,
   *  and the closed control repeats the chosen one. */
  import Icon from './Icon.svelte'
  import Optic from './Optic.svelte'
  let { value, options, label, id, onchange, disabled = false, wide = false }: {
    value: T
    /** `mark` is a logo or drawn sign, in place of a glyph. */
    options: { value: T; label: string; desc?: string; icon?: string; mark?: string; keys?: string; disabled?: boolean }[]
    /** Leave out when a <label for> names it. */
    label?: string
    id?: string
    onchange?: (v: T) => void
    disabled?: boolean
    wide?: boolean
  } = $props()
  const rich = $derived(options.some(o => o.desc))
</script>

<select {id} aria-label={label} {disabled} {value} class="pick" class:rich class:wide onchange={e => onchange?.(e.currentTarget.value as T)}>
  <button type="button"><selectedcontent></selectedcontent></button>
  {#each options as o (o.value)}
    <option value={o.value} disabled={o.disabled} aria-label={o.label}>
      {#if o.mark}<span class="glyph"><Optic name={o.mark} size={20}/></span>{:else if o.icon}<span class="glyph"><Icon name={o.icon} size={16}/></span>{/if}<span class="copy"><b>{o.label}</b>{#if o.desc}<small>{o.desc}</small>{/if}</span>{#if o.keys}<kbd>{o.keys}</kbd>{/if}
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
  option small {margin:1px 0 1px;white-space:normal;line-height:16px;font-size:11.75px;color:var(--text-3);max-width:34ch}
  option kbd {margin-left:14px;min-width:0;padding:1px 6px;font-size:10.5px}
  option:checked .glyph {color:var(--live-2)}
  option:is(:hover,:focus-visible) :is(small,.glyph,kbd) {color:inherit}
  option:is(:hover,:focus-visible) small {opacity:.82}
</style>
