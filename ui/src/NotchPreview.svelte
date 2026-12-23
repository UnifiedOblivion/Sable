<script lang="ts" module>
  /** The box the Notch is drawn in. The stage scales it to fit. */
  export const W = 500, H = 266
  /** How far the curve reaches along the edge of the screen, for each choice of it. */
  export const SHOULDERS = { Tight: 5, Natural: 11, Broad: 20 }
</script>
<script lang="ts">
  /** The Notch, drawn with the native outline and sizes: hanging from the screen edge, floating
   *  as a pill, or resting as a hairline. Width leads and height follows on each change of
   *  state, and the content of two states cross-fades while the shape travels. */
  import VoiceOrb from './VoiceOrb.svelte'
  import SignalLight from './SignalLight.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
  import VoiceControls from './VoiceControls.svelte'
  import VoiceStrip from './VoiceStrip.svelte'
  import Optic from './Optic.svelte'
  import HubFavourite from './HubFavourite.svelte'
  import Points from './Points.svelte'
  import { hoverDelay, matrixNumerals, motionRate, HUB_MOST, temperature, countdownText, type HubItem, type NotebookEntry, type Weather, type Prefs } from './shell'
  import Preview from './Preview.svelte'
  import Sheet from './Sheet.svelte'
  import Icon, { glyphFor } from './Icon.svelte'
  let { mood, prefs, icons, player, time, shortDate, weather, entries=[], visible, style, visual, animate, peek, look, hover = false, calm = false, quick = [], hub = [], fallback = false, onchange }: {
    /** The Hub's favourites in order, each with the name under its tile. */
    hub?: {item: HubItem; label: string}[]
    icons: Record<string,string>
    player?: { title: string; artist: string; playing: boolean }
    time: string; shortDate: string; weather: Weather | null; entries?: NotebookEntry[]
    mood: string; prefs: Prefs; visible: boolean; style: string; visual: string; animate: boolean; peek: boolean
    look: { style: string; light: boolean; glass: boolean }
    hover?: boolean; calm?: boolean; quick?: [string, string][]; fallback?: boolean
    onchange?: (patch: Partial<Prefs>) => void
  } = $props()

  const GAP = 6
  let opened = $state(false)
  let remembered = $state('Controls')
  let tab = $state('Controls')
  let hoverTimer: ReturnType<typeof setTimeout>
  const live = $derived(visible && prefs.icon_micro_animations && !calm)
  const phase = $derived(mood === 'Agents' || mood === 'Hub' ? 'Expanded' : mood === 'Ears' ? 'Rest' : opened && mood === 'Rest' ? 'Expanded' : mood === 'Rest' || mood === 'Glance' || mood === 'Expanded' ? mood : 'Active')
  let alternate = $state(false)
  const shortcuts = $derived(!player?.title || (prefs.hub_player_beside ? !alternate : (mood === 'Hub' || prefs.hub_prefer_shortcuts) !== alternate))
  // As the Notch lays them out: the compact player above one row, or the
  // favourites alone with a Player tile, in two rows past five tiles.
  const favourites = $derived(hub.slice(0, HUB_MOST))
  const strip = $derived(!!player?.title && prefs.hub_player_beside && !alternate)
  const tileCount = $derived(favourites.length + (player?.title && !prefs.hub_player_beside ? 1 : 0))
  const columns = $derived(strip || tileCount <= 5 ? tileCount : Math.ceil(tileCount / 2))
  const label = $derived(({ Lookup: 'Thinking', Write: 'Voice Ask', Listening: 'Listening', Thinking: 'Thinking', Speaking: 'Speaking', 'Searching Web': 'Searching web' } as Record<string, string>)[mood] ?? '')
  let over = $state(false)
  const agentEars = $derived(mood === 'Ears' && prefs.monitor_agents && prefs.agent_ear_priority !== 'Off')
  const ears = $derived(agentEars || (mood !== 'Ears' && player?.playing && prefs.now_playing_side_ears && phase === 'Rest'))
  $effect(() => {
    if (phase === 'Expanded') tab = mood === 'Agents' || mood === 'Hub' ? mood : prefs.default_expanded_tab === 'RememberLast' ? remembered : prefs.default_expanded_tab
    void [prefs.hub_prefer_shortcuts, prefs.hub_player_beside, player?.title, hub.length]
    alternate = false
  })
  function enter() {
    over = true
    if (prefs.notch_trigger === 'HoverAndClick') hoverTimer = setTimeout(() => opened = true, hoverDelay[prefs.hover_open_delay])
  }
  function leave() { clearTimeout(hoverTimer); over = false; opened = false }
  $effect(() => {
    void [prefs.notch_trigger, prefs.hover_open_delay, mood, visible]
    return () => leave()
  })
  const peeking = $derived((over || hover) && peek && phase === 'Rest')
  const joined = $derived(phase==='Active' && !['Recording','Lookup','Write'].includes(mood) && prefs.voice_live_preview)
  const countdown=$derived(prefs.notch_timer?entries.filter(n=>n.timer_ms&&!n.done).sort((a,b)=>a.due-b.due||a.id-b.id)[0]:undefined)
  let now=$state(Date.now())
  $effect(()=>{
    if(!visible||!countdown)return
    now=Date.now()
    const id=window.setInterval(()=>now=Date.now(),500)
    return ()=>clearInterval(id)
  })
  const sky=$derived(prefs.notch_sky&&weather?weather.sky:undefined)
  const grain=$derived(prefs.interface_style==='Dither' && !prefs.increase_contrast ? prefs.dither_strength : 0)
  const points=$derived(matrixNumerals(prefs))
  const temp=$derived(prefs.notch_temp&&weather?temperature(weather.c,prefs.temperature_unit):'')
  // The resting line as the shell lays it out: the parts in their order,
  // the icon and the temperature one piece while they stand side by side.
  type Piece={kind:'Date'|'Clock'|'Sky'|'Temp'|'SkyTemp'|'TempSky';w:number}
  const pieces=$derived.by(()=>{
    const figures=temp.length>4?46:34,out:Piece[]=[]
    for(const part of prefs.notch_order){
      const piece:Piece|false|''|undefined=part==='Date'?prefs.notch_date&&{kind:'Date',w:42}
        :part==='Clock'?prefs.notch_clock&&{kind:'Clock',w:time.includes(' ')?61:39}
        :part==='Sky'?sky&&{kind:'Sky',w:20}:temp&&{kind:'Temp',w:figures}
      if(!piece)continue
      const last=out[out.length-1]
      if(last?.kind==='Sky'&&piece.kind==='Temp')out[out.length-1]={kind:'SkyTemp',w:23+figures}
      else if(last?.kind==='Temp'&&piece.kind==='Sky')out[out.length-1]={kind:'TempSky',w:23+figures}
      else out.push(piece)
    }
    return out
  })
  const line=$derived(countdown?((countdown.timer_ms??0)>=3600000?124:100):pieces.reduce((n,p)=>n+p.w,0)+Math.max(pieces.length-1,0)*17)
  const fitRest=$derived(line?line+(ears?100:36):112)
  const goal = $derived.by(() => {
    if (phase==='Rest'&&line)return [Math.max(prefs.notch_width,fitRest)+(peeking?12:0),ears?36:32]
    if (ears) return [Math.max(186,prefs.notch_width)+(peeking?12:0), 36]
    if (phase === 'Glance') return [244, 36]
    if (joined) return [472, 166+(fallback && prefs.voice_mode==='Local'?18:0)]
    if (phase === 'Active') return [372, 64]
    if (phase === 'Expanded') return [452, 244]
    return style === 'MinimalHairline' ? (peeking ? [prefs.notch_width+12, 24] : [prefs.notch_width*4/7, 5]) : [prefs.notch_width + (peeking ? 12 : 0), 24]
  })
  let w = $state(112), h = $state(24), float = $state(0)
  let vw = 0, vh = 0, raf = 0, last = 0

  // An underdamped spring per axis. Width is the stiffer of the two.
  function sway(x: number, v: number, to: number, rate: number, zeta: number, dt: number) {
    const d = x - to, wd = rate * Math.sqrt(1 - zeta * zeta), b = (v + zeta * rate * d) / wd
    const e = Math.exp(-zeta * rate * dt), s = Math.sin(wd * dt), c = Math.cos(wd * dt)
    return [to + e * (d * c + b * s), e * ((b * wd - zeta * rate * d) * c - (d * wd + zeta * rate * b) * s)]
  }
  function frame(now: number) {
    const dt = Math.min((now - last) / 1000, .05) * motionRate[prefs.animation_speed] * prefs.notch_response/100; last = now
    const [tw, th] = goal, grow = w < tw, to = style === 'HardwareNotch' ? 0 : 1
    const bounce = prefs.balanced_motion ? 0 : prefs.notch_elasticity
    ;[w, vw] = sway(w, vw, tw, grow ? 19 : 15, .94-.0031*bounce, dt)
    ;[h, vh] = sway(h, vh, th, grow ? 16.5 : 14, .97-.002*bounce, dt)
    float = to + (float - to) * Math.exp(-15 * dt)
    const still = Math.abs(w - tw) < .05 && Math.abs(h - th) < .05 && Math.abs(vw) < .5 && Math.abs(vh) < .5 && Math.abs(float - to) < .004
    if (still) { w = tw; h = th; vw = vh = 0; float = to; raf = 0 } else raf = requestAnimationFrame(frame)
  }
  $effect(() => {
    const [tw, th] = goal, to = style === 'HardwareNotch' ? 0 : 1
    if (calm || !visible) { cancelAnimationFrame(raf); raf = 0; w = tw; h = th; float = to; vw = vh = 0 }
    else if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) }
  })
  $effect(() => () => cancelAnimationFrame(raf))

  const outline = $derived.by(() => {
    const f = float, l = 250 - w / 2, r = 250 + w / 2, top = GAP * f, bottom = GAP * f + h
    const b = Math.min(Math.min(h * (.54 - .04 * f), 26), h / 2, w / 2)
    const e = Math.max(b - h, SHOULDERS[prefs.notch_shoulder] * Math.max(0, 1 - 2 * f) - b * Math.max(0, 2 * f - 1))
    // On a low Notch a broad curve runs on along the edge.
    const [k, j] = e >= 0 ? [.36, .27] : [.4, .4], rise = Math.min(h - b, Math.abs(e))
    return `M${l - e} ${top}L${r + e} ${top}C${r + e * k} ${top} ${r} ${top + rise * j} ${r} ${top + rise}L${r} ${bottom - b}C${r} ${bottom - b * .4} ${r - b * .4} ${bottom} ${r - b} ${bottom}L${l + b} ${bottom}C${l + b * .4} ${bottom} ${l} ${bottom - b * .4} ${l} ${bottom - b}L${l} ${top + rise}C${l} ${top + rise * j} ${l - e * k} ${top} ${l - e} ${top}Z`
  })
  // Content keeps its native size and scales down while the shape is still smaller than it.
  const fit = (sw: number, sh: number) => Math.min(w / sw, h / sh, 1)
  const orb = $derived(mood === 'Searching Web' ? 'searching' : mood === 'Thinking' ? 'thinking' : mood === 'Speaking' ? 'speaking' : 'listening')
  let seenActive = $state(false)
  let seenHub = $state(false)
  $effect(() => {
    if (phase === 'Active') seenActive = true
    else if (phase === 'Expanded') seenHub = true
  })
</script>

{#snippet emblem(status:string,size=18)}
  {@const quiet=status==='Waiting' && prefs.agent_attention_style==='Quiet'}
  {#if prefs.signal_mode==='Classic'}
    <Optic name={'Agent'+status} {size} active={live && !quiet} paper={look.light}/>
  {:else}
    <SignalLight state={status==='Working'?'Coding':status==='Completed'?'Done':status==='Error'?'Error':'Attention'} {size} active={live && !quiet} preview/>
  {/if}
{/snippet}
<div class="native" data-attention={prefs.agent_attention_style} class:calm class:light={look.light} style="{look.style};width:{W}px;height:{H}px" role="group" aria-label="Notch preview, {mood}" onpointerleave={leave}>
  <Sheet d={outline} w={W} h={H} {look} box={[250 - w / 2, GAP * float, w, h]} lift={18 * (1 - float)}/>
  <svg viewBox="0 0 {W} {H}" aria-hidden="true"><path class="peek" class:on={peeking} d={outline}/></svg>
  <div class="layer" class:on={phase === 'Rest'} style:transform="translateY({GAP * float + (h - 24 * fit(fitRest, 24)) / 2}px) scale({fit(fitRest, 24)})" style:height="24px">
    <button class="rest" aria-label="Open Notch preview" style:width="{w}px" style:height="{h}px" onpointerenter={enter} onpointerleave={() => { clearTimeout(hoverTimer); over = false }} onclick={() => opened = true}>
      {#if line}
        <span class="readout">
          {#if agentEars}<span class="agent-count">2</span>{:else if ears}<Icon name="film" size={20}/>{/if}
          {#if countdown}
            <span class="timer" style:width="{line}px">
              <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
                <circle cx="10" cy="10" r="7.2" opacity=".23"/>
                <circle cx="10" cy="10" r="7.2" pathLength="100" stroke-dasharray="{Math.max(0,Math.min(100,100*(countdown.due-now)/(countdown.timer_ms||1)))} 100"/>
                <path d="M13.6 10H10l-1.6 3" stroke-width="1.6"/>
              </svg>
              {#if points}<Points text={countdownText(countdown,now)}/>{:else}{countdownText(countdown,now)}{/if}
              <i></i>
            </span>
          {:else}
            <span class="instruments">
              {#each pieces as piece (piece.kind)}
                {#if piece.kind==='Date'}<span class="day">{shortDate}</span>
                {:else if piece.kind==='Clock'}<span>{#if points}<Points text={time.split(' ')[0]}/>{:else}{time.split(' ')[0]}{/if}{#if time.includes(' ')}<em>{time.split(' ')[1]}</em>{/if}</span>
                {:else if piece.kind==='Temp'}<span class="weather">{temp}</span>
                {:else if sky}<span class="weather" class:turned={piece.kind==='TempSky'}>{#if piece.kind==='TempSky'}{temp}{/if}<Optic name={sky} size={20} active={live && peeking} dither={grain} paper={look.light}/>{#if piece.kind==='SkyTemp'}{temp}{/if}</span>
                {/if}
              {/each}
            </span>
          {/if}
          {#if agentEars}{@render emblem('Waiting',20)}{:else if ears}<Optic name="ears" size={20} active={live && peeking}/>{/if}
        </span>
      {:else if agentEars}<span class="agent-count">2</span><i class="camera"></i>{@render emblem('Waiting',22)}
      {:else if ears}<Icon name="film" size={19}/><i class="camera"></i><Optic name="ears" size={22} active={live && (over || hover)}/>{:else}<i class="grip" class:wide={peeking}></i>{/if}
    </button>
  </div>
  <div class="layer glance" class:on={phase === 'Glance'} style:transform="translateY({GAP * float + (h - 36 * fit(244, 36)) / 2}px) scale({fit(244, 36)})" style:height="36px">
    <Icon name="film" size={20}/><b>{player?.title || 'Nothing playing'}</b>
    {#if player?.playing}
    <span class="bars" class:live={phase === 'Glance' && !calm && player.playing}>{#each Array(9) as _, i}<i style:--i={i} style:height="{4 + 12 * Math.abs(Math.sin(i * .9 + .6))}px"></i>{/each}</span>{/if}
  </div>
  <div class="layer active" class:joined class:on={phase === 'Active'} style:transform="translateY({GAP * float + (joined ? 0 : (h - 64 * fit(372, 64)) / 2)}px) scale({fit(372, 64)})" style:height="64px">
    {#if phase === 'Active' || seenActive}
    {#if mood === 'Recording'}
      <span class="orb"><Optic name="record" size={44} active={live}/></span>
      <div class="voice"><b>Recording</b><time>0:14</time><span>Screen capture <kbd>H.264 MP4</kbd></span></div>
    {:else}
    <span class="orb"><VoiceOrb tempo={prefs.avatar_tempo/100} size={52} state={phase === 'Active' ? orb : 'idle'} level={.78} light={look.light} animate={phase === 'Active' && animate}/></span>
    <div class="voice"><b>{#if phase==='Active'}
      <SignalLight state={mood==='Searching Web'?'Searching':mood==='Speaking'?'Speaking':mood==='Listening'?'Listening':'Thinking'} size={18} active={live} preview/>
    {/if}{mood==='Speaking'?'Sable speaking':label}</b><time>0:18</time>
      <div class="visual"><Preview kind={visual} live={phase === 'Active' && animate && !calm} light={look.light} tint={look.style}/></div>
    </div>
    {/if}
    {#if ['Listening','Recording','Lookup','Write'].includes(mood)}
    <span class="ghost"><Icon name="close" size={16}/></span>
    <span class="accept">{#if mood === 'Recording'}<i class="stop"></i>{:else}<Icon name="check" size={18}/>{/if}</span>
    {/if}
    {#if mood === 'Lookup'}
      <div class="transcript connector">
        <div class="headline"><Optic name="ask" size={24} active={live}/>Voice Ask</div>
        <div class="sources" class:pulse={live}>
          {#each ['GitHub','Context7'] as name}
            <span><Optic {name} size={25}/>Reading {name}{#if prefs.signal_mode==='Classic'}<Optic name="AgentWorking" size={17} active={live}/>{:else}<SignalLight state="Syncing" size={18} active={live} preview/>{/if}</span>
          {/each}
        </div>
        <div class="excerpt">Sable has two open PRs, one for the Notch rim and one for Dock spacing. For rounded Direct2D strokes, set both end caps to round in the stroke style.</div>
        <div class="meta"><Optic name="guard" size={18}/>Automatic read<time>Reading…</time></div>
      </div>
    {:else if mood === 'Write'}
      <div class="transcript connector" data-attention={prefs.agent_attention_style}>
        <div class="headline waiting"><Optic name="Slack" size={39}/>
          <div>Confirm Write<small>Slack</small></div>
          <strong>{@render emblem('Waiting',24)}Awaiting approval</strong>
        </div>
        <div class="excerpt"><b>Send message to #sable-releases</b>Sable release summary<br/>The dictation strip now separates live text from the final transcript. Screen Context stays off until you enable it.</div>
        <div class="meta">Only this message<span>Cancel</span><span class="approve"><Icon name="check" size={15}/>Approve</span></div>
      </div>
    {:else if phase === 'Active' && mood !== 'Recording' && prefs.voice_live_preview}
      <div class="transcript">
        <VoiceStrip {prefs} {fallback}
          mode={mood === 'Searching Web' ? 'Web Ask' : mood === 'Thinking' ? 'Voice Ask' : mood === 'Speaking' ? 'Assistant reply' : 'Live dictation'}
          text="Review the OpenRouter changes" interim="before Friday"/>
      </div>
    {/if}
    {/if}
  </div>
  <div class="layer hub" class:on={phase === 'Expanded'} style:transform="translateY({GAP * float + (h - 244 * fit(452, 244)) / 2}px) scale({fit(452, 244)})" style:height="244px">
    {#if phase === 'Expanded' || seenHub}
    <div class="tabs">
      {#each ['Hub','Shelf','Controls','Agents','Tray'] as title, i}
        <button aria-pressed={tab === title} onclick={() => {tab = title; remembered = title}}><Icon name={['hub','shelf','controls','agents','tray'][i]} size={16}/>{title}</button>
      {/each}
      <Icon name="close" size={15}/>
    </div>
    {#if tab === 'Tray'}
      <div class="tray-summary">
        <Icon name="tray" size={30}/>
        <b>Windows tray</b>
        <span>Open a background app or right-click for its menu.</span>
        <div>Hidden icons <span>Power menu</span></div>
      </div>
    {:else if tab === 'Agents'}
      {#if prefs.monitor_agents && prefs.agent_rows === 'Compact'}
        <!-- One line to a session, as the Notch draws it: five to a page. A
             long step takes the time's room and the time returns on hover. -->
        {#each [['T3Code','Review the search results','sable','Waiting','Waiting',''],['Codex','Codex','Vellum','Working',prefs.agent_activity?'Editing live_stt.rs':'Working','1m 22s'],['OpenCode','OpenCode','ScreenCut','Completed','Completed',''],['Claude','Claude Code','Sable','Working','Working','48s'],['Cursor','Cursor','Notes','Completed','Completed','']] as [logo,name,project,state,label,time]}
          <div class="session line" class:waiting={state === 'Waiting'} class:working={state === 'Working'} class:long={label.length > 12}>
            <Optic name={logo} size={22}/>
            <b>{name}</b><span class="place"><Icon name="folder" size={12}/>{project}</span>
            <div class="state">{@render emblem(state,14)}<strong>{label}</strong>{#if time}<span class="timer">{time}</span>{/if}</div>
          </div>
        {/each}
      {:else if prefs.monitor_agents}
        {#each [['T3Code','Review the search results','Sable','Waiting'],['Codex','Codex','Vellum','Working'],['OpenCode','OpenCode','ScreenCut','Completed']] as [logo,name,project,state]}
          <div class="session" class:waiting={state === 'Waiting'} class:working={state === 'Working'}>
            <Optic name={logo} size={34}/>
            <div class="info">
              <div><b>{name}</b>{#if logo!=='T3Code'}<span><Icon name="folder" size={12}/>{project}</span>{/if}</div>
              <div>{@render emblem(state)}<strong>{state==='Working' && prefs.agent_activity ? 'Editing live_stt.rs' : state}</strong>{state === 'Waiting' ? 'claude-fable-5-2' : state === 'Working' ? (prefs.agent_activity ? 'Vellum' : 'gpt-6.3-astra') : 'in 1m 18s'}</div>
            </div>
            {#if state === 'Waiting'}<em>Answer in T3</em>
            {:else if state === 'Working'}<div class="timer">1m 22s</div>
            {:else}<em><Optic name="T3Code" size={18}/>Focus T3 Code</em>{/if}
          </div>
        {/each}
      {:else}<div class="paused">Monitoring is paused</div>{/if}
      <div class="summary">
        {#if prefs.monitor_agents}<span>1 waiting</span>{prefs.agent_rows === 'Compact' ? 2 : 1} working{/if}
        <em><Icon name="plus" size={14}/>Dispatch</em>
      </div>
    {:else}
    {#if tab === 'Shelf'}
      <div class="grid">
        {#each ['Clip','Marten','Notes','Launch','Palette','Take 01','Outline','Mix'] as title,i}
          <div><WidgetIcon name={['film','camera','reply','folder','camera','film','note','mic'][i]} size={19}/>{title}
            {#if i % 5 === 0}<Optic name="badge" size={44}/>{/if}
          </div>
        {/each}
      </div>
    {:else if tab === 'Controls'}
      <div class="commands">
        {#each ['Start dictation','Open Search','Now playing'] as name,i}
          <div><Optic name={'suite' + [0,2,6][i]} size={24}/>{i===2 && !player?.title?'Hub shortcuts':name}<Icon name="right" size={16}/></div>
        {/each}
      </div>
    {:else if shortcuts || !player?.title}
      {@const small = strip || tileCount > 5}
      <div class="hub" class:strip>
        {#if strip && player}
          <div class="mini">
            <Icon name="film" size={30}/>
            <div><b>{player.title}</b><span>{player.artist || (player.playing ? 'Playing' : 'Paused')}</span></div>
            <p><Icon name="prev" size={18}/><Icon name={player.playing ? 'pause' : 'play'} size={22}/><Icon name="next" size={18}/></p>
            <button aria-label="Show the full player" onclick={()=>alternate=true}><Icon name="external" size={16}/></button>
          </div>
        {/if}
        <div class="shortcuts" class:small style:--columns={columns}>
          {#each favourites as {item, label}}
            <div><HubFavourite {item} {icons} size={small ? 26 : 44} {label}/><span>{label}</span></div>
          {/each}
          {#if player?.title && !prefs.hub_player_beside}
            <button onclick={()=>alternate=!alternate}><Icon name="play" size={small ? 24 : 40}/><span>Player</span></button>
          {/if}
        </div>
      </div>
    {:else}
    <div class="now">
      <Icon name="film" size={36}/>
      <div><b>{player.title}</b>
        <span>{player.artist || (player.playing ? 'Playing' : 'Paused')}</span>
        <p><Icon name="prev" size={18}/><Icon name={player.playing ? 'pause' : 'play'} size={22}/><Icon name="next" size={18}/></p>
      </div>
      <button aria-label="Show Hub shortcuts" onclick={()=>alternate=!alternate}><Icon name="tray" size={18}/></button>
    </div>
    {/if}
    <div class="strip">
      {#each quick.slice(0, 3) as [name, status]}
        <!-- The device cell names the device, as the Notch does. -->
        <span><WidgetIcon name={glyphFor(name)} size={20}/>{#if name === 'Output device'}<b>{status}</b>{:else}{name}<em>{status}</em>{/if}</span>
      {:else}<span class="none"><Icon name="plus" size={15}/>Add quick controls</span>{/each}
    </div>
    <div class="utility">
      <div class="shelf"><Icon name="shelf" size={16}/><b>File Shelf</b><span>Drop files here</span></div>
      {#if tab === 'Hub'}<VoiceControls {prefs} {fallback} {onchange} light={look.light} compact/>{/if}
    </div>
    {/if}
    {/if}
  </div>
</div>

<style>
  .native {position:relative;flex:none;color:var(--ink);--paper:#030303}
  .light {--paper:#f8f8fc}
  svg {position:absolute;inset:0;overflow:visible}
  .peek {fill:var(--live);fill-opacity:.1;stroke:var(--ink);stroke-opacity:.34;opacity:0;transition:opacity 240ms var(--ease-out)}
  .peek.on {opacity:1;animation:breathe 2.4s ease-in-out infinite}
  :global(.balanced) .peek.on {animation:none}
  @keyframes breathe {50% {fill-opacity:.17}}
  .layer {position:absolute;left:0;top:0;width:500px;transform-origin:250px 0;display:flex;align-items:center;opacity:0;visibility:hidden;transition:opacity 235ms var(--ease-std),visibility 0s 235ms}
  .layer.on {opacity:1;visibility:visible;transition:opacity 235ms var(--ease-std)}
  .grip {margin:9px auto 0;width:14px;height:2.5px;border-radius:2px;background:var(--ink);opacity:.16;transition:width 240ms var(--ease-out),opacity 240ms}
  .grip.wide {width:22px;opacity:.62}
  .glance {padding:0 140px;gap:10px;font-size:13px;font-weight:600}
  .glance b {flex:1}
  .glance b,.now b,.now span {min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .tray-summary {height:180px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px;padding-top:26px}
  .tray-summary b {font-size:16px}
  .tray-summary span {color:var(--ink-2)}
  .tray-summary div {margin-top:auto;width:100%;display:flex;gap:28px;border-top:1px solid rgb(var(--ink-rgb) / .12);padding:12px 0}
  .bars {display:flex;align-items:center;gap:1.5px;height:17px}
  .bars i {width:2.5px;border-radius:1.25px;background:linear-gradient(var(--ink),var(--ink-2));transform-origin:50% 50%}
  .bars.live i {animation:bar 1.1s ease-in-out calc(var(--i)*-.13s) infinite alternate}
  @keyframes bar {to {transform:scaleY(.3)}}
  .active {padding:0 80px 0 74px;gap:4px}
  .joined {padding:0 34px;gap:9px}
  .joined .transcript {top:64px;background:none;box-shadow:none;border-radius:0}
  .orb {flex:none;width:52px;height:52px;display:grid;place-items:center}
  /* The companion, the state over its lane, the timer, then the actions. */
  .voice {flex:1;min-width:0;display:grid;grid-template-columns:minmax(0,1fr) auto;column-gap:13px;align-items:center;font-size:13px;font-weight:600;line-height:20px;margin:-2px 0 0 3px}
  .voice time {font:500 12px var(--face-mono);color:var(--ink-2);grid-area:1/2/3/3}
  .voice b {display:flex;gap:5px;align-items:center}
  .voice .visual {grid-area:2/1;margin-top:-4px}
  .ghost,.accept {flex:none;width:34px;height:34px;border-radius:var(--p34,10.2px);display:grid;place-items:center}
  .ghost {background:rgb(var(--ink-rgb) / .08);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .07);margin-left:6px}
  .accept {background:var(--ink);color:var(--paper);margin-left:17px}
  .hub {flex-direction:column;align-items:stretch;padding:13px 44px 0;font-size:12px}
  .tabs {font-size:12px;display:flex;align-items:center;gap:2px;height:33px;color:var(--ink-2);border-bottom:1px solid rgb(var(--ink-rgb) / .11)}
  .tabs button {display:flex;align-items:center;gap:5px;padding:0 6px;height:27px;font-weight:600}
  .native:not(.light) .tabs [aria-pressed=true] {background:rgb(255 255 255 / .14);box-shadow:inset 0 0 0 1px #ffffff1c}
  .tabs [aria-pressed=true] {color:var(--ink);background:color-mix(in srgb,var(--live) 18%,transparent);box-shadow:inset 0 0 0 1px var(--live-border)}
  .utility {display:flex;align-items:center;margin-top:6px;gap:8px}
  .tabs button {border-radius:var(--p27,8.1px)}
  .session,.summary,.session em,.summary em,.info div,.info span {display:flex;align-items:center;gap:7px}
  .session,.summary {height:50px;position:relative}
  .session.working .info strong {color:var(--live)}
  .agent-count {width:24px;height:19px;display:grid;place-items:center;border-radius:10px;background:color-mix(in srgb,var(--live) 16%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--live) 35%,transparent);font:600 12px var(--face-ui);color:var(--ink)}
  .summary {height:43px;border:none;color:var(--ink-2)}
  .info {flex:1;display:grid;gap:2px;color:var(--ink-2);margin-left:4px;position:relative}
  .info b {font-size:13px;color:var(--ink);margin-right:5px}
  .info span {font-size:11.5px;gap:4px}
  .info strong {color:#64e2bb}
  .waiting strong {color:#ffc56b}
  .light .info strong {color:#076449}
  .light .waiting strong {color:#87500b}
  .waiting::after {content:'';position:absolute;left:-20px;width:56px;height:50px;background:radial-gradient(ellipse,#ffb44308,transparent);pointer-events:none}
  [data-attention=Quiet] .waiting::after {display:none}
  .session em,.summary em {font-style:normal;padding:6px 12px;border-radius:6px;background:rgb(var(--ink-rgb)/.07);color:var(--ink);font-weight:550}
  .summary em {margin-left:auto}
  .summary span {margin-right:18px;color:#ffc56b}
  .light .summary span {color:#87500b}
  .session .timer {font:11px var(--face-mono);color:var(--ink-2)}
  /* One line to a session: the name and folder, then a fixed column for the
     state, as the native row lays them out. */
  .session.line {height:30px;gap:8px;color:var(--ink-2)}
  .line b {font-size:12.5px;color:var(--ink);max-width:136px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .line .place {display:flex;align-items:center;gap:4px;font-size:11.5px;flex:1;min-width:0;overflow:hidden;white-space:nowrap}
  .line .state {display:flex;align-items:center;gap:6px;width:164px;flex:none;font-size:11.5px}
  .line .state strong {flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#64e2bb}
  .line.working .state strong {color:var(--live)}
  .line.waiting .state strong {color:#ffc56b}
  .light .line .state strong {color:#076449}
  .light .line.waiting .state strong {color:#87500b}
  .light .line.working .state strong {color:var(--live)}
  .line.waiting::after {height:30px}
  .line.long .timer {width:0;opacity:0;overflow:hidden;transition:opacity var(--dur-fast,.15s)}
  .line.long:hover .timer {width:auto;opacity:1}
  .paused {height:150px;display:grid;place-items:center}
  .tabs > :global(svg) {margin-left:auto}
  .now {display:flex;min-height:112px;gap:19px;padding:7px 2px 9px;align-items:center}
  .hub {display:flex;flex-direction:column;justify-content:center;min-height:112px}
  .hub.strip {gap:5px}
  .shortcuts {display:flex;flex-wrap:wrap;align-items:center;justify-content:center;row-gap:3px}
  .shortcuts>* {flex:0 0 calc(100% / var(--columns));max-width:104px;min-width:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;font-weight:560;font-size:12.5px;height:95px}
  .shortcuts span {max-width:100%;padding-inline:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .shortcuts.small>* {gap:3px;font-size:10.5px;height:46px}
  .shortcuts button:hover,.now button:hover,.mini button:hover {background:rgb(var(--ink-rgb) / .08);border-radius:var(--p32)}
  .mini {display:flex;align-items:center;gap:10px;height:44px;padding:0 6px 0 8px;border-radius:12px;background:rgb(var(--ink-rgb) / .045)}
  .mini div {flex:1;min-width:0;display:grid}
  .mini b,.mini span {min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .mini b {font-size:13px;line-height:16px}
  .mini span {color:var(--ink-2);font-size:11px;line-height:14px}
  .mini p {margin:0;display:flex;align-items:center;gap:14px}
  .mini button {width:32px;height:32px;display:grid;place-items:center;color:var(--ink-2)}
  .rest {display:flex;align-items:center;justify-content:space-between;padding-inline:12px;margin:auto;color:var(--ink)}
  .rest:hover:not(:disabled) {background:transparent}
  .readout,.timer,.instruments,.instruments>span{display:flex;align-items:center;justify-content:center}
  .readout{gap:14px;margin:auto;font-size:13.5px;font-weight:600;font-variant-numeric:tabular-nums;white-space:nowrap}
  .instruments>span+span:before{content:"";margin:0 8px;width:1px;height:11px;background:currentColor;opacity:.22}
  .instruments em,.day{font-weight:500;opacity:.84;font-size:11.5px}
  .instruments em{margin:1px 0 0 3px;font-style:normal;font-size:10px}
  .weather{font-size:12.5px;font-weight:500}
  .weather :global(svg){margin-right:3px}
  .weather.turned :global(svg){margin:0 0 0 3px}
  .timer{justify-content:space-between;--timer:#ffb448}
  .light .timer{--timer:#994307}
  .timer svg{position:static;transform:rotate(-90deg);stroke:var(--timer);stroke-linecap:round;stroke-width:2;fill:none}
  .timer i{width:20px;height:20px;border-radius:var(--c-sm);display:grid;place-items:center;background:color-mix(in srgb,var(--timer) 14%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--timer) 20%,transparent)}
  .timer i:after{content:"";width:8px;height:8px;border-radius:2px;background:var(--timer)}
  .camera {width:9px;height:9px;border-radius:50%;background:radial-gradient(circle at 38% 32%,#53516d,#221f35 21%,#06060b 50%);box-shadow:0 0 0 1px #8888ac27}
  .stop {width:12px;height:12px;border-radius:2px;background:var(--paper)}
  .voice > span {grid-area:2/1;font-size:11px;color:var(--ink-2)}
  .transcript {position:absolute;top:71px;left:14px;width:472px;border-radius:14px;background:radial-gradient(290px 58px at 50% 0,rgb(var(--ink-rgb) / .06),transparent),var(--paper);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .2)}
  .connector {padding:12px 19px;display:grid;gap:8px;font-size:12.5px;line-height:16px}
  .connector small {margin:1px 0 0;color:var(--ink-2)}
  .headline,.headline strong,.sources,.sources span,.meta,.meta span {display:flex;align-items:center;gap:8px}
  .headline {font-weight:600;font-size:15px;position:relative}
  .headline strong {margin-left:auto;font-size:12px}
  .sources span {border-radius:9px;padding:4px 7px 4px 4px;background:rgb(var(--ink-rgb)/.055);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb)/.13);font-weight:550}
  .pulse {animation:lookup 1.6s ease-in-out infinite alternate}
  @keyframes lookup {to {opacity:.76}}
  .excerpt b {display:block;margin-bottom:5px;font-size:13px}
  .meta {border-top:1px solid rgb(var(--ink-rgb)/.12);padding-top:7px;color:var(--ink-2);font-size:11.5px}
  .meta time,.meta span:first-of-type {margin-left:auto}
  .meta span {font-weight:550;background:rgb(var(--ink-rgb)/.08);border-radius:7px;padding:7px 16px;color:var(--ink)}
  .meta .approve {background:color-mix(in srgb,var(--live) 28%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--live) 70%,transparent)}
  .commands,.grid {display:grid;gap:6px;height:112px;padding:5px 0 6px}
  .grid {grid-template-columns:repeat(4,1fr)}
  .commands div,.grid div {background:rgb(var(--ink-rgb) / .07);border-radius:7px;display:flex;gap:6px;align-items:center;padding:0 8px}
  .grid div {position:relative;height:48px;align-items:start;padding-top:7px;font-size:11px}
  .grid div :global(.badge) {position:absolute;right:6px;bottom:5px}
  .commands div :global(svg:last-child) {margin-left:auto}
  .now div {min-width:0;flex:1;display:grid;gap:1px}
  .now b {font-size:19px;letter-spacing:-.02em;line-height:24px}
  .now span {color:var(--ink-2);font-size:13px}
  .now p {margin:0;display:flex;align-items:center;justify-content:center;gap:19px}
  .strip,.shelf {display:flex;align-items:center;border-radius:8px;background:rgb(var(--ink-rgb) / .05);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .08)}
  .strip {height:35px;border-radius:var(--p35,10.5px)}
  .strip span {flex:1;display:flex;align-items:center;gap:7px;padding:0 11px;font-weight:600;min-width:0;white-space:nowrap;overflow:hidden}
  .strip span :global(svg) {flex:none}
  .strip b {min-width:0;overflow:hidden;text-overflow:ellipsis;font-weight:600}
  .strip span+span {box-shadow:-1px 0 0 rgb(var(--ink-rgb) / .12)}
  .strip em {margin-left:auto;padding-left:4px;min-width:0;overflow:hidden;text-overflow:ellipsis;font:500 11px var(--face-mono);color:var(--ink-2);font-style:normal}
  .strip .none {justify-content:center;color:var(--ink-2);font-weight:450}
  .shelf {height:30px;flex:1;gap:9px;padding:0 14px;font-weight:600;background:none;box-shadow:none;border:1px dashed rgb(var(--ink-rgb) / .24)}
  .shelf span {margin-left:auto;color:var(--ink-2);font-weight:450}
  .calm * {animation:none!important;transition:none!important}
</style>
