<script lang="ts">
  import WidgetIcon from './WidgetIcon.svelte'
  import { HUB_TOOLS, type HubAction } from './shell'
  let {action, icons, size}: {action: HubAction; icons: Record<string,string>; size: number} = $props()
  const glyph = $derived(HUB_TOOLS[action][1])
  const image = $derived(glyph.startsWith('suite') && icons['suite:' + glyph.slice(5)])
</script>

<span style:width="{size}px" style:height="{size}px" aria-hidden="true">
  {#if image}
    <img src={image} alt=""/>
  {:else}
    <WidgetIcon name={glyph} {size}/>
  {/if}
</span>

<style>
  span {flex:none;position:relative;display:grid;place-items:center;color:var(--ink,var(--text))}
  img {position:absolute;top:-12%;left:-14%;width:128%;height:128%;pointer-events:none}
</style>
