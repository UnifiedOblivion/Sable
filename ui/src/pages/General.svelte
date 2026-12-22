<script lang="ts">
  import Updates from '../Updates.svelte'
  import Switch from '../Switch.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Choice from '../Choice.svelte'
  import { settings } from '../settings'
  import { send, type Prefs } from '../shell'
  let { chapter, calm, opaque }: { chapter: string; calm: boolean; opaque: boolean } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot)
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
  <h2>Accessibility</h2>
  <section>
    <Choice field="reduced_motion" label="Motion" items={[['Windows', 'Windows'], ['Full', 'Full'], ['Balanced', 'Balanced'], ['Reduced', 'Reduced']]}
      value={prefs.reduced_motion ? 'Reduced' : prefs.follow_windows_motion ? 'Windows' : prefs.balanced_motion ? 'Balanced' : 'Full'}
      set={v => s.change({ follow_windows_motion: v === 'Windows', reduced_motion: v === 'Reduced', balanced_motion: v === 'Balanced' })}
      hint={calm
        ? prefs.follow_windows_motion && !prefs.reduced_motion
          ? 'Windows animations are off. Choose Full to animate Sable independently.'
          : 'Live audio levels stay visible. Other animations are reduced.'
        : prefs.follow_windows_motion
          ? 'Sable follows the Windows animation setting.'
          : prefs.balanced_motion
            ? 'Lights step half as often, panels settle without a bounce and nothing moves while idle.'
            : 'Sable animates independently of Windows, including the voice panel.'}/>
    <Choice field="reduce_transparency" label="Transparency" items={[['Windows', 'Windows'], ['Full', 'Full'], ['Reduced', 'Reduced']]}
      value={prefs.reduce_transparency ? 'Reduced' : prefs.follow_windows_transparency ? 'Windows' : 'Full'}
      set={v => s.change({ follow_windows_transparency: v === 'Windows', reduce_transparency: v === 'Reduced' })}
      hint={opaque ? 'Graphite replaces glass. Your finishes are saved.' : 'Use the materials you chose in Appearance.'}/>
    <Choice field="increase_contrast" label="Contrast" items={[['Standard', 'Standard'], ['Increased', 'Increased']]} value={prefs.increase_contrast ? 'Increased' : 'Standard'}
      set={v => s.change({ increase_contrast: v === 'Increased' })}
      hint={prefs.increase_contrast ? 'Firmer edges, brighter secondary text and thicker glass, here and on the desktop.' : 'Edges and secondary text as designed.'}/>
  </section>
{/if}
