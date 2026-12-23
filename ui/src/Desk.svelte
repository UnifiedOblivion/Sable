<script lang="ts">
  /** A whole small desktop in one look: its place, the Notch at rest and the Dock. The stage lays
   *  it over the desktop as it is now, so a look can be compared before it is chosen. */
  import DockPreview, { W as DW, H as DH } from './DockPreview.svelte'
  import NotchPreview, { W as NW } from './NotchPreview.svelte'
  import Vista from './Vista.svelte'
  import { cornerRadius, hubName, lookOf, sheet, tempo, tiles, type Snapshot } from './shell'
  let { snapshot, tone, icons, time, shortDate, dock, notch, floor, calm }: {
    snapshot: Snapshot; tone: number; icons: Record<string, string>; time: string; shortDate: string
    /** How large the Dock and the Notch are drawn, and how much of the Dock's box stands on the screen. */
    dock: number; notch: number; floor: number
    calm: boolean
  } = $props()
  const prefs = $derived(snapshot.preferences)
  const paper = $derived(prefs.settings_theme === 'Light')
  const skin = (key: 'dock' | 'notch' | 'popups') => sheet(snapshot.materials, lookOf(prefs, key), prefs.accent, prefs.increase_contrast)
  const pills = $derived([19, 22, 24, 26, 27, 29, 30, 32, 34, 35].map(h => `--p${h}:${cornerRadius(prefs.corner_style, h)}px`).join(';'))
</script>

<div class="desk" style={pills} aria-hidden="true" inert>
  <div class="sky" class:lines={prefs.interface_style === 'Focus'} class:paper>
    <Vista {tone} as={prefs.interface_style} pattern={prefs.print_pattern} strength={prefs.increase_contrast ? 0 : prefs.dither_strength} {paper} {calm} turns speed={tempo[prefs.animation_speed]}/>
  </div>
  <div class="top" style:width="{NW}px" style:margin-left="{-NW / 2}px" style:transform="scale({notch})">
    <NotchPreview mood="Rest" {prefs} {icons} {time} {shortDate} weather={snapshot.weather} entries={snapshot.notebook} player={snapshot.player} visible style={prefs.notch_style} visual={prefs.visualizer}
      animate={false} peek={false} look={skin('notch')} calm hub={prefs.hub_items.map(item => ({ item, label: hubName(item, snapshot) }))}/>
  </div>
  <div class="foot" style:width="{DW}px" style:margin-left="{-DW / 2}px" style:bottom="{-(DH - floor) * dock}px" style:transform="scale({dock})">
    <DockPreview {prefs} pins={tiles(snapshot.dock_pins)} weather={snapshot.weather} {icons} look={skin('dock')} tip={skin('popups')} {time} calm/>
  </div>
</div>

<style>
  .desk,.sky {position:absolute;inset:0;overflow:hidden}
  .sky {background:#050507}
  .lines {background:#131314}
  .paper {background:#fbfbfc}
  .top,.foot {position:absolute;left:50%;display:grid;justify-items:center}
  .top {top:0;transform-origin:50% 0}
  .foot {transform-origin:50% 100%}
</style>
