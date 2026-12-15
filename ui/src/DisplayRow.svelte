<script lang="ts">
  /** Which displays a surface is on: the choice, and a small map of the desktop with the
   *  displays where Windows has them, each under its own name. The ones the surface is on are
   *  lit. In Pick the map is the control: a click on a display chooses it. */
  import Segmented from './Segmented.svelte'
  import { displayOf, type Display, type Screens } from './shell'

  let { id, what, value, displays, all = true, found = false, onchange }: {
    id: string; what: string; value: Screens; displays: Display[]
    /** Search opens on one display, so it has no All. */
    all?: boolean; found?: boolean; onchange: (v: Screens) => void
  } = $props()

  const MAP = 216, TALL = 96
  const mode = $derived(typeof value === 'string' ? value : 'Pick')
  const main = $derived(Math.max(0, displays.findIndex(d => d.primary)))
  const picked = $derived(typeof value === 'string' ? -1 : displayOf(value.Monitor.key, displays))
  /** The displays the surface is on now, as the shell places it. */
  const lit = $derived(displays.map((d, i) =>
    value === 'All' ? true : value === 'Primary' ? i === main : value === 'Active' ? d.active : i === (picked < 0 ? main : picked)))
  const aspect = $derived(displays[0]?.aspect || 16 / 9)
  const width = $derived(Math.min(MAP, TALL * aspect))
  const hint = $derived.by(() => {
    if (value === 'All') return 'On every display.'
    if (value === 'Primary') return `On the main display, ${displays[main]?.name}.`
    if (value === 'Active') return all ? 'Follows the display you are working on.' : 'Opens on the display you are working on.'
    return picked < 0
      ? `${value.Monitor.key.name || 'That display'} is unplugged. On ${displays[main]?.name} until it is back.`
      : `On ${displays[picked].name}.`
  })
  const options = $derived([
    ...(all ? [{ value: 'All', label: 'All' }] : []),
    { value: 'Primary', label: 'Primary' }, { value: 'Active', label: 'Focused' }, { value: 'Pick', label: 'Pick' },
  ])
  function choose(next: string) {
    if (next !== 'Pick') return onchange(next as Screens)
    // Pick starts on a display the surface is already on.
    const start = displays[Math.max(0, lit.indexOf(true))]
    if (start) onchange({ Monitor: { key: start.key } })
  }
</script>

<div class="row" {id} class:found>
  <div>Display<small>{hint}</small></div>
  <div class="map" class:pick={mode === 'Pick'} role="group" aria-label="Displays the {what} is on" style:width="{width}px" style:height="{width / aspect}px">
    {#each displays as d, i (d.key.path + d.name + i)}
      <button type="button" aria-pressed={lit[i]} disabled={mode !== 'Pick'} title={d.name}
        style:left="{d.x * 100}%" style:top="{d.y * 100}%" style:width="{d.w * 100}%" style:height="{d.h * 100}%"
        onclick={() => onchange({ Monitor: { key: d.key } })}>
        <span><b>{d.name}</b>
          {#if d.primary || d.active}
            <small>{#if d.primary}<em>Main</em>{/if}{#if d.active}<em>Focused</em>{/if}</small>
          {/if}
        </span>
      </button>
    {/each}
  </div>
  <Segmented label="{what} display" value={mode} {options} onchange={choose}/>
</div>

<style>
  .map {position:relative;flex:none;margin-left:auto}
  /* Each display is a button the size Windows gives it, with a hair of desk between them. */
  button {position:absolute;padding:1.5px;border-radius:0;background:none}
  button:hover:not(:disabled),button:active:not(:disabled) {background:none;transform:none}
  button:disabled {opacity:1}
  span {display:grid;align-content:center;justify-items:center;gap:2px;width:100%;height:100%;min-width:0;padding:0 5px;border-radius:5px;
    color:var(--text-3);background:linear-gradient(#17171b,#101013);border:1px solid var(--border-control);border-top-color:var(--border-strong);
    transition:border-color 180ms,background-color 180ms,color 180ms,transform 220ms var(--ease-out)}
  b {max-width:100%;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font:560 11px/13px var(--face-ui);letter-spacing:.01em}
  .map small {display:flex;flex-wrap:wrap;justify-content:center;gap:2px 4px;margin:0;font-size:10px;line-height:12px;color:var(--text-3)}
  .map em {font-style:normal;padding:0 3px;background:color-mix(in srgb,currentColor 8%,transparent);border-radius:3px}
  [aria-pressed=true] span {color:var(--text);border-color:color-mix(in srgb,var(--live) 72%,transparent);
    background:linear-gradient(var(--wash),transparent),linear-gradient(#1b1b21,#121216)}
  [aria-pressed=true] small {color:var(--live-2)}
  .pick button:hover:not(:disabled) span {color:var(--text);border-color:var(--border-strong);transform:translateY(-1px)}
  .pick [aria-pressed=true]:hover:not(:disabled) span {border-color:var(--live-2)}
  button:focus-visible {outline:none}
  button:focus-visible span {outline:2px solid var(--focus-ring);outline-offset:1px}
  @media (forced-colors:active) {
    [aria-pressed=true] span {forced-color-adjust:none;background:Highlight;color:HighlightText;border-color:Highlight}
    [aria-pressed=true] small {color:HighlightText}
  }
</style>
