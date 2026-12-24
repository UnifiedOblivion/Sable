<script lang="ts">
  import type { CatalogModel, VoiceJob } from './shell'
  import Icon from './Icon.svelte'
  let { label, value, kind, presets, names = {}, job, off, startJob, onpick }: {
    label: string
    value: string
    kind: NonNullable<VoiceJob['kind']>
    presets: [string,string,string][]
    /** Names of models that are not offered here, for whoever has chosen one. */
    names?: Record<string,string>
    job?: VoiceJob
    off: boolean
    startJob: (cmd: string, data: VoiceJob) => void
    onpick: (id: string, voices: string[]) => void
  } = $props()

  let open = $state(false)
  let query = $state('')
  let search=$state<HTMLInputElement>()
  let disclosure:HTMLElement
  let resultBox=$state<HTMLDivElement>()
  function keys(e:KeyboardEvent){
    if(!open || e.isComposing || e.keyCode===229)return
    if(e.key==='Escape'){e.preventDefault();e.stopPropagation();open=false;disclosure.focus();return}
    const rows=Array.from(resultBox?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')??[])
    const index=rows.indexOf(e.target as HTMLButtonElement)
    if(e.target===search && e.key==='Enter' && rows.length===1){e.preventDefault();rows[0].click();return}
    if(e.target===search && e.key==='ArrowUp'){e.preventDefault();rows.at(-1)?.focus();return}
    if(e.target!==search && index===-1)return
    if(e.key==='ArrowDown'||e.key==='ArrowUp'){
      e.preventDefault()
      const next=index+(e.key==='ArrowDown'?1:-1)
      if(next<0)search?.focus()
      else rows[Math.min(rows.length-1,next)]?.focus()
    }
  }
  $effect(()=>{
    if(open){
      const initial=requestAnimationFrame(()=>search?.focus({preventScroll:true}))
      return ()=>cancelAnimationFrame(initial)
    }
  })
  let catalog = $state<CatalogModel[]>([])
  $effect(() => {
    if (job?.kind === kind && job.catalog) catalog = job.catalog
  })
  const key = $derived(query.trim())
  const models = $derived.by(() => {
    const rows = new Map<string,CatalogModel>()
    for (const [id,name] of presets) rows.set(id,{id,name})
    for (const model of catalog) rows.set(model.id,{...model,name:rows.get(model.id)?.name ?? model.name})
    if (!rows.has(value)) rows.set(value, { id:value, name:names[value] ?? value })
    return Array.from(rows.values())
  })
  const results = $derived(models.filter(m => (m.id + ' ' + m.name).toLowerCase().includes(key.toLowerCase())))
  const manual = $derived(/^[!-~]{1,128}$/.test(key) && !models.some(m=>m.id===key))
  const active = $derived(models.find(m=>m.id===value))
  function price(rate: unknown) {
    if (rate == null || rate === '' || !Number.isFinite(Number(rate)) || Number(rate)<0) return '—'
    return '$' + (Number(rate)*1e6).toLocaleString('en-US',{maximumFractionDigits:5})
  }
  function description(m: CatalogModel) {
    if (!m.id) return 'Use the same model as Ask'
    if ((kind === 'text' || kind === 'vision') && m.pricing && (m.pricing.prompt != null || m.pricing.completion != null))
      return price(m.pricing.prompt) + ' in · ' + price(m.pricing.completion) + ' out / 1M tokens'
    if (m.voices?.length) return m.voices.length + ' voices'
    return presets.find(p=>p[0]===m.id)?.[2] || (catalog.length ? 'Price unavailable' : 'Refresh for details')
  }
  function choose(model: CatalogModel) {
    onpick(model.id, model.voices ?? [])
    open = false
    disclosure?.focus({preventScroll:true})
    query = ''
  }
</script>
<details bind:open>
  <summary bind:this={disclosure}><span>{label}</span><strong title={value}>{active?.name || value}</strong><i><Icon name="down" size={14}/></i></summary>
  {#if open}
    <div class="tools">
      <input type="search" bind:this={search} onkeydown={keys} bind:value={query} aria-label={'Find ' + label} placeholder="Search or enter a model ID" spellcheck="false"/>
      <button class="add" disabled={off || (!!job && !job.done)} onclick={()=>startJob('voice_catalog',{kind})}>
        {job?.kind===kind && !job.done ? 'Refreshing…' : 'Refresh list'}
      </button>
    </div>
    <small role="status" class:error={job?.kind===kind && job.error}>
      {job?.kind===kind && job.error ? job.message : catalog.length ? results.length + ' matches' : 'Refresh to load the OpenRouter catalog.'}
      {kind === 'speech' ? ' Choose a PCM voice model.' : kind === 'vision' ? ' Only models with image input are listed.' : ''}
    </small>
    <div class="results" bind:this={resultBox}>
      {#if manual}<button onkeydown={keys} disabled={off} onclick={()=>choose({id:key,name:key})}>Use custom ID <code>{key}</code></button>{/if}
      {#each results as m (m.id)}
        <button onkeydown={keys} aria-pressed={value===m.id} disabled={off} onclick={()=>choose(m)}>
          <span>{m.name || m.id}<code>{m.id}</code></span>
          <small>{description(m)}</small>
          {#if value===m.id}<Icon name="check" size={14}/>{/if}
        </button>
      {:else}
        {#if !manual}<small>No matches. Check the ID for spaces or try a shorter search.</small>{/if}
      {/each}
    </div>
  {/if}
</details>
<style>
  details {padding:0 17px;border-bottom:1px solid var(--border)}
  details:last-child {border:0}
  summary,.tools,.results button {display:flex;align-items:center;gap:12px}
  summary {min-height:var(--line-height);cursor:pointer;list-style:none;font-size:13px}
  summary:focus-visible {outline:2px solid var(--focus-ring);outline-offset:-2px;border-radius:var(--c-md)}
  strong {margin-left:auto;font-weight:530;color:var(--text-2);max-width:60%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  summary:hover strong,details[open] strong {color:var(--text)}
  strong {font-size:12.5px;letter-spacing:-.005em}
  i {display:grid;place-items:center;width:25px;height:25px;border-radius:var(--c-sm);color:var(--text-2);transition:color var(--dur-fast),background var(--dur-fast),transform var(--dur-panel) var(--ease-out)}
  summary:hover i,details[open] i {color:var(--live-2);background:var(--live-wash)}
  .results {border-radius:var(--r-card);padding:5px;border:1px solid var(--border-control);background:var(--bg-menu)}
  .results button:focus-visible {outline:1px solid var(--live);outline-offset:-2px}
  details[open] .results {animation:open-list var(--dur-panel) var(--ease-out)}
  @keyframes open-list {from{opacity:0;transform:translateY(-4px)}}
  details[open] i {transform:rotate(180deg)}
  .tools input {flex:1;min-width:0}
  small {font-size:11.5px;margin:6px 0;color:var(--text-2)}
  small.error {color:var(--danger)}
  .results {max-height:224px;overflow-y:auto;margin:6px -6px 14px;overscroll-behavior:contain}
  .results button {text-align:left;width:100%;padding:9px 11px;border-radius:var(--c-md);overflow-wrap:anywhere;font-size:12.5px}
  .results button:hover {background:var(--rail-row-selected)}
  .results button[aria-pressed=true] {background:var(--live-wash);color:var(--live-pale)}
  .results small {margin:0 0 0 auto;text-align:right;flex-shrink:0;max-width:50%}
  code {display:block;color:var(--text-2);font:11px/16px var(--face-mono)}
</style>
