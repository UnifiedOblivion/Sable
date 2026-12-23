<script lang="ts">
  import {onMount,tick} from 'svelte'
  import {send,web,everyMinute,type Incoming,type Turn,type Prefs} from './shell'
  import Icon from './Icon.svelte'
  import Switch from './Switch.svelte'
  import {plain,read,structured,type Inline} from './report'
  let {prefs,found,onchange}:{prefs:Prefs;found:string;onchange:(v:Partial<Prefs>)=>void}=$props()
  let rows=$state<Turn[]|undefined>(), query=$state(''), stars=$state(false)
  let selection=$state(0), notice=$state(''), now=$state(Date.now()), field:HTMLInputElement
  let pending=$state<{action:'continue'|'delete';id:number;route:string}>()
  let requested:number|undefined
  export function openTurn(id:number){
    if(!rows){requested=id;return}
    requested=undefined
    if(rows.some(row=>row.id===id))choose(id,true,true)
    else notice='This answer is no longer in Ask history.'
  }
  let timer:ReturnType<typeof setTimeout>
  const terms=$derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean))
  const searchable=$derived((rows??[]).map(row=>({row,body:(row.question+' '+row.answer).toLowerCase()})))
  const filtered=$derived(searchable.filter(({row,body})=>(!stars||row.starred)&&terms.every(t=>body.includes(t))).map(({row})=>row))
  const pattern=$derived(terms.length?new RegExp('('+terms.map(t=>t.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('|')+')','gi'):null)
  function excerpt(text:string){
    const words=plain(text)
    const hit=pattern?words.search(pattern):-1
    return hit>46?'…'+words.slice(hit-24,hit+95):words.slice(0,128)
  }
  $effect(()=>{
    const key=active?.id, search=query
    if(!key)return
    const frame=requestAnimationFrame(()=>{
      const paper=document.getElementById('answer-text')
      if(!paper)return
      const match=search.trim()?paper.querySelector('mark'):null
      paper.scrollTop=match?paper.scrollTop+(match.getBoundingClientRect().top-paper.getBoundingClientRect().top)*paper.offsetHeight/paper.getBoundingClientRect().height-78:0
    })
    return ()=>cancelAnimationFrame(frame)
  })
  const active=$derived(filtered.find(r=>r.id===selection)??filtered[0])
  // A research report, or any answer with headings, lists or a table, is laid out as a page.
  const report=$derived(active&&!active.partial&&structured(active.answer)?read(active.answer):undefined)
  const source=(n:number)=>report?.sources.find(s=>s.n===n)
  function openSource(n:number){
    if(active)send('answer',{id:active.id,action:'source',route:String(n)})
  }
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
        if(requested!==undefined)openTurn(requested)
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
{#snippet run(parts:Inline[])}{#each parts as part}{#if part.t==='cite'}{@const cited=source(part.n)}<button class="cite" title={cited?cited.title+' · '+cited.domain:''} aria-label={'Open source '+part.n+(cited?': '+cited.title:'')} onclick={()=>openSource(part.n)}>{part.n}</button>{:else if part.t==='b'}<strong>{@render matched(part.s)}</strong>{:else if part.t==='i'}<em>{@render matched(part.s)}</em>{:else if part.t==='code'}<code>{@render matched(part.s)}</code>{:else}{@render matched(part.s)}{/if}{/each}{/snippet}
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
          {#if report}
            <h3>{@render matched(report.title||active.question)}</h3>
            {#if report.title}<p class="asked">{@render matched(active.question)}</p>{/if}
            <div class="signature"><Icon name={report.sources.length?'globe':'ask'} size={19}/>Sable{#if report.sources.length}<span>{report.sources.length} {report.sources.length===1?'source':'sources'}</span>{/if}</div>
            <div class="response page">
              {#each report.blocks as block,i}
                {#if block.k==='h'}
                  {#if block.level===2}<h4>{@render run(block.inl)}</h4>{:else}<h5>{@render run(block.inl)}</h5>{/if}
                {:else if block.k==='p'}
                  <p class:lead={!i&&report.title}>{@render run(block.inl)}</p>
                {:else if block.k==='note'}
                  <p class="aside">{@render run(block.inl)}</p>
                {:else if block.k==='ul'}
                  <ul>{#each block.items as item}<li>{@render run(item)}</li>{/each}</ul>
                {:else if block.k==='ol'}
                  <ol>{#each block.items as item}<li>{@render run(item)}</li>{/each}</ol>
                {:else if block.k==='table'}
                  <!-- A wide table scrolls sideways, so the keyboard has to reach it. -->
                  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
                  <div class="grid" role="region" aria-label="Table" tabindex="0">
                    <table>
                      <thead><tr>{#each block.head as cell}<th scope="col">{@render run(cell)}</th>{/each}</tr></thead>
                      <tbody>{#each block.rows as row}<tr>{#each row as cell}<td>{@render run(cell)}</td>{/each}</tr>{/each}</tbody>
                    </table>
                  </div>
                {/if}
              {/each}
              {#if report.sources.length}
                <h4 id="report-sources">{report.consulted?'Sources consulted':'Sources'}</h4>
                <ol class="sources" aria-labelledby="report-sources">
                  {#each report.sources as item}
                    <li><button onclick={()=>openSource(item.n)} title={'Open '+item.domain+' in your browser'}>
                      <span class="n">{item.n}</span>
                      <span class="name">{@render matched(item.title)}</span>
                      <span class="site">{item.domain}<Icon name="external" size={13}/></span>
                    </button></li>
                  {/each}
                </ol>
              {/if}
              {#if report.made}<p class="made">{report.made}</p>{/if}
            </div>
          {:else}
          <h3>{@render matched(active.question)}</h3>
          <div class="signature"><Icon name="ask" size={19}/>Sable</div>
          <div class="response">{#each active.answer.split(/(\*\*[^*\n]+\*\*|`[^`\n]+`)/g) as part}{#if part.startsWith('**')&&part.endsWith('**')&&part.length>4}<strong>{@render matched(part.slice(2,-2))}</strong>{:else if part.startsWith('`')&&part.endsWith('`')&&part.length>2}<code>{@render matched(part.slice(1,-1))}</code>{:else}{@render matched(part)}{/if}{/each}</div>
          {/if}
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
  .reader{height:clamp(355px,calc(var(--vh) * 100 - 190px),850px);display:grid;grid-template-columns:clamp(210px,35%,320px) minmax(0,1fr);margin-top:8px;container-type:inline-size}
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
  /* A report reads as a page: prose keeps its measure, a table may use the full width. */
  .asked{margin:8px 0 0;color:var(--text-2);font-size:13px;line-height:1.5;max-width:68ch}
  .signature span{color:var(--text-2);font-weight:500;font-variant-numeric:tabular-nums}
  .page{white-space:normal;max-width:none}
  .page>:is(p,ul,ol,h4,h5){max-width:68ch}
  .page p{margin:0 0 .85em}
  .page .lead{font-size:1.07em;line-height:1.58}
  .page h4{font-size:1.06em;font-weight:620;letter-spacing:-.014em;line-height:1.3;margin:1.9em 0 .55em;text-wrap:balance}
  .page h5{font-size:1em;font-weight:600;line-height:1.35;margin:1.4em 0 .4em}
  .page :is(ul,ol){margin:0 0 .9em;padding-left:1.25em}
  .page li{margin:.42em 0;padding-left:.2em}
  .page li::marker{color:var(--text-3);font-variant-numeric:tabular-nums}
  .page strong{font-weight:620}
  .grid{overflow-x:auto;margin:.3em 0 1.1em;border:1px solid var(--border-subtle);border-radius:var(--c-md)}
  .grid:focus-visible{outline:2px solid var(--focus-ring);outline-offset:2px}
  table{border-collapse:collapse;width:100%;font-size:.93em;line-height:1.45;font-variant-numeric:tabular-nums}
  th,td{text-align:left;vertical-align:top;padding:.62em .85em;border-bottom:1px solid var(--border-subtle)}
  th,td{min-width:8.5em}
  th{font-weight:600;font-size:.92em;color:var(--text-2);background:var(--rail-row-hover);vertical-align:bottom}
  tbody tr:last-child td{border-bottom:0}
  .cite{display:inline-grid;place-items:center;min-width:1.55em;height:1.55em;padding:0 .32em;margin:0 .08em;vertical-align:.14em;font:600 .68em/1 var(--face-ui);font-variant-numeric:tabular-nums;color:var(--text-2);background:var(--rail-row-hover);border-radius:var(--c-sm);box-shadow:inset 0 0 0 1px var(--border-subtle)}
  .cite:hover{color:var(--live-ink,var(--text-inv));background:var(--live);box-shadow:none}
  .page .sources{list-style:none;padding:0;margin:0 0 1em;max-width:none}
  .sources li{margin:0;padding:0}
  .sources button{display:grid;grid-template-columns:1.9em minmax(0,1fr) auto;align-items:baseline;justify-content:stretch;gap:.5em;width:100%;text-align:left;padding:.5em .55em;border-radius:var(--c-sm);font-size:.93em;line-height:1.4}
  .sources button:hover{background:var(--rail-row-hover)}
  .sources .n{font-size:.88em;font-weight:500;color:var(--text-3);font-variant-numeric:tabular-nums}
  .sources .name{overflow-wrap:anywhere}
  .sources .site{display:inline-flex;align-items:center;gap:5px;color:var(--text-2);font-size:.9em;white-space:nowrap}
  .sources button:hover .site{color:var(--live-pale)}
  .made,.aside{color:var(--text-2);font-size:12px;line-height:1.5}
  .made{margin:1.6em 0 0;padding-top:.9em;border-top:1px solid var(--border-subtle);font-variant-numeric:tabular-nums}
  @container (max-width:530px){.sources button{grid-template-columns:1.9em minmax(0,1fr)}.sources .site{grid-column:2}}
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
