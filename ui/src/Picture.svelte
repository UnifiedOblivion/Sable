<script lang="ts">
  /** An app's own icon, or a glyph for what has none. */
  import Icon from './Icon.svelte'
  import SettingIcon from './SettingIcon.svelte'
  import { settings } from './settings'
  let { id, size, glyph = 'app' }: { id: string; size: number; glyph?: string } = $props()
  const s = settings()
  const src = $derived(s.icons[id])
</script>

{#if !src && (glyph === 'folder' || glyph === 'app')}<SettingIcon name={glyph} {size}/>
{:else if !src}<span class="well" style:width="{size}px" style:height="{size}px"><Icon name={glyph} size={size * .55}/></span>
{:else if id.startsWith('suite:')}<img class="suite" {src} alt="" draggable="false" style:width="{size * 1.28}px" style:margin="{-size * .12}px {-size * .14}px {-size * .16}px"/>
{:else}<img {src} alt="" draggable="false" style:width="{size}px" style:height="{size}px"/>{/if}

<style>
  img {display:block;flex:none}
</style>
