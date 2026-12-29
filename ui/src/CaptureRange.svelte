<script lang="ts">
  /** A first and a last day for the gallery. It hangs from the date filter and closes like any menu. */
  import { tick } from 'svelte'
  import { dayOf, type Range } from './captures.svelte'
  let { range, choose, closed }: {
    range: Range
    /** Two empty days are all time. */
    choose: (range: Range) => void
    closed: () => void
  } = $props()
  // It is made anew each time it opens, from what was chosen last.
  // svelte-ignore state_referenced_locally
  let from = $state(range.from), to = $state(range.to), wrong = $state(''), at = $state<'from' | 'to' | 'both'>()
  let box: HTMLElement, first: HTMLInputElement, last: HTMLInputElement

  function apply(e: SubmitEvent) {
    e.preventDefault()
    // A day that is only half typed reads as an empty one.
    const odd = (field: HTMLInputElement) => field.validity.badInput || !!field.value && !(dayOf(field.value) > 0)
    at = odd(first) ? 'from' : odd(last) ? 'to' : !from && !to ? 'both' : from && to && from > to ? 'to' : undefined
    if (!at) { choose({ from, to }); return box.hidePopover() }
    wrong = odd(first) || odd(last) ? 'Enter a valid date.' : at === 'both' ? 'Choose a start date, an end date, or both.' : 'End date must be on or after the start date.'
    ;(at === 'to' ? last : first).focus()
  }
  const change = () => { wrong = ''; at = undefined }
  function show(node: HTMLElement) {
    // The list this was chosen from closes first, or it would take this along.
    tick().then(() => { if (node.isConnected) { node.showPopover(); first.focus() } })
  }
</script>

<div popover="auto" class="range" role="group" aria-label="Filter by date" bind:this={box} {@attach show} ontoggle={e => { if (e.newState === 'closed') closed() }}>
  <form novalidate onsubmit={apply}>
    <label>From<input type="date" aria-label="Start date" aria-describedby="range-note" aria-invalid={at === 'from' || at === 'both'} bind:this={first} bind:value={from} oninput={change}/></label>
    <label>To<input type="date" aria-label="End date" aria-describedby="range-note" aria-invalid={at === 'to' || at === 'both'} bind:this={last} bind:value={to} oninput={change}/></label>
    <p id="range-note" class:wrong={!!wrong} role={wrong ? 'alert' : undefined}>{wrong || 'Both dates are included.'}</p>
    <div class="ends">
      <button type="button" class="add" onclick={() => { choose({ from: '', to: '' }); box.hidePopover() }}>Clear</button>
      <button type="submit" class="add primary">Apply</button>
    </div>
  </form>
</div>

<style>
  .range {position:fixed;position-anchor:--capture-dates;inset:auto;position-area:block-end span-inline-end;position-try-fallbacks:flip-inline,flip-block;margin:6px 0;width:320px;padding:14px;color:var(--text);
    background:var(--bg-menu);border:1px solid var(--border-control);border-radius:var(--r-card);box-shadow:var(--menu-light)}
  .range:popover-open {animation:reveal var(--dur-panel) var(--ease-out)}
  @keyframes reveal {from {opacity:.3;transform:translateY(-4px)}}
  form {display:grid;grid-template-columns:1fr 1fr;gap:10px}
  label {display:grid;gap:5px;font-size:12px;line-height:16px;color:var(--text-2)}
  input {width:100%;min-width:0;height:32px;padding:0 6px 0 9px;font-size:13px;color:var(--text);background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--c-md);user-select:text}
  input:focus-visible {outline:2px solid var(--focus-ring);outline-offset:-1px}
  input[aria-invalid=true] {border-color:var(--danger)}
  p {grid-column:1/-1;margin:0;font-size:12px;line-height:16px;color:var(--text-3)}
  .wrong {color:var(--danger)}
  .ends {grid-column:1/-1;display:flex;justify-content:flex-end;gap:8px;margin-top:2px}
</style>
