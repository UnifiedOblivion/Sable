<script lang="ts">
  import Optic from './Optic.svelte'
  import type { Prefs } from './shell'

  // Mirror the native header. Only the Voice page can change settings.
  let { prefs, compact = false, fallback = false, onchange }: {
    prefs: Prefs
    compact?: boolean
    fallback?: boolean
    onchange?: (patch: Partial<Prefs>) => void
  } = $props()
  const local = $derived(prefs.voice_mode === 'Local')
  const engine = $derived(fallback || prefs.local_stt_engine === 'WindowsOffline' ? 'SAPI' :
    prefs.local_stt_engine === 'LocalServer' ? 'Server' : 'Whisper')
  const styles: Prefs['voice_cleanup_style'][] = ['Clean', 'Concise', 'Email', 'Code', 'Raw']
  const next = $derived(styles[(styles.indexOf(prefs.voice_cleanup_style) + 1) % styles.length])
</script>

{#if !compact && prefs.screen_context_mode !== 'Off'}
  <span class="context"><Optic name="focusEye" size={20}/><span>Context ·</span> VS Code</span>
{/if}
<span class="bezel" class:compact>
  <button type="button" disabled={!onchange} title={local ? 'Switch to Cloud' : 'Switch to Local'}
    onclick={() => onchange?.({voice_mode:local ? 'Cloud' : 'Local'})}>
    <Optic name={local ? 'onDevice' : 'cloudEngine'} size={compact ? 15 : 17}/>
    {local ? (compact ? engine : 'Local · ' + engine) : 'Cloud'}
  </button>
  <button type="button" disabled={!onchange} title={'Change cleanup style to ' + next}
    onclick={() => onchange?.({voice_cleanup_style: next})}>
    <Optic name="quill" size={compact ? 15 : 17}/>{prefs.voice_cleanup_style}
  </button>
</span>

<style>
  .context,.bezel,.bezel button {display:inline-flex;align-items:center;white-space:nowrap;flex:none;font-size:10.5px;font-weight:600;color:var(--ink,var(--text))}
  .context {gap:3px;margin-right:4px}
  .context span {font-size:10px;font-weight:400;color:var(--ink-2,var(--text-2))}
  .bezel {
    --face:linear-gradient(#393746,#24232e 46%,#181720);
    --rim:linear-gradient(#8a879e,#454257 40%,#232030 76%,#5a516e);
    border:1px solid transparent;border-radius:12px;height:23px;
    background:radial-gradient(65px 21px at calc(100% - 34px) 100%,rgb(var(--live-rgb) / .25),transparent) padding-box,
      var(--face) padding-box,var(--rim) border-box;
    box-shadow:0 1px 2px #08071c42,inset 0 .5px 0 #ffffff36;
  }
  :global(.light) .bezel {
    --face:linear-gradient(#fff,#f1f0fa 54%,#e0dfef);
    --rim:linear-gradient(#fff,#b9b7d1 60%,#9c99b7);
    box-shadow:0 1px 2px #08071c21;
  }
  .bezel button {position:relative;gap:3px;justify-content:center;border-radius:11px;min-width:60px;padding:0 7px;height:100%;opacity:1}
  .bezel button:disabled {cursor:default}
  .bezel button:enabled:hover {background:rgb(var(--live-rgb) / .2)}
  .bezel button:enabled:active {transform:scale(.96)}
  .bezel button + button::before {content:'';position:absolute;left:0;width:1px;height:16px;background:linear-gradient(transparent,currentColor,transparent);opacity:.35}
  .compact button {font-size:9.8px;padding:0 5px}
  .bezel :global(svg),.context :global(svg) {filter:drop-shadow(0 0 4px rgb(var(--live-rgb) / .2))}
</style>
