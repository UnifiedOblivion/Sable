<script lang="ts">
  /** What has just happened, said where it happened. The region stays in the page while it is
   *  empty, so a screen reader hears what arrives. Trouble is read out at once. The sign and the
   *  words carry the meaning, and colour only agrees with them. */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import SignalLight from './SignalLight.svelte'
  let { tone = 'good', text = '', inset = false, action }: {
    tone?: 'good' | 'bad' | 'busy' | 'plain'; text?: string | null
    /** Between the rows of a section, with a line above it. */
    inset?: boolean
    action?: Snippet
  } = $props()
</script>

<div class="notice {tone}" class:inset class:shown={!!text} role={tone === 'bad' ? 'alert' : 'status'}>
  {#if text}
    {#key text}
      <div class="line">
        <span class="sign" aria-hidden="true">{#if tone === 'busy'}<SignalLight state="Syncing" size={18}/>{:else}<Icon name={tone === 'bad' ? 'alert' : tone === 'good' ? 'check' : 'note'} size={15}/>{/if}</span>
        <span class="text">{text}</span>
        {#if action}<span class="act">{@render action()}</span>{/if}
      </div>
    {/key}
  {/if}
</div>

<style>
  .line {display:flex;align-items:center;gap:12px;min-height:40px;padding:8px var(--row-x,16px);font-size:13px;line-height:20px;color:var(--text-2);animation:arrive var(--dur-panel) var(--ease-out)}
  .inset.shown {border-top:1px solid var(--border-subtle)}
  .sign {display:grid;place-items:center;flex:none;width:20px;height:20px}
  .text {min-width:0;overflow-wrap:anywhere;text-wrap:pretty}
  .act {display:flex;gap:8px;margin-left:auto;flex:none}
  .good .sign {color:var(--live-2)}
  .bad .line {color:var(--text)}
  .bad .sign {color:var(--danger)}
  @keyframes arrive {from {opacity:0;transform:translateY(-4px)}}
  :global(.focus) .line {animation-name:shown}
  @keyframes shown {from {opacity:0}}
  :global(.dither) .good .sign {background:radial-gradient(circle,rgb(var(--live-rgb) / .5) 1px,transparent 1.3px) 0 0 / 4px 4px;border-radius:var(--c-xs)}
</style>
