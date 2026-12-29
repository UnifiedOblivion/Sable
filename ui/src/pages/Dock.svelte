<script lang="ts">
  import Arrange from '../Arrange.svelte'
  import DisplayRow from '../DisplayRow.svelte'
  import Icon from '../Icon.svelte'
  import Notice from '../Notice.svelte'
  import Optic from '../Optic.svelte'
  import Picture from '../Picture.svelte'
  import Pictures from '../Pictures.svelte'
  import Segmented from '../Segmented.svelte'
  import Switch from '../Switch.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Range from '../Range.svelte'
  import Choice from '../Choice.svelte'
  import WaveEditor from '../WaveEditor.svelte'
  import { WIDGETS, ms, options, px, settings, type Patch } from '../settings'
  import { WIDGET_NAMES, dockTools, send, tiles, type Pin, type Prefs } from '../shell'
  let { chapter }: { chapter: string } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot)
  const dither = $derived(prefs.interface_style === 'Dither')
  const many = $derived(snapshot.displays.length > 1)
  const tints: Record<string, number> = { Whisper: .5, Balanced: 1, Defined: 1.7 }

  // Layout
  const shapes = [['Nook', 'Nook', 'Sits on the screen edge.'], ['Rectangular', 'Rectangular', 'Floats with crisp corners.'], ['Pill', 'Pill', 'Floats, fully rounded.']]
  const enabled = $derived(dockTools.filter(key => prefs.dock_suite[key]))
  const mini = $derived([...enabled.map(key => 'suite:' + dockTools.indexOf(key)), ...tiles(snapshot.dock_pins).map(a => a.id)].slice(0, 5))

  // Motion
  const returnMs: Record<string, number> = { UltraGentle: 720, Gentle: 510, Balanced: 300, Crisp: 175 }
  let undo = $state<Patch>()
  const defaults = $derived(snapshot.dock_motion_defaults)
  const changed = $derived(Object.entries(defaults).some(([key, v]) => prefs[key as keyof Prefs] !== v))
  // Moving any of the same settings by hand makes the undo stale.
  let kept = ''
  $effect(() => { const now = JSON.stringify(Object.keys(defaults).map(k => prefs[k as keyof Prefs])); if (undo && kept && now !== kept) undo = undefined })
  function reset() {
    undo = Object.fromEntries(Object.keys(defaults).map(k => [k, prefs[k as keyof Prefs]]))
    kept = JSON.stringify(Object.values(defaults))
    s.change({ ...defaults })
    s.show('dock', 'Hover')
  }
  function restore() {
    if (undo) s.change(undo)
    undo = undefined; kept = ''
    s.show('dock', 'Hover')
  }

  // Items
  const pinned = $derived(snapshot.dock_pins.filter(p => !p.open_only))
  const full = $derived(pinned.length >= snapshot.max_pins)
  const toolNames = ['Dictate', 'Capture', 'Search', 'Settings']
  const shortcuts = $derived([prefs.hotkeys.dictate, prefs.hotkeys.capture_region, prefs.hotkeys.search, 'Ctrl+,'])
  /** What an item without an icon of its own is drawn as, and what it is called under its name. */
  const glyphOf = (pin: Pin) => pin.kind === 'Spacer' ? (pin.style === 'Divider' ? 'divider' : 'spacer')
    : ({ 'widget:volume': 'suite5', 'widget:media': 'suite6', 'widget:system': 'suite4', 'shortcut:recycle-bin': 'bin' } as Record<string, string>)[pin.id]
      ?? (pin.kind === 'Shortcut' || pin.kind === 'Folder' ? 'folder' : 'app')
  const about = (pin: Pin) => [pin.windows ? pin.windows > 1 ? pin.windows + ' windows open' : 'Running' : '', pin.kind && pin.kind !== 'App' ? pin.kind : ''].filter(Boolean).join(' · ')

  // Window switcher
  const layouts = { Grid: 'Show window thumbnails in rows.', Strip: 'Keep every window in one horizontal row.', List: 'Show app icons and full titles in a vertical list.' }
  /** What the keys do while it is open. Two keys on one line do the same thing in two directions. */
  const switcherKeys: [string[], string][] = [[['Shift+Tab'], 'Go back'], [['Arrows'], 'Move'], [['Home', 'End'], 'First or last window'],
    [['Page Up', 'Page Down'], 'Previous or next page'], [['Enter'], 'Switch'], [['Esc'], 'Cancel'], [['Space'], 'Find an app or title']]

  // Clock and weather
  let city = $state<string | null>(null)
  function setCity(value: string) {
    s.change({ weather_location: [...value.replace(/[\x00-\x1f\x7f-\x9f]/g, '').trim()].slice(0, 80).join('') })
    city = null
  }
</script>

{#if chapter === 'Layout'}
  <h2>Shape</h2>
  <div class="cards" id="s-dock_shape" class:found={s.found === 'dock_shape'}>
    {#each shapes as [key, title, detail], i}
      {@const chosen = prefs.dock_shape === key}
      <button aria-pressed={chosen} class="card" data-set={'dock_shape:' + key} onclick={() => s.change({ dock_shape: key })}>
        <div class="model">
          <svg viewBox="0 0 200 76" aria-hidden="true">
            <defs><linearGradient id={'shape' + i} x2="0" y2="1"><stop stop-color="#2b2b32"/><stop offset="1" stop-color="#0c0c10"/></linearGradient></defs>
            <path d={key === 'Nook' ? 'M8 66C20 66 26 60 26 48V31Q26 19 38 19H162Q174 19 174 31V48C174 60 180 66 192 66Z' : key === 'Pill' ? 'M46 19H154A20 20 0 0 1 154 59H46A20 20 0 0 1 46 19Z' : 'M33 19H167Q173 19 173 25V53Q173 59 167 59H33Q27 59 27 53V25Q27 19 33 19Z'} fill={'url(#shape' + i + ')'} stroke="#ffffff52"/>
            {#if key === 'Nook'}<path d="M0 66.5H200" stroke="#ffffff38" stroke-dasharray="1 5"/>{/if}
            <circle cx="100" cy="37" r="19" fill="var(--live)" opacity={.16 * (tints[prefs.hover_tint] ?? 1)}/>
            {#each mini as id, n}
              {@const w = n === 2 ? 23 : 19}
              {#if s.icons[id]}
                {@const k = id.startsWith('suite:') ? 1.28 : 1}
                <image href={s.icons[id]} x={100 + (n - (mini.length - 1) / 2) * 24 - w * k / 2} y={(n === 2 ? 23 : 28) - (k > 1 ? w * .12 : 0)} width={w * k} height={w * k}/>
              {:else}<rect x={100 + (n - (mini.length - 1) / 2) * 24 - w / 2} y={n === 2 ? 24 : 28} width={w} height={w} rx={w * .27} fill={n === 2 ? 'var(--live-2)' : '#ffffff2e'}/>{/if}
            {/each}
            <rect x="95.5" y={key === 'Nook' ? 56 : 51} width="10" height="1.6" fill="white" rx=".8"/>
          </svg>
        </div>
        <div class="caption">{title}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        <small>{detail}</small>
      </button>
    {/each}
  </div>
  <h2>Where and when</h2>
  <section>
    <Choice field="dock_visibility" label="Show Dock" items={[['Always', 'Always'], ['Smart', 'Smart'], ['Edge', 'On hover']]} hint="Smart hides it in maximized windows. Move to the bottom edge to bring it back."/>
    {#if many}<DisplayRow id="s-dock_screens" what="Dock" value={prefs.dock_screens} displays={snapshot.displays} found={s.found === 'dock_screens'} onchange={v => s.change({ dock_screens: v })}/>{/if}
    <Toggle field="hide_windows_taskbar" label="Hide the Windows taskbar" hint="Put the taskbar away on every display while Sable runs. It returns when you turn this off or quit Sable. Start and the Win key keep working."/>
    <Toggle field="screen_edge" label="Align to full screen edge"/>
    <Toggle field="hide_on_fullscreen" label="Hide behind full-screen apps" hint="The Dock steps aside on a display while a full-screen app or game covers it."/>
  </section>
  <h2>Edge timing and placement</h2>
  <section class="pairs">
    <Range field="dock_reveal_ms" label="Dock reveal time" min={90} max={550} step={10} format={ms} hint="How quickly the Dock slides into view."/>
    <Range field="dock_hide_ms" label="Dock hide duration" min={80} max={680} step={10} format={ms} hint="How quickly it slides off screen."/>
    <Range field="edge_band" label="Edge sensitivity" min={1} max={14} format={px} hint="Distance from the top or bottom edge that triggers a reveal."/>
    <Range field="bottom_offset" label="Bottom offset" min={0} max={24} format={px} value={prefs.dock_shape === 'Nook' ? 0 : prefs.bottom_offset} off={prefs.dock_shape === 'Nook'} hint={prefs.dock_shape === 'Nook' ? 'The Nook always sits on the screen edge.' : 'Space between the Dock and the edge.'}/>
  </section>
{:else if chapter === 'Icons'}
  <h2>Icons</h2>
  <section>
    <Choice field="icon_style" label="Icon style" items={[['Native', 'Native'], ['SquircleGlass', 'Glass'], ['Porcelain', 'Porcelain'], ['Carbon', 'Carbon'], ['Monochrome', 'Mono']]} hint="Keep original artwork or frame each icon in a light or dark finish."/>
    <Choice field="dock_icon_size" label="Icon size" items={[['Compact', 'Compact 40 px'], ['Standard', 'Standard 46 px'], ['Large', 'Large 54 px']]}/>
    <Choice field="dock_spacing" label="Icon spacing" items={[['Tight', 'Tight'], ['Balanced', 'Balanced'], ['Airy', 'Airy']]}/>
  </section>
  <h2>Running apps</h2>
  <section>
    <Choice field="running_indicator" label="Running indicator" items={[['LuminousBar', 'Luminous bar'], ['SubtleDot', 'Window tabs'], ['MinimalLine', 'Minimal line']]} hint={prefs.running_indicator === 'SubtleDot' ? 'Overlapping tabs mean the app has more than one window.' : 'Marks apps with open windows.'}/>
    <Range field="indicator_intensity" label="Indicator intensity" min={10} max={160} step={5} hint="Above 100%, add a soft glow."/>
  </section>
  <h2>Light</h2>
  <section>
    <Choice field="dock_hover_light" label="Hover light" items={[['Glow', 'Soft glow'], ['Line', 'Glow and line'], ['Off', 'Off']]} hint="The light under an icon when you point at it."/>
    <Choice field="hover_tint" label="Hover glow" items={[['Whisper', 'Whisper'], ['Balanced', 'Balanced'], ['Defined', 'Defined']]} hint="How strongly a hovered icon takes the accent."/>
    {#if dither}<Choice field="dither_accent" label="Dither marks" items={[['Fade', 'Dithered fade'], ['Dots', 'Dots'], ['Off', 'Off']]} hint="Under a lit icon, and under the weather and the clock."/>{/if}
  </section>
{:else if chapter === 'Motion'}
  <h2>The wave<span>Pull the handles, or move along it to try it</span></h2>
  <section>
    <WaveEditor/>
    <Choice field="hover_curve" label="Wave shape" items={[['Dock', 'Dock'], ['Smooth', 'Smooth'], ['Steep', 'Steep'], ['Linear', 'Linear']]} hint={prefs.hover_curve === 'Dock' ? 'Icons expand together around the pointer.' : 'Change how the magnification falls off across nearby icons.'}/>
    <div class="finish">
      <Range field="magnification" label="Hover magnification" max={80} share format={v => v ? '+' + v + '%' : 'Off'} hint="How far the icon under the pointer grows."/>
      <Range field="hover_reach" label="Hover reach" max={4} format={v => v === 0 ? 'One icon' : v + ' per side'} hint="How many neighbours lift with it."/>
      <Range field="hover_lift" label="Hover lift" max={85} hint="At zero, icons grow from one baseline."/>
      <Range field="dock_tracking_ms" label="Pointer smoothing" step={5} off={!prefs.magnification} format={v => v ? v + ' ms' : 'Direct'} hint="Direct keeps the largest icon under the pointer."/>
    </div>
    <Row id="dock_motion" label="Dock defaults" hint="Reset size, spacing and motion. Keep pins, theme and placement.">
      <div class="pair">
        {#if undo}<button class="add" data-undo-motion onclick={restore}>Undo</button>{/if}
        <button class="add" data-reset-motion disabled={!changed} onclick={reset}>Reset to default</button>
      </div>
    </Row>
  </section>
  <h2>Timing</h2>
  <section>
    <Range field="hover_ms" label="Hover response" min={70} max={500} step={10} format={ms} hint="Time to reach 90% of the selected magnification."/>
    <Row id="exit_smoothness" label="Return smoothness" hint="The wave contracts by 90% in about {prefs.exit_smoothness === 'Custom' ? prefs.return_ms : returnMs[prefs.exit_smoothness]} ms.">
      <Segmented label="Return smoothness" value={prefs.exit_smoothness} options={options([['UltraGentle', 'Ultra gentle'], ['Gentle', 'Gentle'], ['Balanced', 'Balanced'], ['Crisp', 'Crisp'], ['Custom', 'Custom']])} onchange={v => s.change({ exit_smoothness: v })}/>
    </Row>
    {#if prefs.exit_smoothness === 'Custom'}<Range field="return_ms" label="Custom return time" min={120} max={900} step={10} format={ms}/>{/if}
  </section>
  <h2>Press and launch</h2>
  <section>
    <Toggle field="dock_press" label="Icons give when pressed" hint="An icon sinks a little under the pointer and springs back."/>
    <Choice field="launch_bounce" label="Launch bounce" items={[['Off', 'Off'], ['Subtle', 'Subtle'], ['Lively', 'Lively']]} hint="An app hops when you open it from the Dock."/>
    <Range field="bounce_count" label="Launch bounces" min={1} max={3} format={String} off={prefs.launch_bounce === 'Off'}/>
  </section>
{:else if chapter === 'Items'}
  <h2 class="dock-items">On the Dock<span class="count">{pinned.length} of {snapshot.max_pins}</span><button class="add" onclick={() => send('sync_taskbar')}>Sync Windows Taskbar</button><button class="add" disabled={full} onclick={() => send('add_app')}><Icon name="plus" size={15}/>Add app…</button></h2>
  <section id="s-pins" class:found={s.found === 'pins'}>
    {#if pinned.length}
      <Arrange items={pinned} key={p => p.id} name={p => p.name} note={about} label="Dock items" still={s.still}
        onmove={(from, to) => send('reorder_pin', { id: pinned[from].id, to })} onremove={p => send('unpin_app', { id: p.id })}>
        {#snippet tile(pin)}
          {#if pin.kind === 'Spacer'}<span class="gap" class:rule={pin.style === 'Divider'}></span>
          {:else}<Picture id={pin.id} size={40} glyph={glyphOf(pin)}/>{#if pin.windows}<i class="running"></i>{/if}{/if}
        {/snippet}
      </Arrange>
    {:else}<div class="row">Add an app here, or drag one onto the Dock.</div>{/if}
    <div class="row adds"><div>Shortcuts</div>
      <div class="chips">
        {#each snapshot.dock_shortcuts as item (item.id)}
          <button aria-pressed={item.present} disabled={full && !item.present} onclick={() => send('add_item', { id: item.id })}><Icon name={item.present ? 'check' : 'plus'} size={13}/>{item.name}</button>
        {/each}
      </div>
    </div>
    <div class="row adds"><div>Widgets</div>
      <div class="chips">
        {#each snapshot.dock_widgets as item (item.id)}
          <button aria-pressed={item.present} disabled={full && !item.present} onclick={() => send('add_item', { id: item.id })}><Icon name={item.present ? 'check' : 'plus'} size={13}/>{item.name}</button>
        {/each}
        <span class="rule" aria-hidden="true"></span>
        <button disabled={full} onclick={() => send('add_item', { id: 'spacer:gap' })}><Icon name="plus" size={13}/>Spacer</button>
        <button disabled={full} onclick={() => send('add_item', { id: 'spacer:divider' })}><Icon name="plus" size={13}/>Divider</button>
      </div>
    </div>
    <Toggle field="show_open_apps" label="Show open unpinned apps" hint="Keep running apps after the last pinned item until they close."/>
  </section>
  <h2>Sable tools</h2>
  <section id="s-dock_suite" class:found={s.found === 'dock_suite'}>
    <div class="row">
      <div class="tool-name">Show all Sable tools<span class="tool-count">{enabled.length === 4 ? 'All 4' : enabled.length ? enabled.length + ' of 4' : 'Hidden'}</span></div>
      <Switch label="Show all Sable tools" checked={enabled.length === 4} onchange={v => s.change({ dock_suite: { dictate: v, capture: v, search: v, settings: v } })}/>
    </div>
    {#each dockTools as tool, i}
      <div class="row tool-row" id={'s-tool-' + tool} class:found={s.found === 'tool-' + tool}>
        <div class="tool-name"><Optic name={tool} size={30}/>{toolNames[i]}</div>
        {#if prefs.show_shortcut_hints}<kbd>{shortcuts[i]}</kbd>{/if}
        <Switch label={'Show ' + toolNames[i] + ' on Dock'} checked={prefs.dock_suite[tool]} onchange={v => s.change({ dock_suite: { ...prefs.dock_suite, [tool]: v } })}/>
      </div>
    {/each}
  </section>
{:else if chapter === 'Clock & weather'}
  <h2>Layout</h2>
  <section>
    <Choice field="dock_widget_style" label="Widget layout" items={[['Integrated', 'Integrated'], ['Separate', 'Separate'], ['Compact', 'Compact'], ['Dial', 'Dial']]}
      hint={prefs.dock_widget_style === 'Dial' ? 'A live clock face beside the time.' : prefs.dock_widget_style === 'Compact' ? 'A single line leaves more room for apps.' : prefs.dock_widget_style === 'Separate' ? 'Give the clock and weather their own backgrounds.' : 'Set the clock and weather directly on the Dock.'}/>
    {#if prefs.dock_widget_style !== 'Compact'}<Toggle field="dock_details" label="Date and conditions" hint="Show the day below the time and conditions below the temperature."/>
    {:else}<Row id="dock_details" label="Date and conditions" hint="Choose another layout to show a second line."/>{/if}
    <Row label="Widgets in the Dock" hint={prefs.dock_widgets.map(k => WIDGET_NAMES[k]).join(', ') || 'None yet'}><button class="add" onclick={() => s.jump(WIDGETS, 'dock_widgets')}>Choose and arrange…</button></Row>
    <Choice field="clock_position" label="Clock & weather position" items={[['Left', 'Left'], ['Right', 'Right']]}/>
    <Choice field="dock_widget_hover" label="On hover" items={[['Off', 'Off'], ['Highlight', 'Highlight'], ['Detail', 'Details']]}
      hint={prefs.dock_widget_hover === 'Detail' ? 'See the month over the clock and local conditions over the weather.' : 'Click the clock or weather for details.'}/>
    <Range field="dock_widget_delay_ms" label="Detail delay" max={1200} step={20} format={v => v ? v + ' ms' : 'Instant'} off={prefs.dock_widget_hover !== 'Detail'}/>
  </section>
  <h2>Clock</h2>
  <section>
    <Toggle field="show_clock" label="Show clock"/>
    <Choice field="clock_format" label="Time format" items={[['Hour12', '12-hour'], ['Hour24', '24-hour']]}/>
  </section>
  <h2>Weather</h2>
  <section>
    <Toggle field="show_weather" label="Show weather & temperature" hint="Conditions from Open-Meteo. Auto uses GeoJS to estimate your city by IP."/>
    <Choice field="weather_art" label="Weather artwork" items={[['Theme', 'Theme'], ['Halftone', 'Halftone'], ['Optical', 'Glass']]}
      hint={prefs.weather_art === 'Halftone' ? 'The sky is printed in shaded dots.' : prefs.weather_art === 'Optical' ? 'Cut-glass sun, cloud and rain.' : 'Dots in Dither, glass in Sable and Focus.'}/>
    <Toggle field="weather_hours" label="Hourly forecast" hint="Show the next hours in the weather card. Point along them to read each one."/>
    <Row id="weather_location" label="Weather location" hint={(prefs.show_weather || prefs.notch_weather !== 'Off') && snapshot.weather ? snapshot.weather.city : ''}>
      <form class="location" onsubmit={event => { event.preventDefault(); setCity(city ?? prefs.weather_location) }}>
        <input id="city" aria-label="Weather location" placeholder="Auto (by IP)" autocomplete="off" value={city ?? prefs.weather_location} oninput={e => city = [...e.currentTarget.value].slice(0, 80).join('')}/>
        <button class="add" disabled={!(city ?? prefs.weather_location).trim()}>Set</button>
        <button class="add" type="button" onclick={() => setCity('')}>Auto</button>
      </form>
    </Row>
    <Choice field="measurement_system" label="Regional units" items={[['Us', 'US'], ['Metric', 'Metric']]}
      hint={prefs.measurement_system === 'Us' ? 'US defaults to °F, mph, miles and a 12-hour clock.' : 'Metric defaults to °C, km/h, kilometers and a 24-hour clock.'}/>
    <Choice field="temperature_unit" label="Temperature unit" items={[['Fahrenheit', '°F'], ['Celsius', '°C']]}/>
  </section>
{:else}
  <h2>Window previews</h2>
  <section>
    <Toggle field="window_previews" label="Window hover previews" hint="Rest on a running app to see its windows. Move up into the preview to choose a window."/>
    <Range field="preview_delay_ms" label="Delay before a preview opens" min={150} max={900} step={10} format={ms} off={!prefs.window_previews}/>
    <Choice field="preview_switch" label="Switching apps" off={!prefs.window_previews} items={[['Instant', 'Instant'], ['Brief', 'Brief pause'], ['Full', 'Full delay']]}
      hint={prefs.preview_switch === 'Instant' ? 'Show each window as the pointer crosses its app.' : prefs.preview_switch === 'Full' ? `Wait the full ${prefs.preview_delay_ms} ms on each new app.` : `Skip apps you pass over. Pause for ${Math.round(Math.max(90, Math.min(180, prefs.preview_delay_ms / 2)))} ms to switch.`}/>
    <Choice field="preview_size" label="Preview size" off={!prefs.window_previews} items={[['Compact', 'Compact 200 px'], ['Standard', 'Standard 240 px'], ['Large', 'Large 288 px']]} hint="Several windows share the row and shrink before they scroll."/>
    <!-- It holds for the switcher too, so it stays in reach while that is on. -->
    <Toggle field="preview_private" label="Private previews" off={!prefs.window_previews && !prefs.switcher_enabled} hint="Replace titles and thumbnails with app icons and window numbers."/>
  </section>
  <h2>Window switcher</h2>
  <section>
    <Toggle field="switcher_enabled" label="Replace Alt+Tab" hint="Switch open windows with Left Alt+Tab. Release Left Alt or click a window to switch. Ctrl+Alt+Tab and Right Alt+Tab stay with Windows."/>
    <Notice inset tone="bad" text={prefs.switcher_enabled && snapshot.switcher_available === false ? 'Sable could not start the Alt+Tab switcher. Windows Alt+Tab is still active.' : ''}/>
    <!-- Only where they work: with the switch off, or refused, Windows has its own. -->
    {#if prefs.switcher_enabled && snapshot.switcher_available !== false}
      <ul class="keys" aria-label="Keys while the switcher is open">
        {#each switcherKeys as [keys, what] (what)}<li>{#each keys as key (key)}<kbd>{key}</kbd>{/each}<span>{what}</span></li>{/each}
        <li class="find">To find a window, keep holding Left Alt after Tab and press Space. Type letters A–Z or numbers, and use Backspace to edit. Tab and Shift+Tab move between matches. Release Left Alt to switch, or to cancel if nothing matches.</li>
      </ul>
    {/if}
    <Row id="switcher_layout" label="Layout" off={!prefs.switcher_enabled} hint={layouts[prefs.switcher_layout]}>
      <span class="layouts"><Pictures label="Switcher layout" value={prefs.switcher_layout} options={[{ value: 'Grid', label: 'Grid' }, { value: 'Strip', label: 'Strip' }, { value: 'List', label: 'List' }]} onchange={switcher_layout => s.change({ switcher_layout })}>
        {#snippet art(value)}
          <svg class="layout" viewBox="0 0 76 48">
            {#if value === 'List'}{#each [9, 17, 25, 33] as y, i}{#if i === 1}<rect class="on" x="14" y={y - 2} width="48" height="8" rx="2"/>{/if}<rect x="17" {y} width="4" height="4" rx="1"/><rect x="24" y={y + 1} width={[27, 20, 31, 23][i]} height="2" rx="1"/>{/each}
            {:else}{#each value === 'Grid' ? [[12, 8], [30, 8], [48, 8], [12, 26], [30, 26], [48, 26]] : [[3, 17], [21, 17], [39, 17], [57, 17]] as [x, y], i}<rect class:on={i === 1} {x} {y} width="16" height="14" rx="2"/>{/each}{/if}
          </svg>
        {/snippet}
      </Pictures></span>
    </Row>
    <Choice field="switcher_size" label="Switcher size" off={!prefs.switcher_enabled} items={[['Compact', 'Compact'], ['Standard', 'Standard'], ['Large', 'Large']]} hint="Adjust how large each window card or row appears."/>
    <Choice field="switcher_scope" label="Windows shown" off={!prefs.switcher_enabled} items={[['All', 'All displays'], ['Display', 'Active display']]}
      hint={prefs.switcher_scope === 'Display' ? 'Show only windows on the display with focus.' : 'Show open windows on the current desktop across every display.'}/>
    <Toggle field="switcher_grouped" label="Group windows by app" off={!prefs.switcher_enabled} hint="Keep each app’s windows together. The first press of Alt+Tab goes to another app when one is open."/>
    <Toggle field="switcher_minimized" label="Include minimized windows" off={!prefs.switcher_enabled} hint="Keep minimized windows in the switcher so you can restore them with Alt+Tab."/>
    <Toggle field="switcher_private" label="Private switcher" off={!prefs.switcher_enabled}
      hint={prefs.preview_private ? 'Private previews is on, so thumbnails and titles are already hidden.' : 'Replace window titles and thumbnails with app icons and window numbers.'}/>
    <Range field="switcher_delay_ms" label="Delay before panel opens" max={350} step={10} format={v => v ? ms(v) : 'Instant'} off={!prefs.switcher_enabled} hint="Quick taps of Alt+Tab switch straight to your last window without showing the panel."/>
  </section>
{/if}

<style>
  .pair {display:flex;gap:8px;flex:none}
  .gap {display:block;width:22px;height:40px;border-radius:5px;background:repeating-linear-gradient(135deg,rgb(var(--text-rgb) / .16) 0 1px,transparent 1px 5px)}
  .gap.rule {width:14px;background:linear-gradient(90deg,transparent calc(50% - .75px),rgb(var(--text-rgb) / .5) 0 calc(50% + .75px),transparent 0)}
  /* Rows part from one another by themselves, and here a notice or the keys stand between two. */
  section :global(.notice+.row::before),.keys+:global(.row::before) {content:"";position:absolute;inset:0 var(--row-x,16px) auto;border-top:1px solid var(--border-subtle)}
  /* A key keeps its words beside it, and what has no room goes to the next line whole. */
  .keys {display:flex;flex-wrap:wrap;gap:8px 18px;margin:0;padding:2px var(--row-x,16px) 14px;list-style:none;font-size:12.5px;line-height:20px;color:var(--text-2)}
  .keys li {display:flex;align-items:center;gap:5px;min-width:0}
  .keys kbd {flex:none;min-width:0;padding:2px 6px;font-size:11.5px;line-height:16px;color:var(--text)}
  .keys span {margin-left:2px}
  /* What Space begins takes more than a key's few words, so it has a line of its own. */
  .keys .find {display:block;flex:0 0 100%;padding-right:max(0px,100% - 72ch)}
  @media(max-width:960px) {.keys {padding-inline:13px}}
  /* The words give way before a picture goes to a second line. */
  .layouts {flex:none;max-width:100%}
  .layout {position:absolute;inset:0;width:100%;height:100%;fill:#8d8d96}
  .layout .on {fill:var(--live)}
  .running {position:absolute;left:50%;bottom:0;width:12px;height:2px;translate:-50% 0;border-radius:2px;background:var(--live-2);box-shadow:0 0 6px var(--live)}
</style>
