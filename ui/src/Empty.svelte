<script lang="ts">
  /** A place with nothing in it yet: what will stand here, and the one thing to do about it. The
   *  picture is the ball of the style in use, unlit. */
  import type { Snippet } from 'svelte'
  import Orb from './Orb.svelte'
  import { settings } from './settings'
  import { sceneFor } from './themes'
  let { label, hint = '', tall = false, children }: {
    label: string; hint?: string
    /** Stands in the middle of a pane of its own, under one another and not side by side. */
    tall?: boolean
    children?: Snippet
  } = $props()
  const s = settings()
  const pale = $derived(s.light)
</script>

<div class="empty" class:tall>
  <span class="ball" aria-hidden="true"><Orb style={s.prefs.interface_style} tone={sceneFor(s.prefs.accent, s.prefs.interface_style)} size={tall ? 88 : 56} {pale} calm/></span>
  <div class="words" role={tall ? 'status' : undefined}><b>{label}</b>{#if hint}<small>{hint}</small>{/if}</div>
  {#if children}<div class="act">{@render children()}</div>{/if}
</div>

<style>
  .empty {display:flex;flex-wrap:wrap;align-items:center;gap:16px;padding:20px var(--row-x,16px)}
  .tall {grid-row:1/-1;flex-direction:column;align-self:center;justify-self:center;max-width:360px;padding:20px;text-align:center}
  .tall .words {flex:none}
  .tall b {font-size:18px;line-height:24px;font-weight:620;letter-spacing:-.02em}
  .tall small {margin-top:8px;font-size:13px;line-height:20px;color:var(--text-2)}
  .ball {flex:none;border-radius:50%;opacity:.86}
  .words {flex:1 1 220px;min-width:0}
  b {display:block;font-size:14px;line-height:20px;font-weight:570}
  small {margin:4px 0 0;font-size:12.5px;line-height:18px;max-width:64ch;text-wrap:pretty;color:var(--text-3)}
  .act {display:flex;flex-wrap:wrap;gap:8px}
</style>
