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
    prefs.local_stt_engine === 'LocalServer' ? (compact ? 'Server' : 'Local Server') : 'Whisper')
  const styles: Prefs['voice_cleanup_style'][] = ['Clean', 'Concise', 'Email', 'Code', 'Raw']
  const next = $derived(styles[(styles.indexOf(prefs.voice_cleanup_style) + 1) % styles.length])
</script>

<span class="bezel" class:compact class:whisper={local && engine === 'Whisper'} class:server={local && engine === 'Local Server'}>
  <button type="button" disabled={!onchange} title={local ? 'Switch to Cloud' : 'Switch to Local'}
    aria-label={local ? engine + ', switch to Cloud' : 'Cloud, switch to Local'}
    onclick={() => onchange?.({voice_mode:local ? 'Cloud' : 'Local'})}>
    <Optic name={local ? 'onDevice' : 'cloudEngine'} size={compact ? 15 : 17}/>
    {local ? engine : 'Cloud'}
  </button>
  <button type="button" disabled={!onchange} title={'Change cleanup style to ' + next}
    aria-label={prefs.voice_cleanup_style + ', change cleanup style to ' + next}
    onclick={() => onchange?.({voice_cleanup_style: next})}>
    <Optic name="quill" size={compact ? 15 : 17}/>{prefs.voice_cleanup_style}
  </button>
</span>

<style>
  .bezel,.bezel button {display:inline-flex;align-items:center;white-space:nowrap;flex:none;font-size:10.5px;font-weight:600;color:var(--ink,var(--text))}
  .bezel {
    --face:linear-gradient(#393746,#24232e 46%,#181720);
    --rim:linear-gradient(#8a879e,#454257 40%,#232030 76%,#5a516e);
    border:1px solid transparent;border-radius:12px;height:22px;gap:0;
    background:radial-gradient(65px 21px at calc(100% - 34px) 100%,rgb(var(--live-rgb) / .25),transparent) padding-box,
      var(--face) padding-box,var(--rim) border-box;
    box-shadow:0 1px 2px #08071c42,inset 0 .5px 0 #ffffff36;
  }
  :global(.light) .bezel {
    --face:linear-gradient(#fff,#f1f0fa 54%,#e0dfef);
    --rim:linear-gradient(#fff,#b9b7d1 60%,#9c99b7);
    box-shadow:0 1px 2px #08071c21;
  }
  .bezel button {position:relative;gap:3px;justify-content:center;border-radius:11px;width:64px;height:24px;opacity:1}
  .bezel button:first-child {width:59px}
  .bezel.server button:first-child {width:99px}
  .bezel.whisper button:first-child {width:89px}
  .bezel.whisper button:last-child {width:74px}
  .bezel button:disabled {cursor:default}
  .bezel button:enabled:hover {background:rgb(var(--live-rgb) / .2);color:var(--ink,var(--text))}
  .bezel button:enabled:active {transform:scale(.96)}
  .bezel button + button::before {content:'';position:absolute;left:0;width:1px;height:16px;background:linear-gradient(transparent,currentColor,transparent);opacity:.35}
  .bezel.compact button:last-child {width:60px}
  .bezel.compact button {font-size:9.8px}
  .bezel.compact button:first-child {width:70px}
  .bezel :global(svg) {filter:drop-shadow(0 0 4px rgb(var(--live-rgb) / .2))}
</style>
