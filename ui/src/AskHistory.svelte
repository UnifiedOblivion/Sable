<script lang="ts">
  import {onMount,tick} from 'svelte'
  import {send,web,everyMinute,type Incoming,type Turn,type Prefs} from './shell'
  import Icon from './Icon.svelte'
  import Switch from './Switch.svelte'
  let {prefs,found,onchange}:{prefs:Prefs;found:string;onchange:(v:Partial<Prefs>)=>void}=$props()
  let rows=$state<Turn[]|undefined>(), query=$state(''), stars=$state(false)
  let selection=$state(0), notice=$state(''), now=$state(Date.now()), field:HTMLInputElement
  let pending=$state<{action:'continue'|'delete';id:number;route:string}>()
  let timer:ReturnType<typeof setTimeout>
  const terms=$derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean))
  const searchable=$derived((rows??[]).map(row=>({row,body:(row.question+' '+row.answer).toLowerCase()})))
  const filtered=$derived(searchable.filter(({row,body})=>(!stars||row.starred)&&terms.every(t=>body.includes(t))).map(({row})=>row))
  const pattern=$derived(terms.length?new RegExp('('+terms.map(t=>t.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('|')+')','gi'):null)
  function excerpt(text:string){
    const plain=text.replace(/\*\*|`|^#{1,6} /gm,'').replace(/\s+/g,' ')
    const hit=pattern?plain.search(pattern):-1
    return hit>46?'…'+plain.slice(hit-24,hit+95):plain.slice(0,128)
  }
  $effect(()=>{
    const key=active?.id, search=query
    if(!key)return
    const frame=requestAnimationFrame(()=>{
      const paper=document.getElementById('answer-text')
      if(!paper)return
      const match=search.trim()?paper.querySelector('mark'):null
      paper.scrollTop=match?paper.scrollTop+match.getBoundingClientRect().top-paper.getBoundingClientRect().top-78:0
    })
    return ()=>cancelAnimationFrame(frame)
  })
  const active=$derived(filtered.find(r=>r.id===selection)??filtered[0])
  const parent=$derived(rows?.find(r=>r.id===active?.parent))
  const children=$derived(rows?.filter(r=>r.parent===active?.id)??[])
  const route=$derived(prefs.voice_mode==='Cloud'?'OpenRouter':prefs.local_llm_url)
  const label=(at:number)=>new Date(at).toLocaleTimeString([], {hour:'numeric',minute:'2-digit'})
  function day(at:number){
    const d=new Date(at),today=new Date(now)
    if(d.toDateString()===today.toDateString())return 'Today'
    today.setDate(today.getDate()-1)
    if(d.toDateString()===today.toDateString())return 'Yesterday'
    return d.toLocaleDateString([],{month:'short',day:'numeric',year:d.getFullYear()!==new Date(now).getFullYear()?'numeric':undefined})
  }
  function choose(id:number,clear=false,focus=false){
    selection=id;pending=undefined;notice=''
    if(clear){query='';stars=false}
    tick().then(()=>{
      const el=document.getElementById('answer-'+id)
      if(focus)el?.focus({preventScroll:true})
      el?.scrollIntoView({block:'nearest'})
    })
  }
  function keys(e:KeyboardEvent){
    if(e.defaultPrevented)return
    if(e.key==='Escape'&&(pending||query)){
      e.preventDefault()
      if(pending)pending=undefined
      else query=''
      return
    }
    if(e.key==='Enter'&&e.target instanceof HTMLElement&&e.target.closest('.inbox')&&(e.target===field||e.target.closest('.turn'))){
      document.getElementById('answer-text')?.focus()
      e.preventDefault();return
    }
    if(e.altKey||e.metaKey||e.ctrlKey||!['ArrowUp','ArrowDown'].includes(e.key)||!active)return
    if(!(e.target instanceof HTMLElement&&e.target.closest('.inbox')))return
    e.preventDefault()
    const i=filtered.indexOf(active)+(e.key==='ArrowDown'?1:-1)
    if(filtered[i])choose(filtered[i].id,false,e.target!==field)
  }
  function request(action:string){
    if(!active)return
    send('answer',{id:active.id,action,route})
    pending=undefined
  }
  onMount(()=>{
    function listen({data}:MessageEvent<Incoming>){
      const value=data.reader
      if(!value)return
      if(value.rows){
        const before=selection
        rows=value.rows
        if(!rows.some(r=>r.id===before))selection=0
        if(pending?.id!==active?.id)pending=undefined
      }
      if(value.message!==undefined){
        notice=value.message;clearTimeout(timer)
        timer=setTimeout(()=>notice='',4600)
      }
    }
    const stop=everyMinute(()=>now=Date.now())
    web.addEventListener('message',listen)
    return ()=>{stop();clearTimeout(timer);web.removeEventListener('message',listen)}
  })
</script>
<svelte:window onkeydown={keys}/>
{#snippet matched(text:string)}
  {#if pattern}{#each text.split(pattern) as bit,i}{#if i%2}<mark>{bit}</mark>{:else}{bit}{/if}{/each}{:else}{text}{/if}
{/snippet}
<section class="reader" style:--reading-size="{prefs.answer_text_size}px" id="s-answers" class:found={found==='answers'} class:motion={!prefs.reduced_motion}>
  <div class="inbox">
    <div class="tools">
      <label><Icon name="search" size={15}/><input type="search" maxlength="128" aria-label="Search questions and answers" placeholder="Search answers" bind:this={field} bind:value={query} oninput={()=>pending=undefined}/></label>
      <button class="tool" class:gold={stars} aria-pressed={stars} aria-label="Starred only" title={stars?'Show all answers':'Show starred answers'} onclick={()=>{stars=!stars;pending=undefined}}><Icon name="star" size={17}/></button>
    </div>
    <div class="results">
      {#each filtered as turn, i (turn.id)}
        {#if !i || day(turn.at)!==day(filtered[i-1].at)}<div class="date">{day(turn.at)}</div>{/if}
        <button id={'answer-'+turn.id} class="turn" title={turn.question} class:selected={turn.id===active?.id} aria-current={turn.id===active?.id?'true':undefined} tabindex={turn.id===active?.id?0:-1} onclick={()=>choose(turn.id)}>
          <span class="subject">{#if turn.starred}<span class="gold"><Icon name="star" size={13}/></span>{/if}<b>{@render matched(turn.question)}</b><time>{label(turn.at)}</time></span>
          {#if prefs.answer_excerpts}<span class="excerpt">{@render matched(excerpt(turn.answer))}</span>{/if}
        </button>
      {:else}
        <div class="none">{!rows?'Loading answers…':query?'No matches':stars?'No starred answers':'No saved answers'}</div>
      {/each}
    </div>
    <div class="count" id="s-answer_excerpts"><span>{filtered.length} {filtered.length===1?'answer':'answers'}</span>
      <button class="tool" class:on={prefs.answer_excerpts} title={prefs.answer_excerpts?'Show questions only':'Show answer excerpts'} aria-label="Show answer excerpts" aria-pressed={prefs.answer_excerpts} onclick={()=>onchange({answer_excerpts:!prefs.answer_excerpts})}><Icon name="notes" size={16}/></button>
    </div>
  </div>
  <div class="reading">
    {#if active}
      <div class="tools">
        <time>{day(active.at)} · {label(active.at)}</time>
        <button class="tool" class:gold={active.starred} aria-pressed={active.starred} aria-label="Star answer" title={active.starred?'Remove star':'Star this answer'} onclick={()=>request('star')}><Icon name="star" size={17}/></button>
        <button class="tool" aria-label="Copy answer" title="Copy answer" disabled={active.partial} onclick={()=>request('copy')}><Icon name="copy" size={16}/></button>
        <button class="tool" aria-label="Save as note" title="Save a copy in Notes & Alerts" disabled={active.partial} onclick={()=>request('note')}><Icon name="note" size={17}/></button>
        <button class="tool remove" aria-label="Delete answer" title="Delete this exchange" onclick={()=>pending={action:'delete',id:active.id,route}}><Icon name="trash" size={16}/></button>
      </div>
      {#key active.id}
        <div id="answer-text" class="paper" role="region" aria-label="Selected exchange" tabindex="-1">
          {#if parent}<button class="related" title={parent.question} onclick={()=>parent&&choose(parent.id,true)}><Icon name="previous" size={14}/>Previous question</button>{/if}
          <h3>{@render matched(active.question)}</h3>
          <div class="signature"><Icon name="ask" size={19}/>Sable</div>
          <div class="response">{#each active.answer.split(/(\*\*[^*\n]+\*\*|`[^`\n]+`)/g) as part}{#if part.startsWith('**')&&part.endsWith('**')&&part.length>4}<strong>{@render matched(part.slice(2,-2))}</strong>{:else if part.startsWith('`')&&part.endsWith('`')&&part.length>2}<code>{@render matched(part.slice(1,-1))}</code>{:else}{@render matched(part)}{/if}{/each}</div>
          {#if active.partial}<p>Only the Shelf excerpt is available.</p>{/if}
          {#each children as child}<button class="related next" onclick={()=>choose(child.id,true)}>{child.question}<Icon name="right" size={13}/></button>{/each}
        </div>
      {/key}
      <div class="actions">
        {#if pending && pending.id===active.id && pending.route===route}
          {@const remove=pending.action==='delete'}
          <p>{remove?'Remove this exchange from Ask history and the Shelf?':('Use this question and answer as context for a voice follow-up with '+route+'? No previous images are attached.')}</p>
          <button class="add" onclick={()=>pending=undefined}>Cancel</button>
          <button class="add" class:danger={remove} class:primary={!remove} onclick={()=>pending&&request(pending.action)}>{remove?'Delete':'Start listening'}</button>
        {:else}
          <div class="typesize" id="s-answer_text_size">
            <button title="Smaller text" aria-label="Smaller text" disabled={prefs.answer_text_size<=13} onclick={()=>onchange({answer_text_size:prefs.answer_text_size-1})}>A</button>
            <button title="Larger text" aria-label="Larger text" disabled={prefs.answer_text_size>=18} onclick={()=>onchange({answer_text_size:prefs.answer_text_size+1})}>A</button>
          </div>
          <span role="status">{notice || (active.partial?'Excerpt':active.answer.trim().split(/\s+/).length+' words')}</span>
          <button class="add primary" disabled={active.partial} onclick={()=>pending={action:'continue',id:active.id,route}}><Icon name="mic" size={15}/>Follow up</button>
        {/if}
      </div>
    {:else}
      <div class="blank">
        <Icon name="ask" size={38}/>
        <h3>{!rows?'Opening history…':rows.length?'No matching answers':prefs.keep_answers?'Your first answer will appear here':'History is paused'}</h3>
        {#if notice}<p role="status">{notice}</p>
        {:else if rows?.length}<button class="add" onclick={()=>choose(0,true)}>Clear filters</button>
        {:else if rows}<p>{prefs.keep_answers?'Use '+prefs.hotkeys.ask+' to ask a question.':'Turn on saving to keep new questions and answers here.'}</p>{/if}
      </div>
    {/if}
  </div>
</section>
<section>
  <div class="row" id="s-keep_answers" class:found={found==='keep_answers'}>
    <div>Save Ask history<small>Keep questions and answers on this PC. History shows Ask replies from the 256 most recent Shelf items. Turning this off keeps existing entries.</small></div>
    <Switch label="Save Ask history" checked={prefs.keep_answers} onchange={keep_answers=>onchange({keep_answers})}/>
  </div>
</section>
<style>
  .reader{height:clamp(355px,calc(100vh - 190px),850px);display:grid;grid-template-columns:clamp(210px,35%,320px) minmax(0,1fr);margin-top:8px;container-type:inline-size}
  .inbox,.reading{min-width:0;min-height:0;display:grid;grid-template-rows:50px minmax(0,1fr) auto}
  .inbox{border-right:1px solid var(--border);background:var(--bg-well)}
  .tools,.actions,.subject,.signature,.related,.tools label{display:flex;align-items:center;gap:7px}
  .tools{gap:3px;padding:0 10px;color:var(--text-2);border-bottom:1px solid var(--border-subtle)}
  .tools label{padding:6px;min-width:0;flex:1;border-radius:var(--c-sm)}
  .tools label:focus-within{box-shadow:0 0 0 2px var(--live-border)}
  .tools input{font:inherit;font-size:13px;outline:0;min-width:0;width:100%;color:var(--text);background:none;border:none;user-select:text;caret-color:var(--live)}
  .reader :global(svg){flex:none}
  .tools time,.count,.date,.none,.actions span{color:var(--text-2);font-size:12px}
  .tools time{flex:1;padding-left:8px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  .tool{width:30px;height:30px;flex:none;display:grid;place-items:center;border-radius:var(--c-sm)}
  .tool:hover,.turn:hover,.related:hover{background:var(--rail-row-hover)}
  .tool.remove:hover,.danger{color:var(--danger)}
  .gold :global(svg){fill:currentColor;color:light-dark(#945700,#ffd17a)}
  .results,.paper{min-height:0;overflow:auto;overscroll-behavior:contain}
  .results{padding:0 7px 8px}
  .none,.date,.count{padding:13px 10px 6px}
  .date{font-weight:580}
  .turn{display:block;text-align:left;width:100%;padding:10px;border-radius:var(--c-md);margin:2px 0}
  .turn.selected{background:var(--rail-row-active);box-shadow:inset 0 0 0 1px var(--border)}
  .turn:focus-visible{outline-offset:-2px}
  .turn b{font-size:13px;line-height:19px;letter-spacing:-.01em;font-weight:590;overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow-wrap:anywhere}
  .subject time{font-size:10.8px;font-variant-numeric:tabular-nums;color:var(--text-2);flex:none;margin-left:auto}
  .excerpt{display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere;color:var(--text-2);font-size:12px;line-height:17px;margin-top:3px}
  .count{display:flex;align-items:center;justify-content:space-between;padding:11px 10px 11px 17px;border-top:1px solid var(--border-subtle)}
  .count .on{color:var(--text);background:var(--rail-row-selected)}
  .typesize{display:flex;align-items:center;gap:1px;margin-right:4px}
  .typesize button{display:grid;place-items:center;width:26px;height:26px;color:var(--text-2);font-size:12px;border-radius:var(--c-sm)}
  .typesize button+button{font-size:16px}
  .typesize button:hover:not(:disabled){color:var(--text);background:var(--rail-row-hover)}
  mark{color:inherit;background:color-mix(in srgb,var(--live) 32%,transparent);border-radius:2px}
  .paper mark{box-shadow:inset 0 -1px var(--live)}
  .subject time{margin-top:2px}
  .subject{align-items:flex-start}
  .paper{padding:clamp(18px,3cqw,32px);user-select:text;overflow-wrap:anywhere;outline-offset:-3px}
  .motion .paper{animation:read min(.28s,var(--tempo)) var(--ease-out)}
  @keyframes read{from{opacity:.62;transform:translateY(4px)}}
  .reader h3{font-size:clamp(18px,2.65cqw,23px);font-weight:620;letter-spacing:-.024em;line-height:1.27;margin:0;color:var(--text);text-transform:none}
  .signature{font-size:13px;letter-spacing:-.01em;font-weight:600;margin:26px 0 10px}
  .response{font-size:var(--reading-size);line-height:1.62;white-space:pre-wrap;max-width:68ch}
  code{font: .92em var(--face-mono);background:var(--rail-row-hover);padding:1px 3px;border-radius:3px}
  .related{color:var(--text-2);font-size:12px;margin:0 0 14px;padding:5px;border-radius:var(--c-sm)}
  .related.next{margin:18px 0 0;text-align:left;max-width:100%;overflow-wrap:anywhere;color:var(--live-pale)}
  .actions{border-top:1px solid var(--border);padding:12px 16px;justify-content:flex-end;flex-wrap:wrap}
  .actions span{flex:1}
  .actions p,.blank p{width:100%;font-size:13px;color:var(--text-2);line-height:1.5;margin:0 0 6px;overflow-wrap:anywhere}
  .blank{grid-row:1/-1;align-self:center;justify-self:center;text-align:center;padding:20px;max-width:340px}
  .blank h3{margin:12px 0;font-size:18px}
  @container (max-width:530px){.tools{padding:0 4px}.tools time{font-size:11px;padding:0}.tools .tool{width:25px}.actions{padding:10px}.reading .tools{gap:1px}}
</style>
