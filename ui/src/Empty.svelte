<script lang="ts">
  /** A place with nothing in it yet: what will stand here, and the one thing to do about it. The
   *  picture is the ball of the style in use, unlit. */
  import type { Snippet } from 'svelte'
  import Orb from './Orb.svelte'
  import { settings } from './settings'
  import { sceneFor } from './themes'
  let { label, hint = '', small = false, children }: { label: string; hint?: string; small?: boolean; children?: Snippet } = $props()
  const s = settings()
  const pale = $derived(s.light)
</script>

<div class="empty" class:small>
  {#if !small}<span class="ball" aria-hidden="true"><Orb style={s.prefs.interface_style} tone={sceneFor(s.prefs.accent, s.prefs.interface_style)} size={56} {pale} calm/></span>{/if}
  <div class="words"><b>{label}</b>{#if hint}<small>{hint}</small>{/if}</div>
  {#if children}<div class="act">{@render children()}</div>{/if}
</div>

<style>
  .empty {display:flex;flex-wrap:wrap;align-items:center;gap:16px;padding:20px var(--row-x,16px)}
  .small {padding-block:12px}
  .ball {flex:none;border-radius:50%;opacity:.86}
  .words {flex:1 1 220px;min-width:0}
  b {display:block;font-size:14px;line-height:20px;font-weight:570}
  small {margin:4px 0 0;font-size:12.5px;line-height:18px;max-width:64ch;text-wrap:pretty;color:var(--text-3)}
  .act {display:flex;flex-wrap:wrap;gap:8px}
</style>
