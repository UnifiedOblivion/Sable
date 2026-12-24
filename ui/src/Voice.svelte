<script lang="ts">
  /** Atelier Stage Voice & Assistant page: OpenRouter key status (never secret bytes),
   *  STT & Ask models, web search, SpeechSynthesizer playback, gated insert behavior,
   *  and non-conflicting voice shortcuts. */
  import Slider from './Slider.svelte'
  import Switch from './Switch.svelte'
  import Optic from './Optic.svelte'
  import SignalLight from './SignalLight.svelte'
  import Speech from './Speech.svelte'
  import Phrases from './Phrases.svelte'
  import ModelPicker from './ModelPicker.svelte'
  import Writing from './Writing.svelte'
  import {send, whisperAvailable, type VoiceJob, type WhisperModel} from './shell'
  import Segmented from './Segmented.svelte'
  import Notice from './Notice.svelte'
  import Progress from './Progress.svelte'
  import Icon from './Icon.svelte'
  import ShortcutsCard from './ShortcutsCard.svelte'
  import type { HotkeyCapture, HotkeyKey, HotkeyStatus, ImportStatus, Prefs, VoiceStatus } from './shell'

  let {
    prefs,icons,
    voice,
    job,
    startJob,
    hotkeyStatus = {},
    capture = null,
    historyImport,
    chapter, jump,
    found,
    onchange,
    onStartCapture,
    onCancelCapture,
    onRestoreShortcut,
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
    icons:Record<string,string>
    voice: VoiceStatus
    job?: VoiceJob
    startJob: (cmd: string, data: VoiceJob & {model?: WhisperModel}) => void
    hotkeyStatus?: Record<string, HotkeyStatus>
    capture?: HotkeyCapture | null
    historyImport?: ImportStatus
    chapter: string
    jump: (id:string)=>void
    found: string
    onchange: (patch: Partial<Prefs>) => void
    onStartCapture: (action: HotkeyKey) => void
    onCancelCapture: () => void
    onRestoreShortcut?: (action: HotkeyKey) => void
    saveKey: (key: string) => void
    clearKey: () => void
    importVellum: () => void
    saveDeepgramKey: (key: string) => void
    clearDeepgramKey: () => void
    importVellumDeepgram: () => void
    importScreenCutHistory: () => void
    importVellumHistory: () => void
  } = $props()

  const sttModels: [id: string, name: string, note: string][] = [
    ['microsoft/mai-transcribe-2.5', 'MAI-Transcribe 2.5', 'Default · $0.10/hr in Dec 2026'],
    ['elevenlabs/scribe-v3', 'ElevenLabs Scribe v3', '$0.20/hr in Dec 2026, $0.25 with names'],
    ['mistralai/voxtral-small-transcribe-3-1', 'Voxtral Small Transcribe 3.1', 'Close to the best in 25 languages · $0.24/hr in Dec 2026'],
    ['cohere/transcribe-2', 'Cohere Transcribe 2', 'Good with code, takes no names · $0.09/hr in Dec 2026'],
  ]
  const deepseek = 'deepseek/deepseek-v4.1-flash-1214'
  // Ask, pictures and cleanup each want something else of a model, so each has a list of its own.
  const askModels: [id: string, name: string, note: string][] = [
    [deepseek, 'DeepSeek V4.1 Flash · 1214', 'Default · Fast responses'],
    ['anthropic/claude-haiku-5.5', 'Claude Haiku 5.5', 'Says more often when it does not know'],
    ['google/gemini-helium', 'Gemini Helium', 'Knows more, starts later and costs more'],
    ['openai/gpt-6.2-sol', 'GPT-6.2 Sol', 'Complex questions'],
  ]
  const visionModels: [id: string, name: string, note: string][] = [
    [deepseek, 'DeepSeek V4.1 Flash · 1214', 'Default'],
    ['openai/gpt-6.1-terra', 'GPT-6.1 Terra', 'Documents and tables'],
    ['openai/gpt-6.2-sol', 'GPT-6.2 Sol', 'Most exact with documents, starts later'],
    ['google/gemini-helium', 'Gemini Helium', ''],
  ]
  const cleanupModels: [id: string, name: string, note: string][] = [
    ['', 'Same as Ask', ''],
    ['google/gemma-4-31b-it', 'Gemma 4 31B', 'Best in a test of real dictations'],
    ['anthropic/claude-haiku-5.5', 'Claude Haiku 5.5', ''],
  ]
  // The research model runs the searches, weighs the sources and writes the report.
  const researchModels: [id: string, name: string, note: string][] = [
    ['google/gemini-4-hydrogen', 'Gemini 4 Hydrogen', 'Default'],
    ['google/gemini-helium', 'Gemini Helium', ''],
    ['google/gemini-4-neon', 'Gemini 4 Neon', 'Best, and the most expensive'],
    ['openai/gpt-6.2-sol', 'GPT-6.2 Sol', ''],
    [deepseek, 'DeepSeek V4.1 Flash · 1214', 'Lowest cost'],
  ]
  // No longer offered. Whoever chose one keeps it, and sees it by its name.
  const former: Record<string, string> = {
    'elevenlabs/scribe-v2': 'ElevenLabs Scribe v2',
    'mistralai/voxtral-small-transcribe-3-0': 'Voxtral Small Transcribe 3',
    'anthropic/claude-sonnet-5.5': 'Claude Sonnet 5.5',
  }
  const names: Record<string, string> = {...former,
    ...Object.fromEntries([...sttModels, ...askModels, ...visionModels, ...cleanupModels, ...researchModels].map(([id, name]) => [id, name]))}
  // Models for Ollama that answer well on an ordinary PC.
  const pcModels: [id: string, note: string][] = [
    ['qwen3.5:4b', 'Default'], ['qwen3.5:9b', 'Better, for a PC with 16 GB of memory'], ['gemma4:e4b', 'Quickest'],
  ]

  const opened = $state<Record<string, boolean>>({})
  $effect.pre(() => { opened[chapter] = true })
  let draft = $state('')
  let dgDraft = $state('')
  const off = $derived(!voice.writable)
  const local = $derived(prefs.voice_mode === 'Local')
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

  const models: Record<WhisperModel,string> = {TinyEn:'Whisper Tiny.en',BaseEn:'Whisper Base.en',SmallEn:'Whisper Small.en',LargeV3Turbo:'Whisper Large-v3-Turbo',ParakeetV3:'Parakeet v3'}
  const about: Partial<Record<WhisperModel,string>> = {
    BaseEn:'Small. English, and it takes your word list.',
    ParakeetV3:'Recommended. 25 languages, and no word list. By NVIDIA, licensed CC BY 4.0.',
    LargeV3Turbo:'Most languages, and it takes your word list. Slow without a graphics card.'}
  // Tiny and Small are behind Parakeet at everything. They stay for whoever has them.
  const library = $derived(voice.library.filter(e => e.asset === 'Runtime' || e.installed ||
    e.asset.Model === prefs.local_whisper_model || !['TinyEn','SmallEn'].includes(e.asset.Model)))
  const whisper = $derived(prefs.local_stt_engine === 'Whisper')
  const available = $derived(whisperAvailable(voice, prefs.local_whisper_model))
  const engine = $derived(prefs.local_stt_engine === 'LocalServer' ? prefs.local_stt_model :
    whisper && available ? models[prefs.local_whisper_model] : 'Windows Offline')
  const busy = $derived(!!job && !job.done)
  const context = $derived(prefs.screen_context_mode !== 'Off')
  let app = $state('')
  let error = $state('')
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
    <div class="shead"><span>{title} server</span><small>{stt ? 'OpenAI-compatible transcription' : 'Ollama, LM Studio, llama.cpp or vLLM'}</small></div>
    <div class="key-row fields">
      <input aria-label={title + ' base URL'} value={url} maxlength="160" spellcheck="false" onchange={e=>serverChange(stt,'url',e.currentTarget)}/>
      <input aria-label={title + ' model'} value={model} maxlength="96" spellcheck="false" onchange={e=>serverChange(stt,'model',e.currentTarget)}/>
      <button class="add" disabled={off || busy} onclick={()=>startJob('voice_probe',{url,stt})}>{busy && job?.stt===stt ? 'Detecting…' : 'Test & Detect Models'}</button>
    </div>
    {#if !stt}
      <div class="fields wrap">
        <small>Good on a PC</small>
        {#each pcModels as [id,note]}
          <button class="add" title={note} aria-pressed={id===model} onclick={()=>onchange({local_llm_model:id})}>{id}</button>
        {/each}
      </div>
    {/if}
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

<!-- A chapter is built when it is first opened, then kept: draft credentials, unsaved dictionary
     entries and open model pickers stay in memory while navigating within Voice. -->
{#if opened.Models}<div hidden={chapter!=='Models'} class="voice-section">
<h2>Voice engine</h2>
<section id="s-voice_mode" class:found={found==='voice_mode'}>
  <div class="row engine">
    <div class="fields"><Optic name={local ? 'onDevice' : 'cloudEngine'} size={37}/>
      <div><strong>{local ? 'On this PC' : 'OpenRouter'}</strong>
        <small>{local ? 'Microphone audio stays on this PC.' : 'Audio is sent to your selected cloud provider.'}</small>
      </div>
    </div>
    <Segmented label="Voice engine" value={prefs.voice_mode}
      options={[{value:'Cloud',label:'Cloud'},{value:'Local',label:'Local'}]}
      onchange={v=>onchange({voice_mode:v as Prefs['voice_mode']})}/>
  </div>
  <div class="row">
    <span class="engine-name"><Optic name="wave" size={23}/>{local ? engine : names[prefs.voice_stt_model] ?? prefs.voice_stt_model}</span>
    <small class="assistant">
      {#if local && prefs.local_llm_mode === 'Off'}
        Local rules only <b>Ask off</b>
      {:else if local}
        Cleanup &amp; Ask <b>{prefs.local_llm_model}</b>
      {:else if voice.has_key}
        Ask <b>{names[prefs.voice_ask_model] ?? prefs.voice_ask_model}</b>
      {:else}
        OpenRouter key required
      {/if}
    </small>
  </div>
  {#if local}
    <div class="row"><div>Local speech engine<small>Uses Sable’s microphone input.</small></div>
      <Segmented label="Local speech engine" value={prefs.local_stt_engine}
        options={[{value:'Whisper',label:'Whisper & Parakeet'},{value:'WindowsOffline',label:'Windows Offline'},{value:'LocalServer',label:'Local Server'}]}
        onchange={v=>onchange({local_stt_engine:v as Prefs['local_stt_engine']})}/>
    </div>
    {#if prefs.local_stt_engine==='LocalServer'}{@render server(true)}{/if}
  {/if}
</section>

{#if local}
  {#if whisper}
    <h2>Speech model library<span>Downloads for 16 kHz mono audio</span></h2>
    <section id="s-whisper" class:found={found==='whisper'}>
      {#each library as entry (entry.name)}
        {@const asset = entry.asset}
        {@const model = asset === 'Runtime' ? undefined : asset.Model}
        {@const selected = model === prefs.local_whisper_model}
        {@const downloading = busy && JSON.stringify(job?.asset)===JSON.stringify(asset)}
        <div class="row model-row">
          <div>
            <strong>{model ? models[model] : 'Speech runtime'}</strong>
            <small>{entry.name}<span>{Math.ceil(entry.bytes/1048576)} MiB</span></small>
            {#if model && about[model]}<small>{about[model]}</small>{/if}
          </div>
          <div class="fields">
            {#if downloading}
              <SignalLight state="Syncing"/>
              <div class="coming"><Progress label="Download progress" max={job?.total ?? 1} value={job?.received ?? 0}/></div>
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
      <Notice text={job?.done && !job.kind && job.stt===undefined ? job.message : ''} tone={job?.error ? 'bad' : 'good'} inset/>
    </section>
  {/if}
  <h2>Local AI cleanup &amp; Ask</h2>
  <section id="s-local_llm" class:found={found==='local_llm'}>
    <div class="row"><div>Assistant<small>Connect a local model to ask questions and refine dictation.</small></div>
      <Segmented label="Local AI cleanup and Ask" value={prefs.local_llm_mode}
        options={[{value:'Off',label:'Off',hint:'Use local cleanup rules only'},{value:'LocalServer',label:'Local Server'}]}
        onchange={v=>onchange({local_llm_mode:v as Prefs['local_llm_mode']})}/>
    </div>
    {#if prefs.local_llm_mode==='LocalServer'}{@render server(false)}{/if}
  </section>
{/if}
{#if !local || prefs.speech_provider==='OpenRouter'}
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
  <Notice text={voice.notice?.message} tone={voice.notice?.ok ? 'good' : 'bad'} inset/>
</section>

{/if}
{#if !local}
<h2>OpenRouter models<span>Search the catalog or enter a new ID.</span></h2>
<section id="s-voice_models" class:found={found === 'voice_models'}>
  <ModelPicker label="Transcription" kind="transcription" value={prefs.voice_stt_model} presets={sttModels} {names}
    {job} {off} {startJob} onpick={id=>onchange({voice_stt_model:id})}/>
  <ModelPicker label="Ask" kind="text" value={prefs.voice_ask_model} presets={askModels} {names}
    {job} {off} {startJob} onpick={id=>onchange({voice_ask_model:id})}/>
  <ModelPicker label="Research" kind="text" value={prefs.voice_research_model} presets={researchModels} {names}
    {job} {off} {startJob} onpick={id=>onchange({voice_research_model:id})}/>
  <ModelPicker label="Ask about image" kind="vision" value={prefs.voice_vision_model} presets={visionModels} {names}
    {job} {off} {startJob} onpick={id=>onchange({voice_vision_model:id})}/>
  <ModelPicker label="Cleanup & Edit" kind="text" value={prefs.voice_cleanup_model} presets={cleanupModels} {names}
    {job} {off} {startJob} onpick={id=>onchange({voice_cleanup_model:id})}/>
</section>
<section>
  <div class="row" id="s-voice_send_names" class:found={found==='voice_send_names'}>
    <div>Names for transcription<small>Send up to 40 names with each recording, so they are spelled right: words from your dictionary, apps on this PC and playlists. They go to OpenRouter and the host of the model. A person's name goes along only if it is in your dictionary. Contacts, window titles and names with a longer number stay on this PC.</small></div>
    <Switch label="Send names with a recording" checked={prefs.voice_send_names} onchange={v=>onchange({voice_send_names:v})}/>
  </div>
  <div class="row" id="s-voice_live_router" class:found={found==='voice_live_router'}>
    <div>Live words over OpenRouter<small>Show words while you speak without a Deepgram key, by ElevenLabs Scribe v3 Live. It hears the recording as well as the model above and costs $0.22/hr in Dec 2026 on top. OpenRouter holds 50 cents of your balance until you stop. A Deepgram key goes first.</small></div>
    <Switch label="Live words over OpenRouter" checked={prefs.voice_live_router} onchange={v=>onchange({voice_live_router:v})}/>
  </div>
</section>
<h2>Deepgram live preview key<span>Optional key stored in Windows Credential Manager.</span></h2>
<section id="s-voice_deepgram" class:found={found === 'voice_deepgram'}>
  <div class="row">
    <div>
      Deepgram status
      <small>Stream audio to Deepgram for live words. Without a key, previews use OpenRouter audio chunks.</small>
    </div>
    {@render credential(voice.has_deepgram_key, 'Not configured')}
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
  <div class="row" id="s-voice_web_access" class:found={found === 'voice_web_access'}>
    <div>
      Web search and research
      <small>
        {#if prefs.voice_web_access === 'Automatic'}
          Ask searches when a question needs current or outside facts, and starts a research report when you ask for one or the question needs sources weighed. Say “stop the research” to cancel a report.
        {:else if prefs.voice_web_access === 'WhenAsked'}
          Start with “search the web” or “look up” for a quick answer, or “research” or “look into” for a report. Other questions get a direct answer.
        {:else}
          Ask answers from the model alone. <b>Ask with Web Search</b> in the menu still searches.
        {/if}
        Only the question goes to the search: saved memories, screen data and connected tools stay out. OpenRouter bills each search, and a report runs several.
      </small>
    </div>
    <Segmented label="Web search and research" value={prefs.voice_web_access}
      onchange={v => onchange({ voice_web_access: v })}
      options={[
        {value:'Automatic',label:'Automatic',desc:'Ask decides when a question needs the web.'},
        {value:'WhenAsked',label:'When asked',desc:'Only when you say search, look up or research.'},
        {value:'Off',label:'Off',desc:'No web search or research from the Ask shortcut.'},
      ]}/>
  </div>
</section>
{/if}

</div>{/if}
{#if opened.Transcript}<div hidden={chapter!=='Transcript'} class="voice-section">
<h2>Live transcript</h2>
<section>
  <div class="row" id="s-voice_live_preview" class:found={found === 'voice_live_preview'}>
    <div>
      Live transcript
      <small>Scroll up to review earlier lines. Scroll to the end to follow new words.</small>
    </div>
    <Switch label="Live transcript" checked={prefs.voice_live_preview} onchange={v => onchange({ voice_live_preview: v })}/>
  </div>
  <div class="row" id="s-dictation_gesture" class:found={found==='dictation_gesture'}>
    <div>Hands-free dictation<small>Hold to speak. Tap again when locked to finish.</small></div>
    <Segmented label="Hands-free activation" value={prefs.dictation_gesture}
      options={[{value:'DoubleTap',label:'Double tap'},{value:'SingleTap',label:'Single tap'},{value:'Hold',label:'Hold only'}]}
      onchange={v=>onchange({dictation_gesture:v as Prefs['dictation_gesture']})}/>
  </div>
  <div class="row" id="s-waveform_gain" class:found={found==='waveform_gain'}>
    <div>Waveform response<small>Changes the motion without changing microphone volume.</small></div>
    <div class="range"><Slider label="Waveform response" value={prefs.waveform_gain} min={40} max={220} step={5} format={n=>n+'%'} onchange={v=>onchange({waveform_gain:v})}/><output>{prefs.waveform_gain}%</output></div>
  </div>
  <div class="row" id="s-transcript_lines" class:found={found==='transcript_lines'}>
    <div>Transcript height<small>Choose how much stays in view before scrolling.</small></div>
    <Segmented label="Transcript height" value={String(prefs.transcript_lines)} options={[2,3,4].map(n=>({value:String(n),label:n+' lines'}))} onchange={v=>onchange({transcript_lines:Number(v)})}/>
  </div>
  <div class="row">Show word count<Switch label="Show word count" checked={prefs.show_word_count} onchange={v=>onchange({show_word_count:v})}/></div>
  <div class="row" id="s-smooth_pauses" class:found={found==='smooth_pauses'}>
    <div>Allow longer pauses<small>Give Deepgram more time between phrases. During cleanup, reconnect unfinished thoughts across pauses and keep explicit line breaks.</small></div>
    <Switch label="Allow longer pauses" checked={prefs.smooth_pauses} onchange={v=>onchange({smooth_pauses:v})}/>
  </div>
  {#if prefs.voice_mode==='Cloud'}
    <div class="row" id="s-deepgram_terms" class:found={found==='deepgram_terms'}>
      <div>Recognition hints<small>Send up to 24 dictionary entries and visible terms to Deepgram for live transcription. Screen exclusions still apply. Snippet rules stay local.</small></div>
      <Switch label="Share recognition hints with Deepgram" checked={prefs.deepgram_terms} onchange={v=>onchange({deepgram_terms:v})}/>
    </div>
  {/if}
</section>

</div>{/if}
{#if opened.Writing}<div hidden={chapter!=='Writing'} class="voice-section">
<Writing active={chapter==='Writing'} {icons} suggestions={voice.suggestions??{}} {prefs} {onchange} {found} apps={voice.writing_apps ?? {}} fallback={whisper && !available}/>
</div>{/if}
{#if opened.Dictionary}<div hidden={chapter!=='Dictionary'} class="voice-section">
<Phrases {prefs} {onchange} {found} groups={voice.word_groups}/>
</div>{/if}
{#if opened.Editing}<div hidden={chapter!=='Editing'} class="voice-section">
<h2>Voice editing</h2>
<section id="s-review_edits" class:found={found==='review_edits'}>
  <div class="row">
    <div>Review before replacing<small>{prefs.voice_insert_mode==='CopyOnly'?'Copy only is on. Revisions go to the clipboard.':prefs.review_edits?'Compare underlined changes with the original, then apply, copy or cancel.':'Replace immediately if the same text is still selected.'}</small></div>
    <Switch label="Review before replacing" checked={prefs.review_edits} onchange={v=>onchange({review_edits:v})}/>
  </div>
  <div class="row lead">
    <Optic name="quill" size={24}/>
    <div>Edit selection<small>{context?'Select text, use the Edit shortcut and say “Make this more concise.”':'Turn on screen context below to read selected text.'}</small></div>
    <button class="add" onclick={()=>jump(context?'voice_shortcuts':'screen_context')}>{context?'Shortcuts':'Screen context'}<Icon name="external" size={13}/></button>
  </div>
  <div class="row lead">
    <Icon name="copy" size={24}/>
    <div>Edit clipboard<small>Copy text, choose “Edit clipboard” in Sable Search and speak. Press the checkmark to copy the revision back. Applies to plain text up to 8,000 characters.</small></div>
  </div>
  <div class="row status"><Icon name="lock" size={15}/>{local ? 'Edit requires a local language server.' : 'Cloud Edit sends the chosen text and your instruction to the cleanup model.'}</div>
</section>
<h2>Insertion</h2>
<section>
  {#if prefs.voice_insert_mode==='Paste'}
    <div class="row" id="s-follow_focus" class:found={found==='follow_focus'}>
      <div>Follow focus while dictating<small>Use the text field you’re in when you finish. Edits always stay with the original selection.</small></div>
      <Switch label="Follow focus while dictating" checked={prefs.follow_focus} onchange={v=>onchange({follow_focus:v})}/>
    </div>
  {/if}
  <div class="row" id="s-voice_insert_mode" class:found={found === 'voice_insert_mode'}>
    <div>
      Insert behavior
      <small>If the window changes after submission, Sable keeps the text on the clipboard.</small>
    </div>
    <Segmented
      label="Insert behavior"
      value={prefs.voice_insert_mode}
      options={[{ value: 'Paste', label: 'Paste into focused app' }, { value: 'CopyOnly', label: 'Copy only' }]}
      onchange={v => onchange({ voice_insert_mode: v as 'Paste' | 'CopyOnly' })}
    />
  </div>
</section>

</div>{/if}
{#if opened.Context}<div hidden={chapter!=='Context'} class="voice-section">
<h2>Circle a reference<span>One question or dictation at a time</span></h2>
<section id="s-circle" class:found={found==='circle'}>
  <div class="row reference">
    <svg aria-hidden="true" viewBox="0 0 114 74" width="114" height="74" fill="none">
      <g stroke="currentColor" stroke-linecap="round" stroke-width="3" opacity=".24">
        <path d="M11 11h40m6 0h32M11 23h6m11 0h23m7 0h24m9 0h10M11 36h12m9 0h16m7 0h30m6 0h6M11 49h16m7 0h37m7 0h18M11 62h55"/>
      </g>
      <rect x="30" y="32" width="57" height="8" rx="3" fill="currentColor" opacity=".72"/>
      <path class="trace" pathLength="1" d="M86 20C55 8 14 19 19 39S97 66 97 35Q97 23 79 18" stroke="currentColor" stroke-linecap="round" stroke-width="2.2" fill="var(--live-wash)"/>
      <path d="m87 17 6 21 4-7 7 7 3-3-7-7 7-4Z" stroke="var(--bg-raised)" stroke-linejoin="round" stroke-width="1.8" fill="var(--text)"/>
    </svg>
    <div>Move in a loop or drag a box
      <small>Use the shortcut or search for “Circle a reference”. No click is needed for a loop. Choose an action, speak, then press the checkmark. Esc cancels.</small>
    </div>
    <button class="add" title="Change shortcut" onclick={()=>jump('voice_shortcuts')}>{hotkeyStatus.circle?.active || prefs.hotkeys.circle}<Icon name="external" size={13}/></button>
  </div>
  <div class="row" id="s-circle_while_dictating" class:found={found==='circle_while_dictating'}><div>Circle during dictation<small>Click Circle while speaking. Sable keeps listening hands-free. Choose Ask about image to use this take as a question, or Dictate for local spelling hints.</small></div>
  <Switch label="Circle during dictation" checked={prefs.circle_while_dictating} onchange={v=>onchange({circle_while_dictating:v})}/></div>
  <div class="row lead"><kbd>A</kbd><div>Ask about image<small>{local ? 'Your local server needs a model that accepts images.' : 'Only this crop goes to the selected OpenRouter vision model when you submit. Usage charges apply.'} Web search and connectors stay off.</small></div></div>
  <div class="row lead"><kbd>D</kbd><div>Dictate<small>Windows reads the area on this PC for spelling hints. The image and list of hints stay here. Your usual audio and writing settings apply.</small></div></div>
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
      <div>Smart app style adaptation<small>Keep technical terms, email structure and chat phrasing in Default.</small></div>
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
    <div>Automatic context skips password fields, password managers, incognito windows and Sable.
      {#if context}<small>{local ? 'Local engines can use' : 'Cloud Ask and AI cleanup receive'} the app name, terms and up to 200 characters before the cursor{prefs.screen_context_mode==='FullSnippet' ? ', plus up to 1,200 visible characters' : ''}. {local ? 'Edit uses the selected text on this PC.' : 'Edit sends the selected text and your instruction to the cleanup model.'} Automatic context never uploads screen images.</small>{/if}
    </div>
  </div>
</section>

</div>{/if}
{#if opened.Audio}<div hidden={chapter!=='Audio'} class="voice-section">
<Speech {prefs} {voice} {job} {startJob} {found} {onchange}/>
</div>{/if}
{#if opened.Shortcuts}<div hidden={chapter!=='Shortcuts'} class="voice-section">
<ShortcutsCard
  hotkeys={prefs.hotkeys}
  statuses={hotkeyStatus}
  writable={voice.writable}
  {capture}
  mode="voice"
  {found}
  onstart={onStartCapture}
  oncancel={onCancelCapture}
  onrestore={onRestoreShortcut}
/>
<h2>Import standalone history<span>Optional read-only import. Sable leaves source folders unchanged and skips drive D.</span></h2>
<section id="s-standalone_import" class:found={found === 'standalone_import'}>
  <div class="row">
    <div>
      ScreenCut captures
      <small>
        {#if historyImport?.screencut.available}
          {historyImport.screencut.importable_entries} new out of {historyImport.screencut.total_entries} captures.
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
          {historyImport.vellum.importable_entries} new out of {historyImport.vellum.total_entries} entries.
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
  <Notice text={historyImport?.notice?.message} tone={historyImport?.notice?.ok ? 'good' : 'bad'} inset/>
</section>
</div>{/if}

{#snippet credential(saved: boolean, empty: string)}
  <span class="pill" class:saved>
    {#if saved}<Optic name="guard" size={18}/>{:else}<Icon name="key" size={13}/>{/if}
    {saved ? 'Saved in Credential Manager' : empty}
  </span>
{/snippet}

<style>
  .reference {background:linear-gradient(100deg,var(--live-wash),transparent 48%);padding-block:16px;gap:16px}
  .reference svg {color:var(--live);flex:none}
  .reference button {flex:none}
  #s-circle kbd {min-width:25px;padding:4px 6px;text-align:center}
  .trace {stroke-dasharray:1;animation:draw-loop 1s cubic-bezier(.18,.6,.24,1) both}
  .reference:hover .trace {animation-name:draw-again}
  @keyframes draw-loop {from{stroke-dashoffset:1;fill:transparent}}
  @keyframes draw-again {from{stroke-dashoffset:1;fill:transparent}}
  @media (max-width:830px) {.reference svg{width:70px}.reference{gap:10px}}
  .stack {flex-direction:column;align-items:stretch;gap:9px;padding-block:12px}
  .fields, .privacy {display:flex;align-items:center;gap:10px}
  .wrap {flex-wrap:wrap}
  .fields :global(svg),.privacy :global(svg) {flex:none}
  .fields .add {overflow-wrap:anywhere}
  .fields input:first-child {flex:1.7}
  .engine {background:linear-gradient(110deg,var(--live-wash),transparent 70%)}
  .engine strong, .model-row strong {font-weight:560}
  .engine-name,.installed {display:inline-flex;align-items:center;gap:8px;font-weight:560;font-size:13px}
  .engine-name,.assistant {min-width:0;overflow-wrap:anywhere}
  .assistant {margin:0;text-align:right}
  .assistant b {margin-left:8px;color:var(--text);font-weight:540}
  .installed {font-size:12px;color:var(--text-2);margin-right:5px}
  .installed.current {color:var(--live-pale)}
  .model-row small {font:11px/16px var(--face-mono);margin-top:3px}
  .model-row small span {margin-left:10px;padding-left:10px;border-left:1px solid var(--border-control);white-space:nowrap}
  .privacy {justify-content:flex-start;font-size:12.5px}
  .err {color:var(--danger)}
  .coming {width:112px}
  @media (max-width:870px) {.engine,.fields {flex-wrap:wrap}}
  .shead {display:flex;align-items:baseline;justify-content:space-between;gap:12px;flex-wrap:wrap}
  .shead small {margin:0}
  .pill {display:inline-flex;align-items:center;gap:8px;padding:5px 11px;border-radius:var(--c-sm,6.5px);font-size:12px;font-weight:520;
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

  .primary {height:34px;border:1px solid transparent}
  /* With nothing to save the pearl key rests as a quiet outline, so the row never carries a
     greyed slab beside an empty field. */
  .primary:disabled {opacity:1;color:var(--text-3);background:var(--bg-raised);border-color:var(--border-control);box-shadow:var(--bevel-top)}
  .danger {height:34px;padding:0 12px;font-size:12.5px;font-weight:500;color:var(--danger);
    background:var(--bg-raised);border:1px solid var(--border-control);border-radius:var(--r-soft)}
  .danger:hover:not(:disabled) {background:var(--danger-wash);border-color:rgb(var(--danger-rgb) / .45);color:var(--danger)}


  .voice-section:not([hidden]){animation:section-in var(--tempo) var(--ease-out)}
  .voice-section :global(h2:first-child){margin-top:12px}
  @keyframes section-in{from{opacity:.42;transform:translateY(4px)}}
</style>
