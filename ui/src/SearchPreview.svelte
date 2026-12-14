<script lang="ts" module>
  /** The box Search is drawn in. The stage scales it to fit. */
  export const W = 620, H = 232
</script>
<script lang="ts">
  /** Search in the chosen material: the query, the selected result and its Enter action on one
   *  line of sight, then the quick controls placed in Search. */
  import Sheet from './Sheet.svelte'
  import Icon, { glyphFor } from './Icon.svelte'
  import type { Pin } from './shell'
  let { look, pins, icons, scene = 'Rest', quick = [], pane = false }: {
    look: { style: string; light: boolean; glass: boolean }
    pins: Pin[]; icons: Record<string, string>; scene?: string; quick?: [string, string][]; pane?: boolean
  } = $props()
  const searching = $derived(scene === 'Searching')
  const rows = $derived(pins.slice(0, 3))
  const hot = $derived(scene === 'Hover' ? 1 : 0)
  const outline = `M16 0h${W - 32}a16 16 0 0 1 16 16v${H - 32}a16 16 0 0 1-16 16h${-(W - 32)}a16 16 0 0 1-16-16v${-(H - 32)}a16 16 0 0 1 16-16Z`
</script>

<div class="search" class:light={look.light} style="{look.style};width:{W}px;height:{H}px" role="img" aria-label="Search preview">
  <Sheet d={outline} w={W} h={H} {look}/>
  <div class="bar">
    <Icon name="search" size={19}/>
    {#if searching}<b>{(rows[0]?.name ?? 'Notes').slice(0, 3).toLowerCase()}<i class="caret"></i></b>{:else}<span>Search apps, files and settings</span>{/if}
    <kbd>Enter</kbd><em>Open</em>
  </div>
  <div class="list" class:pane>
    <div class="results">
      <span class="kind">{searching ? 'Best match' : 'Suggested'}</span>
      {#each rows as row, i (row.id)}
        <div class="hit" class:on={i === hot}>
          {#if icons[row.id]}<img src={icons[row.id]} alt=""/>{:else}<span class="blank"><Icon name="app" size={13}/></span>{/if}
          <b>{row.name}</b><span>{row.windows ? 'Running' : 'App'}</span>
        </div>
      {:else}<div class="hit"><span class="blank"><Icon name="app" size={13}/></span><b>Pin an app to the Dock to see it here</b></div>{/each}
    </div>
    {#if pane && rows[hot]}
      <div class="detail">
        {#if icons[rows[hot].id]}<img src={icons[rows[hot].id]} alt=""/>{/if}
        <b>{rows[hot].name}</b><span>{rows[hot].windows ? 'Running now' : 'Application'}</span>
      </div>
    {/if}
  </div>
  <div class="foot">
    {#each quick.slice(0, 4) as [name, status]}
      <span><Icon name={glyphFor(name)} size={13}/>{name}{#if status}<em>{status}</em>{/if}</span>
    {:else}<span class="none">No quick controls placed in Search</span>{/each}
    {#if quick.length > 4}<span class="none">+{quick.length - 4} more</span>{/if}
  </div>
</div>

<style>
  .search {position:relative;flex:none;color:var(--ink);display:grid;grid-template-rows:54px 1fr 38px;font-size:13px}
  .bar,.list,.foot {position:relative}
  .bar {display:flex;align-items:center;gap:12px;padding:0 18px;border-bottom:1px solid rgb(var(--ink-rgb) / .1);color:var(--ink-2)}
  .bar b {color:var(--ink);font-size:17px;font-weight:520;letter-spacing:-.01em;display:flex;align-items:center}
  .bar span {font-size:16px}
  .caret {width:1.5px;height:19px;margin-left:2px;background:var(--line);animation:blink 1.1s steps(2) infinite}
  @keyframes blink {50% {opacity:0}}
  .bar kbd {margin-left:auto;min-width:0;padding:2px 7px;font:500 11px var(--face-mono);color:var(--ink);background:rgb(var(--ink-rgb) / .08);border:1px solid rgb(var(--ink-rgb) / .16);border-radius:5px;box-shadow:none}
  .bar em {font-style:normal;font-size:12.5px;color:var(--ink)}
  .list {display:grid;grid-template-columns:1fr;min-height:0}
  .list.pane {grid-template-columns:1fr 176px}
  .results {padding:7px 8px 0;min-width:0}
  .kind {display:block;margin:0 0 3px 10px;font-size:11px;line-height:17px;font-weight:600;color:var(--ink-2)}
  .hit {display:flex;align-items:center;gap:11px;height:31px;padding:0 10px;border-radius:8px}
  .hit.on {background:rgb(var(--ink-rgb) / .09);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .09)}
  .hit img,.blank {flex:none;width:21px;height:21px}
  .blank {display:grid;place-items:center;border-radius:6px;background:rgb(var(--ink-rgb) / .1)}
  .hit b {font-weight:560;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .hit span:last-child {margin-left:auto;font-size:12px;color:var(--ink-2)}
  .hit.on span:last-child {color:var(--line)}
  .detail {display:grid;justify-items:center;align-content:center;gap:3px;border-left:1px solid rgb(var(--ink-rgb) / .1);font-size:12px}
  .detail img {width:40px;height:40px;margin-bottom:4px}
  .detail span {color:var(--ink-2);font-size:11.5px}
  .foot {display:flex;align-items:center;gap:6px;padding:0 12px;border-top:1px solid rgb(var(--ink-rgb) / .1)}
  .foot span {display:flex;align-items:center;gap:6px;height:24px;padding:0 9px;border-radius:6px;font-size:11.5px;font-weight:560;background:rgb(var(--ink-rgb) / .07)}
  .foot em {font:500 10.5px var(--face-mono);font-style:normal;color:var(--ink-2)}
  .foot .none {background:none;color:var(--ink-2);font-weight:450;padding:0 6px}
  :global(.calm) .caret {animation:none}
</style>
