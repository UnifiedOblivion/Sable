<script lang="ts">
  /** The picture of one Hub favourite: a tool's mark, a Dock item's icon, or a glyph on a plate. */
  import Icon, { glyphFor } from './Icon.svelte'
  import HubIcon from './HubIcon.svelte'
  import type { HubItem } from './shell'
  let {item, icons, size, label = ''}: {item: HubItem; icons: Record<string,string>; size: number; label?: string} = $props()
  const image = $derived('Pin' in item ? icons[item.Pin] : '')
  const glyph = $derived('Control' in item ? glyphFor(label) : 'Timer' in item ? 'timer' : 'external')
</script>

{#if 'Action' in item}
  <HubIcon action={item.Action} {icons} {size}/>
{:else if image}
  <img src={image} alt="" style:width="{size}px" style:height="{size}px"/>
{:else}
  <span style:width="{size}px" style:height="{size}px" aria-hidden="true"><Icon name={glyph} size={size * .56}/></span>
{/if}

<style>
  img {flex:none}
  span {flex:none;display:grid;place-items:center;color:var(--ink,var(--text));border-radius:25%;background:rgb(var(--ink-rgb,var(--line-rgb,255 255 255)) / .09);box-shadow:inset 0 0 0 1px var(--border-control)}
</style>
