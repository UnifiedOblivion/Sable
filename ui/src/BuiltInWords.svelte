<script lang="ts">
  import {tick} from 'svelte'
  import Icon from './Icon.svelte'
  import type {Phrase, Prefs, WordGroup} from './shell'

  let {prefs,groups,query,editing,edit,update}:{
    prefs:Prefs; groups:WordGroup[]; query:string; editing:boolean
    edit:(index:number)=>void; update:(words:Phrase[],label:string)=>void
  }=$props()

  type Term = {written:string; category:string; forms:{spoken:string; index:number; overridden:boolean}[]}
  const norm=(s:string)=>s.trim().replace(/\s+/g,' ').toLowerCase()
  const searchKey=(s:string)=>norm(s.replace(/-/g,' '))
  const q=$derived(searchKey(query)||norm(query))
  let expanded=$state(false)
  let restoring=$state(false)
  let category=$state('')
  let picked=$state<string>()
  let detail=$state<HTMLDivElement>()
  let lastButton:HTMLButtonElement|undefined

  // Only the saved rules are active. Factory data supplies labels and an explicit reset.
  const factory=$derived.by(()=>{
    const byWord=new Map<string,string>()
    const byForm=new Map<string,string>()
    const words:Phrase[]=[]
    for(const [name,terms] of groups){
      for(const [written,forms] of terms){
        byWord.set(written,name)
        for(const spoken of forms){
          byForm.set(spoken,written)
          words.push({spoken,written})
        }
      }
    }
    return {byWord,byForm,words}
  })
  const changed=$derived(prefs.built_in_words.length!==factory.words.length ||
    prefs.built_in_words.some(({spoken,written})=>factory.byForm.get(spoken)!==written))

  const terms=$derived.by(()=>{
    const personal=new Set([...prefs.dictionary,...prefs.snippets].map(p=>norm(p.spoken)))
    const index=new Map<string,Term>()
    prefs.built_in_words.forEach(({spoken,written},i)=>{
      let term=index.get(written)
      if(!term){
        // A renamed spelling keeps its original category when the spoken form is known.
        const name=factory.byWord.get(written) ?? factory.byWord.get(factory.byForm.get(norm(spoken))??'') ?? 'Other'
        term={written,category:name,forms:[]}
        index.set(written,term)
      }
      term.forms.push({spoken,index:i,overridden:personal.has(norm(spoken))})
    })
    return [...index.values()].sort((a,b)=>a.written.localeCompare(b.written,'en'))
  })
  const categories=$derived([...groups.map(([name])=>name),'Other']
    .map(name=>({name,terms:terms.filter(t=>t.category===name)})).filter(c=>c.terms.length))
  const current=$derived(categories.find(c=>c.name===category))
  const matches=$derived.by(()=>{
    const pool=current?.terms??terms
    if(!q)return pool
    const exact:Term[]=[], partial:Term[]=[]
    for(const t of pool){
      const keys=[t.written,...t.forms.map(f=>f.spoken)].map(searchKey)
      if(keys.includes(q))exact.push(t)
      else if(keys.some(k=>k.includes(q)))partial.push(t)
    }
    return [...exact,...partial]
  })
  const visible=$derived(!!q || expanded)
  const selected=$derived.by(()=>{
    if(picked!==undefined)return matches.find(t=>t.written===picked)
    const first=matches[0]
    if(q && first && (matches.length===1 || searchKey(first.written)===q ||
      first.forms.some(f=>searchKey(f.spoken)===q)))return first
  })

  $effect(()=>{
    void q
    picked=undefined
  })
  $effect(()=>{if(editing)restoring=false})

  async function select(term:Term,button:HTMLButtonElement){
    lastButton=button
    picked=selected===term?'':term.written
    await tick()
    if(detail){
      detail.scrollIntoView({block:'nearest'})
      if(button.matches(':focus-visible'))detail.focus({preventScroll:true})
    }
  }
  function remove(term:Term,index?:number){
    const all=index===undefined
    const label=all?term.written:prefs.built_in_words[index].spoken
    update(prefs.built_in_words.filter((p,i)=>all?p.written!==term.written:i!==index),'Removed “'+label+'”')
    if(all || term.forms.length===1)picked=''
    if(!categories.some(c=>c.name===category))category=''
  }
</script>

{#snippet termButton(term:Term)}
  <button class="term" aria-pressed={term===selected} title={term.forms.map(f=>f.spoken).join(', ')}
    onclick={e=>select(term,e.currentTarget)}>{term.written}</button>
{/snippet}

<div class="builtin" role="group" aria-label="Built-in terms">
  <div class="bar">
    <span class="heading" role="status">
      <Icon name="notes" size={15}/>Built-in terms
      <span class="count">{q?matches.length+' of '+(current?.terms.length??terms.length):terms.length}</span>
    </span>
    {#if terms.length}
      <select aria-label="Built-in term category" value={current?.name??''}
        onchange={e=>{category=e.currentTarget.value;expanded=true;picked=undefined}}>
        <option value="">All categories</option>
        {#each categories as c (c.name)}
          <option value={c.name}>{c.name} · {c.terms.length}</option>
        {/each}
      </select>
      {#if !q}
        <button class="toggle" aria-expanded={expanded} aria-controls="term-list" onclick={()=>expanded=!expanded}>
          {expanded?'Hide list':current?'Show list':'Show all'}<Icon name={expanded?'up':'down'} size={13}/>
        </button>
      {/if}
    {/if}
  </div>
  <div id="term-list" hidden={!visible}>
    {#if visible}
      {#if selected}
        <div class="detail" bind:this={detail} tabindex="-1" role="group" aria-label={'Spoken forms of '+selected.written}>
          <div class="line">
            <strong>{selected.written}</strong>
            <span class="count">{selected.category}</span>
            <button class="delete" disabled={editing} aria-label={'Delete built-in term '+selected.written}
              title="Delete this term and all its spoken forms" onclick={()=>selected && remove(selected)}>
              <Icon name="trash" size={14}/>Delete term
            </button>
            <button class="close" aria-label="Close term details" onclick={()=>{picked='';lastButton?.focus()}}><Icon name="close" size={14}/></button>
          </div>
          <div class="forms">
            <span>Heard as</span>
            {#each selected.forms as form}
              <span class="form">
                <button class="spoken" aria-label={'Edit spoken form '+form.spoken} title="Edit this spoken form" onclick={()=>edit(form.index)}>
                  {form.spoken}{#if form.overridden}<span>Overridden</span>{/if}
                </button>
                {#if selected.forms.length>1}
                  <button class="remove" disabled={editing} aria-label={'Remove spoken form '+form.spoken} title="Remove this spoken form" onclick={()=>selected && remove(selected,form.index)}>
                    <Icon name="close" size={12}/>
                  </button>
                {/if}
              </span>
            {/each}
          </div>
        </div>
      {/if}
      {#if matches.length && !(q && matches.length===1 && selected)}
        {#key (current?.name??'')+'\n'+q}
          <div class="index">
            {#if q || current}
              <div class="grid">
                {#each matches as term (term.written)}{@render termButton(term)}{/each}
              </div>
            {:else}
              {#each categories as c (c.name)}
                <details open>
                  <summary><Icon name="down" size={13}/>{c.name}<span class="count">{c.terms.length}</span></summary>
                  <div class="grid">
                    {#each c.terms as term (term.written)}{@render termButton(term)}{/each}
                  </div>
                </details>
              {/each}
            {/if}
          </div>
        {/key}
      {:else if !matches.length}
        <div class="empty" role="status">
          {#if current}
            No matches in {current.name}. <button onclick={()=>{category='';picked=undefined}}>Search all categories</button>
          {:else if q}
            No matching built-in term. Use Add word to save a personal spelling.
          {:else}
            All built-in terms have been removed.
          {/if}
        </div>
      {/if}
    {/if}
  </div>
  {#if changed && restoring}
    <div class="foot">
      <small>Restore all built-in terms and replace your edits? Your words and snippets will stay.</small>
      <button onclick={()=>restoring=false}>Cancel</button>
      <button class="add" onclick={()=>{restoring=false;category='';picked=undefined;update(factory.words,'Restored built-ins')}}>Restore</button>
    </div>
  {:else if changed || (visible && matches.length)}
    <div class="foot">
      {#if visible && matches.length}
        <small>{selected?'Select a spoken form to edit it.':'Select a term to edit its spoken forms or delete it.'}</small>
      {/if}
      {#if changed}<button class="restore" disabled={editing} onclick={()=>restoring=true}>Restore built-ins</button>{/if}
    </div>
  {/if}
</div>

<style>
  .builtin{border-top:1px solid var(--border);font-size:13px}
  .bar,.heading,.line,.forms,.form,.foot,summary{display:flex;align-items:center;gap:8px}
  .bar,.foot{padding:11px 16px;justify-content:space-between;flex-wrap:wrap}
  .heading{font-weight:550;min-height:30px;margin-right:auto}
  .heading :global(svg){color:var(--text-2)}
  .toggle{font-size:12.5px;min-height:30px;padding:0 6px;gap:5px;color:var(--live-pale)}
  @container(max-width:515px){
    .heading{flex:1 0 100%}
    .bar select{flex:1;min-width:0}
  }
  .count{font-size:12px;color:var(--text-3);font-weight:450}
  .bar select{font-size:12.5px;max-width:100%}
  .detail,.index,.foot{border-top:1px solid var(--border-subtle)}
  .detail{background:var(--bg-well);padding:11px 16px 14px;outline:none}
  .detail:focus-visible{outline:2px solid var(--focus-ring);outline-offset:-3px}
  .line,.forms{flex-wrap:wrap}
  .line strong{font-size:14px;font-weight:600;overflow-wrap:anywhere;user-select:text}
  .delete,.close,.remove{color:var(--text-2);min-height:26px}
  .delete{margin-left:auto;gap:5px;padding:0 7px;font-size:12px}
  .delete:hover:not(:disabled),.remove:hover:not(:disabled){color:var(--danger)}
  .close,.remove{width:26px;flex:none}
  .forms{margin-top:6px;font-size:12px;color:var(--text-2);gap:6px}
  .forms>span:first-child{margin-right:3px}
  .form{background:var(--bg-raised);border:1px solid var(--border-control);border-radius:var(--c-sm);gap:0;max-width:100%}
  .spoken{padding:4px 8px;min-height:26px;min-width:0;overflow-wrap:anywhere;color:var(--text)}
  .spoken span{color:var(--live-pale);font-size:11px}
  .remove{border-left:1px solid var(--border);border-start-start-radius:0;border-end-start-radius:0}
  .index{max-height:clamp(200px,calc(var(--vh) * 36),390px);overflow:auto;overscroll-behavior:contain;scrollbar-color:var(--border-strong) transparent;scrollbar-width:thin}
  details+details{border-top:1px solid var(--border)}
  summary{list-style:none;cursor:pointer;color:var(--text);font-weight:550;font-size:12.5px;padding:10px 17px}
  summary:hover{background:var(--rail-row-hover)}
  summary:focus-visible{outline:2px solid var(--focus-ring);outline-offset:-3px}
  details:not([open]) summary :global(svg){rotate:-90deg}
  .grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(145px,100%),1fr));padding:8px 10px 10px;gap:2px 4px}
  details .grid{padding-top:0}
  .term{justify-content:flex-start;text-align:left;padding:5px 8px;min-height:30px;overflow-wrap:anywhere;color:var(--text-2)}
  .term[aria-pressed=true]{background:var(--rail-row-selected);color:var(--live-pale);font-weight:550}
  .term:focus-visible{outline-offset:-2px}
  .empty{padding:6px 16px 15px;color:var(--text-2);font-size:12.5px}
  .foot{gap:12px;justify-content:flex-end;font-size:12px}
  .foot small{font-size:12px;margin:0 auto 0 0;flex:1;min-width:145px}
  .restore,.empty button{color:var(--live-pale)}
</style>
