<script lang="ts" module>
  /** The box Search is drawn in. The stage scales it to fit. */
  export const W = 620, H = 232
</script>
<script lang="ts">
  /** Search in the chosen material: the query, the selected result and its Enter action on one
   *  line of sight, then the quick controls placed in Search. */
  import Sheet from './Sheet.svelte'
  import SignalLight from './SignalLight.svelte'
  import Icon, { glyphFor } from './Icon.svelte'
  import { SEARCH_GROUPS, type Pin, type Prefs } from './shell'
  import Optic from './Optic.svelte'
  let { look, prefs, pins, icons, scene = 'Rest', quick = [], pane = false }: {
    prefs: Prefs
    look: { style: string; light: boolean; glass: boolean }
    pins: Pin[]; icons: Record<string, string>; scene?: string; quick?: [string, string][]; pane?: boolean
  } = $props()
  const searching = $derived(scene === 'Searching' || scene === 'Files')
  const compact = $derived(prefs.launcher_density === 'Compact')
  const category = $derived(scene === 'Files' ? 'Files' : prefs.search_category)
  const stream = $derived(prefs.search_layout==='Streamlined')
  type Row = Pin & { glyph?: string; source?: string; ext?: string; size?:string }
  const rows = $derived.by<Row[]>(() => {
    const samples = (source:string, ...examples:[string, string][]):Row[] =>
      examples.map(([name,glyph])=>({name,glyph,source,id:glyph+name}))
    switch(category) {
      case 'Apps': return [...pins.filter(p=>icons[p.id] && !p.id.startsWith('widget:')), ...samples('App',['Settings','gear'],['Calculator','app'],['Notepad','notes'])]
      case 'Files': return [
        {id:'proof-pdf',name:'Coast guide.pdf',glyph:'note',source:'File',ext:'PDF',size:'2.4 MB'},
        {id:'proof-image',name:'Coastline.png',glyph:'camera',source:'File',ext:'PNG',size:'830 KB'},
        {id:'proof-text',name:'Coast notes.txt',glyph:'note',source:'File',ext:'TXT',size:'3.2 KB'},
      ]
      case 'Actions': return samples('Action',['Start dictation','suite0'],['Capture a region','suite1'],['Open Search','suite2'])
      case 'Settings': return samples('Windows settings',['Display','monitor'],['Sound','sound'],['Bluetooth','bluetooth'])
      case 'Shelf': return samples('Shelf',['Screenshot','camera'],['Recording','film'],['Transcript','mic'])
      default: return [...pins.slice(0,1), ...samples('Action',['Start dictation','suite0'],['Capture a region','suite1'],['Open Search','suite2'])]
    }
  })
  const visible = $derived(rows.slice(0, compact ? 3 : 2))
  const live = $derived(!prefs.reduced_motion && prefs.icon_micro_animations)
  const hot = $derived(scene === 'Hover' && visible.length > 1 ? 1 : 0)
  const detail = $derived(visible[hot])
  const glow=$derived(prefs.preview_light==='Off'?0:prefs.preview_intensity/100)
  const size=$derived(Math.round(prefs.preview_icon_size*.58))
  const filters = $derived(prefs.search_filters || category!=='All')
  const outline = `M22 0h${W - 44}a22 22 0 0 1 22 22v${H - 44}a22 22 0 0 1-22 22h${-(W - 44)}a22 22 0 0 1-22-22v${-(H - 44)}a22 22 0 0 1 22-22Z`
</script>

<div class="search" class:compact class:light={look.light} style="{look.style};width:{W}px;height:{H}px" role="img" aria-label="Search preview">
  <Sheet d={outline} w={W} h={H} {look}/>
  <div class="bar" class:stream>
    <Optic name="suite2" size={27} active={live && (searching || scene === 'Hover')}/>
    {#if searching}<b>{visible[0].name.slice(0, 3).toLowerCase()}<i class="caret"></i></b>
    {:else}<span>{category==='All'?'Search apps, files or actions':'Search '+category}</span>{/if}
    <div class="filters">
      {#if searching}<Icon name="close" size={13}/>{/if}
      {#if filters && stream}
        <i class="current picker"><Icon name={category==='All'?'controls':SEARCH_GROUPS.find(([group])=>group===category)?.[1]??'controls'} size={15}/>{category==='All'?'All types':category}<svg width="10" height="8" viewBox="0 0 10 8"><path d="M1 2l4 4 4-4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/></svg></i>
      {:else if filters}
        {#each SEARCH_GROUPS.slice(1) as [group, icon]}
          <i class:current={category===group}><Icon name={icon} size={17}/></i>
        {/each}
      {/if}
      {#if !stream||!filters}<kbd>Esc</kbd>{/if}
    </div>
  </div>
  <div class="list" class:pane style:--pane="{prefs.preview_width/9.6}%">
    <div class="results">
      <span class="kind">{category!=='All'?category:searching ? 'Best match' : 'Suggested'}</span>
      <i class="rail" style:transform="translateY({hot * (compact ? 34 : 46)}px)"></i>
      {#each visible as row, i (row.id)}
        <div class="hit" class:on={i === hot}>
          {#if icons[row.id]}<img src={icons[row.id]} alt=""/>{:else}<Icon name={row.glyph??'app'} size={compact?19:23}/>{/if}
          <b>{row.name}</b>
          {#if row.ext && prefs.search_file_details}
            <span class="metadata">{row.ext}<span>{row.size}</span></span>
          {:else if stream ? prefs.search_type_labels : category==='All'||row.windows}<span>{stream&&category==='Settings'?'Windows':row.source ?? (row.windows ? 'Running' : 'App')}</span>{/if}
        </div>
      {:else}<div class="hit"><span class="blank"><Icon name="app" size={13}/></span><b>Pin an app to the Dock to see it here</b></div>{/each}
    </div>
    {#if pane && detail}
      <div class="detail" class:rules={prefs.preview_rows==='Rules'} class:tinted={prefs.preview_rows==='Tinted'}>
        {#key detail.id}
          <div class="art" class:live style:--size="{size}px" style:--power={glow} style:--hue={prefs.preview_light==='Neutral'?'255 255 255':'var(--live-rgb)'}>
            {#if icons[detail.id]}
              {#if prefs.preview_light==='Icon'}<img class="aura" src={icons[detail.id]} alt=""/>{/if}
              <img src={icons[detail.id]} alt=""/>
            {:else}<Icon name={detail.glyph??'app'} size={size}/>{/if}
          </div>
        {/key}
        <b>{detail.name}</b>
        {#if detail.ext}
          <span class="caption">{prefs.search_file_details?'Modified 12 min ago':detail.ext+' · '+detail.size}</span>
          {#if prefs.preview_paths}<div class="info"><span>Location</span>Documents › Coast</div>{/if}
          {#if !prefs.search_file_details}<div class="info"><span>Modified</span>12 min ago</div>{/if}
        {:else}
          <div class="info"><span>Kind</span>{detail.source ?? 'Application'}</div>
        {/if}
        {#if prefs.preview_paths && (!detail.source || detail.source==='App'||detail.source==='Folder')}
          <div class="info"><span>Location</span>{detail.source==='Folder'?'Home':'Applications'}</div>
        {/if}
      </div>
    {/if}
  </div>
  <div class="foot">
    {#if stream}
      <span><Icon name="gear" size={15}/></span>
      <span><svg width="16" height="14" viewBox="0 0 16 14" fill="none" stroke="currentColor"><rect x="1" y="2" width="14" height="10" rx="2"/><path d="M9 2v10"/></svg></span>
      {#if searching && (category==='All'||category==='Files')}{@render scanning()}{/if}
      <span class="commands">{category==='Actions'?'Run command':'Open'} <kbd>Enter</kbd><em>Actions</em><kbd>Ctrl K</kbd></span>
    {:else}
    <span>Actions <kbd>Ctrl</kbd><kbd>K</kbd></span>
    {#if searching && category==='Files'}{@render scanning()}{:else}
    {#each quick.slice(0, 2) as [name, status]}
      <span><Icon name={glyphFor(name)} size={13}/>{name}{#if status}<em>{status}</em>{/if}</span>
    {:else}<span class="none"><kbd>Ctrl P</kbd> Preview</span><span class="none"><kbd>Enter</kbd> Open</span>{/each}
    {#if quick.length > 2}<span class="none">+{quick.length - 2} more</span>{/if}
    {/if}
    {/if}
  </div>
  {#if scene === 'Actions'}
    <div class="panel"><b>Actions</b>
      <div>Open <kbd>Enter</kbd></div>
      <div>Copy name <kbd>Ctrl</kbd><kbd>C</kbd></div>
      <div>Copy path <kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>C</kbd></div>
    </div>
  {/if}
</div>

{#snippet scanning()}
  <small class="busy" class:classic={prefs.signal_mode==='Classic'} class:still={prefs.reduced_motion || !prefs.fades}>
    <SignalLight state="Searching" size={20} preview/>Searching files…
  </small>
{/snippet}

<style>
  .search {position:relative;flex:none;color:var(--ink);display:grid;grid-template-rows:54px 1fr 38px;font-size:13px}
  .bar,.list,.foot {position:relative}
  .bar {display:flex;align-items:center;gap:12px;padding:0 12px;margin:7px;border-radius:15px;background:rgb(var(--ink-rgb) / .052);border:1px solid rgb(var(--ink-rgb) / .08);color:var(--ink-2)}
  .bar b {color:var(--ink);font-size:17px;font-weight:520;letter-spacing:-.01em;display:flex;align-items:center}
  .bar span {font-size:16px}
  .caret {width:1.5px;height:19px;margin-left:2px;background:var(--line);animation:blink 1.1s steps(2) infinite}
  @keyframes blink {50% {opacity:0}}
  .bar kbd {margin-left:auto;min-width:0;padding:2px 7px;font:500 11px var(--face-mono);color:var(--ink);background:rgb(var(--ink-rgb) / .08);border:1px solid rgb(var(--ink-rgb) / .16);border-radius:5px;box-shadow:none}
  .filters {margin-left:auto;display:flex;align-items:center;gap:5px}
  .filters i {display:grid;place-items:center;width:27px;height:28px;border-radius:var(--p27)}
  .filters i.current {color:var(--ink);background:rgb(var(--ink-rgb) / .13);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .16)}
  .filters kbd {margin-left:7px}
  .bar.stream {background:none;border-color:transparent}
  .filters .picker.current {display:flex;width:auto;gap:9px;padding:0 10px;font-size:12px;font-style:normal;background:rgb(var(--ink-rgb) / .07)}
  .foot .commands {margin-left:auto;gap:9px;height:27px;border:1px solid rgb(var(--ink-rgb) / .1)}
  .commands em {font:inherit;border-left:1px solid rgb(var(--ink-rgb) / .13);padding-left:10px}
  .list {display:grid;grid-template-columns:1fr;min-height:0}
  .list.pane {grid-template-columns:minmax(0,1fr) var(--pane)}
  .panel {position:absolute;right:16px;top:64px;width:236px;border-radius:18px;padding:9px;background:#111;color:#f5f5f5;box-shadow:0 14px 28px -8px #0009,inset 0 0 0 1px #ffffff35}
  .light .panel {background:#f9f8ff;color:#171421}
  .panel b {display:block;margin:0 7px 5px;font-size:11.5px}
  .panel div {display:flex;align-items:center;gap:3px;height:30px;padding:0 7px;border-radius:10px}
  .panel div:first-of-type {background:rgb(var(--live-rgb) / .18)}
  .panel kbd,.foot kbd {min-width:17px;font:500 10.5px var(--face-mono);padding:2px 4px;color:inherit;background:rgb(var(--ink-rgb) / .08);border:1px solid rgb(var(--ink-rgb) / .16);border-radius:4px;box-shadow:none}
  .panel kbd:first-of-type {margin-left:auto}
  .results {position:relative;padding:7px 8px 0;min-width:0}
  .kind {display:block;margin:0 0 3px 10px;font-size:11px;line-height:17px;font-weight:600;color:var(--ink-2)}
  .hit {display:flex;align-items:center;gap:11px;height:46px;padding:0 10px;border-radius:8px}
  .search:not(.light) .rail,.search:not(.light) .panel div:first-of-type {background:linear-gradient(115deg,#ffffff26,#ffffff19);box-shadow:inset 0 0 0 1px #ffffff1c}
  .rail {position:absolute;left:8px;right:8px;height:46px;border-radius:13px;background:linear-gradient(115deg,rgb(var(--live-rgb) / .18),rgb(var(--ink-rgb) / .055));box-shadow:inset 0 0 0 1px rgb(var(--live-rgb) / .22);transition:transform var(--tempo) var(--ease-out)}
  :global(.window.dither) .rail::after {content:"";position:absolute;inset:auto 12px 2px;height:4px;background:var(--screen-dots);opacity:calc(var(--dither-strength)*.38);mask:linear-gradient(90deg,transparent,#000 18%,#000 82%,transparent)}
  .compact .rail,.compact .hit {height:34px}
  .hit {position:relative}
  .hit img {flex:none;width:21px;height:21px}
  .hit :global(svg) {flex:none}
  .detail b {max-width:160px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  .hit b {font-weight:560;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .hit span:last-child {margin-left:auto;font-size:12px;color:var(--ink-2)}
  .hit.on span:last-child {color:var(--line)}
  .caption {font-size:11px;color:var(--ink-2)}
  .hit.on .metadata:last-child,.hit.on .metadata span:last-child {color:var(--ink-2)}
  .metadata {display:grid;flex:none;grid-template-columns:auto 62px;align-items:center;text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}
  .busy {display:flex;align-items:center;gap:7px;font-size:12px;color:var(--ink-2)}
  .busy.classic::before {content:"";width:10px;height:10px;border-radius:50%;background:conic-gradient(transparent,currentColor);mask:radial-gradient(transparent 44%,#000 48%);animation:scan 850ms linear infinite}
  .busy.still::before {animation:none}
  @keyframes scan {to {transform:rotate(360deg)}}
  .detail {display:grid;justify-items:center;align-content:center;gap:3px;border-left:1px solid rgb(var(--ink-rgb) / .1);font-size:12px}
  .detail {overflow:hidden;isolation:isolate;padding:0 12px}
  .art {position:relative;display:grid;place-items:center;height:52px;isolation:isolate}
  .art img {display:block;width:var(--size);height:var(--size)}
  .art:before {content:"";position:absolute;z-index:-1;inset:-55% -100%;background:radial-gradient(ellipse,rgb(var(--hue) / .6),transparent 70%);opacity:var(--power)}
  .art:has(.aura):before {display:none}
  .art .aura {position:absolute;z-index:-1;filter:blur(13px) saturate(1.5);transform:scale(1.85,1.3);opacity:var(--power)}
  .detail .info {display:flex;width:100%;padding:2px 8px;justify-content:space-between;font-size:11.5px}
  .detail b+.info {margin-top:3px}
  .detail.tinted b+.info {background:rgb(var(--ink-rgb) / .05);border-radius:var(--c-sm)}
  .detail.rules .info {box-shadow:inset 0 -1px rgb(var(--ink-rgb) / .1)}
  .art.live {animation:seat min(var(--tempo),.22s) ease-out}
  @keyframes seat {from{opacity:.48;transform:scale(.96)}}
  .detail span {color:var(--ink-2);font-size:11.5px}
  .foot {display:flex;align-items:center;gap:6px;padding:0 12px;border-top:1px solid rgb(var(--ink-rgb) / .1)}
  .foot span {display:flex;align-items:center;gap:6px;height:24px;padding:0 9px;border-radius:var(--p24,7.2px);font-size:11.5px;font-weight:560;background:rgb(var(--ink-rgb) / .07)}
  .foot em {font:500 10.5px var(--face-mono);font-style:normal;color:var(--ink-2)}
  .foot .none {background:none;color:var(--ink-2);font-weight:450;padding:0 6px}
  :global(.calm) .caret {animation:none}
</style>
