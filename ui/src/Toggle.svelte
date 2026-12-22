<script lang="ts">
  /** A setting that is on or off. */
  import Row from './Row.svelte'
  import Switch from './Switch.svelte'
  import { settings } from './settings'
  import type { Prefs } from './shell'
  let { field, label, hint = '', off = false }: { field: keyof Prefs; label: string; hint?: string; off?: boolean } = $props()
  const s = settings()
</script>

<Row id={field} {label} {hint} {off}><Switch {label} checked={!!s.prefs[field]} onchange={v => s.change({ [field]: v })}/></Row>
