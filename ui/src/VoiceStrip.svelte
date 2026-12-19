<script lang="ts">
  import Optic from './Optic.svelte'
  import type { Prefs } from './shell'

  /** The state has one indicator, beside the avatar; the strip only names the mode. */
  let { prefs, text, interim, mode = 'Live dictation', fallback, replayable = false }: {
    prefs: Prefs
    text: string
    interim: string
    mode?: 'Live dictation' | 'Voice Ask' | 'Web Ask' | 'Assistant reply'
    fallback: boolean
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
    <strong>{mode}</strong>
    {#if mode==='Live dictation'}
      <span class="strip-choice"><Optic name="quill" size={14}/>{prefs.voice_cleanup_style==='Clean'?'Default':prefs.voice_cleanup_style==='Code'?'Coding':prefs.voice_cleanup_style}<svg width="9" height="6" viewBox="0 0 9 6"><path d="m1 1 3.5 3.5L8 1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg></span>
    {:else if mode==='Assistant reply'}
      <span class="strip-choice">Follow up <span>›</span></span>
    {/if}
  </div>
  <div class="body">
    {#key replay + prefs.voice_cleanup_style}
      <div class="sentence" class:sweep={replayable && !prefs.reduced_motion}><span>{text}</span> <em>{interim}</em><i></i></div>
    {/key}
    {#if replayable}<button class="add" onclick={() => replay++}>Replay</button>{/if}
  </div>
  <div class="metadata">
    {#if prefs.screen_context_mode !== 'Off'}
      <span class:blocked title="Screen context">{#if blocked}<Optic name="guard" size={18}/>{/if}
        {blocked ? 'Protected' : web ? 'Chrome' : 'VS Code'}
      </span>
    {/if}
    {#if prefs.show_word_count}<span class="count">{words ? words + (words === 1 ? ' word' : ' words') : 'Listening…'}</span>{/if}
  </div>
  {#if fallback && prefs.voice_mode === 'Local'}
    <div class="hint">Using Windows Offline. Download Whisper in Settings &gt; Voice.</div>
  {/if}
</div>

<style>
  .voice-strip {--primary:var(--ink,var(--text));--secondary:var(--ink-2,var(--text-2));color:var(--primary);width:100%;text-align:left}
  .headline,.body,.metadata,.metadata span {display:flex;align-items:center}
  /* As the native strip: the mode recedes, and one even hairline spans the text column. */
  .headline {height:34px;gap:6px;margin:0 16px;border-bottom:1px solid color-mix(in srgb,var(--primary) 7.5%,transparent)}
  .strip-choice{display:inline-flex;align-items:center;justify-content:center;gap:7px;font-size:11.5px;font-weight:560;color:var(--secondary);min-width:106px;height:22px;border-radius:var(--p22,6px);background:color-mix(in srgb,var(--primary) 5%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--primary) 12%,transparent)}
  .strip-choice span {font-size:15px;line-height:1}
  strong {margin-right:auto;font-size:11.5px;font-weight:560;white-space:nowrap;color:color-mix(in srgb,var(--primary) 86%,transparent)}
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
