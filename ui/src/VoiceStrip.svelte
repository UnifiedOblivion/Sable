<script lang="ts">
  import Optic from './Optic.svelte'
  import VoiceControls from './VoiceControls.svelte'
  import type { Prefs } from './shell'

  const marks = { 'Live dictation': 'wave', 'Voice Ask': 'ask', 'Web Ask': 'web', 'Assistant reply': 'jewel' }
  let { prefs, text, interim, mode = 'Live dictation', active = false, fallback, onchange, replayable = false }: {
    prefs: Prefs
    text: string
    interim: string
    mode?: keyof typeof marks
    active?: boolean
    fallback: boolean
    onchange?: (patch: Partial<Prefs>) => void
    replayable?: boolean
  } = $props()

  let replay = $state(0)
  const words = $derived((text + ' ' + interim).trim().split(/\s+/).filter(Boolean).length)
  const web = $derived(mode === 'Web Ask')
  const blocked = $derived(prefs.screen_context_excluded_apps.some(app =>
    app.toLowerCase().replace(/\.exe$/, '') === (web ? 'chrome' : 'code')))
</script>

<div class="voice-strip">
  <div class="headline">
    <Optic name={marks[mode]} size={24} {active}/>
    <strong>{mode}</strong>
    <VoiceControls {prefs} {fallback} {onchange}/>
  </div>
  <div class="body">
    {#key replay + prefs.voice_cleanup_style}
      <div class="sentence" class:sweep={replayable && !prefs.reduced_motion}><span>{text}</span> <em>{interim}</em><i></i></div>
    {/key}
    {#if replayable}<button class="add" onclick={() => replay++}>Replay</button>{/if}
  </div>
  <div class="metadata">
    {#if prefs.screen_context_mode !== 'Off'}
      <span class:blocked title="Screen context"><Optic name={blocked ? 'guard' : 'focusEye'} size={18}/>
        {blocked ? 'Protected' : web ? 'Chrome' : 'VS Code'}
      </span>
    {/if}
    <span class="count">{words ? words + (words === 1 ? ' word' : ' words') : 'Listening…'}</span>
  </div>
  {#if fallback && prefs.voice_mode === 'Local'}
    <div class="hint">Using Windows Offline. Download Whisper in Settings &gt; Voice.</div>
  {/if}
</div>

<style>
  .voice-strip {--primary:var(--ink,var(--text));--secondary:var(--ink-2,var(--text-2));color:var(--primary);width:100%;text-align:left}
  .headline,.body,.metadata,.metadata span {display:flex;align-items:center}
  .headline {height:34px;gap:6px;margin:0 11px 0 10px;border-bottom:1px solid color-mix(in srgb,var(--primary) 12%,transparent)}
  strong {margin-right:auto;font-size:11.5px;font-weight:600;white-space:nowrap}
  .body {padding:7px 16px;gap:12px}
  .sentence {flex:1;font-size:13px;line-height:19px}
  .sentence em {font-style:normal;color:color-mix(in srgb,var(--live),var(--primary) 65%);opacity:.76}
  .sentence i {display:inline-block;width:2px;height:15px;vertical-align:middle;margin-left:3px;background:var(--live);border-radius:2px;box-shadow:0 0 7px var(--live)}
  .sentence span {position:relative;display:inline-block}
  .sweep span::after {content:'';position:absolute;inset:0 -2px;border-radius:5px;
    background:linear-gradient(108deg,transparent 30%,var(--live-wash) 46%,rgb(var(--live-2-rgb) / .42),transparent 70%) 160% 50% / 250% 100% no-repeat;
    animation:sweep 760ms var(--ease-out) both}
  @keyframes sweep {from{background-position:140% 50%}to{background-position:-40% 50%}}
  .metadata,.hint {margin:0 16px;color:var(--secondary);font-size:10.5px}
  .metadata {height:30px;border-top:1px solid color-mix(in srgb,var(--primary) 7.5%,transparent)}
  .metadata span {gap:5px;font-weight:560}
  .metadata .blocked {color:var(--primary)}
  .metadata .count {margin-left:auto;font:450 10.5px var(--face-mono);font-variant-numeric:tabular-nums}
  .hint {padding-bottom:6px;line-height:12px}
</style>
