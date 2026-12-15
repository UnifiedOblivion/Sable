<script lang="ts">
  /** The desktop stage: the Notch, Search and the Dock on one small screen, in the looks chosen
   *  below it. It stays pinned while the page scrolls and shrinks out of the way; the switch
   *  brings one surface forward, the chips play its states, and the background chips put it over
   *  a dark, a bright and a busy desktop to check the material holds up. */
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import DockPreview, { W as DW, H as DH } from './DockPreview.svelte'
  import NotchPreview, { W as NW } from './NotchPreview.svelte'
  import SearchPreview, { W as SW, H as SH } from './SearchPreview.svelte'
  import { brief, lookOf, sheet, tiles, notchScale, whisperAvailable, type Snapshot } from './shell'

  let { connectorPage = false, agentPage = false, snapshot, icons, wallpaper, time, scene = $bindable('Rest'), surface = $bindable('all'), scrolled = false, compact = false, calm = false, onscene, onvoice }: {
    connectorPage?: boolean
    agentPage?: boolean; snapshot: Snapshot; icons: Record<string, string>; wallpaper?: string | null; time: string
    scene?: string; surface?: string; scrolled?: boolean; compact?: boolean; calm?: boolean; onscene?: (scene: string) => void
    onvoice?: (patch: Partial<Snapshot['preferences']>) => void
  } = $props()
  // The screen is small once the page has scrolled, and from the start on a page that only
  // needs a glance at the desktop.
  const small = $derived(scrolled || compact)

  const FLOOR = 172
  const prefs = $derived(snapshot.preferences)
  const pins = $derived(tiles(snapshot.dock_pins))
  const dockPins = $derived(snapshot.dock_pins.filter(p => !p.open_only || prefs.show_open_apps))
  let ground = $state('')
  let closed = $state(false)
  let width = $state(800)
  const grounds = $derived([...(wallpaper ? [['Yours', 'Yours']] : []), ['Dark', 'Dark'], ['Bright', 'Bright'], ['Busy', 'Busy']] as [string, string][])
  const back = $derived(grounds.some(([g]) => g === ground) ? ground : grounds[0][0])
  const skin = $derived({
    dock: sheet(snapshot.materials, lookOf(prefs, 'dock'), prefs.accent),
    notch: sheet(snapshot.materials, lookOf(prefs, 'notch'), prefs.accent),
    search: sheet(snapshot.materials, lookOf(prefs, 'search'), prefs.accent),
    popups: sheet(snapshot.materials, lookOf(prefs, 'popups'), prefs.accent),
  })
  const mood = $derived(({ Actions: 'Rest', Rest: 'Rest', Hover: 'Rest', Launch: 'Rest', Searching: 'Searching Web' } as Record<string, string>)[scene] ?? scene)
  const placed = (where: 'notch' | 'search') => prefs.controls.filter(c => c[where])
    .map(c => snapshot.controls.find(x => x.id === c.id)).filter(c => c?.status != null)
    .map(c => [c!.label, brief(c!.status!)] as [string, string])
  const height = $derived(closed ? 0 : small ? 132 : 236)
  // How large each surface is drawn, by what the switch has brought forward.
  const scale = $derived.by(() => {
    const fit = (k: number, w: number) => Math.min(k, (width - 24) / w)
    if (connectorPage) return { dock: 0, notch: fit(small ? .48 : .89, NW), search: 0 }
    if (agentPage) return { dock: fit(small ? .42 : .68, DW), notch: fit(small ? .34 : .68, NW), search: 0 }
    if (surface === 'dock') return { dock: fit(small ? .72 : 1, DW), notch: 0, search: 0 }
    if (surface === 'notch') return { dock: 0, notch: fit((small ? .45 : .84) * notchScale[prefs.notch_scale], NW), search: 0 }
    if (surface === 'search') return { dock: 0, notch: 0, search: fit(small ? .52 : .9, SW) }
    return { dock: fit(small ? .5 : .64, DW), notch: fit((small ? .42 : .59) * notchScale[prefs.notch_scale], NW), search: !small && scene === 'Searching' ? fit(.5, SW) : 0 }
  })
  function play(next: string) {
    scene = next
    onscene?.(next)
  }
</script>

<div class="stage" class:closed class:compact role="region" aria-label="Live desktop preview">
  <div class="body">
  <div class="screen {back}" bind:clientWidth={width} style:height="{height}px" style:background-image={back === 'Yours' ? `url(${wallpaper})` : undefined} inert={closed}>
    {#if back === 'Busy'}
      <div class="clutter" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
    {/if}
    <div class="slot top" class:away={!scale.notch} style:--k={scale.notch || .62} style:--w="{NW}px">
      <NotchPreview {mood} {prefs} visible={!closed && scale.notch > 0} style={prefs.notch_style} visual={prefs.voice_visual} animate={prefs.animate_avatar && !calm && !closed && scale.notch > 0} peek={prefs.notch_peek}
        onchange={onvoice} fallback={prefs.local_stt_engine === 'Whisper' && !whisperAvailable(snapshot.voice, prefs.local_whisper_model)}
        look={skin.notch} hover={scene === 'Hover'} {calm} quick={placed('notch')}/>
    </div>
    <div class="slot mid" class:away={!scale.search} style:--k={scale.search || .5} style:--w="{SW}px" style:--h="{SH}px">
      <SearchPreview {prefs} look={skin.search} {pins} {icons} {scene} quick={placed('search')} pane={prefs.preview_pane && surface === 'search' && !small}/>
    </div>
    <div class="slot foot" class:away={!scale.dock} style:--k={scale.dock || .64} style:--w="{DW}px" style:--sink="{DH - FLOOR}px">
      <DockPreview {prefs} pins={dockPins} weather={snapshot.weather} {icons} look={skin.dock} tip={skin.popups} {time} {scene} {calm}/>
    </div>
  </div>
  <div class="tools">
    {#if connectorPage}
      <Segmented label="Connector preview" value={scene} onchange={play} options={[{value:'Lookup',label:'Read lookup'},{value:'Write',label:'Confirm write'}]}/>
    {:else if agentPage}
      <Segmented label="Agent preview" value={scene} onchange={play} options={[{value:'Agents',label:'Sessions'},{value:'Ears',label:'Side ears'}]}/>
    {:else}
    <Segmented label="Surface on stage" value={surface} onchange={v => surface = v}
      options={[{ value: 'all', label: 'All surfaces' }, { value: 'dock', label: 'Dock' }, { value: 'notch', label: 'Top Notch' }, { value: 'search', label: 'Search' }]}/>
    <span data-moods>
      <Segmented label="State on stage" value={scene} onchange={play}
        options={(surface === 'search' ? ['Rest', 'Hover', 'Searching', 'Actions'] : surface === 'notch' ? ['Rest', 'Hover', 'Expanded', 'Listening', 'Searching', 'Recording'] : ['Rest', 'Hover', 'Launch', 'Listening', 'Searching']).map(value => ({ value, label: value }))}/>
    </span>
    {/if}
    <div class="grounds" role="radiogroup" aria-label="Desktop behind the surfaces">
      {#each grounds as [id, name]}
        <button role="radio" aria-checked={back === id} title="{name} desktop" aria-label="{name} desktop" class={id}
          style:background-image={id === 'Yours' ? `url(${wallpaper})` : undefined} onclick={() => ground = id}></button>
      {/each}
    </div>
    <button class="fold" aria-expanded={!closed} aria-label={closed ? 'Show the desktop preview' : 'Hide the desktop preview'} title={closed ? 'Show preview' : 'Hide preview'} onclick={() => closed = !closed}>
      <Icon name={closed ? 'down' : 'up'} size={15}/>
    </button>
  </div>
  </div>
</div>

<style>
  /* The stage holds its full height in the page while the screen inside it shrinks, so scrolling
     never moves the content it is pinned over. */
  .stage {position:sticky;top:0;z-index:1;height:306px;pointer-events:none}
  .stage.compact {height:202px}
  .stage.closed {height:58px}
  .body {pointer-events:auto;padding:14px 0 0;background:linear-gradient(var(--bg-canvas) calc(100% - 12px),transparent)}
  .screen {position:relative;overflow:hidden;border-radius:12px;background-size:cover;background-position:50% 60%;
    box-shadow:inset 0 0 0 1px rgb(255 255 255 / .1),0 18px 30px -22px #000;transition:height 300ms var(--ease-out)}
  .screen::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .12);pointer-events:none}
  .Dark {background-image:radial-gradient(90% 120% at 78% 108%,#3a2d78 0,transparent 58%),radial-gradient(70% 110% at 12% -12%,#1d3b5c 0,transparent 62%),linear-gradient(160deg,#10111c,#07070c)}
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
  .top {top:0;transform-origin:50% 0;transform:scale(var(--k))}
  .top.away {transform:translateY(-110%) scale(var(--k))}
  .foot {bottom:calc(var(--sink) * var(--k) * -1);transform-origin:50% 100%;transform:scale(var(--k))}
  .foot.away {transform:translateY(110%) scale(var(--k))}
  .mid {top:50%;height:var(--h);margin-top:calc(var(--h) / -2);transform:scale(var(--k))}
  .mid.away {transform:translateY(16px) scale(calc(var(--k) * .94))}

  .tools {display:flex;align-items:center;gap:10px;padding:10px 0 14px}
  .closed .tools {padding-top:0}
  .grounds {display:flex;gap:5px;margin-left:auto}
  .grounds button {width:24px;height:24px;border-radius:6px;background-size:cover;background-position:center;box-shadow:inset 0 0 0 1px rgb(255 255 255 / .2)}
  .grounds button:hover:not(:disabled) {background-color:transparent;transform:scale(1.08)}
  .grounds [aria-checked=true] {box-shadow:inset 0 0 0 1px rgb(0 0 0 / .3),0 0 0 2px var(--bg-canvas),0 0 0 3.5px var(--primary-bg)}
  .fold {width:28px;height:28px;color:var(--text-2);border:1px solid var(--border)}
  @media(max-width:1180px){
    .tools {gap:8px;flex-wrap:wrap}
    .tools :global(.seg button[role=radio]) {padding-inline:5px}
    .grounds button {width:21px;height:21px}
  }
  @media(max-width:1024px){
    .stage {height:346px}
    .stage.compact {height:242px}
    .stage.closed {height:98px}
    .tools [data-moods] {order:1;width:100%}
  }
</style>
