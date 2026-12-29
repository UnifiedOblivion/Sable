<script lang="ts">
  /** The desktop stage: the Notch, Search and the Dock on one small screen, in the looks chosen
   *  below it. It stays pinned while the page scrolls and shrinks out of the way; the switch
   *  brings one surface forward, the chips play its states, and the background chips put it over
   *  a dark, a bright and a busy desktop to check the material holds up. */
  import { untrack } from 'svelte'
  import Desk from './Desk.svelte'
  import Segmented from './Segmented.svelte'
  import Vista from './Vista.svelte'
  import Icon from './Icon.svelte'
  import DockPreview, { W as DW, H as DH, FLOOR } from './DockPreview.svelte'
  import NotchPreview, { W as NW } from './NotchPreview.svelte'
  import SearchPreview, { NARROW, TALL, W as SW, paned } from './SearchPreview.svelte'
  import SidePreview, { VIEWS } from './SidePreview.svelte'
  import SwitcherPreview from './SwitcherPreview.svelte'
  import { REST_AFTER, provideRest } from './rest'
  import { describe } from './drawn.svelte'
  import { settings } from './settings'
  import { lookOf, sheet, notchScale, tempo, type Snapshot } from './shell'

  let { overview=false, tone=0, trying=false, versus, connectorPage = false, agentPage = false, switcher = false, snapshot, icons, wallpaper, time, scene = $bindable('Rest'), surface = $bindable('all'), closed = $bindable(false), scrolled = false, compact = false, side = false, room = 0, calm = false, light = false, ox = 0, oy = 0, onscene, onvoice }: {
    overview?:boolean; tone?:number; trying?:boolean
    /** A look to stand beside the desktop as it is: now on the left, this on the right. */
    versus?:{ snapshot:Snapshot; tone:number; name:string }
    connectorPage?: boolean
    agentPage?: boolean
    /** The page is about windows, so the switcher that Alt+Tab opens can be shown over the desktop. */
    switcher?: boolean
    snapshot: Snapshot; icons: Record<string, string>; wallpaper?: string | null; time: string
    scene?: string; surface?: string; closed?: boolean; scrolled?: boolean; compact?: boolean; calm?: boolean; onscene?: (scene: string) => void
    /** Set beside the settings in a wide window: a part of the desktop as tall as the page, with
     *  everything on it as large as it is. It never shrinks. */
    side?: boolean
    /** The height of the page it stands beside. */
    room?: number
    /** Settings is on a pale page, so a print is ink on paper. */
    light?: boolean
    /** Where the page's column stands in the window, for the light behind it to go on under this. */
    ox?: number; oy?: number
    onvoice?: (patch: Partial<Snapshot['preferences']>) => void
  } = $props()
  // The screen is small once the page has scrolled, and from the start on a page that only
  // needs a glance at the desktop.
  const small = $derived(scrolled || compact)

  const s = settings()
  const prefs = $derived(snapshot.preferences)
  /** What the shell draws from for the stage. Only a look that is being tried is written out again:
   *  every value in it is watched, and there are thousands. */
  const source = $derived({ text: snapshot === s.snapshot ? s.look : describe(prefs, snapshot.weather, s.opaque), snapshot, opaque: s.opaque })
  let ground = $state('')
  let width = $state(800), shelf = $state(44)
  /** The states take a row of their own when they do not fit beside the backgrounds, and the page
   *  makes room for it. The overview and the stage beside the settings have their own room. */
  const stacked = $derived(!side && !overview && shelf > (closed ? 60 : 72))
  /** How wide the Dock is with its wave up, in its own units. */
  let dockWide = $state(720)
  let seenSearch = $state(false)
  $effect(() => { if (scale.search > 0) seenSearch = true })
  const grounds = $derived([['Theme', 'The theme’s'], ...(wallpaper ? [['Yours', 'Your']] : []), ['Bright', 'Bright'], ['Busy', 'Busy']] as [string, string][])
  const back = $derived(trying ? 'Theme' : grounds.some(([g]) => g === ground) ? ground : 'Theme')
  // The desktop is drawn the way the interface style draws.
  const drawn = $derived({ as: prefs.interface_style, pattern: prefs.print_pattern, strength: prefs.increase_contrast ? 0 : prefs.dither_strength, paper: light })
  const BRIGHT = 3
  const skin = $derived({
    dock: sheet(snapshot.materials, lookOf(prefs, 'dock'), prefs.accent, prefs.increase_contrast),
    notch: sheet(snapshot.materials, lookOf(prefs, 'notch'), prefs.accent, prefs.increase_contrast),
    search: sheet(snapshot.materials, lookOf(prefs, 'search'), prefs.accent, prefs.increase_contrast, true),
    popups: sheet(snapshot.materials, lookOf(prefs, 'popups'), prefs.accent, prefs.increase_contrast),
    card: sheet(snapshot.materials, lookOf(prefs, 'popups'), prefs.accent, prefs.increase_contrast, true),
    side: sheet(snapshot.materials, lookOf(prefs, 'notch'), prefs.accent, prefs.increase_contrast, true),
  })
  const mood = $derived(({ Actions: 'Rest', Rest: 'Rest', Hover: 'Rest', Launch: 'Rest', Searching: 'Searching Web' } as Record<string, string>)[scene] ?? scene)
  const voiceDetail = $derived(surface === 'notch' && ['Listening','Thinking','Speaking','Searching Web'].includes(mood))
  const gallery=$derived(overview && surface==='all')
  // Beside the settings the screen takes the shape of a display, within what the column allows.
  // Reserve the space before hover. Moving the Dock under the pointer
  // when a detail opens would immediately dismiss it.
  const switching = $derived(switcher && surface==='dock' && scene==='Switcher')
  const instruments = $derived(surface==='dock' && (switcher || prefs.window_previews || prefs.show_weather || prefs.show_clock))
  const deep = $derived(surface === 'search' || switcher)
  const height = $derived(closed ? 0 : side ? Math.round(Math.max(250, Math.min(width * 1.7, room - 40 - shelf))) : small ? voiceDetail ? 154 : switching && !compact ? 196 : instruments || deep || surface==='side' ? 158 : 116 : gallery?180:deep?264:216)
  // Search hangs from the upper part of the screen. A low screen shows it shorter than it is, down
  // to the height that still holds what each state is about.
  const LOW = 312, LOW_PANE = 364
  const search = $derived.by(() => {
    const pane = paned(scene, prefs), k = Math.min(1, (width - 24) / (pane ? SW : NARROW), (height - 20) / (side ? TALL : small ? 280 : pane ? LOW_PANE : LOW))
    const tall = Math.min(TALL, (height - 20) / k)
    return { k, tall, top: Math.max(10, (height - tall * k) * .3) }
  })
  // A state plays for as long as someone is likely to be watching it. After that the screen holds
  // its last frame, and the pointer or any change sets it going again.
  let over = $state(false), rested = $state(false)
  provideRest({ get on() { return rested } })
  const shown = $derived(JSON.stringify(prefs))
  $effect(() => {
    void [scene, surface, shown, connectorPage, agentPage, back, closed]
    rested = false
    if (over || calm) return
    const id = window.setTimeout(() => rested = true, REST_AFTER)
    return () => clearTimeout(id)
  })
  const fitNotch = (other: Snapshot) => Math.min((side ? 1 : small ? .42 : .59) * notchScale[other.preferences.notch_scale], (width - 24) / NW)
  // How large each surface is drawn, by what the switch has brought forward.
  const scale = $derived.by(() => {
    const fit = (k: number, w: number) => Math.min(k, (width - 24) / w)
    if (side) {
      const all = surface === 'all', dock = Math.min(1, (width - 40) / dockWide), notch = fit(notchScale[prefs.notch_scale], NW)
      if (connectorPage) return { dock: 0, notch, search: 0 }
      if (agentPage) return { dock, notch, search: 0 }
      return { dock: all || surface === 'dock' ? dock : 0, notch: all || surface === 'notch' ? notch : 0, search: surface === 'search' || all && scene === 'Searching' ? search.k : 0 }
    }
    if (connectorPage) return { dock: 0, notch: fit(small ? .48 : .89, NW), search: 0 }
    if (agentPage) return { dock: fit(small ? .42 : .68, dockWide), notch: fit(small ? .34 : .68, NW), search: 0 }
    if (surface === 'side') return { dock: 0, notch: 0, search: 0 }
    if (surface === 'dock') return { dock: switching ? 0 : fit(small ? .72 : 1, dockWide), notch: 0, search: 0 }
    if (surface === 'notch') return { dock: 0, notch: fit(voiceDetail && small ? Math.min(.74, .68 * notchScale[prefs.notch_scale]) : Math.min(small ? .49 : .91,(small ? .45 : .84) * notchScale[prefs.notch_scale]), NW), search: 0 }
    if (surface === 'search') return { dock: 0, notch: 0, search: search.k }
    return { dock: fit(small ? .5 : .64, dockWide), notch: fit((small ? .42 : .59) * notchScale[prefs.notch_scale], NW), search: !small && scene === 'Searching' ? search.k * .8 : 0 }
  })
  // The other look slides in from the right as far as the middle. When it is chosen it goes on to
  // cover the rest, and when it is not it goes back the way it came. Then it is taken away.
  let beside = $state.raw<typeof versus>()
  let cut = $state(100)
  $effect(() => {
    if (versus) {
      const fresh = !untrack(() => beside)
      beside = versus
      // A new layer has to stand at the edge for a moment before it can slide.
      if (fresh && !calm) requestAnimationFrame(() => requestAnimationFrame(() => { if (versus) cut = 50 }))
      else cut = 50
    } else if (untrack(() => beside)) {
      cut = untrack(() => beside!.tone) === tone ? 0 : 100
      if (calm) beside = undefined
    }
  })
  function slid(e: TransitionEvent) {
    if (e.propertyName !== '--cut' || versus) return
    beside = undefined
    cut = 100
  }
  const states = $derived(
    surface === 'side' ? ['Rest',...VIEWS.map(([view]) => view)] :
    surface === 'search' ? ['Rest','Searching','Preview','Answer','Shelf','Files','Actions'] :
    surface === 'dock' ? ['Rest','Hover','Launch',...(overview ? [] : [...(prefs.window_previews?['Preview']:[]),...(switcher?['Switcher']:[]),...(prefs.monitor_agents && prefs.dock_agent_badges?['Agents']:[]),...(prefs.show_clock?['Clock']:[]),...(prefs.show_weather?['Weather']:[])])] :
    surface === 'notch' ? onvoice ? ['Rest','Listening','Thinking','Speaking','Searching'] :
      ['Rest','Hover','Expanded','Listening','Searching','Recording'] :
    ['Rest','Hover','Launch','Listening','Searching']
  )
  /** What a state is called on the surface where its own name says too little. */
  const LABELS: Record<string, string> = { notchSearching: 'Web', sideRest: 'Tab', searchRest: 'Home', searchSearching: 'Results' }
  function choose(next:string){
    surface=next
    if(!states.includes(scene)) scene='Rest'
  }
  function play(next: string) {
    scene = next
    onscene?.(next)
  }
</script>

<div class="stage" class:overview class:gallery={gallery && !side} class:closed class:small class:compact class:side class:voiceDetail class:rested
  class:instruments class:deep class:switching class:stacked class:tall={instruments || deep || surface==='side'} class:expanded={prefs.preview_layout==='Expanded'} role="region" aria-label="Live desktop preview" style:--ox="{ox}px" style:--oy="{oy}px"
  onpointerenter={() => over = true} onpointerleave={() => over = false}>
  <div class="body" style:--ox="{ox}px" style:--oy="{oy}px">
  <div class="screen {back}" bind:clientWidth={width} style:height="{height}px" style:background-image={back === 'Yours' ? `url(${wallpaper})` : undefined} inert={closed}>
    {#if back==='Theme'||back==='Bright'}
      {@const place = back==='Bright' ? BRIGHT : tone}
      <div class="sky"><Vista tone={place} {...drawn} {calm} follow={!prefs.balanced_motion} turns speed={tempo[prefs.animation_speed]}/></div>
    {:else if back === 'Busy'}
      <div class="clutter" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
    {/if}
    {#if surface==='side' || prefs.side_notch && surface==='notch' && !onvoice && !agentPage && !connectorPage && !closed}
      <SidePreview {source} look={skin.side} scene={surface==='side' ? scene : 'Rest'} {width} {height} {calm} real={side}/>
    {/if}
    <div class="slot top" class:away={!scale.notch} inert={!scale.notch} style:--scale={scale.notch || .62} style:--w="{NW}px">
      <NotchPreview {mood} {source} {icons} visible={!closed && scale.notch > 0} look={skin.notch} hover={scene === 'Hover'} {calm} onchange={onvoice}/>
    </div>
    <div class="slot mid" class:away={!scale.search} style:--scale={scale.search || .5} style:--w="{SW}px" style:--fall="{search.top}px">
      {#if scale.search > 0 || seenSearch}
        <SearchPreview {source} look={skin.search} {icons} {scene} visible={!closed && scale.search > 0} tall={search.tall} {calm}/>
      {/if}
    </div>
    <div class="slot foot" class:away={!scale.dock} inert={!scale.dock} style:--scale={scale.dock || .64} style:--w="{DW}px" style:--sink="{DH - FLOOR}px">
      <DockPreview {source} {icons} look={skin.dock} tip={skin.popups} card={skin.card} {time} {scene} visible={!closed && scale.dock > 0} {calm} bind:wide={dockWide} view={[width / (scale.dock || 1), height / (scale.dock || 1)]}/>
    </div>
    {#if switching && !closed}
      <!-- Beside the settings the Dock stays in sight under it. -->
      <SwitcherPreview {snapshot} {icons} look={skin.card} {width} height={height - (side ? 96 * scale.dock : 0)} {calm}/>
    {/if}
    {#if beside && gallery}
      <div class="versus" style:--cut={cut} ontransitionend={slid}>
        <div class="other"><Desk snapshot={beside.snapshot} tone={beside.tone} {icons} {time} dock={scale.dock} notch={fitNotch(beside.snapshot)} floor={FLOOR} {calm}/></div>
        <i class="seam"></i>
        <span class="tag now">Now</span><span class="tag then">{beside.name}</span>
      </div>
    {/if}
  </div>
  <div class="tools" bind:offsetHeight={shelf}>
    {#if connectorPage}
      <Segmented label="Connector preview" value={scene} onchange={play} options={[{value:'Lookup',label:'Read lookup'},{value:'Write',label:'Confirm write'}]}/>
    {:else if agentPage}
      <Segmented label="Agent preview" value={scene} onchange={play} options={[{value:'Agents',label:'Agents'},{value:'Ears',label:'Side ears'}]}/>
    {:else}
    {#if overview}
    <Segmented label="Surface on stage" value={surface} onchange={choose}
      options={[{ value: 'all', label: 'All' }, { value: 'dock', label: 'Dock' }, { value: 'notch', label: 'Notch' }, { value: 'search', label: 'Search' }]}/>
    {/if}
    {#if !gallery}
    <span data-moods>
      <Segmented fades label="State on stage" value={scene==='Hub'?'Expanded':scene} onchange={play}
        options={states.map(value => ({ value, label: LABELS[surface + value] ?? value }))}/>
    </span>
    {/if}
    {/if}
    <div class="ends">
    <div class="grounds" role="radiogroup" aria-label="Desktop behind the surfaces">
      {#each grounds as [id, name]}
        <button role="radio" aria-checked={back === id} title="{name} desktop" aria-label="{name} desktop" class={id}
          style:background-image={id === 'Yours' ? `url(${wallpaper})` : undefined} onclick={() => ground = id}>{#if id==='Theme'||id==='Bright'}<Vista tone={id==='Bright'?BRIGHT:tone} calm/>{/if}</button>
      {/each}
    </div>
    <button class="fold" aria-expanded={!closed} aria-label={closed ? 'Show the desktop preview' : 'Hide the desktop preview'} title={closed ? 'Show preview' : 'Hide preview'} onclick={() => closed = !closed}>
      <Icon name={closed ? 'down' : 'up'} size={15}/>
    </button>
    </div>
  </div>
  </div>
</div>

<style>
  /* The stage holds its full height in the page while the screen inside it shrinks, so scrolling
     never moves the content it is pinned over. */
  .stage {position:sticky;top:0;z-index:1;height:279px;pointer-events:none}
  .rested :global(:is(*,::before,::after)) {animation-play-state:paused!important}
  .stage.deep {height:327px}
  .stage.gallery:not(.closed){height:196px}
  .stage.gallery.compact:not(.closed){height:132px}
  .stage.gallery:not(.closed) .body{padding-bottom:9px}
  .gallery:not(.closed) .tools {position:absolute;left:12px;right:12px;top:17px;padding:0;pointer-events:none}
  .gallery:not(.closed) .tools :global(.seg),.gallery:not(.closed) .tools .grounds,.gallery:not(.closed) .tools .fold {
    pointer-events:auto;color:white;--text:white;--text-2:#eeeeff;--text-rgb:255 255 255;--segment:#ffffff2b;--border-lit:#ffffff2b;background:#101014c4;
    border-radius:var(--c-md,8.5px);border:1px solid #ffffff2e;box-shadow:inset 0 1px 0 #ffffff14,0 1px 5px #0002}
  .gallery:not(.closed) .grounds {padding:4px;gap:4px}
  .gallery:not(.closed) .grounds button {width:24px;height:24px;border-radius:calc(var(--c-md,8.5px) - 3px)}
  .gallery:not(.closed) .grounds button[aria-checked=true]{box-shadow:none;outline-color:white!important}
  .gallery:not(.closed) .tools .fold{width:32px;height:32px}
  .stage.compact {height:179px;background:var(--bg-canvas)}
  .stage.small:not(.closed) .body{box-shadow:0 9px 16px -17px #0007}
  .stage.compact.voiceDetail:not(.closed,.side) {height:217px}
  .stage.compact.tall:not(.closed,.side) {height:221px}
  .stage.closed {height:58px}
  /* The second row of tools: atelier.css adds as much to where a jump in the page stops. */
  .stage.stacked {box-sizing:content-box;padding-bottom:35px}
  /* Beside the settings the stage is as tall as its screen and tools, and nothing passes under it. */
  .stage.side,.stage.side.closed {position:sticky;top:18px;height:auto;pointer-events:auto}
  .stage.side .body {padding:0;background:none}
  .stage.side .tools {flex-wrap:wrap;row-gap:8px;padding-bottom:0}
  .body {pointer-events:auto;padding:5px 0 0;background:var(--bg-canvas)}
  /* Clip, not hidden: the surfaces stand wider than the screen, and nothing may scroll it to them. */
  .screen {position:relative;overflow:clip;border-radius:18px;background-size:cover;background-position:50% 60%;
    box-shadow:inset 0 0 0 1px rgb(255 255 255 / .1),0 9px 18px -13px #0007;transition:height var(--tempo) var(--ease-out)}
  .screen::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .12);pointer-events:none}
  .sky {position:absolute;inset:0}
  /* Contour lines are a ground, so they stay behind what stands on them. */
  :global(.window.focus) .sky {opacity:.55}
  :global(.window.focus.light) .sky {opacity:.8}
  :global(.window.focus.light) .screen.Theme {background-color:#fbfbfc}
  .Theme {background-color:#050507}
  .Bright {background-image:radial-gradient(80% 120% at 20% 110%,#ffd9b8 0,transparent 60%),radial-gradient(70% 110% at 88% -10%,#bfe0ff 0,transparent 64%),linear-gradient(160deg,#f6f3ee,#e9eef6)}
  .Busy {background-image:linear-gradient(135deg,#19324d,#4a2a59 46%,#7a3b33)}
  .clutter i {position:absolute;border-radius:6px;box-shadow:0 8px 18px -6px rgb(0 0 0 / .6)}
  .clutter i:nth-child(1) {left:4%;top:9%;width:40%;height:124%;background:linear-gradient(#e7e7ec 0 20px,transparent 0),repeating-linear-gradient(#fbfbfd 0 9px,#c9cbd6 9px 12px)}
  .clutter i:nth-child(2) {left:34%;top:34%;width:36%;height:96%;background:linear-gradient(#22232b 0 20px,transparent 0),conic-gradient(from 40deg at 30% 60%,#f0b44c,#ef6f8a,#7e7bf3,#48c7b3,#f0b44c)}
  .clutter i:nth-child(3) {right:3%;top:-14%;width:31%;height:92%;background:linear-gradient(#1b1c22 0 20px,transparent 0),repeating-linear-gradient(90deg,#15161b 0 15px,#2c7be5 15px 22px,#15161b 22px 31px,#e3586c 31px 35px)}
  .clutter i:nth-child(4) {right:9%;bottom:-30%;width:27%;height:70%;background:linear-gradient(#fff 0 20px,transparent 0),linear-gradient(120deg,#ffe27a,#ff8f6b)}

  /* Each surface keeps its place on the screen and its own scale. A surface the switch has put
     away slides off its edge, so a glass never fades over nothing. */
  .slot {position:absolute;left:50%;width:var(--w);margin-left:calc(var(--w) / -2);display:grid;justify-items:center;
    transition:transform var(--tempo) var(--ease-out),visibility 0s}
  .slot.away {visibility:hidden;transition:transform var(--tempo) var(--ease-out),visibility 0s var(--tempo)}
  .top {top:0;transform-origin:50% 0;transform:scale(var(--scale))}
  .top.away {transform:translateY(-110%) scale(var(--scale))}
  .foot {bottom:calc(var(--sink) * var(--scale) * -1);transform-origin:50% 100%;transform:scale(var(--scale))}
  .foot.away {transform:translateY(110%) scale(var(--scale))}
  .mid {top:var(--fall);transform-origin:50% 0;transform:scale(var(--scale))}
  .mid.away {transform:translateY(16px) scale(calc(var(--scale) * .94))}

  /* Two looks side by side, with a seam between them. */
  .versus {position:absolute;inset:0;border-radius:inherit;overflow:clip;pointer-events:none;transition:--cut var(--tempo) var(--ease-out)}
  .other {position:absolute;inset:0;clip-path:inset(0 0 0 calc(var(--cut) * 1%))}
  .seam {position:absolute;top:0;bottom:0;left:calc(var(--cut) * 1%);width:2px;margin-left:-1px;background:#fff;box-shadow:0 0 0 1px #0004,0 0 14px #0006}
  .tag {position:absolute;bottom:12px;padding:3px 9px;font:570 12px/18px var(--face-ui);color:#fff;background:#0c0c10c9;border-radius:var(--c-sm,6.5px);box-shadow:inset 0 0 0 1px #ffffff2b;opacity:calc((100 - var(--cut)) / 50)}
  .now {left:12px}
  .then {right:12px}
  :global(.window.dither) .versus {transition-timing-function:steps(12)}
  :global(.window.dither) .seam {width:4px;margin-left:-2px;background:repeating-linear-gradient(#fff 0 2px,transparent 2px 4px)}
  :global(.window.focus) .seam {width:1px}
  :global(.window.still) .versus {transition:none}

  .tools {display:flex;align-items:center;gap:8px;padding:12px 0 16px}
  .tools [data-moods] {min-width:0}
  .side.deep.instruments .tools [data-moods] {flex:0 0 100%}
  .side.deep.instruments .tools [data-moods] :global(.seg) {width:fit-content}
  .tools [data-moods] :global(.seg) {display:flex}
  .tools :global(.seg) {flex-shrink:0}
  .closed .tools {padding-top:0}
  /* The backgrounds and the fold go to the next row together. */
  .ends {display:flex;flex:none;align-items:center;gap:inherit;margin-left:auto}
  .gallery .ends {display:contents}
  .grounds {display:flex;flex:none;gap:6px;margin-left:auto}
  .grounds button {position:relative;overflow:hidden;width:28px;height:24px;border-radius:var(--c-sm,6.5px);background-size:cover;background-position:center;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .2)}
  .grounds button:hover:not(:disabled) {background-color:transparent;transform:scale(1.08)}
  .grounds [aria-checked=true] {box-shadow:inset 0 0 0 1px rgb(0 0 0 / .3),0 0 0 2px var(--bg-canvas),0 0 0 3.5px var(--primary-bg)}
  .fold {width:28px;height:28px;color:var(--text-2);border:1px solid var(--border);border-radius:var(--c-md,8.5px)}
  @media(max-width:1180px){
    .tools {gap:7px;flex-wrap:wrap}
    .tools :global(.seg button[role=radio]) {padding-inline:6px}
    .grounds button {width:24px}
  }
  @media(max-width:1024px){
    .stage.overview:not(.gallery,.closed) {height:319px}
    .stage.overview.deep:not(.closed) {height:367px}
    .stage.overview.deep.compact:not(.closed) {height:261px}
    .stage.overview.closed:not(.gallery) {height:98px}
    .overview .tools [data-moods] {order:1;width:100%}
    .gallery:not(.closed) .tools :global(.seg button[role=radio]) {padding-inline:4px}
  }
</style>
