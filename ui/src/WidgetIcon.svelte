<script lang="ts">
  /** A tool as the shell shows it, for the previews. */
  import ToolTile from './ToolTile.svelte'
  let {name,size=28}:{name:string;size?:number}=$props()
</script>

<ToolTile {name} {size}/>
