<script lang="ts">
  import Segmented from './Segmented.svelte'
  import Select from './Select.svelte'
  import Slider from './Slider.svelte'
  import Switch from './Switch.svelte'
  import ModelPicker from './ModelPicker.svelte'
  import { send, type Prefs, type VoiceStatus, type VoiceJob } from './shell'

  let {prefs, voice, job, startJob, found, onchange}: {
    prefs: Prefs; voice: VoiceStatus; job?: VoiceJob; found: string
    startJob: (cmd:string, data:VoiceJob)=>void
    onchange: (patch:Partial<Prefs>)=>void
  } = $props()
  const voices = [
    ['SAz9YHcvj6GT2YYXdXww','River · Relaxed'],
    ['OYTbf65OHHFELVut7v2H','Hope · Calm'],
    ['Fahco4VZzobUeiPqni1S','Archer · Friendly'],
    ['UgBBYS2sOqTuMpoF3BR0','Mark · Conversational']
  ]
  const provider = $derived(prefs.speech_provider)
  const windows = $derived(provider==='Windows')
  const eleven = $derived(provider==='ElevenLabs')
  const off = $derived(!voice.writable)
  const ready = $derived(windows || (eleven ? voice.has_eleven_key : voice.has_key))
  const percent = (n:number)=>n+'%'
  const speed = (n:number)=>(n/100).toFixed(2)+'×'
  let draft = $state('')
  let verifying = $state(false)
  let noticeBefore = $state<typeof voice.notice>()
  $effect(()=>{if(verifying && voice.notice!==noticeBefore)verifying=false})
  function verify() {
    if(off || verifying || draft.trim().length<8)return
    noticeBefore=voice.notice
    verifying=true
    send('voice_save_eleven_key',{key:draft.trim(),model:prefs.eleven_model,voice:prefs.eleven_voice})
    draft=''
  }
  const suggestions:Record<string,string[]> = {
    'elevenlabs/eleven-v4-turbo':['sarah','george','matilda','river','roger','lily','charlie','adam'],
    'qwen/qwen-audio-3.1-tts-plus':['longanlingxin_v3.1','xunanchuan_v3.1','longanhuan_v3.1','longanfengyue_v3.1'],
    'speechify/simba-3.5':['beth','alec','archie','alicia','bridget','benjamin'],
  }
  let routerVoices = $state<string[]>([])
  $effect(()=>{
    if (job?.kind==='speech' && job.catalog)
      routerVoices = job.catalog.find(m=>m.id===prefs.router_speech_model)?.voices ?? []
  })
  function setId(field:'eleven_voice'|'router_voice',el:HTMLInputElement) {
    const id=el.value.trim()
    if (/^[!-~]{1,128}$/.test(id)) onchange({[field]:id})
    else el.value=prefs[field]
  }
</script>
<h2>Assistant voice</h2>
<section id="s-speech" class:found={found==='speech'}>
  <div class="row" id="s-voice_speak_replies" class:found={found==='voice_speak_replies'}>
    <div>Speak Ask replies<small>Dictation and Edit stay silent.</small></div>
    <Switch label="Speak Ask replies" checked={prefs.voice_speak_replies} onchange={v=>onchange({voice_speak_replies:v})}/>
  </div>
  <div class="row">
    <div>Read aloud<small>Cloud voices send text to that provider, including previews and Shelf selections. Charges may apply.</small></div>
    <Segmented label="Speech provider" value={provider}
      options={[{value:'Windows',label:'Windows'},{value:'ElevenLabs',label:'ElevenLabs'},{value:'OpenRouter',label:'OpenRouter'}]}
      onchange={v=>{draft='';onchange({speech_provider:v as Prefs['speech_provider']})}}/>
  </div>
  {#if windows}
    <label class="row"><div>Windows voice<small>Speech runs on this PC.</small></div>
      <select value={prefs.windows_voice} onchange={e=>onchange({windows_voice:e.currentTarget.value})}>
        <option value="">System default</option>
        {#each voice.windows_voices as name}<option value={name}>{name}</option>{/each}
      </select>
    </label>
  {:else if eleven}
    <form class="row" onsubmit={e=>{e.preventDefault();verify()}}>
      <div>ElevenLabs secret<small>Use the full API key, not the key ID. Verification generates a short paid sample before saving.</small></div>
      <input type="password" aria-label="ElevenLabs API key" autocomplete="off" spellcheck="false" placeholder={voice.has_eleven_key?'Replace key':'Paste key'} bind:value={draft}/>
      <button class="add" disabled={off || verifying || draft.trim().length<8 || (!!job && !job.done)}>{verifying?'Testing…':'Test & save'}</button>
      {#if voice.has_eleven_key}<button type="button" class="add" disabled={off || verifying} onclick={()=>send('voice_clear_eleven_key')}>Remove</button>{/if}
    </form>
    {#if voice.notice && !verifying}<div role="status" class="row">{voice.notice.message}</div>{/if}
    <div class="row">Speech model
      <Select label="Speech model" value={prefs.eleven_model} onchange={v=>onchange({eleven_model:v})} options={[
        {value:'eleven_v4_turbo',label:'v4 Turbo',desc:'Default'},
        {value:'eleven_flash_v2_5',label:'Flash v2.5',desc:'Starts a little sooner'},
        ...(prefs.eleven_model==='eleven_v4_turbo'||prefs.eleven_model==='eleven_flash_v2_5'?[]:[{value:prefs.eleven_model,
          label:prefs.eleven_model==='eleven_multilingual_v2'?'Multilingual v2':prefs.eleven_model,desc:'Your earlier choice'}])]}/>
    </div>
    <div class="row"><div>Character<small>Choose a voice or enter its ID.</small></div>
      <Select label="Character" value={prefs.eleven_voice} onchange={v=>onchange({eleven_voice:v})} options={[
        ...voices.map(([value,name])=>({value,label:name.split(' · ')[0],desc:name.split(' · ')[1],icon:'wave'})),
        ...(voices.some(v=>v[0]===prefs.eleven_voice)?[]:[{value:prefs.eleven_voice,label:'Custom',desc:'The voice ID beside this menu',icon:'nib'}])]}/>
      <input aria-label="ElevenLabs voice ID" maxlength="128" value={prefs.eleven_voice} onchange={e=>setId('eleven_voice',e.currentTarget)}/>
    </div>
  {:else}
    <ModelPicker label="Speech model" value={prefs.router_speech_model} kind="speech" presets={[
        ['elevenlabs/eleven-v4-turbo','Eleven v4 Turbo','Default for OpenRouter · Sarah'],
        ['speechify/simba-3.5','Speechify Simba 3.5','Starts soonest · Beth']
      ]} names={{'qwen/qwen-audio-3.1-tts-plus':'Qwen Audio 3.1 TTS Plus'}} {job} {off} {startJob}
      onpick={(id,names)=>{routerVoices=names;onchange({router_speech_model:id,router_voice:suggestions[id]?.[0]??names[0]??prefs.router_voice})}}/>
    <label class="row"><div>Voice ID<small>{voice.has_key ? 'Refresh the speech models to load voice suggestions.' : 'Add an OpenRouter key above to enable speech.'}</small></div>
      <input list="router-voices" value={prefs.router_voice} maxlength="128" onchange={e=>setId('router_voice',e.currentTarget)}/>
      <datalist id="router-voices">{#each (routerVoices.length ? routerVoices : suggestions[prefs.router_speech_model] ?? []) as id}<option value={id}></option>{/each}</datalist>
    </label>
  {/if}
  <div class="row" id="s-reply_seconds" class:found={found==='reply_seconds'}>
    <div>Keep answers visible<small>Starts after speech finishes. Scroll to extend.</small></div>
    <div class="range"><Slider label="Answer reading time" value={prefs.reply_seconds} min={5} max={60} step={1} format={v=>v+' s'} onchange={v=>onchange({reply_seconds:v})}/><output>{prefs.reply_seconds} s</output></div>
  </div>
  <div class="row"><div>Speaking rate</div>
    <div class="range"><Slider label="Speaking rate" value={prefs.speech_speed} min={70} max={120} step={5} format={speed} onchange={v=>onchange({speech_speed:v})}/><output>{speed(prefs.speech_speed)}</output></div>
  </div>
  <div class="row">
    <div>Voice volume<small><button class="listen" disabled={off || !ready || !prefs.speech_volume} onclick={()=>send('voice_sample')}>{windows?'Preview voice':'Preview with '+provider}</button></small></div>
    <div class="range"><Slider label="Voice volume" value={prefs.speech_volume} min={0} max={100} step={1} format={percent} onchange={v=>onchange({speech_volume:v})}/><output>{percent(prefs.speech_volume)}</output></div>
  </div>
</section>
<h2>Sound effects</h2>
<section id="s-sounds" class:found={found==='sounds'}>
  <div class="row"><div>Sound palette<small>{({Soft:'Felt piano and a warm tone.',Glass:'Struck crystal and small glass bells.',Wood:'Marimba and wood block.',Pulse:'Analog synthesizer.',Studio:'Soft mallet on glass, with a synthesizer for timers.'})[prefs.cue_palette]} Recorded for Sable. Applies to every sound below.</small></div>
    <Segmented label="Sound palette" value={prefs.cue_palette} options={['Soft','Glass','Wood','Pulse','Studio'].map(value=>({value,label:value}))} onchange={v=>onchange({cue_palette:v as Prefs['cue_palette']})}/>
  </div>
  {#each [
    ['cue_success','When text is ready','success'],
    ['cue_capture','Screen capture','capture'],
    ['cue_answer','When an answer is ready','answer'],
    ['cue_report','When a research report is ready','report'],
    ['cue_timer','When a timer ends','timer'],
    ['cue_acts','When Ask did something, could not, or has a question','done'],
    ['agent_attention_chime','When an agent needs you','alert'],
    ['cue_agent_done','When an agent finishes','agent_done'],
    ['cue_agent_failed','When an agent fails','agent_failed'],
  ] as const as [key,label,cue]}
    <div class="row" id={'s-'+key} class:found={found===key}>
      <div>{label}<small><button class="listen" disabled={off || !prefs.sound_volume} onclick={()=>send('sound_sample',{cue})}>Play</button></small></div>
      <Switch {label} checked={prefs[key]} onchange={v=>onchange({[key]:v})}/>
    </div>
  {/each}
  <div class="row">
    <div>Shortcut and status cues<small>Set to zero to mute. <button class="listen" disabled={off || !prefs.sound_volume} onclick={()=>send('sound_sample')}>Play cue</button></small></div>
    <div class="range"><Slider label="Cue volume" value={prefs.sound_volume} min={0} max={100} step={1} format={percent} onchange={v=>onchange({sound_volume:v})}/><output>{percent(prefs.sound_volume)}</output></div>
  </div>
</section>
<style>
  .row {flex-wrap:wrap;gap:10px;border-top:1px solid var(--border-subtle)}
  .row:first-child {border:0}
  .row+.row::before {display:none}
  .row>div:first-child {flex:1;min-width:145px}
  input {max-width:210px;min-width:120px;flex:1}
  select {max-width:65%}
  .listen {min-height:24px;min-width:32px;justify-content:flex-start;color:var(--live-2);text-decoration:underline;text-underline-offset:3px}
</style>
