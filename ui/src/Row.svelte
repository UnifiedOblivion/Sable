<script lang="ts">
  /** One setting: its name, a line under it, and its control. When the setting changes the row
   *  answers with a short mark at the end nearest the control. */
  import type { Snippet } from 'svelte'
  import { settings } from './settings'
  let { id, label, hint = '', off = false, stack = false, children, name }: {
    id?: string; label: string; hint?: string
    /** Dimmed and out of reach, because another setting makes it moot. */
    off?: boolean
    /** The control is wide, so it stands under the name and not beside it. */
    stack?: boolean
    children?: Snippet
    /** Drawn in place of the label when it needs more than text. */
    name?: Snippet
  } = $props()
  const s = settings()
</script>

<div class="row" id={id ? 's-' + id : undefined} class:found={!!id && s.found === id} class:off class:stacked={stack} inert={off}>
  <div>{#if name}{@render name()}{:else}{label}{/if}{#if hint}<small>{hint}</small>{/if}</div>
  {@render children?.()}
</div>

<style>
  .stacked {display:grid;justify-content:stretch;gap:12px}
</style>
