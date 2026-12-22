<script lang="ts">
  /** One setting: its name, a line under it, and its control. */
  import type { Snippet } from 'svelte'
  import { settings } from './settings'
  let { id, label, hint = '', off = false, children, name }: {
    id?: string; label: string; hint?: string
    /** Dimmed and out of reach, because another setting makes it moot. */
    off?: boolean
    children?: Snippet
    /** Drawn in place of the label when it needs more than text. */
    name?: Snippet
  } = $props()
  const s = settings()
</script>

<div class="row" id={id ? 's-' + id : undefined} class:found={!!id && s.found === id} class:off inert={off}>
  <div>{#if name}{@render name()}{:else}{label}{/if}{#if hint}<small>{hint}</small>{/if}</div>
  {@render children?.()}
</div>
