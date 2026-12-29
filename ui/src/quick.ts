/** The settings that one simple control can change, so search can offer the control itself. A switch
 *  needs no entry: any setting that is on or off has one. */
import type { Item, Patch } from './settings'
import type { Prefs, Snapshot } from './shell'

export type Quick =
  | { kind: 'switch' }
  | { kind: 'choice'; items: Item[]; get?: (p: Prefs) => string; set?: (v: string) => Patch }
  /** `zero` is what the lowest value is called where a figure says too little. */
  | { kind: 'range'; min: number; max: number; step?: number; unit?: string; share?: boolean; zero?: string }

const pick = (...items: (string | Item)[]): Quick => ({ kind: 'choice', items: items.map(i => typeof i === 'string' ? [i, i] : i) })
const range = (min: number, max: number, step = 1, unit = '%'): Quick => ({ kind: 'range', min, max, step, unit })
const share: Quick = { kind: 'range', min: 0, max: 100, unit: '%', share: true }

const QUICK: Partial<Record<string, Quick>> = {
  interface_style: pick('Sable', 'Dither', 'Focus'), settings_theme: pick('System', 'Light', 'Dark'), settings_density: pick('Compact', 'Regular', 'Spacious'),
  preview_layout: pick('Automatic', 'Expanded', 'Hidden'), settings_text: range(90, 140, 5), corner_style: pick('Subtle', 'Rounded', 'Capsule'),
  print_pattern: pick('Dots', ['Bayer', 'Pixels'], 'Cells', ['Glyphs', 'Characters'], 'Lines', 'Weave'), dither_strength: share,
  view_change: pick(['Theme', 'Match style'], 'Morph', 'Points', 'Fade'), companion: pick('Marten', 'Sphere', 'Sign'), icon_motion: pick('Lively', 'Subtle'),
  animation_speed: pick('Relaxed', 'Fluid', 'Gentle', 'Balanced', 'Brisk', 'Snappy', 'Swift'), numerals: pick('Theme', ['Matrix', 'Dot matrix'], 'Standard'),
  widget_icons: pick('Theme', 'Color', 'Accent', 'Outline'), signal_mode: pick('Matrix', 'Still', 'Classic'), signal_color: pick('Spectrum', 'Accent', 'Pearl'), signal_glow: share,
  focus_tone: pick('Neutral', 'Slate', 'Sand'), focus_edges: pick('Soft', 'Balanced', 'Crisp'), focus_icons: pick('Color', 'Accent', 'Outline'),
  glass_lens: share, glass_dispersion: share, vibrancy: share, accent_tint: share, shadow_depth: share,
  increase_contrast: { kind: 'choice', items: [['Standard', 'Standard'], ['Increased', 'Increased']], get: p => p.increase_contrast ? 'Increased' : 'Standard', set: v => ({ increase_contrast: v === 'Increased' }) },
  reduce_transparency: { kind: 'choice', items: [['Windows', 'Windows'], ['Full', 'Full'], ['Reduced', 'Reduced']],
    get: p => p.reduce_transparency ? 'Reduced' : p.follow_windows_transparency ? 'Windows' : 'Full', set: v => ({ follow_windows_transparency: v === 'Windows', reduce_transparency: v === 'Reduced' }) },
  reduced_motion: { kind: 'choice', items: [['Windows', 'Windows'], ['Full', 'Full'], ['Balanced', 'Balanced'], ['Reduced', 'Reduced']],
    get: p => p.reduced_motion ? 'Reduced' : p.follow_windows_motion ? 'Windows' : p.balanced_motion ? 'Balanced' : 'Full',
    set: v => ({ follow_windows_motion: v === 'Windows', reduced_motion: v === 'Reduced', balanced_motion: v === 'Balanced' }) },
  notch_shoulder: pick('Tight', 'Natural', 'Broad'),
  dock_visibility: pick('Always', 'Smart', ['Edge', 'On hover']), dock_icon_size: pick('Compact', 'Standard', 'Large'), dock_spacing: pick('Tight', 'Balanced', 'Airy'),
  dock_hover_light: pick(['Glow', 'Soft glow'], ['Line', 'Glow and line'], 'Off'), hover_tint: pick('Whisper', 'Balanced', 'Defined'), launch_bounce: pick('Off', 'Subtle', 'Lively'),
  dock_widget_style: pick('Integrated', 'Separate', 'Compact', 'Dial'), clock_format: pick(['Hour12', '12-hour'], ['Hour24', '24-hour']), clock_position: pick('Left', 'Right'),
  weather_art: pick('Theme', 'Halftone', ['Optical', 'Glass']), measurement_system: pick(['Us', 'US'], 'Metric'), temperature_unit: pick(['Fahrenheit', '°F'], ['Celsius', '°C']),
  switcher_layout: pick('Grid', 'Strip', 'List'), switcher_size: pick('Compact', 'Standard', 'Large'), switcher_scope: pick(['All', 'All displays'], ['Display', 'Active display']),
  switcher_delay_ms: { kind: 'range', min: 0, max: 350, step: 10, unit: ' ms', zero: 'Instant' },
  notch_visibility: pick('Always', ['Edge', 'On hover'], ['Activity', 'Activity only']), notch_trigger: pick(['HoverAndClick', 'Hover & Click'], ['ClickOnly', 'Click only']), edge_light: pick('Off', 'Subtle', 'Vivid'),
  side_notch_show: pick('Always', ['Active', 'While something runs']), side_notch_edge: pick('Left', 'Right'), side_notch_width: range(236, 396, 4, ' px'), side_notch_rows: range(2, 6, 1, ''),
  search_layout: pick('Streamlined', 'Classic'), launcher_density: pick('Comfortable', 'Compact'), preview_light: pick('Off', 'Neutral', ['Icon', 'Icon color'], 'Accent'), preview_rows: pick('Plain', ['Rules', 'Lines'], 'Tinted'),
  focus_goal_hours: range(0, 80, 1, ' h'), cleanup_strength: pick('Light', 'Balanced', 'Thorough'), dictation_gesture: pick(['DoubleTap', 'Double tap'], ['SingleTap', 'Single tap'], ['Hold', 'Hold only']), waveform_gain: range(40, 220, 5),
}
/** The control for a setting search has found, or nothing when it needs its page. */
export function quickFor(id: string, prefs: Prefs, snapshot: Snapshot): Quick | undefined {
  // Its page says why it cannot be turned on.
  if (id === 'replace_explorer' && (!snapshot.file_manager?.follows || snapshot.file_manager.name === 'Sable')) return
  return QUICK[id] ?? (typeof prefs[id as keyof Prefs] === 'boolean' ? { kind: 'switch' } : undefined)
}
