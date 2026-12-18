<script lang="ts">
  import Icon from './Icon.svelte'
  import { HUB_TOOLS, type HubAction } from './shell'
  let {action, icons, size}: {action: HubAction; icons: Record<string,string>; size: number} = $props()
  const glyph = $derived(HUB_TOOLS[action][1])
  const image = $derived(glyph.startsWith('suite') && icons['suite:' + glyph.slice(5)])
</script>

<span class:plate={!image && glyph!=='ask' && !glyph.startsWith('suite')} style:width="{size}px" style:height="{size}px" aria-hidden="true">
  {#if image}
    <img src={image} alt=""/>
  {:else}
    <Icon name={glyph} size={glyph==='ask'||glyph.startsWith('suite')?size:size*.56}/>
  {/if}
</span>

<style>
  span {flex:none;position:relative;display:grid;place-items:center;color:var(--ink,var(--text))}
  img {position:absolute;top:-12%;left:-14%;width:128%;height:128%;pointer-events:none}
  .plate {border-radius:25%;background:rgb(var(--ink-rgb,var(--line-rgb,255 255 255)) / .09);box-shadow:inset 0 0 0 1px var(--border-control)}
</style>
