<script lang="ts">
  /** The picture of one Hub favourite: a tool's mark, a Dock item's icon, or a glyph on a plate. */
  import { glyphFor } from './Icon.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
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
  <WidgetIcon name={glyph} {size}/>
{/if}

<style>
  img {flex:none}
</style>
