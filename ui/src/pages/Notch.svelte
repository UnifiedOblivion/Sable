<script lang="ts">
  import Arrange from '../Arrange.svelte'
  import DisplayRow from '../DisplayRow.svelte'
  import HubFavourite from '../HubFavourite.svelte'
  import Icon from '../Icon.svelte'
  import Optic from '../Optic.svelte'
  import Pictures from '../Pictures.svelte'
  import Preview from '../Preview.svelte'
  import Segmented from '../Segmented.svelte'
  import Select from '../Select.svelte'
  import SpringCurve from '../SpringCurve.svelte'
  import Switch from '../Switch.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Range from '../Range.svelte'
  import Choice from '../Choice.svelte'
  import { SHOULDERS } from '../NotchPreview.svelte'
  import { WIDGETS, ms, options, px, settings, type Item } from '../settings'
  import { HUB_DEFAULTS, HUB_MOST, HUB_TIMERS, HUB_TOOLS, NOTCH_ORDER, NOTCH_PARTS, WIDGET_NAMES, hubKey, hubName, temperature, tiles, type HubAction, type HubItem, type NotchPart, type Prefs } from '../shell'
  let { chapter, scene, play, newTimer }: { chapter: string; scene: string; play: (state: string) => void; newTimer: () => void } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot)
  const many = $derived(snapshot.displays.length > 1)
  // Choices labelled by their figure. The row names the one in use.
  const delays: Item[] = [['Instant', '60 ms', 'Instant'], ['Quick', '130 ms', 'Quick'], ['Natural', '220 ms', 'Natural'], ['Deliberate', '420 ms', 'Deliberate'], ['Patient', '700 ms', 'Patient']]
  const scales: Item[] = [['Small', '82%', 'Small'], ['Compact', '90%', 'Compact'], ['Balanced', '100%', 'Balanced'], ['Expansive', '112%', 'Expansive'], ['Large', '124%', 'Large'], ['Wide', '136%', 'Wide']]
  const shapes = [['HardwareNotch', 'Hardware notch', 'Hangs from the screen edge.'], ['FloatingPill', 'Floating pill', 'Sits just below the edge.'], ['MinimalHairline', 'Minimal hairline', 'A thin line until you reach for it.']]
  const shoulders = (['Tight', 'Natural', 'Broad'] as const).map(value => ({ value, label: value }))
  const visuals = [['Aurora', 'Aurora Silk', 'Ribbons that swell with your voice.'], ['Halftone', 'Halftone Matrix', 'Dots stacked by loudness.'], ['StudioBars', 'Studio Bars', 'A meter with falling peaks.'],
    ['Horizon', 'Horizon', 'Light rising over a dark edge.'], ['Ripple', 'Ripple', 'Rings that leave the voice.']]
  // The visualizer under the pointer plays. The others hold still.
  let over = $state('')

  // The resting line: each part shows what it would read right now.
  const restDefault = $derived(prefs.notch_order.every((part, i) => part === NOTCH_ORDER[i]))
  const restAny = $derived(prefs.notch_date || prefs.notch_clock || prefs.notch_sky || prefs.notch_temp)
  const restNow = $derived.by((): Record<NotchPart, string> => {
    const sky = snapshot.weather
    return { Date: s.shortDate, Clock: s.time, Sky: sky ? sky.city : 'No reading yet', Temp: sky ? temperature(sky.c, prefs.temperature_unit) : 'No reading yet' }
  })
  function shift<T>(list: T[], from: number, to: number) {
    const next = [...list]
    next.splice(to, 0, ...next.splice(from, 1))
    return next
  }

  // The Hub's favourites.
  const nameOf = (item: HubItem) => hubName(item, snapshot)
  const kindOf = (item: HubItem) => 'Pin' in item ? 'Dock item' : 'Control' in item ? 'Control' : 'Timer' in item ? 'Timer' : 'Sable tool'
  const has = (item: HubItem) => prefs.hub_items.some(i => hubKey(i) === hubKey(item))
  const hubDefault = $derived(prefs.hub_items.length === HUB_DEFAULTS.length && prefs.hub_items.every((v, i) => 'Action' in v && v.Action === HUB_DEFAULTS[i]))
  const hubFull = $derived(prefs.hub_items.length >= HUB_MOST), hubLast = $derived(prefs.hub_items.length < 2)
  /** Add a favourite to the end, or take it out. The Hub keeps at least one and at most eight. */
  function toggleHub(item: HubItem) {
    const key = hubKey(item), on = has(item)
    if (on ? hubLast : hubFull) return
    s.change({ hub_items: on ? prefs.hub_items.filter(i => hubKey(i) !== key) : [...prefs.hub_items, item] })
  }
</script>

{#if chapter === 'Layout'}
  <h2>Resting style</h2>
  <div class="cards" id="s-notch_style" class:found={s.found === 'notch_style'}>
    {#each shapes as [key, title, detail], i}
      {@const chosen = prefs.notch_style === key}
      <button aria-pressed={chosen} class="card" data-set={'notch_style:' + key} onclick={() => s.change({ notch_style: key })}>
        <div class="model">
          <svg viewBox="0 0 200 76" aria-hidden="true">
            <defs><linearGradient id={'rest' + i} x2="0" y2="1"><stop stop-color="#26262c"/><stop offset="1" stop-color="#0c0c10"/></linearGradient></defs>
            <path d="M0 9.5H200" stroke="#ffffff38" stroke-dasharray="1 5"/>
            <path d={key === 'HardwareNotch' ? 'M42 10C50 10 54 13 54 21V35Q54 53 72 53H128Q146 53 146 35V21C146 13 150 10 158 10Z' : key === 'FloatingPill' ? 'M70 17H130A18 18 0 0 1 130 53H70A18 18 0 0 1 70 17Z' : 'M76 18H124A2.5 2.5 0 0 1 124 23H76A2.5 2.5 0 0 1 76 18Z'} fill={'url(#rest' + i + ')'} stroke="#ffffff52"/>
            {#if key !== 'MinimalHairline'}<rect x="92" y="39" width="16" height="2.4" rx="1.2" fill="#f4f4f6" opacity=".5"/>{/if}
          </svg>
        </div>
        <div class="caption">{title}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        <small>{detail}</small>
      </button>
    {/each}
  </div>
  <section class="edge-curve">
    <Row id="notch_shoulder" label="Shoulders" hint={prefs.notch_style === 'HardwareNotch' ? 'How the Notch curves into the edge of the screen.' : 'For the hardware notch, which hangs from the edge.'} off={prefs.notch_style !== 'HardwareNotch'}>
      <Pictures label="Notch shoulders" value={prefs.notch_shoulder} options={shoulders} width={104} height={56} onchange={notch_shoulder => s.change({ notch_shoulder })}>
        {#snippet art(value)}
          {@const e = SHOULDERS[value] * 1.5}
          <svg viewBox="0 0 104 56" class="shoulder"><path class="glow" d="M0 .5H104"/><path d="M{28 - e} 0H{76 + e}C{76 + e * .36} 0 76 {e * .27} 76 {e}V24Q76 38 62 38H42Q28 38 28 24V{e}C28 {e * .27} {28 - e * .36} 0 {28 - e} 0Z"/></svg>
        {/snippet}
      </Pictures>
    </Row>
  </section>
  <h2>Where and when</h2>
  <section>
    <Choice field="notch_visibility" label="Show Top Notch" items={[['Always', 'Always'], ['Edge', 'On hover'], ['Activity', 'Activity only']]} hint="On hover reveals it at the top center. Activity only includes active agents and running timers."/>
    {#if many}<DisplayRow id="s-notch_screens" what="Top Notch" value={prefs.notch_screens} displays={snapshot.displays} found={s.found === 'notch_screens'} onchange={v => s.change({ notch_screens: v })}/>{/if}
    <Range field="notch_width" label="Resting width" min={92} max={340} step={2} format={px} hint="The listening view expands to fit your transcript."/>
    <Choice field="notch_scale" label="Notch scale" items={scales} hint={prefs.notch_scale + '. Sizes the Notch and its panels together.'}/>
  </section>
  <h2>Opening it</h2>
  <section>
    <Choice field="notch_trigger" label="Notch trigger" items={[['HoverAndClick', 'Hover & Click'], ['ClickOnly', 'Click only']]}/>
    <Choice field="hover_open_delay" label="Hover open delay" items={delays} off={prefs.notch_trigger === 'ClickOnly'} hint={prefs.hover_open_delay + '. How long the pointer rests before the Notch opens.'}/>
    <Toggle field="notch_peek" label="Notch hover peek" hint="The resting Notch widens and breathes under the pointer."/>
  </section>
{:else if chapter === 'Resting line'}
  <h2>What it shows at rest<button class="add" disabled={restDefault} onclick={() => s.change({ notch_order: NOTCH_ORDER })}>Reset order</button></h2>
  <section id="s-notch_order" class:found={s.found === 'notch_order'}>
    <Arrange items={prefs.notch_order} key={p => p} name={p => NOTCH_PARTS[p][0]} label="Parts of the resting line" still={s.still}
      note={p => prefs[NOTCH_PARTS[p][1]] ? restNow[p] : 'Off'} onmove={(from, to) => s.change({ notch_order: shift(prefs.notch_order, from, to) })}>
      {#snippet tile(part)}
        {@const [name, field, glyph] = NOTCH_PARTS[part]}
        <span class="part" class:idle={!prefs[field]}>{#if part === 'Sky' && snapshot.weather}<Optic name={snapshot.weather.sky} size={26}/>{:else}<Icon name={glyph} size={20}/>{/if}<b>{part === 'Sky' ? 'Sky' : restNow[part]}</b><small>{name}</small></span>
      {/snippet}
    </Arrange>
    {#each NOTCH_ORDER as part}
      {@const [name, field, glyph] = NOTCH_PARTS[part]}
      <div class="row part-row" id={'s-' + field} class:found={s.found === field}><Icon name={glyph} size={18}/><span>{name}<small>{restNow[part]}</small></span>
        <Switch label={name} checked={prefs[field]} onchange={v => s.change({ [field]: v })}/></div>
    {/each}
    <div class="row status">The Notch widens just enough to fit, even in Hairline. Weather uses the Dock location; Auto uses GeoJS to estimate your city by IP.</div>
    {#if restAny}
      <Row label="Shared with the Dock" hint={[prefs.notch_clock ? prefs.clock_format === 'Hour12' ? '12-hour' : '24-hour' : '', prefs.notch_sky || prefs.notch_temp ? snapshot.weather?.city ?? (prefs.weather_location || 'Auto') : '', prefs.notch_temp ? prefs.temperature_unit === 'Celsius' ? '°C' : '°F' : ''].filter(Boolean).join(' · ') || 'Clock format, location and units'}>
        <button class="add" onclick={() => s.jump(1, prefs.notch_sky || prefs.notch_temp ? 'weather_location' : 'clock_format')}>Clock & weather…</button>
      </Row>
    {/if}
  </section>
  <h2>While something runs</h2>
  <section>
    <Toggle field="now_playing_side_ears" label="Now playing side ears" hint="Show cover art and levels while playing. Swipe sideways to skip tracks."/>
    <Toggle field="notch_timer" label="Timer countdown" hint="Show the next timer due with a Stop button. Your usual view returns when it ends."/>
    <Row label="Timers" hint={prefs.desktop_actions ? 'Ask “Start a timer for 15 minutes” or set one in Notes & Alerts.' : 'Start a countdown in Notes & Alerts.'}><button class="add" onclick={newTimer}>Set a timer…</button></Row>
  </section>
{:else if chapter === 'Hub'}
  <h2>Favorites<span class="count">{prefs.hub_items.length} of {HUB_MOST}</span><button class="add" disabled={hubDefault} onclick={() => s.change({ hub_items: HUB_DEFAULTS.map(Action => ({ Action })) })}>Reset</button></h2>
  <section id="s-hub_shortcuts" class:found={s.found === 'hub_shortcuts'}>
    <Arrange items={prefs.hub_items} key={hubKey} name={nameOf} note={kindOf} label="Hub favorites" least={1} still={s.still} wrap={prefs.hub_items.length > 5 ? 4 : Math.max(4, prefs.hub_items.length)}
      onmove={(from, to) => s.change({ hub_items: shift(prefs.hub_items, from, to) })} onremove={toggleHub}>
      {#snippet tile(item)}<span class="fav"><HubFavourite {item} icons={s.icons} size={36} label={nameOf(item)}/><b>{nameOf(item)}</b></span>{/snippet}
    </Arrange>
    {#snippet chips(label: string, items: HubItem[])}
      {#if items.length}
        <div class="row adds"><div>{label}</div>
          <div class="chips">
            {#each items as item (hubKey(item))}
              {@const on = has(item)}
              <button aria-pressed={on} disabled={on ? hubLast : hubFull} onclick={() => toggleHub(item)}><Icon name={on ? 'check' : 'plus'} size={13}/>{nameOf(item)}</button>
            {/each}
          </div>
        </div>
      {/if}
    {/snippet}
    {@render chips('Tools', (Object.keys(HUB_TOOLS) as HubAction[]).map(Action => ({ Action })))}
    {@render chips('Dock items', tiles(snapshot.dock_pins.filter(p => !p.open_only)).map(p => ({ Pin: p.id })))}
    {@render chips('Controls', snapshot.controls.map(c => ({ Control: c.id })))}
    {@render chips('Timers', HUB_TIMERS.map(Timer => ({ Timer })))}
    <div class="row status">Up to five stand in one row and more make two. Right-click one in the Notch to swap or remove it.</div>
    <Row label="Widgets in the Hub" hint={(prefs.hub_widgets ?? []).map(k => WIDGET_NAMES[k]).join(', ') || 'None yet'}><button class="add" onclick={() => s.jump(WIDGETS, 'hub_widgets')}>Choose and arrange…</button></Row>
  </section>
  <h2>Opening</h2>
  <section>
    <Row id="default_expanded_tab" label="Open Notch to" hint="Choose the first tab you see when the Notch expands.">
      <Select id="first-panel" label="Open Notch to" value={prefs.default_expanded_tab} onchange={v => s.change({ default_expanded_tab: v as Prefs['default_expanded_tab'] })} options={[
        { value: 'Hub', label: 'Hub', icon: 'grid', desc: 'Favorites and what is playing' }, { value: 'Shelf', label: 'Shelf', icon: 'shelf', desc: 'Captures and files you set aside' },
        { value: 'Controls', label: 'Controls', icon: 'control', desc: 'Volume, brightness and quick switches' }, { value: 'Agents', label: 'Agents', icon: 'agents', desc: 'Sessions at work and waiting' },
        { value: 'Tray', label: 'Tray', icon: 'tray', desc: 'Background apps and the power menu' }, { value: 'RememberLast', label: 'Last used tab', icon: 'history', desc: 'Wherever you left it' }]}/>
    </Row>
    <Toggle field="hub_player_beside" label="Player with favorites" hint="While something plays, playback controls sit above one row of favorites. Turn off to have the two take turns."/>
    <Toggle field="hub_prefer_shortcuts" label="Keep shortcuts in front" off={prefs.hub_player_beside} hint="While media is available, choose Player in the Hub to see playback controls."/>
  </section>
{:else if chapter === 'Voice'}
  <h2>Vocal visualizer</h2>
  <div class="cards visuals" id="s-visualizer" class:found={s.found === 'visualizer'}>
    {#each visuals as [key, title, detail]}
      {@const chosen = prefs.visualizer === key}
      <button aria-pressed={chosen} class="card" data-set={'visualizer:' + key} onclick={() => { s.change({ visualizer: key }); play('Listening') }}
        onpointerenter={() => over = key} onpointerleave={() => over = ''} onfocus={() => over = key} onblur={() => over = ''}>
        <div class="model"><Preview kind={key} zoom={.72} height={26} live={over === key && !s.still} tint={JSON.stringify(prefs.accent)}/></div>
        <div class="caption">{title}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        <small>{detail}</small>
      </button>
    {/each}
  </div>
  <h2>Around it</h2>
  <section>
    <Choice field="edge_light" label="Edge light while listening" items={[['Off', 'Off'], ['Subtle', 'Subtle'], ['Vivid', 'Vivid']]} hint={prefs.edge_light === 'Off' ? 'The screen edge stays dark.' : 'A thin light runs along the top of the screen and rises with your voice.'}/>
    <Row id="states" label="More Notch states" hint="Shown on the stage and on the desktop Notch.">
      <Segmented label="More Notch states" value={scene} options={options([['Glance', 'Glance'], ['Thinking', 'Thinking'], ['Speaking', 'Speaking'], ['Expanded', 'Expanded']])} onchange={play}/>
    </Row>
    <Toggle field="animate_avatar" label="Animate companion and globe"/>
    <Range field="avatar_tempo" label="Companion tempo" min={55} max={170} step={5} off={!prefs.animate_avatar} hint="Adjust the rhythm of Sable’s gestures while keeping audio in sync."/>
  </section>
{:else}
  <h2>How it opens<span>Drag across for pace, up for bounce</span></h2>
  <section>
    <SpringCurve/>
    <div class="finish">
      <Range field="notch_response" label="Transition speed" min={55} max={170} step={5} hint="Separate from the Dock."/>
      <Range field="notch_elasticity" label="Spring bounce" step={5} off={prefs.balanced_motion} hint={prefs.balanced_motion ? 'Balanced motion settles without a bounce.' : 'Raise for a more elastic opening.'}/>
    </div>
  </section>
  <h2>At the screen edge</h2>
  <section class="pairs">
    <Range field="edge_ms" label="Notch reveal time" min={90} max={550} step={10} format={ms} hint="Time to slide in from the top edge."/>
    <Range field="edge_hide_ms" label="Notch hide duration" min={80} max={680} step={10} format={ms} hint="Time to slide out of view."/>
  </section>
  <section>
    <Range field="hover_close_ms" label="Keep panel open" min={100} max={1500} step={20} format={ms} off={prefs.notch_trigger === 'ClickOnly'} hint="Time to wait after leaving a panel opened by hover."/>
  </section>
{/if}

<style>
  .part {display:grid;justify-items:center;align-content:center;gap:4px;min-width:92px;height:76px;padding:0 10px}
  .part b {font:560 13px/16px var(--face-ui);white-space:nowrap}
  .part small {margin:0;font-size:11px}
  .part.idle {opacity:.38}
  .part-row>span {flex:1;display:flex;align-items:baseline;gap:9px}
  .part-row small {margin:0}
  .part-row>:global(svg) {color:var(--text-2);flex:none}
  .edge-curve {margin-top:12px}
  .shoulder {display:block;width:100%;background:linear-gradient(#5b6f9e,#2b3355)}
  .shoulder path {fill:#08080a}
  .shoulder .glow {fill:none;stroke:#fff;stroke-opacity:.4}
  .fav {display:grid;justify-items:center;gap:7px;padding:8px 4px 5px}
  .fav b {max-width:100%;font:500 12px/15px var(--face-ui);color:var(--text-2);overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  h2 .count {margin:0 auto 0 0;padding-left:8px}
</style>
