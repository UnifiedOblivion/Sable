<script lang="ts">
  /** A page or a device in Settings, on the tile the shell's tools stand on. The text beside it names it. */
  import ToolTile from './ToolTile.svelte'
  let {name,size=24}:{name:string;size?:number}=$props()
</script>

<span class="setting-symbol"><ToolTile {name} {size} page/></span>

<style>
  /* Focus gives it a smaller box. The tile keeps its size and stays in the middle. */
  .setting-symbol {flex:none;display:grid;place-content:center}
  /* A row is an odd number of pixels tall and a tile an even one. This settles which way it leans. */
  :global(nav) .setting-symbol {margin-bottom:1px}
  .setting-symbol :global(.outline) {color:var(--text-2)}
  :global(nav .current) .setting-symbol :global(.outline) {color:var(--live-2)}
  @media(forced-colors:active) {.setting-symbol :global(.outline) {color:CanvasText}}
</style>
