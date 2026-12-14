<script lang="ts">
  /** Atelier Stage Voice & Assistant page: OpenRouter key status (never secret bytes),
   *  STT & Ask models, web search, SpeechSynthesizer playback, gated insert behavior,
   *  and non-conflicting voice shortcuts. */
  import Switch from './Switch.svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import ShortcutsCard from './ShortcutsCard.svelte'
  import type { HotkeyCapture, HotkeyKey, HotkeyStatus, ImportStatus, Prefs, VoiceStatus } from './shell'

  let {
    prefs,
    voice,
    hotkeyStatus = {},
    capture = null,
    historyImport,
    found,
    onchange,
    onStartCapture,
    onCancelCapture,
    saveKey,
    clearKey,
    importVellum,
    saveDeepgramKey,
    clearDeepgramKey,
    importVellumDeepgram,
    importScreenCutHistory,
    importVellumHistory,
  }: {
    prefs: Prefs
    voice: VoiceStatus
    hotkeyStatus?: Record<string, HotkeyStatus>
    capture?: HotkeyCapture | null
    historyImport?: ImportStatus
    found: string
    onchange: (patch: Partial<Prefs>) => void
    onStartCapture: (action: HotkeyKey) => void
    onCancelCapture: () => void
    saveKey: (key: string) => void
    clearKey: () => void
    importVellum: () => void
    saveDeepgramKey: (key: string) => void
    clearDeepgramKey: () => void
    importVellumDeepgram: () => void
    importScreenCutHistory: () => void
    importVellumHistory: () => void
  } = $props()

  const cleanupStyles: { value: Prefs['voice_cleanup_style']; label: string }[] = [
    { value: 'Raw', label: 'Raw' },
    { value: 'Clean', label: 'Clean' },
    { value: 'Concise', label: 'Concise' },
    { value: 'Email', label: 'Email' },
    { value: 'Code', label: 'Code' },
  ]

  const sttModels: [id: string, name: string, note: string][] = [
    ['cohere/transcribe-2', 'Cohere Transcribe 2', 'Default · fast & accurate'],
    ['mistralai/voxtral-mini-transcribe-3-0', 'Voxtral Mini 3.0', 'Compact multilingual STT'],
    ['openai/whisper-large-v3', 'Whisper Large v3', 'Broad domain vocabulary'],
  ]
  const askModels: [id: string, name: string, note: string][] = [
    ['deepseek/deepseek-v4.1-flash', 'DeepSeek v4.1 Flash', 'Default · low-latency answers'],
    ['google/gemini-2.5-flash', 'Gemini 2.5 Flash', 'Crisp synthesis & web grounding'],
    ['anthropic/claude-sonnet-4', 'Claude Sonnet 4', 'Deep reasoning & editing'],
  ]

  let draft = $state('')
  let dgDraft = $state('')
  const off = $derived(!voice.writable)
  const canSave = $derived(!off && draft.trim().length >= 8)
  const canSaveDg = $derived(!off && dgDraft.trim().length >= 8)

  function submitKey() {
    const k = draft.trim()
    if (!k || off) return
    draft = ''
    saveKey(k)
  }

  function submitDeepgramKey() {
    const k = dgDraft.trim()
    if (!k || off) return
    dgDraft = ''
    saveDeepgramKey(k)
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Enter' && canSave) {
      e.preventDefault()
      submitKey()
    }
  }

  function onDgKeyDown(e: KeyboardEvent) {
    if (e.key === 'Enter' && canSaveDg) {
      e.preventDefault()
      submitDeepgramKey()
    }
  }
</script>

<h2>OpenRouter API key</h2>
<section id="s-voice_key" class:found={found === 'voice_key'}>
  <div class="row">
    <div>
      Credential Manager status
      <small>Stored locally under Windows Credential Manager. Never logged or written to disk JSON.</small>
    </div>
    <span class="pill" class:saved={voice.has_key}>
      <i></i>{voice.has_key ? 'Saved in Credential Manager' : 'Not configured'}
    </span>
  </div>
  <div class="row key-row">
    <input
      type="password"
      autocomplete="off"
      spellcheck="false"
      aria-label="OpenRouter API key"
      placeholder={voice.has_key ? 'Enter a new key to replace the stored one…' : 'Paste OpenRouter API key (sk-or-…)'}
      disabled={off}
      bind:value={draft}
      onkeydown={onKeyDown}
    />
    <button class="primary" disabled={!canSave} onclick={submitKey}>
      <Icon name="check" size={14}/>Save Key
    </button>
    <button class="danger" disabled={off || !voice.has_key} onclick={clearKey}>
      Remove
    </button>
  </div>
  {#if voice.vellum_key_available}
    <div class="row">
      <div>
        Use Vellum's key
        <small>Copy your existing OpenRouter key from Vellum into Sable's own Credential Manager entry.</small>
      </div>
      <button class="add" disabled={off} onclick={importVellum}>
        <Icon name="wave" size={14}/>Use Vellum's key
      </button>
    </div>
  {/if}
  {#if voice.notice}
    <div class="row status" class:err={!voice.notice.ok} role="status">
      <Icon name={voice.notice.ok ? 'check' : 'close'} size={14}/>{voice.notice.message}
    </div>
  {/if}
</section>

<h2>Models<span>Routed over WinHTTP to OpenRouter on demand.</span></h2>
<section id="s-voice_models" class:found={found === 'voice_models'}>
  <div class="row stack">
    <div class="shead">
      <span>Speech-to-text model</span>
      <small>Used for Dictate and voice Ask transcription.</small>
    </div>
    <div class="models" role="radiogroup" aria-label="Speech-to-text model">
      {#each sttModels as [id, name, note]}
        {@const on = prefs.voice_stt_model === id}
        <button role="radio" aria-checked={on} onclick={() => onchange({ voice_stt_model: id })}>
          <span class="mhead"><strong>{name}</strong>{#if on}<Icon name="check" size={14}/>{/if}</span>
          <code>{id}</code>
          <small>{note}</small>
        </button>
      {/each}
    </div>
  </div>
  <div class="row stack">
    <div class="shead">
      <span>Ask assistant model</span>
      <small>Answers spoken questions and saves each reply as a searchable Note.</small>
    </div>
    <div class="models" role="radiogroup" aria-label="Ask assistant model">
      {#each askModels as [id, name, note]}
        {@const on = prefs.voice_ask_model === id}
        <button role="radio" aria-checked={on} onclick={() => onchange({ voice_ask_model: id })}>
          <span class="mhead"><strong>{name}</strong>{#if on}<Icon name="check" size={14}/>{/if}</span>
          <code>{id}</code>
          <small>{note}</small>
        </button>
      {/each}
    </div>
  </div>
</section>

<h2>Assistant &amp; Dictation</h2>
<section>
  <div class="row" id="s-voice_live_preview" class:found={found === 'voice_live_preview'}>
    <div>
      Live dictation preview strip
      <small>Shows a compact dark card beneath the Active Notch with live words, cleanup chip, and caret.</small>
    </div>
    <Switch label="Live dictation preview strip" checked={prefs.voice_live_preview} onchange={v => onchange({ voice_live_preview: v })}/>
  </div>
  <div class="row" id="s-voice_cleanup_style" class:found={found === 'voice_cleanup_style'}>
    <div>
      Dictation cleanup style
      <small>Applies deterministic local tidy offline and structured cleanup prompts on OpenRouter.</small>
    </div>
    <Segmented
      label="Dictation cleanup style"
      value={prefs.voice_cleanup_style}
      options={cleanupStyles}
      onchange={v => onchange({ voice_cleanup_style: v as Prefs['voice_cleanup_style'] })}
    />
  </div>
  <div class="row" id="s-voice_web_search" class:found={found === 'voice_web_search'}>
    <div>
      Web search in Ask
      <small>Adds OpenRouter web grounding and morphs the Notch into the Celestial Meridian Globe while searching.</small>
    </div>
    <Switch label="Web search in Ask" checked={prefs.voice_web_search} onchange={v => onchange({ voice_web_search: v })}/>
  </div>
  <div class="row" id="s-voice_speak_replies" class:found={found === 'voice_speak_replies'}>
    <div>
      Speak replies
      <small>Reads answers aloud via Windows SpeechSynthesizer and drives the Notch FFT visualizer.</small>
    </div>
    <Switch label="Speak replies" checked={prefs.voice_speak_replies} onchange={v => onchange({ voice_speak_replies: v })}/>
  </div>
  <div class="row" id="s-voice_insert_mode" class:found={found === 'voice_insert_mode'}>
    <div>
      Insert behavior
      <small>Re-verifies target window identity before pasting; elevated apps always copy safely.</small>
    </div>
    <Segmented
      label="Insert behavior"
      value={prefs.voice_insert_mode}
      options={[{ value: 'Paste', label: 'Paste into focused app' }, { value: 'CopyOnly', label: 'Copy only' }]}
      onchange={v => onchange({ voice_insert_mode: v as 'Paste' | 'CopyOnly' })}
    />
  </div>
</section>

<ShortcutsCard
  hotkeys={prefs.hotkeys}
  statuses={hotkeyStatus}
  writable={voice.writable}
  {capture}
  mode="voice"
  {found}
  onstart={onStartCapture}
  oncancel={onCancelCapture}
/>

<h2>Deepgram live preview key<span>Optional · stored write-only under Windows Credential Manager.</span></h2>
<section id="s-voice_deepgram" class:found={found === 'voice_deepgram'}>
  <div class="row">
    <div>
      Deepgram status
      <small>Enables optional streaming interim preview words during dictation (deepgram.Sable).</small>
    </div>
    <span class="pill" class:saved={voice.has_deepgram_key}>
      <i></i>{voice.has_deepgram_key ? 'Saved in Credential Manager' : 'Optional · not configured'}
    </span>
  </div>
  <div class="row key-row">
    <input
      type="password"
      autocomplete="off"
      spellcheck="false"
      aria-label="Deepgram API key"
      placeholder={voice.has_deepgram_key ? 'Enter a new Deepgram key to replace…' : 'Paste optional Deepgram API key…'}
      disabled={off}
      bind:value={dgDraft}
      onkeydown={onDgKeyDown}
    />
    <button class="primary" disabled={!canSaveDg} onclick={submitDeepgramKey}>
      <Icon name="check" size={14}/>Save Key
    </button>
    <button class="danger" disabled={off || !voice.has_deepgram_key} onclick={clearDeepgramKey}>
      Remove
    </button>
  </div>
  {#if voice.vellum_deepgram_key_available}
    <div class="row">
      <div>
        Use Vellum's Deepgram key
        <small>Copy your existing Deepgram key from Vellum into Sable's own Credential Manager entry.</small>
      </div>
      <button class="add" disabled={off} onclick={importVellumDeepgram}>
        <Icon name="wave" size={14}/>Use Vellum's Deepgram key
      </button>
    </div>
  {/if}
</section>

<h2>Import standalone history<span>Opt-in &amp; strictly read-only · never modifies standalone folders or reads D:.</span></h2>
<section id="s-standalone_import" class:found={found === 'standalone_import'}>
  <div class="row">
    <div>
      ScreenCut captures
      <small>
        {#if historyImport?.screencut.available}
          {historyImport.screencut.total_entries} captures found · {historyImport.screencut.importable_entries} new to import.
        {:else}
          Reads %LOCALAPPDATA%\ScreenCut\captures on demand without altering source files.
        {/if}
      </small>
    </div>
    <button
      class="add"
      disabled={off || !historyImport?.screencut.available}
      onclick={importScreenCutHistory}
    >
      <Icon name="download" size={14}/>Import ScreenCut
    </button>
  </div>
  <div class="row">
    <div>
      Vellum dictation history
      <small>
        {#if historyImport?.vellum.available}
          {historyImport.vellum.total_entries} entries found · {historyImport.vellum.importable_entries} new to import.
        {:else}
          Opens %APPDATA%\Vellum\history.db strictly read-only via Windows native winsqlite3.dll.
        {/if}
      </small>
    </div>
    <button
      class="add"
      disabled={off || !historyImport?.vellum.available}
      onclick={importVellumHistory}
    >
      <Icon name="download" size={14}/>Import Vellum
    </button>
  </div>
  {#if historyImport?.notice}
    <div class="row status" class:err={!historyImport.notice.ok} role="status">
      <Icon name={historyImport.notice.ok ? 'check' : 'close'} size={14}/>{historyImport.notice.message}
    </div>
  {/if}
</section>

<style>
  .stack {flex-direction:column;align-items:stretch;gap:9px;padding-block:12px}
  .shead {display:flex;align-items:baseline;justify-content:space-between;gap:12px;flex-wrap:wrap}
  .shead small {margin:0}
  .pill {display:inline-flex;align-items:center;gap:8px;padding:5px 11px;border-radius:99px;font-size:12px;font-weight:520;
    color:var(--text-2);background:var(--bg-raised);border:1px solid var(--border-control);white-space:nowrap;
    transition:color 200ms,background-color 200ms,border-color 200ms}
  .pill i {width:7px;height:7px;border-radius:50%;background:var(--text-4);transition:background-color 200ms,box-shadow 200ms}
  .pill.saved {color:var(--text);border-color:var(--live-border);background:var(--live-wash)}
  .pill.saved i {background:var(--live-2);box-shadow:0 0 8px var(--live)}

  .key-row {gap:8px}
  .key-row input {flex:1;min-width:0;height:34px;padding:0 12px;font-size:13px;font-family:var(--face-mono);
    color:var(--text);background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--r-md);
    box-shadow:var(--recess);user-select:text;transition:border-color 150ms,box-shadow 150ms}
  .key-row input:focus {outline:none;border-color:color-mix(in srgb,var(--live) 70%,transparent);
    box-shadow:var(--recess),0 0 0 3px color-mix(in srgb,var(--live) 16%,transparent)}
  .key-row input:disabled {opacity:.45}

  .primary {height:34px;padding:0 13px;font-size:12.5px;font-weight:600;color:var(--text-inv);
    background:linear-gradient(180deg,#ffffff,#dcdce2);border:1px solid #ffffff;border-radius:var(--r-soft);
    box-shadow:var(--lip-pearl)}
  .primary:hover:not(:disabled) {background:#ffffff;color:var(--text-inv)}
  .primary:active:not(:disabled) {background:var(--primary-bg-active);border-color:var(--primary-bg-active)}
  /* With nothing to save the pearl key rests as a quiet outline, so the row never carries a
     greyed slab beside an empty field. */
  .primary:disabled {opacity:1;color:var(--text-3);background:var(--bg-raised);border-color:var(--border-control);box-shadow:var(--bevel-top)}
  .danger {height:34px;padding:0 12px;font-size:12.5px;font-weight:500;color:var(--danger);
    background:var(--bg-raised);border:1px solid var(--border-control);border-radius:var(--r-soft)}
  .danger:hover:not(:disabled) {background:var(--danger-wash);border-color:rgb(var(--danger-rgb) / .45);color:var(--danger)}

  .status.err {color:var(--danger)}

  .models {display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;width:100%}
  .models button {display:flex;flex-direction:column;align-items:flex-start;justify-content:flex-start;gap:4px;
    padding:11px 13px 12px;text-align:left;background:var(--bg-well);border:1px solid var(--border);border-radius:var(--r-md);
    box-shadow:var(--recess);transition:background-color 180ms,border-color 180ms,box-shadow 180ms,transform 180ms var(--ease-out)}
  .models button:hover:not(:disabled) {border-color:var(--border-strong);background:var(--bg-raised)}
  .models button[aria-checked=true] {border-color:var(--live-border);background:linear-gradient(var(--live-wash),transparent),var(--bg-raised);
    box-shadow:inset 0 1px 0 rgb(var(--live-2-rgb) / .16)}
  .mhead {display:flex;align-items:center;justify-content:space-between;width:100%;min-height:16px;gap:6px;font-size:12.5px;line-height:16px;color:var(--text)}
  .mhead strong {font-weight:560;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .mhead :global(svg) {color:var(--live-2);flex:none;animation:tick 260ms var(--ease-tactile)}
  .models code {font:450 10.5px/14px var(--face-mono);color:var(--text-3);max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .models small {margin:2px 0 0;font-size:11.5px;line-height:15px;color:var(--text-3)}
</style>
