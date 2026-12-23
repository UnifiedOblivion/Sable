<script lang="ts">
  /** A setting along a scale. `share` marks one stored from 0 to 1 and shown as a percentage. */
  import Figure from './Figure.svelte'
  import Row from './Row.svelte'
  import Slider from './Slider.svelte'
  import { percent, settings } from './settings'
  import type { Prefs } from './shell'
  let { field, label, min = 0, max = 100, format = v => v + '%', step = 1, hint = '', off = false, share = false, value, set }: {
    field: string; label: string; min?: number; max?: number; format?: (v: number) => string; step?: number
    hint?: string; off?: boolean; share?: boolean
    /** For a setting that is not stored as it is shown. */
    value?: number; set?: (v: number) => void
  } = $props()
  const s = settings()
  const raw = $derived(s.prefs[field as keyof Prefs] as number)
  const shown = $derived(value ?? (share ? percent(raw) : raw))
</script>

<Row id={field} {label} {hint} {off}>
  <div class="range"><Slider {label} value={shown} {min} {max} {format} {step} onchange={v => set ? set(v) : s.change({ [field]: share ? v / 100 : v })}/><Figure text={format(shown)} value={shown}/></div>
</Row>
