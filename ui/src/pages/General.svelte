<script lang="ts">
  import Updates from '../Updates.svelte'
  import Switch from '../Switch.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Choice from '../Choice.svelte'
  import MotionAmount from '../MotionAmount.svelte'
  import Figure from '../Figure.svelte'
  import Icon from '../Icon.svelte'
  import Slider from '../Slider.svelte'
  import { settings } from '../settings'
  import Notice from '../Notice.svelte'
  import { send, type FolderOpening, type Prefs } from '../shell'
  let { chapter, opaque }: { chapter: string; opaque: boolean } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot), manager = $derived(snapshot.file_manager)
  // The size on the slider. The window takes it once the slider is let go, so the slider never moves
  // away from under the pointer that holds it.
  let size = $state(s.prefs.settings_text)
  $effect(() => { size = prefs.settings_text })
  const opening = $derived(snapshot.folder_opening)
  // What the switch was moved to, until Windows has answered. It goes back by itself after a refusal.
  let wanted = $state<boolean>()
  $effect(() => { if (opening && !opening.busy) wanted = undefined })
  const ask = (on: boolean) => { wanted = on; send('open_folders_here', { on }) }
  /** "Folders and Drives open in Sable. This PC opens in File Explorer." */
  function openers(who: FolderOpening['who']) {
    const by = new Map<string, string[]>()
    for (const { what, name } of who) by.set(name || 'File Explorer', [...by.get(name || 'File Explorer') ?? [], what])
    const list = new Intl.ListFormat('en', { type: 'conjunction' })
    return [...by].map(([name, what]) => `${list.format(what)} ${what.length > 1 || what[0].endsWith('s') ? 'open' : 'opens'} in ${name}.`).join(' ')
  }
  const focus = $derived(prefs.interface_style === 'Focus')
  const iconStyle = $derived(focus ? prefs.focus_icons : !prefs.settings_icons ? 'Outline' : prefs.tint_settings_icons ? 'Accent' : 'Color')
</script>

{#if chapter === 'Updates'}
  <h2>Sable</h2>
  <section id="s-updates" class:found={s.found === 'updates'}>
    <Updates update={snapshot.update} writable={!!snapshot.writable}/>
    <Toggle field="check_updates" label="Check for updates automatically" hint="Check GitHub at startup and every 12 hours. Downloads always wait for you."/>
  </section>
  <h2>Startup</h2>
  <section>
    <div class="row" id="s-start_at_sign_in" class:found={s.found === 'start_at_sign_in'} class:off={!snapshot.writable} inert={!snapshot.writable}>
      <div>Start Sable when I sign in<small>Opens the Dock and Notch with Windows. This is the same entry as <b>Startup apps</b> in Windows Settings, and it follows this copy of Sable.</small></div>
      <Switch label="Start Sable when I sign in" checked={!!snapshot.start_at_sign_in} onchange={v => send('start_at_sign_in', { on: v })}/>
    </div>
  </section>
  <h2>Folders</h2>
  <section>
    <!-- Both rows stay readable when they cannot be turned on, because they say why. -->
    <Row id="open_folders" label="Open folders in Sable" off={!snapshot.writable} hint={opening?.why_not
      ?? 'Use Sable for folders, drives and Windows + E, also when another app opens them. While Sable is closed, and once you turn this off or remove Sable, they open as they did before.'
        + (opening?.portable ? ' This copy is portable. If the power fails while it runs, start it once more before you delete it, or no folder will open.' : '')}>
      <Switch label="Open folders in Sable" disabled={!opening || opening.busy || (!!opening.why_not && !opening.on)} checked={wanted ?? !!opening?.on} onchange={ask}/>
    </Row>
    <Row label="What opens them now" off={!snapshot.writable} hint={opening ? openers(opening.who) : 'Asking Windows…'}>
      {#if opening?.repair}<button class="add" data-repair-folders disabled={opening.busy} onclick={() => send('repair_folders')}><Icon name="retry" size={15}/>Repair</button>{/if}
    </Row>
    <Notice text={opening?.trouble} tone="bad" inset/>
  </section>
  <section>
    <Row id="replace_explorer" label="Replace File Explorer" off={!!opening?.on} hint={opening?.on
      ? 'Sable already opens the folders that other apps send to File Explorer.'
      : !manager
      ?'Windows opens your folders with File Explorer. Set another file manager as your default for folders to turn this on.'
      : manager.follows
      ? `Windows opens your folders with ${manager.name}. Turn this on to send folders other apps open in File Explorer to ${manager.name} instead. Hold Shift to open a folder in File Explorer. Control Panel, the Recycle Bin, phones and zip files stay in File Explorer.`
      : `Windows opens your folders with ${manager.name}, but Sable can’t detect its windows. Folders that other apps open in File Explorer will stay in File Explorer.`}>
      <Switch label="Replace File Explorer" disabled={!manager?.follows} checked={!!manager?.follows && prefs.replace_explorer} onchange={v => s.change({ replace_explorer: v })}/>
    </Row>
  </section>
{:else if chapter === 'This window'}
  <h2>Settings window</h2>
  <section>
    <Choice field="settings_theme" label="Appearance" items={[['System', 'System'], ['Light', 'Light'], ['Dark', 'Dark']]} hint="Only changes Settings. Desktop materials stay as chosen."/>
    <Choice field="settings_density" label="List spacing" items={[['Compact', 'Compact'], ['Regular', 'Regular'], ['Spacious', 'Spacious']]}/>
    <Choice field="preview_layout" label="Desktop preview" items={[['Automatic', 'Automatic'], ['Expanded', 'Expanded'], ['Hidden', 'Hidden']]} hint="Automatic shrinks the preview as you scroll. A wide window sets it beside the settings."/>
    <Toggle field="inset_sidebar" label="Floating sidebar" hint="Inset navigation from the window edges."/>
    <Toggle field="window_tinting" label="Tint window with accent" hint={prefs.interface_style === 'Sable' ? 'Let more of your theme show through the window.' : 'Add a subtle tint to the neutral background.'}/>
    <Choice field="settings_icons" label="Settings icons" hint="Saved separately for Sable and Focus." items={[['Color', 'Color'], ['Accent', 'Accent'], ['Outline', 'Outline']]} value={iconStyle}
      set={v => s.change(focus ? { focus_icons: v as Prefs['focus_icons'] } : { settings_icons: v !== 'Outline', tint_settings_icons: v === 'Accent' })}/>
    <Toggle field="show_shortcut_hints" label="Show keyboard hints" hint="Show shortcuts in Settings. Press F6 to move between areas."/>
  </section>
{:else}
  <h2>Reading<span>In this window</span></h2>
  <section>
    <Row id="settings_text" label="Text size" hint="Makes everything in this window larger or smaller together.">
      <div class="sizes">
        <span class="small" aria-hidden="true">A</span>
        <Slider label="Text size" value={size} min={90} max={140} step={5} width={200} format={v => v + '%'} oninput={v => size = v} onchange={v => s.change({ settings_text: v })}/>
        <span class="large" aria-hidden="true">A</span>
        <Figure text="{size}%" value={size}/>
      </div>
    </Row>
    <div class="row sample" aria-hidden="true"><p style:font-size="{size / prefs.settings_text}em">Sable keeps to the edges of the screen until you want it.</p></div>
  </section>
  <h2>Seeing<span>Here and on the desktop</span></h2>
  <section>
    <Choice field="reduce_transparency" label="Transparency" items={[['Windows', 'Windows'], ['Full', 'Full'], ['Reduced', 'Reduced']]}
      value={prefs.reduce_transparency ? 'Reduced' : prefs.follow_windows_transparency ? 'Windows' : 'Full'}
      set={v => s.change({ follow_windows_transparency: v === 'Windows', reduce_transparency: v === 'Reduced' })}
      hint={opaque ? 'Graphite replaces glass. Your finishes are saved.' : 'Use the materials you chose in Appearance.'}/>
    <Choice field="increase_contrast" label="Contrast" items={[['Standard', 'Standard'], ['Increased', 'Increased']]} value={prefs.increase_contrast ? 'Increased' : 'Standard'}
      set={v => s.change({ increase_contrast: v === 'Increased' })}
      hint={prefs.increase_contrast ? 'Firmer edges, brighter secondary text and thicker glass, here and on the desktop.' : 'Edges and secondary text as designed.'}/>
    <Row label="An easy-to-read look" hint="Beacon is solid black with firm edges and one bright color.">
      <button class="add" onclick={() => s.jump(0, 'presets')}>See Beacon<Icon name="right" size={13}/></button>
    </Row>
  </section>
  <h2>Motion</h2>
  <section><MotionAmount label="How much moves"/></section>
  <h2>Hearing about changes</h2>
  <section>
    <Toggle field="announce" label="Announce changes" hint="Tell a screen reader when something changes in this window or on the desktop. Problems are always announced."/>
  </section>
{/if}

<style>
  .sizes {display:flex;align-items:center;gap:8px}
  .sizes span {color:var(--text-2);line-height:1}
  .small {font-size:12px}
  .large {font-size:20px}
  .sizes :global(output) {min-width:48px;margin-left:4px}
  .sample {min-height:64px;overflow:hidden}
  .sample p {margin:0;color:var(--text-2);line-height:1.5}
</style>
