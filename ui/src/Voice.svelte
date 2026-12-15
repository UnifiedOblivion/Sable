<script lang="ts">
  /** Atelier Stage Voice & Assistant page: OpenRouter key status (never secret bytes),
   *  STT & Ask models, web search, SpeechSynthesizer playback, gated insert behavior,
   *  and non-conflicting voice shortcuts. */
  import Switch from './Switch.svelte'
  import Optic from './Optic.svelte'
  import VoiceControls from './VoiceControls.svelte'
  import {send, whisperAvailable, type VoiceJob, type WhisperModel} from './shell'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import ShortcutsCard from './ShortcutsCard.svelte'
  import type { HotkeyCapture, HotkeyKey, HotkeyStatus, ImportStatus, Prefs, VoiceStatus } from './shell'

  let {
    prefs,
    voice,
    job,
    startJob,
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
    job?: VoiceJob
    startJob: (cmd: string, data: VoiceJob & {model?: WhisperModel}) => void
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

  const models: Record<WhisperModel,string> = {TinyEn:'Tiny.en',BaseEn:'Base.en',SmallEn:'Small.en',LargeV3Turbo:'Large-v3-Turbo'}
  const local = $derived(prefs.voice_mode === 'Local')
  const whisper = $derived(prefs.local_stt_engine === 'Whisper')
  const available = $derived(whisperAvailable(voice, prefs.local_whisper_model))
  const engine = $derived(prefs.local_stt_engine === 'LocalServer' ? prefs.local_stt_model :
    whisper && available ? 'Whisper ' + models[prefs.local_whisper_model] : 'Windows Offline')
  const busy = $derived(!!job && !job.done)
  const context = $derived(prefs.screen_context_mode !== 'Off')
  let app = $state('')
  let error = $state('')
  let replay = $state(0)
  const sample = $derived(({Clean:'OpenRouter, check the', Raw:'um open router check the',
    Email:'Hi Sam, please check the', Concise:'Review the', Code:'OpenRouter calls useEffect in the'})[prefs.voice_cleanup_style])
  function addApp(){
    const exe = app.trim().toLowerCase().replace(/\.exe$/, '').trim()
    if (!exe || exe.includes('..') || /[\\/:*?"<>|]/.test(exe)) { error='Enter an app name, such as notes.exe.';return }
    const names = new Set(prefs.screen_context_excluded_apps)
    names.add(exe)
    onchange({screen_context_excluded_apps:[...names].slice(0,32)})
    app = ''; error = ''
  }
  function serverChange(stt: boolean, field: 'url' | 'model', input: HTMLInputElement) {
    const value = input.value.trim().replace(/\/+$/, '')
    const valid = field === 'url' ? /^https?:\/\/(127\.0\.0\.1|localhost)(:\d{1,5})?(\/[\w./-]*)?$/.test(value) &&
      !value.includes('..') && Number(value.match(/:(\d+)/)?.[1] ?? '1') > 0 && Number(value.match(/:(\d+)/)?.[1] ?? '1') < 65536 : /^[!-~]{1,96}$/.test(value)
    input.setCustomValidity(valid ? '' : field === 'url' ? 'Use a localhost or 127.0.0.1 HTTP(S) address.' : 'Enter a model ID without spaces.')
    if (!valid) { input.reportValidity();return }
    onchange({['local_' + (stt ? 'stt_' : 'llm_') + field]:value})
  }
</script>

{#snippet server(stt: boolean)}
  {@const url = stt ? prefs.local_stt_url : prefs.local_llm_url}
  {@const model = stt ? prefs.local_stt_model : prefs.local_llm_model}
  {@const title = stt ? 'Speech' : 'Assistant'}
  <div class="row stack">
    <div class="shead"><span>{title} server</span><small>{stt ? 'OpenAI-compatible transcription' : 'Ollama · LM Studio · llama.cpp · vLLM'}</small></div>
    <div class="key-row fields">
      <input aria-label={title + ' base URL'} value={url} maxlength="160" spellcheck="false" onchange={e=>serverChange(stt,'url',e.currentTarget)}/>
      <input aria-label={title + ' model'} value={model} maxlength="96" spellcheck="false" onchange={e=>serverChange(stt,'model',e.currentTarget)}/>
      <button class="add" disabled={off || busy} onclick={()=>startJob('voice_probe',{url,stt})}>{busy && job?.stt===stt ? 'Detecting…' : 'Test & Detect Models'}</button>
    </div>
    {#if job?.stt === stt && job.url === url && job.done}
      <div class="fields wrap" class:err={job.error} role="status">
        <small>{job.message}</small>
        {#each job.models ?? [] as id}
          <button class="add" aria-pressed={id===model} onclick={()=>onchange(stt ? {local_stt_model:id} : {local_llm_model:id})}>{id}</button>
        {/each}
      </div>
    {/if}
  </div>
{/snippet}

<h2>Voice engine</h2>
<section id="s-voice_mode" class:found={found==='voice_mode'}>
  <div class="row engine">
    <div class="fields"><Optic name={local ? 'onDevice' : 'cloudEngine'} size={37}/>
      <div><strong>{local ? 'On this PC' : 'OpenRouter'}</strong>
        <small>{local ? 'Microphone audio stays on this PC.' : 'Audio is sent to your selected cloud provider.'}</small>
      </div>
    </div>
    <Segmented label="Voice engine" value={prefs.voice_mode}
      options={[{value:'Cloud',label:'Cloud · OpenRouter'},{value:'Local',label:'Local · On-Device'}]}
      onchange={v=>onchange({voice_mode:v as Prefs['voice_mode']})}/>
  </div>
  <div class="row">
    <span class="engine-name"><Optic name="wave" size={23}/>{local ? engine : sttModels.find(m=>m[0]===prefs.voice_stt_model)?.[1] ?? prefs.voice_stt_model}</span>
    <small>{local ? (prefs.local_llm_mode==='Off' ? 'Local rules · Ask off' : 'Cleanup & Ask · '+prefs.local_llm_model) :
      (voice.has_key ? 'Ask · '+(askModels.find(m=>m[0]===prefs.voice_ask_model)?.[1] ?? prefs.voice_ask_model) : 'OpenRouter key required')}</small>
  </div>
  {#if local}
    <div class="row"><div>Local speech engine<small>Uses Sable’s microphone input.</small></div>
      <Segmented label="Local speech engine" value={prefs.local_stt_engine}
        options={[{value:'Whisper',label:'Whisper'},{value:'WindowsOffline',label:'Windows Offline'},{value:'LocalServer',label:'Local Server'}]}
        onchange={v=>onchange({local_stt_engine:v as Prefs['local_stt_engine']})}/>
    </div>
    {#if prefs.local_stt_engine==='LocalServer'}{@render server(true)}{/if}
  {/if}
</section>

{#if local}
  {#if whisper}
    <h2>Whisper model library<span>Managed downloads · 16 kHz mono</span></h2>
    <section id="s-whisper" class:found={found==='whisper'}>
      {#each voice.library as entry (entry.name)}
        {@const asset = entry.asset}
        {@const model = asset === 'Runtime' ? undefined : asset.Model}
        {@const selected = model === prefs.local_whisper_model}
        {@const downloading = busy && JSON.stringify(job?.asset)===JSON.stringify(asset)}
        <div class="row model-row">
          <div>
            <strong>{model ? models[model] : 'Whisper runtime'}</strong>
            <small>{entry.name} · {Math.ceil(entry.bytes/1048576)} MiB</small>
          </div>
          <div class="fields">
            {#if downloading}
              <progress aria-label="Download progress" max={job?.total ?? 1} value={job?.received ?? 0}></progress>
              <span>{Math.floor((job?.received ?? 0)*100/(job?.total ?? 1))}%</span>
              <button class="add" onclick={()=>send('voice_cancel')}>Cancel</button>
            {:else if entry.installed}
              <span class="installed" class:current={selected || !model}>
                {#if selected}<Optic name="wave" size={20}/>{:else}<Icon name="check" size={14}/>{/if}
                {selected ? 'In use' : model ? 'Installed' : 'Ready'}
              </span>
              {#if model}
                {#if !selected}<button class="add" onclick={()=>onchange({local_whisper_model:model})}>Use</button>{/if}
                <button class="danger" disabled={off || busy} onclick={()=>startJob('voice_delete',{model})}>Delete</button>
              {/if}
            {:else}
              <button class="add" disabled={off || busy} onclick={()=>startJob('voice_install',{asset})}>Download</button>
            {/if}
          </div>
        </div>
      {/each}
      {#if !available}<div class="row"><small>Using Windows Offline until the runtime and {models[prefs.local_whisper_model]} are installed.</small></div>{/if}
      {#if job?.done && job.stt===undefined}<div class="row status" role="status" class:err={job.error}>{job.message}</div>{/if}
    </section>
  {/if}
  <h2>Local AI cleanup &amp; Ask</h2>
  <section id="s-local_llm" class:found={found==='local_llm'}>
    <div class="row"><div>Assistant<small>Connect a local model to ask questions and refine dictation.</small></div>
      <Segmented label="Local AI cleanup and Ask" value={prefs.local_llm_mode}
        options={[{value:'Off',label:'Off · Local Rules'},{value:'LocalServer',label:'Local Server'}]}
        onchange={v=>onchange({local_llm_mode:v as Prefs['local_llm_mode']})}/>
    </div>
    {#if prefs.local_llm_mode==='LocalServer'}{@render server(false)}{/if}
  </section>
{:else}
<h2>OpenRouter API key</h2>
<section id="s-voice_key" class:found={found === 'voice_key'}>
  <div class="row">
    <div>
      Credential Manager status
      <small>Stored in Windows Credential Manager. Kept out of logs and settings files.</small>
    </div>
    {@render credential(voice.has_key, 'Not configured')}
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
<h2>Deepgram live preview key<span>Optional · stored write-only under Windows Credential Manager.</span></h2>
<section id="s-voice_deepgram" class:found={found === 'voice_deepgram'}>
  <div class="row">
    <div>
      Deepgram status
      <small>Stream audio to Deepgram for live words. Without a key, previews use OpenRouter audio chunks.</small>
    </div>
    {@render credential(voice.has_deepgram_key, 'Optional · not configured')}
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
<section>
  <div class="row" id="s-voice_web_search" class:found={found === 'voice_web_search'}>
    <div>
      Web search in Ask
      <small>Adds OpenRouter web grounding and morphs the Notch into the Celestial Meridian Globe while searching.</small>
    </div>
    <Switch label="Web search in Ask" checked={prefs.voice_web_search} onchange={v => onchange({ voice_web_search: v })}/>
  </div>
</section>
{/if}

<h2>Live preview &amp; cleanup</h2>
<section>
  <div class="row" id="s-voice_live_preview" class:found={found === 'voice_live_preview'}>
    <div>
      Live dictation preview strip
      <small>Watch words settle as you speak. Switch engines and styles on the strip.</small>
    </div>
    <Switch label="Live dictation preview strip" checked={prefs.voice_live_preview} onchange={v => onchange({ voice_live_preview: v })}/>
  </div>
  <div class="row" id="s-voice_cleanup_style" class:found={found === 'voice_cleanup_style'}>
    <div>
      Dictation cleanup style
      <small>Change the style to preview how your words will read.</small>
    </div>
    <Segmented
      label="Dictation cleanup style"
      value={prefs.voice_cleanup_style}
      options={cleanupStyles}
      onchange={v => onchange({ voice_cleanup_style: v as Prefs['voice_cleanup_style'] })}
    />
  </div>
  {#if prefs.voice_live_preview}
    <div class="row sample stack">
      <div class="fields wrap">
        <Optic name="wave" size={24}/><strong>Live dictation</strong>
        <VoiceControls {prefs} {onchange} fallback={whisper && !available}/>
      </div>
      <div class="fields">
        {#key replay + prefs.voice_cleanup_style}
          <div class="sentence" class:calm={prefs.reduced_motion}><span>{sample}</span> <em>latest changes</em><i></i></div>
        {/key}
        <button class="add" onclick={()=>replay++}>Replay</button>
      </div>
    </div>
  {/if}
</section>

<h2>Screen context &amp; privacy</h2>
<section id="s-screen_context" class:found={found==='screen_context'}>
  <div class="row">
    <div>Context mode<small>Collected once when you start speaking.</small></div>
    <Segmented label="Context mode" value={prefs.screen_context_mode}
      options={[{value:'Off',label:'Off'},{value:'AppAndTerms',label:'App & Terms'},{value:'FullSnippet',label:'Full Snippet'}]}
      onchange={v=>onchange({screen_context_mode:v as Prefs['screen_context_mode']})}/>
  </div>
  {#if context}
    <div class="row">
      <div>On-device OCR fallback<small>Read text from images and canvas apps using Windows OCR.</small></div>
      <Switch label="On-device OCR fallback" checked={prefs.screen_context_ocr_fallback} onchange={v=>onchange({screen_context_ocr_fallback:v})}/>
    </div>
    <div class="row">
      <div>Smart app style adaptation<small>Keep technical terms, email structure and chat phrasing in Clean.</small></div>
      <Switch label="Smart app style adaptation" checked={prefs.screen_context_auto_style} onchange={v=>onchange({screen_context_auto_style:v})}/>
    </div>
    <div class="row stack">
      <div class="shead"><span>Excluded apps</span><small>{prefs.screen_context_excluded_apps.length} of 32</small></div>
      <div class="fields key-row wrap">
        {#each prefs.screen_context_excluded_apps as name}
          <button class="add" aria-label={'Remove '+name+' from exclusions'} onclick={()=>onchange({screen_context_excluded_apps:prefs.screen_context_excluded_apps.filter(x=>x!==name)})}>{name}<Icon name="close" size={12}/></button>
        {/each}
        <input aria-label="Excluded app name" maxlength="96" placeholder="App name or executable" bind:value={app} onkeydown={e=>{if(e.key==='Enter')addApp()}}/>
        <button class="add" disabled={!app.trim() || prefs.screen_context_excluded_apps.length>=32} onclick={addApp}><Icon name="plus" size={13}/>Add app…</button>
      </div>
      {#if error}<small class="err" role="alert">{error}</small>{/if}
    </div>
  {/if}
  <div class="row privacy">
    <Optic name="guard" size={26}/>
    <div>Password fields, password managers, incognito windows, and Sable are always blocked.
      {#if context}<small>{local ? 'Local engines can use' : 'Cloud Ask and AI cleanup receive'} the app name, terms and up to 200 characters before the cursor{prefs.screen_context_mode==='FullSnippet' ? ', plus up to 1,200 visible characters' : ''}. Screen images stay on your PC.</small>{/if}
    </div>
  </div>
</section>

<h2>Audio &amp; insertion</h2>
<section>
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

{#snippet credential(saved: boolean, empty: string)}
  <span class="pill" class:saved>
    {#if saved}<Optic name="guard" size={18}/>{:else}<Icon name="key" size={13}/>{/if}
    {saved ? 'Saved in Credential Manager' : empty}
  </span>
{/snippet}

<style>
  .stack {flex-direction:column;align-items:stretch;gap:9px;padding-block:12px}
  .fields, .sample, .privacy {display:flex;align-items:center;gap:10px}
  .wrap {flex-wrap:wrap}
  .fields :global(svg),.privacy :global(svg) {flex:none}
  .fields .add {overflow-wrap:anywhere}
  .fields input:first-child {flex:1.7}
  .engine {background:linear-gradient(110deg,var(--live-wash),transparent 70%)}
  .engine strong, .model-row strong {font-weight:560}
  .engine-name,.installed {display:inline-flex;align-items:center;gap:8px;font-weight:560;font-size:13px}
  .installed {font-size:12px;color:var(--text-2);margin-right:5px}
  .installed.current {color:var(--live-pale)}
  .model-row small {font:11px/16px var(--face-mono);margin-top:3px}
  .sample.stack {background:linear-gradient(rgb(var(--live-rgb) / .05),transparent),var(--bg-well);gap:10px;align-items:stretch}
  .sample strong {font-size:12px;font-weight:570;margin-right:auto}
  .sample .fields:first-child {padding-bottom:10px;border-bottom:1px solid var(--border-control);gap:6px}
  .sentence {flex:1;line-height:22px}
  .sentence em {font-style:normal;color:color-mix(in srgb,var(--live-2),var(--text) 40%);opacity:.72}
  .sentence i {display:inline-block;width:2px;height:15px;vertical-align:middle;margin-left:3px;background:var(--live-2);border-radius:2px;box-shadow:0 0 7px var(--live)}
  .sentence span {position:relative;display:inline-block}
  .sentence:not(.calm) span::after {content:'';position:absolute;inset:0 -2px;border-radius:5px;
    background:linear-gradient(108deg,transparent 30%,var(--live-wash) 46%,rgb(var(--live-2-rgb) / .42),transparent 70%) 160% 50% / 250% 100% no-repeat;
    animation:sweep 760ms var(--ease-out) both}
  @keyframes sweep {from{background-position:140% 50%}to{background-position:-40% 50%}}
  .privacy {justify-content:flex-start;font-size:12.5px}
  .err {color:var(--danger)}
  progress {accent-color:var(--live);height:6px;width:100px}
  @media (max-width:870px) {.engine,.fields {flex-wrap:wrap}.models {grid-template-columns:1fr}}
  .shead {display:flex;align-items:baseline;justify-content:space-between;gap:12px;flex-wrap:wrap}
  .shead small {margin:0}
  .pill {display:inline-flex;align-items:center;gap:8px;padding:5px 11px;border-radius:99px;font-size:12px;font-weight:520;
    color:var(--text-2);background:var(--bg-raised);border:1px solid var(--border-control);white-space:nowrap;
    transition:color 200ms,background-color 200ms,border-color 200ms}
  .pill :global(svg) {flex:none}
  .pill.saved {color:var(--text);border-color:var(--live-border);background:var(--live-wash)}
  .pill.saved :global(svg) {color:var(--live-2)}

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
