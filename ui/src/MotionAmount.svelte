<script lang="ts">
  /** How much of Sable moves. The same choice sits under Appearance and under Accessibility. */
  import Choice from './Choice.svelte'
  import { settings } from './settings'
  let { label = 'Motion' }: { label?: string } = $props()
  const s = settings()
  const prefs = $derived(s.prefs)
  const calm = $derived(prefs.reduced_motion || (prefs.follow_windows_motion && s.snapshot.system_reduced))
  const hint = $derived(calm
    ? prefs.follow_windows_motion && !prefs.reduced_motion
      ? 'Windows animations are off. Choose Full to animate Sable independently.'
      : 'Live audio levels stay visible. Other animations are reduced.'
    : prefs.follow_windows_motion
      ? 'Sable follows the Windows animation setting.'
      : prefs.balanced_motion
        ? 'Lights step half as often, panels settle without a bounce and nothing moves while idle.'
        : 'Sable animates independently of Windows, including the voice panel.')
</script>

<Choice field="reduced_motion" {label} {hint} items={[['Windows', 'Windows'], ['Full', 'Full'], ['Balanced', 'Balanced'], ['Reduced', 'Reduced']]}
  value={prefs.reduced_motion ? 'Reduced' : prefs.follow_windows_motion ? 'Windows' : prefs.balanced_motion ? 'Balanced' : 'Full'}
  set={v => s.change({ follow_windows_motion: v === 'Windows', reduced_motion: v === 'Reduced', balanced_motion: v === 'Balanced' })}/>
