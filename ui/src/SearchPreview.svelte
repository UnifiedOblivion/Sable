<script lang="ts" module>
  /** The box Search is drawn in. The stage scales it to fit. */
  export const W = 620, H = 232
</script>
<script lang="ts">
  /** Search in the chosen material: the query, the selected result and its Enter action on one
   *  line of sight, then the quick controls placed in Search. */
  import Sheet from './Sheet.svelte'
  import Icon, { glyphFor } from './Icon.svelte'
  import type { Pin, Prefs } from './shell'
  import Optic from './Optic.svelte'
  let { look, prefs, pins, icons, scene = 'Rest', quick = [], pane = false }: {
    prefs: Prefs
    look: { style: string; light: boolean; glass: boolean }
    pins: Pin[]; icons: Record<string, string>; scene?: string; quick?: [string, string][]; pane?: boolean
  } = $props()
  const searching = $derived(scene === 'Searching')
  const compact = $derived(prefs.launcher_density === 'Compact')
  const rows = $derived<Pin[]>([...pins.slice(0, 1), { id: 'clip', name: 'Clip' }, ...(compact ? [{ id:'voiceweb', name:'Web Ask' }] : [])])
  const live = $derived(!prefs.reduced_motion && prefs.icon_micro_animations)
  const hot = $derived(scene === 'Hover' && rows.length > 1 ? 1 : 0)
  const detail = $derived(rows[hot])
  const outline = `M16 0h${W - 32}a16 16 0 0 1 16 16v${H - 32}a16 16 0 0 1-16 16h${-(W - 32)}a16 16 0 0 1-16-16v${-(H - 32)}a16 16 0 0 1 16-16Z`
</script>

<div class="search" class:compact class:light={look.light} style="{look.style};width:{W}px;height:{H}px" role="img" aria-label="Search preview">
  <Sheet d={outline} w={W} h={H} {look}/>
  <div class="bar">
    <Optic name="suite2" size={27} active={live && (searching || scene === 'Hover')}/>
    {#if searching}<b>{(rows[0]?.name ?? 'Notes').slice(0, 3).toLowerCase()}<i class="caret"></i></b>{:else}<span>Search apps, files and settings</span>{/if}
    <kbd>Enter</kbd><em>Open</em>
  </div>
  <div class="list" class:pane>
    <div class="results">
      <span class="kind">{searching ? 'Best match' : 'Suggested'}</span>
      <i class="rail" style:transform="translateY({hot * (compact ? 34 : 46)}px)"></i>
      {#each rows as row, i (row.id)}
        <div class="hit" class:on={i === hot}>
          {#if row.id === 'clip'}<Optic name="film" size={compact ? 22 : 27} active={live && hot === i}/>
          {:else if row.id === 'voiceweb'}<Optic name="web" size={22}/>
          {:else if icons[row.id]}<img src={icons[row.id]} alt=""/>{:else}<span class="blank"><Icon name="app" size={13}/></span>{/if}
          <b>{row.name}</b>{#if row.id === 'clip'}<Optic name="badge" size={44} active={live && hot === i}/>{/if}
          <span>{row.id === 'clip' ? 'File Shelf' : row.id === 'voiceweb' ? 'Assistant' : row.windows ? 'Running' : 'App'}</span>
        </div>
      {:else}<div class="hit"><span class="blank"><Icon name="app" size={13}/></span><b>Pin an app to the Dock to see it here</b></div>{/each}
    </div>
    {#if pane && detail}
      <div class="detail">
        {#if detail.id === 'clip'}<Optic name="film" size={42}/>{:else if detail.id === 'voiceweb'}<Optic name="web" size={42}/>{:else if icons[detail.id]}<img src={icons[detail.id]} alt=""/>{/if}
        <b>{detail.name}</b>
        <span>{detail.id === 'clip' ? 'File Shelf' : detail.id === 'voiceweb' ? 'Assistant' : detail.windows ? detail.windows + (detail.windows === 1 ? ' window open' : ' windows open') : 'Application'}</span>
      </div>
    {/if}
  </div>
  <div class="foot">
    <span>Actions <kbd>Ctrl</kbd><kbd>K</kbd></span>
    {#each quick.slice(0, 2) as [name, status]}
      <span><Icon name={glyphFor(name)} size={13}/>{name}{#if status}<em>{status}</em>{/if}</span>
    {:else}<span class="none">No quick controls placed in Search</span>{/each}
    {#if quick.length > 2}<span class="none">+{quick.length - 2} more</span>{/if}
  </div>
  {#if scene === 'Actions'}
    <div class="panel"><b>Actions</b>
      <div>Open <kbd>Enter</kbd></div>
      <div>Copy name <kbd>Ctrl</kbd><kbd>C</kbd></div>
      <div>Copy path <kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>C</kbd></div>
    </div>
  {/if}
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
  .panel {position:absolute;right:16px;top:64px;width:236px;border-radius:12px;padding:9px;background:#191820;color:#f7f6ff;box-shadow:0 14px 28px -8px #0009,inset 0 0 0 1px #ffffff35}
  .light .panel {background:#f9f8ff;color:#171421}
  .panel b {display:block;margin:0 7px 5px;font-size:11.5px}
  .panel div {display:flex;align-items:center;gap:3px;height:30px;padding:0 7px;border-radius:6px}
  .panel div:first-of-type {background:rgb(var(--live-rgb) / .18)}
  .panel kbd,.foot kbd {min-width:17px;font:500 10.5px var(--face-mono);padding:2px 4px;color:inherit;background:rgb(var(--ink-rgb) / .08);border:1px solid rgb(var(--ink-rgb) / .16);border-radius:4px;box-shadow:none}
  .panel kbd:first-of-type {margin-left:auto}
  .results {position:relative;padding:7px 8px 0;min-width:0}
  .kind {display:block;margin:0 0 3px 10px;font-size:11px;line-height:17px;font-weight:600;color:var(--ink-2)}
  .hit {display:flex;align-items:center;gap:11px;height:46px;padding:0 10px;border-radius:8px}
  .rail {position:absolute;left:8px;right:8px;height:46px;border-radius:9px;background:linear-gradient(115deg,rgb(var(--live-rgb) / .18),rgb(var(--ink-rgb) / .055));box-shadow:inset 0 0 0 1px rgb(var(--live-rgb) / .22);transition:transform var(--tempo) cubic-bezier(.21,.94,.25,1.12)}
  .compact .rail,.compact .hit {height:34px}
  .hit {position:relative}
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
