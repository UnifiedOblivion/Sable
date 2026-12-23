<script lang="ts">
  import StylePicker from '../StylePicker.svelte'
  import ThemeGallery from '../ThemeGallery.svelte'
  import AccentPicker from '../AccentPicker.svelte'
  import Segmented from '../Segmented.svelte'
  import Slider from '../Slider.svelte'
  import Switch from '../Switch.svelte'
  import Icon from '../Icon.svelte'
  import SettingIcon from '../SettingIcon.svelte'
  import WidgetIcon from '../WidgetIcon.svelte'
  import SignalLight from '../SignalLight.svelte'
  import Vista from '../Vista.svelte'
  import Sheet from '../Sheet.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Range from '../Range.svelte'
  import Choice from '../Choice.svelte'
  import MotionAmount from '../MotionAmount.svelte'
  import Pace from '../Pace.svelte'
  import Picture from '../Picture.svelte'
  import Pictures from '../Pictures.svelte'
  import Orb from '../Orb.svelte'
  import ViewArt from '../ViewArt.svelte'
  import { options, percent, settings } from '../settings'
  import type { Accent } from '../accent'
  import { GLASS_CHARACTERS, SURFACE_NAMES, characterOf, cornerRadius, lookOf, sharedLook, sheet, tempo, tiles, dockTools, type CornerStyle, type DitherPattern, type GlassCharacter, type Look, type Prefs, type SurfaceKey } from '../shell'
  let { chapter, tone, opaque, trial = $bindable(null), editingFocus = $bindable(false) }: {
    chapter: string; tone: number
    /** Glass is off, by choice or because Windows says so. */
    opaque: boolean
    trial?: number | null; editingFocus?: boolean
  } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot), still = $derived(s.still)
  const focus = $derived(prefs.interface_style === 'Focus'), dither = $derived(prefs.interface_style === 'Dither')
  // What Focus is set to, in words, while its options are folded away.
  const focusSummary = $derived(prefs.focus_tone + ' tone, ' + (prefs.increase_contrast ? 'high-contrast' : prefs.focus_edges.toLowerCase())
    + ' borders, ' + prefs.focus_icons.toLowerCase() + ' icons.' + (prefs.focus_desktop ? ' Also on the desktop.' : ''))
  const patterns: [DitherPattern, string][] = [['Dots', 'Dots'], ['Bayer', 'Pixels'], ['Cells', 'Cells'], ['Glyphs', 'Characters'], ['Lines', 'Lines'], ['Weave', 'Weave']]
  const blurbs: Record<string, string> = {
    PitchObsidian: 'Black with a fine edge. The Notch default.',
    PureObsidian: 'Soft black with a subtle lift. The Dock default.',
    Graphite: 'Neutral charcoal with more separation.',
    LiquidGlass: 'Clear smoked glass. The desktop shows through most.',
    LightLiquidGlass: 'Pale frosted glass with dark ink. Reads on any wallpaper.',
    DarkLiquidGlass: 'Black glass with muted background colors.',
  }
  type Part = 'glass_intensity' | 'frost' | 'vibrancy' | 'accent_tint' | 'border_sheen' | 'shadow_depth'
  // The six numbers of a finish, each with what moving it does. The first three belong to glass.
  const parts: [Part, string, string][] = [
    ['glass_intensity', 'Transparency', 'Show more of the desktop.'],
    ['frost', 'Frost', 'Blur details behind the glass.'],
    ['vibrancy', 'Vibrancy', 'Intensify background colors.'],
    ['accent_tint', 'Accent tint', 'Blend in your accent color.'],
    ['border_sheen', 'Edge highlight', 'Brighten the rim.'],
    ['shadow_depth', 'Shadow depth', 'Deepen the shadow below.'],
  ]
  const characters: [GlassCharacter, string][] = [['Clear', 'Clear'], ['Balanced', 'Balanced'], ['Frosted', 'Frosted']]
  const character = $derived(characterOf(prefs))
  // Whether any surface is drawn in glass now, so the glass sliders have something to move.
  const glassy = $derived(SURFACE_NAMES.some(([key]) => snapshot.materials.find(m => m.id === lookOf(prefs, key).material)?.glass))
  const mini = $derived([...dockTools.filter(key => prefs.dock_suite[key]).map(key => 'suite:' + dockTools.indexOf(key)), ...tiles(snapshot.dock_pins).map(a => a.id)].slice(0, 3))
  const firm = $derived(opaque || prefs.increase_contrast)
  const corners: [CornerStyle, string][] = [['Subtle', 'Subtle'], ['Rounded', 'Rounded'], ['Capsule', 'Capsule']]
  const companions: [Prefs['companion'], string, string][] = [
    ['Marten', 'Marten', 'The marten that lives in the Notch.'], ['Sphere', 'Sphere', 'A ball of points that turns with your voice.'], ['Sign', 'Sign', 'Only the status light, for a quiet Notch.'],
  ]
  const changes: [Prefs['view_change'], string, string][] = [
    ['Theme', 'The style’s own', 'Sable changes shape, Dither comes apart into points and Focus fades.'], ['Morph', 'Changing shape', 'One shape grows into the other.'],
    ['Points', 'Points', 'The view comes apart into points and gathers again.'], ['Fade', 'Fading', 'One view fades as the next appears.'],
  ]
  const examples = ['Listening', 'Searching', 'Thinking', 'Writing', 'Coding', 'Uploading', 'Syncing', 'Done'] as const
  let replay = $state(0)
  function setCharacter(name: string) {
    if (name in GLASS_CHARACTERS) s.change({ ...GLASS_CHARACTERS[name as keyof typeof GLASS_CHARACTERS] })
  }
  const own = (key: SurfaceKey, part: Partial<Look>) => s.change({ looks: { ...prefs.looks, [key]: { ...prefs.looks[key], ...part } } })
  function choiceKey(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || !(e.currentTarget instanceof HTMLElement)) return
    const list = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('button[role=radio]:enabled'))
    const i = list.findIndex(button => button === e.target)
    if (i < 0) return
    const next = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? (i + 1) % list.length
      : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? (i + list.length - 1) % list.length
      : e.key === 'Home' ? 0 : e.key === 'End' ? list.length - 1 : -1
    if (next < 0) return
    e.preventDefault()
    list[next].focus()
    list[next].click()
  }
</script>

{#if chapter === 'Themes'}
  <h2 class="style-heading">Interface style
    <Segmented label="Settings appearance" value={prefs.settings_theme} options={options([['System', 'System'], ['Light', 'Light'], ['Dark', 'Dark']])}
      onchange={v => s.change({ settings_theme: v as Prefs['settings_theme'] })}/>
  </h2>
  <div class="style-picker" id="s-interface_style" class:found={s.found === 'interface_style'}>
    <StylePicker value={prefs.interface_style} {tone} pattern={prefs.print_pattern} pale={s.light} animate={!still && prefs.icon_micro_animations}
      balanced={prefs.balanced_motion} duration={tempo[prefs.animation_speed]} onchange={interface_style => s.change({ interface_style })}/>
    {#if dither}
      <div class="tray">
        <Row id="print_pattern" label="Print pattern" hint="How light turns into ink, here and on the desktop." stack>
          <Pictures label="Print pattern" value={prefs.print_pattern} options={patterns.map(([value, label]) => ({ value, label }))} width={104} height={64}
            onchange={print_pattern => s.change({ print_pattern })}>
            {#snippet art(value)}<Vista tone={tone} as="Dither" pattern={value} calm/>{/snippet}
          </Pictures>
        </Row>
        <Range field="dither_strength" label="Dither intensity" share off={prefs.increase_contrast}
          hint={prefs.increase_contrast ? 'Increased contrast hides background textures.' : 'Adjust the texture in Settings and on the desktop.'}/>
      </div>
    {:else if focus}
      <div class="tray">
        <Row label="Focus settings" hint={focusSummary}>
          <button class="add" aria-expanded={editingFocus} aria-controls="focus-options" onclick={() => editingFocus = !editingFocus}>
            <Icon name="controls" size={15}/>Customize<Icon name={editingFocus ? 'up' : 'down'} size={13}/>
          </button>
        </Row>
        <div id="focus-options" hidden={!editingFocus}>
          <Choice field="focus_tone" label="Surface tone" hint="Adjust the base color without changing your accent." items={[['Neutral', 'Neutral'], ['Slate', 'Slate'], ['Sand', 'Sand']]}/>
          <Choice field="focus_edges" label="Borders" items={[['Soft', 'Soft'], ['Balanced', 'Balanced'], ['Crisp', 'Crisp']]} hint={prefs.increase_contrast ? 'Increased contrast takes priority.' : 'Adjust the strength of outlines and dividers.'}/>
          <Choice field="focus_icons" label="Settings icons" items={[['Color', 'Color'], ['Accent', 'Accent'], ['Outline', 'Outline']]}/>
          <Toggle field="focus_desktop" label="Use Focus on the desktop" hint="Apply the tone and borders to the Dock, Notch, Search and menus."/>
        </div>
      </div>
    {:else}
      <div class="tray">
        <Range field="glass_dispersion" label="Split light" share off={firm} hint={firm ? 'Glass edges stay plain while contrast is raised or glass is off.' : 'Let glass rims break a little light into color.'}/>
        <Toggle field="glass_follow_light" label="Highlight follows the pointer" off={firm} hint="The bright edge of the glass leans toward your cursor."/>
      </div>
    {/if}
  </div>
  <ThemeGallery bind:trial/>
{:else if chapter === 'Material'}
  <h2>Material<span>{opaque ? 'Reduce transparency is on' : 'Choose a finish or customize each surface below'}</span></h2>
  <div class="cards materials" id="s-material" class:found={s.found === 'material'}>
    {#each snapshot.materials as m}
      {@const chosen = prefs.material === m.id}
      {@const skin = sheet(snapshot.materials, sharedLook(prefs, m.id), prefs.accent, prefs.increase_contrast)}
      <button aria-pressed={chosen} class="card" data-set={'material:' + m.id} onclick={() => s.change({ material: m.id })}>
        <div class="model swatch" class:bright={skin.light}>
          <Vista tone={skin.light ? 3 : tone} calm/>
          <div class="slab" style={skin.style}>
            <Sheet d="M12 0h160a12 12 0 0 1 12 12v22a12 12 0 0 1-12 12H12A12 12 0 0 1 0 34V12A12 12 0 0 1 12 0Z" w={184} h={46} look={skin}/>
            <span>{#each mini as id}<Picture {id} size={24}/>{/each}{#if prefs.show_clock}<b>{s.time}</b>{/if}</span>
          </div>
        </div>
        <div class="caption">{m.label}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        <small>{blurbs[m.id] ?? ''}</small>
      </button>
    {/each}
  </div>
  <h2>Finish<span>{glassy ? 'Shared by every surface without a look of its own' : 'Transparency, frost and vibrancy apply to glass finishes'}</span></h2>
  <section id="s-glass" class:found={s.found === 'glass'}>
    <Row id="glass_character" label="Glass character" hint={character === 'Custom' ? 'Choose a preset to reset the three glass sliders.' : 'Sets transparency, frost and vibrancy.'}>
      <Segmented label="Glass character" value={character as string} options={options(character === 'Custom' ? [...characters, ['Custom', 'Custom']] : characters).map(o => ({ ...o, disabled: o.value === 'Custom' }))} onchange={setCharacter}/>
    </Row>
    <div class="finish">
      <Range field="glass_lens" label="Lens depth" share off={firm} hint={prefs.increase_contrast ? 'Increased contrast keeps glass edges plain.' : 'Shape the inner reflections on all glass surfaces.'}/>
      <Range field="glass_dispersion" label="Split light" share off={firm} hint="Let the rim break light into color."/>
      {#each parts as [part, label, hint]}<Range field={part} {label} {hint} share/>{/each}
    </div>
    <Toggle field="glass_follow_light" label="Highlight follows the pointer" off={firm} hint="The bright edge of the glass leans toward your cursor and stays there."/>
    <div class="row status"><Icon name="layers" size={15}/>
      {#if opaque}Reduce transparency is on, so glass finishes are drawn in Graphite.
      {:else if !snapshot.glass.available}Windows backdrop effects are unavailable. Sable uses a tinted surface instead.
      {:else if snapshot.glass.tunable === false}Windows is using standard blur. Frost and vibrancy change only the preview.
      {:else if snapshot.glass.active}Live glass is active on {snapshot.glass.active} surface{snapshot.glass.active > 1 ? 's' : ''}.
      {:else if glassy}Glass is ready. The backdrop appears when you open a surface that uses it.
      {:else}Choose a glass material to use transparency, frost and vibrancy.{/if}
    </div>
  </section>
  <h2>Per-surface looks</h2>
  <section id="s-overrides" class:found={s.found === 'overrides'}>
    <Row label="Customize individual surfaces" hint="Set a different finish for the Dock, Top Notch, Search or popups. Turn this off to use the shared finish.">
      <Switch label="Per-surface looks" checked={prefs.surface_overrides} onchange={v => s.change({ surface_overrides: v })}/>
    </Row>
    {#if prefs.surface_overrides}
      {#each SURFACE_NAMES as [key, name]}
        {@const mine = prefs.looks[key]}
        {@const shown = lookOf(prefs, key)}
        <div class="row lead">
          <SettingIcon name={({ dock: 'dock', notch: 'notch', search: 'search', popups: 'layers' })[key]}/>
          <div class="grow">{name}<small>{snapshot.materials.find(m => m.id === shown.material)?.label}</small></div>
          <Segmented label="{name} look" value={mine.inherit ? 'shared' : 'own'} options={[{ value: 'shared', label: 'Shared' }, { value: 'own', label: 'Own look' }]}
            onchange={v => own(key, { inherit: v === 'shared' })}/>
        </div>
        {#if !mine.inherit}
          <div class="own">
            <div class="chips" role="radiogroup" tabindex="-1" onkeydown={choiceKey} aria-label="{name} material">
              {#each snapshot.materials as m}
                <button role="radio" aria-checked={mine.material === m.id} tabindex={mine.material === m.id ? 0 : -1} class:glass={m.glass} title={m.label} onclick={() => own(key, { material: m.id })}>
                  <i style:background="linear-gradient(#{m.top.toString(16).padStart(6, '0')},#{m.bottom.toString(16).padStart(6, '0')})"></i>{m.label}
                </button>
              {/each}
            </div>
            {#each parts as [part, label, hint]}
              <label title={hint}><span>{label}</span><Slider label="{name} {label.toLowerCase()}" value={percent(mine[part])} min={0} max={100} step={1} width={150} format={v => v + '%'} onchange={v => own(key, { [part]: v / 100 })}/><output>{percent(mine[part])}%</output></label>
            {/each}
          </div>
        {/if}
      {/each}
    {/if}
  </section>
{:else if chapter === 'Color'}
  <h2>Accent<span>Selection, motion and playback</span></h2>
  <section id="s-accent" class:found={s.found === 'accent'}>
    <AccentPicker value={prefs.accent} onchange={(accent: Accent) => s.change({ accent })}/>
  </section>
{:else if chapter === 'Details'}
  <h2>Shape and figures<span>Here and on the desktop</span></h2>
  <section>
    <Row id="corner_style" label="Control corners" hint={prefs.corner_style === 'Capsule' ? 'Fully round ends.' : prefs.corner_style === 'Subtle' ? 'Nearly square, with a small radius.' : 'A rounded rectangle that follows each control’s height.'}>
      <Pictures label="Control corners" value={prefs.corner_style} options={options(corners) as { value: CornerStyle; label: string }[]} width={88} height={48} onchange={corner_style => s.change({ corner_style })}>
        {#snippet art(value)}<span class="corner" style:--k="{cornerRadius(value, 20)}px"><i></i><i></i></span>{/snippet}
      </Pictures>
    </Row>
    <Choice field="numerals" label="Large numerals" items={[['Theme', 'Theme'], ['Matrix', 'Dot matrix'], ['Standard', 'Standard']]}
      hint={prefs.numerals === 'Matrix' ? 'The clock, temperature and timers are set in lit points.' : prefs.numerals === 'Standard' ? 'Plain figures everywhere.' : 'Dither uses a dot matrix. Sable and Focus use plain figures.'}/>
  </section>
  <h2>Companion<span>In the Notch, while Sable listens, thinks and speaks</span></h2>
  <section>
    <Row id="companion" label="Shown as" hint={companions.find(c => c[0] === prefs.companion)?.[2] ?? ''}>
      <Pictures label="Companion" value={prefs.companion} options={companions.map(([value, label]) => ({ value, label }))} width={88} height={64} onchange={companion => s.change({ companion })}>
        {#snippet art(value, active)}
          <span class="companion">
            {#if value === 'Marten'}<Icon name="brand" size={44}/>
            {:else if value === 'Sphere'}<Orb style="Dither" size={48} {active} calm={still} balanced={prefs.balanced_motion} speed={tempo[prefs.animation_speed]}/>
            {:else}<SignalLight state="Listening" size={38} active={active} preview/>{/if}
          </span>
        {/snippet}
      </Pictures>
    </Row>
  </section>
  <h2>Widget icons</h2>
  <section id="s-widget_icons" class:found={s.found === 'widget_icons'}>
    <div class="row">
      <div>Tool artwork<small>Theme follows your desktop style. Choose a finish for Sable tools without changing app logos.</small>
        <div class="widget-finishes" aria-hidden="true">{#each ['reply', 'memo', 'agents', 'shelf', 'mic', 'timer'] as name}<WidgetIcon {name} size={28}/>{/each}</div>
      </div>
      <Segmented label="Widget icons" value={prefs.widget_icons ?? 'Theme'} options={['Theme', 'Color', 'Accent', 'Outline'].map(value => ({ value, label: value }))}
        onchange={v => s.change({ widget_icons: v as Prefs['widget_icons'] })}/>
    </div>
  </section>
  <h2>Status lights</h2>
  <section class="signals">
    <Choice field="signal_mode" label="Light style" items={[['Matrix', 'Matrix'], ['Still', 'Still'], ['Classic', 'Classic']]}
      hint={prefs.signal_mode === 'Classic' ? 'Original icons for voice, Search and agents.' : prefs.signal_mode === 'Still' || still || !prefs.icon_micro_animations ? 'Still matrix symbols for voice, Search and agents.' : 'Animated matrix symbols for voice, Search and agents.'}/>
    {#if prefs.signal_mode !== 'Classic'}
      <details class="tuning" open>
        <summary>Customize status lights<span>{prefs.signal_color} · {percent(prefs.signal_glow)}% glow</span><Icon name="down" size={14}/></summary>
        {#key replay}
          <div class="samples" aria-label="Status light examples" role="group">
            {#each examples as state}<div><SignalLight {state} size={34} preview/>{state}</div>{/each}
          </div>
        {/key}
        {#if !still && prefs.icon_micro_animations && prefs.signal_mode === 'Matrix'}
          <div class="replay"><button onclick={() => replay++}><Icon name="undo" size={13}/>Replay animations</button></div>
        {/if}
        <Choice field="signal_color" label="Light color" items={[['Spectrum', 'Spectrum'], ['Accent', 'Accent'], ['Pearl', 'Pearl']]} hint="Spectrum assigns a color to each activity."/>
        <Range field="signal_glow" label="Light glow" share off={prefs.increase_contrast} hint={prefs.increase_contrast ? 'Increased contrast turns off the glow.' : 'Adjust the light around each dot.'}/>
        {#if !still && prefs.icon_micro_animations && prefs.signal_mode === 'Matrix'}
          <Choice field="signal_response" label="Light response" items={[['Calm', 'Calm'], ['Balanced', 'Balanced'], ['Lively', 'Lively']]}
            hint={'The listening and speaking lights fill for ' + (prefs.signal_response === 'Calm' ? 'a raised voice' : prefs.signal_response === 'Lively' ? 'quiet speech' : 'speech at a normal level') + '.'}/>
        {/if}
      </details>
    {/if}
  </section>
{:else}
  <h2>Animation speed<span>Shared by the desktop and this window</span></h2>
  <section><Pace/></section>
  <h2>What moves</h2>
  <section>
    <MotionAmount label="How much moves"/>
    <Toggle field="icon_micro_animations" label="Icon animations" hint="Animate icons on hover, during playback and while listening."/>
    <Choice field="icon_motion" label="How icons move" items={[['Lively', 'Lively'], ['Subtle', 'Subtle']]} off={still || !prefs.icon_micro_animations}
      hint={prefs.icon_motion === 'Lively' ? 'Each icon acts out what it stands for.' : 'Icons only shift a little.'}/>
    <Toggle field="fades" label="Subtle hover and fade animations"/>
  </section>
  <h2>Change between views<span>When the Notch, Search or a panel turns to something else</span></h2>
  <section>
    <Row id="view_change" label="One view becomes the next by" hint={changes.find(c => c[0] === prefs.view_change)?.[2] ?? ''} stack off={still}>
      <Pictures label="Change between views" value={prefs.view_change} options={changes.map(([value, label]) => ({ value, label }))} width={112} height={72} onchange={view_change => s.change({ view_change })}>
        {#snippet art(value, active)}<ViewArt kind={value} style={prefs.interface_style} {active} {still}/>{/snippet}
      </Pictures>
    </Row>
  </section>
{/if}

<style>
  .corner {position:absolute;inset:0;display:flex;align-items:center;justify-content:center;gap:6px}
  .corner i {width:30px;height:20px;border-radius:var(--k);background:var(--selection)}
  .corner i+i {width:24px;background:#2b2b31;box-shadow:inset 0 0 0 1px #ffffff40}
  .companion {position:absolute;inset:0;display:grid;place-items:center}
</style>
