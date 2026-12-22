<script lang="ts">
  /** A setting with a few choices side by side. */
  import Row from './Row.svelte'
  import Segmented from './Segmented.svelte'
  import { options, settings, type Item } from './settings'
  import type { Prefs } from './shell'
  let { field, label, items, hint = '', off = false, value, set }: {
    field: string; label: string; items: Item[]; hint?: string; off?: boolean
    /** For a choice that stands for more than one setting. */
    value?: string; set?: (v: string) => void
  } = $props()
  const s = settings()
</script>

<Row id={field} {label} {hint} {off}>
  <Segmented {label} value={value ?? String(s.prefs[field as keyof Prefs])} options={options(items)} onchange={v => set ? set(v) : s.change({ [field]: v })}/>
</Row>
