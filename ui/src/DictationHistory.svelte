<script lang="ts">
  /** Dictation history: every take as it was heard and as it was written, with when, for how
   *  long and where it went. A take that failed can be tried again from its recording, where
   *  one is kept. The list is read from disk by the shell while this page is open. */
  import {onMount,tick} from 'svelte'
  import {send,web,everyMinute,type Incoming,type Take,type TakeCounts,type Prefs} from './shell'
  import Icon from './Icon.svelte'
  import Switch from './Switch.svelte'
  import Segmented from './Segmented.svelte'
  let {prefs,found,still,onchange}:{prefs:Prefs;found:string;still:boolean;onchange:(v:Partial<Prefs>)=>void}=$props()

  type Show='All'|'Failed'|'Recorded'
  type Older=keyof TakeCounts
  const STEP=200
  let rows=$state<Take[]|undefined>(), total=$state(0), failed=$state(0), matching=$state(0), more=$state(false)
  let counts=$state<TakeCounts>()
  let query=$state(''), show=$state<Show>('All'), limit=$state(STEP)
  let selection=$state(0), notice=$state(''), now=$state(Date.now()), field:HTMLInputElement
  let retrying=$state<number|null>(null), playing=$state<number|null>(null)
  let pending=$state<{id:number;what:'entry'|'audio'}>()
  // The Delete sheet at the foot of the page.
  let purging=$state(false), what=$state<'Audio'|'All'>('Audio'), older=$state<Older>('All')
  let timer:ReturnType<typeof setTimeout>, typing:ReturnType<typeof setTimeout>
  let sheet:HTMLElement, settle:ReturnType<typeof setTimeout>
  let opener:HTMLButtonElement, asker:HTMLElement|undefined
  // The sheet opens at the foot of the page, often below the window's edge:
  // once it has its height the page follows, so Delete is never out of sight.
  function toggleSheet(){
    purging=!purging
    what=counts?.All.recordings?'Audio':'All'
    clearTimeout(settle)
    if(purging)settle=setTimeout(()=>sheet?.scrollIntoView({block:'nearest',behavior:still?'auto':'smooth'}),still?0:280)
  }

  const ask=()=>send('dictations',{query:query.trim(),show,limit})
  const active=$derived(rows?.find(r=>r.id===selection)??rows?.[0])
  const terms=$derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean))
  const pattern=$derived(terms.length?new RegExp('('+terms.map(t=>t.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('|')+')','gi'):null)

  const clock=(at:number)=>new Date(at).toLocaleTimeString([], {hour:'numeric',minute:'2-digit'})
  function day(at:number){
    const d=new Date(at),today=new Date(now)
    if(d.toDateString()===today.toDateString())return 'Today'
    today.setDate(today.getDate()-1)
    if(d.toDateString()===today.toDateString())return 'Yesterday'
    return d.toLocaleDateString([],{weekday:'short',month:'short',day:'numeric',year:d.getFullYear()!==new Date(now).getFullYear()?'numeric':undefined})
  }
  function length(ms:number){
    const s=Math.max(1,Math.round(ms/1000))
    return s<60?s+' s':Math.floor(s/60)+' min'+(s%60?' '+s%60+' s':'')
  }
  const size=(bytes:number)=>bytes>=1048576?(bytes/1048576).toFixed(bytes>=10485760?0:1)+' MB':Math.max(1,Math.round(bytes/1024))+' KB'
  const many=(n:number,one:string,more=one+'s')=>n.toLocaleString()+' '+(n===1?one:more)
  /** `Code.exe` reads as Code. */
  const program=(app:string)=>app.replace(/\.exe$/i,'')
  const states={
    Inserted:{icon:'check',label:'Inserted',tone:'ok'},
    Copied:{icon:'copy',label:'Copied',tone:'quiet'},
    Failed:{icon:'alert',label:'Failed',tone:'bad'},
    Recovered:{icon:'retry',label:'Recovered',tone:'ok'},
    Saved:{icon:'note',label:'From the Shelf',tone:'quiet'},
  } as const
  /** A failed take that still has its text reached neither the app nor the clipboard. */
  const condition=(t:Take)=>t.status==='Failed'&&t.text?{...states.Failed,label:'Not delivered'}:states[t.status]
  const headline=(t:Take)=>t.text||t.note||'No text'

  /** The words cleanup took out of what was heard, and the ones it put in: the longest run of
   *  words the two texts share stays plain, compared without case or punctuation. Very long
   *  takes are shown plain. */
  type Piece={s:string;changed:boolean}
  function compare(raw:string,text:string):{raw:Piece[];text:Piece[]}|undefined{
    const split=(s:string)=>s.split(/(\s+)/).filter(Boolean)
    const key=(w:string)=>w.toLowerCase().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu,'')
    const a=split(raw),b=split(text)
    const wa=a.map((w,i)=>[key(w),i] as const).filter(([k,i])=>/\S/.test(a[i])&&k)
    const wb=b.map((w,i)=>[key(w),i] as const).filter(([k,i])=>/\S/.test(b[i])&&k)
    const n=wa.length,m=wb.length
    if(!n||!m||n>1200||m>1200)return
    const w=m+1,lcs=new Uint16Array((n+1)*w)
    for(let i=n-1;i>=0;i--)for(let j=m-1;j>=0;j--)
      lcs[i*w+j]=wa[i][0]===wb[j][0]?lcs[(i+1)*w+j+1]+1:Math.max(lcs[(i+1)*w+j],lcs[i*w+j+1])
    const keptA=new Set<number>(),keptB=new Set<number>()
    for(let i=0,j=0;i<n&&j<m;){
      if(wa[i][0]===wb[j][0]){keptA.add(wa[i][1]);keptB.add(wb[j][1]);i++;j++}
      else if(lcs[(i+1)*w+j]>=lcs[i*w+j+1])i++
      else j++
    }
    const pieces=(parts:string[],kept:Set<number>,words:(readonly [string,number])[])=>{
      const word=new Set(words.map(([,i])=>i))
      return parts.map((s,i)=>({s,changed:word.has(i)&&!kept.has(i)}))
    }
    return {raw:pieces(a,keptA,wa),text:pieces(b,keptB,wb)}
  }
  const both=$derived(active&&active.raw&&active.text&&active.raw.trim()!==active.text.trim())
  const changes=$derived(active&&both&&!pattern?compare(active.raw,active.text):undefined)

  function choose(id:number,focus=false){
    selection=id;pending=undefined;notice=''
    tick().then(()=>{
      const el=document.getElementById('take-'+id)
      if(focus)el?.focus({preventScroll:true})
      el?.scrollIntoView({block:'nearest'})
    })
  }
  function act(action:string,id=active?.id){
    if(id===undefined)return
    send('dictation',{id,action})
    pending=undefined
  }
  function filter(next:Show){
    show=show===next?'All':next
    limit=STEP;pending=undefined
    ask()
  }
  function search(){
    pending=undefined
    clearTimeout(typing)
    typing=setTimeout(()=>{limit=STEP;ask()},160)
  }
  function keys(e:KeyboardEvent){
    if(e.defaultPrevented)return
    if(e.key==='Escape'&&(pending||purging||query)){
      e.preventDefault()
      if(pending)answer()
      else if(purging)closeSheet()
      else{query='';search()}
      return
    }
    if(e.altKey||e.metaKey||e.ctrlKey||!['ArrowUp','ArrowDown'].includes(e.key)||!active||!rows)return
    if(!(e.target instanceof HTMLElement&&e.target.closest('.inbox')))return
    e.preventDefault()
    const next=rows[rows.indexOf(active)+(e.key==='ArrowDown'?1:-1)]
    if(next)choose(next.id,e.target!==field)
  }
  // What the Delete sheet would take, in words.
  const due=$derived(counts?.[older])
  const nothing=$derived(!due||(what==='Audio'?!due.recordings:!due.entries))
  // No recordings are kept and none are here: their time to live has
  // nothing to act on.
  const idle=$derived(prefs.dictation_audio==='Off'&&!counts?.All.recordings)
  const sentence=$derived.by(()=>{
    if(!due)return ''
    const span=older==='All'?'':' older than '+({Week:'a week',TwoWeeks:'two weeks',Month:'a month'} as Record<string,string>)[older]
    if(what==='Audio')return due.recordings
      ?'Deletes '+many(due.recordings,'recording')+span+' ('+size(due.bytes)+'). The text of those dictations stays.'
      :'No recordings'+span+' are on this PC.'
    return due.entries
      ?'Deletes '+many(due.entries,'dictation')+span+(due.recordings?', with '+many(due.recordings,'recording')+' ('+size(due.bytes)+')':'')+', and their transcripts on the Shelf. This cannot be undone.'
      :'No dictations'+span+' are on this PC.'
  })
  // Closing the sheet makes it inert, so the key focus goes back to the
  // button that opened it and is not lost.
  function closeSheet(){
    purging=false
    clearTimeout(settle)
    opener?.focus()
  }
  function purge(){
    send('dictation_purge',{what,older})
    closeSheet()
  }
  // The same for a row's question: its buttons leave the page with it.
  function question(e:MouseEvent,kind:'entry'|'audio'){
    if(!active)return
    asker=e.currentTarget as HTMLElement
    pending={id:active.id,what:kind}
  }
  function answer(action?:string){
    if(action)act(action)
    pending=undefined
    asker?.focus()
  }
  onMount(()=>{
    function listen({data}:MessageEvent<Incoming>){
      const value=data.dictations
      if(!value)return
      if(value.rows){
        rows=value.rows
        total=value.total??0;failed=value.failed??0;matching=value.matching??0;more=!!value.more
        counts=value.counts
        if(!rows.some(r=>r.id===selection))selection=0
        if(pending&&!rows.some(r=>r.id===pending?.id))pending=undefined
      }
      if(value.retrying!==undefined)retrying=value.retrying
      if(value.playing!==undefined)playing=value.playing
      if(value.message){
        notice=value.message;clearTimeout(timer)
        timer=setTimeout(()=>notice='',5200)
      }
    }
    const stop=everyMinute(()=>now=Date.now())
    web.addEventListener('message',listen)
    ask()
    return ()=>{stop();clearTimeout(timer);clearTimeout(typing);clearTimeout(settle);web.removeEventListener('message',listen)}
  })
</script>
<svelte:window onkeydown={keys}/>
{#snippet matched(text:string)}
  {#if pattern}{#each text.split(pattern) as bit,i}{#if i%2}<mark>{bit}</mark>{:else}{bit}{/if}{/each}{:else}{text}{/if}
{/snippet}
{#snippet body(text:string,pieces:Piece[]|undefined,kind:'cut'|'new')}
  {#if pieces}{#each pieces as piece}{#if piece.changed}<span class={kind}>{piece.s}</span>{:else}{piece.s}{/if}{/each}{:else}{@render matched(text)}{/if}
{/snippet}
<section class="reader" id="s-dictations" class:found={found==='dictations'} class:motion={!prefs.reduced_motion}>
  <div class="inbox">
    <div class="tools">
      <label><Icon name="search" size={15}/><input type="search" maxlength="128" aria-label="Search dictations" placeholder="Search dictations" bind:this={field} bind:value={query} oninput={search}/></label>
      <button class="tool" class:bad={show==='Failed'} aria-pressed={show==='Failed'} aria-label={'Failed only, '+failed} title={show==='Failed'?'Show every dictation':failed+' failed dictations'} onclick={()=>filter('Failed')}>
        <Icon name="alert" size={17}/>{#if failed&&show!=='Failed'}<span class="failures" aria-hidden="true">{failed>99?'99+':failed}</span>{/if}
      </button>
      <button class="tool" class:on={show==='Recorded'} aria-pressed={show==='Recorded'} aria-label="With a recording only" title={show==='Recorded'?'Show every dictation':'Show dictations that have a recording'} onclick={()=>filter('Recorded')}><Icon name="wave" size={17}/></button>
    </div>
    <div class="results">
      {#each rows??[] as take, i (take.id)}
        {@const s=condition(take)}
        {#if !i || day(take.at)!==day(rows![i-1].at)}<div class="date">{day(take.at)}</div>{/if}
        <button id={'take-'+take.id} class="take" class:selected={take.id===active?.id} aria-current={take.id===active?.id?'true':undefined} tabindex={take.id===active?.id?0:-1} onclick={()=>choose(take.id)}>
          <span class="subject">
            <span class="mark {s.tone}" title={s.label}><Icon name={take.id===retrying?'retry':s.icon} size={13}/></span>
            <b class:none={!take.text}>{@render matched(headline(take))}</b>
            <time>{clock(take.at)}</time>
          </span>
          <span class="excerpt">{length(take.dur_ms)}{#if take.words} · {many(take.words,'word')}{/if}{#if take.app} · {program(take.app)}{/if}{#if take.audio}<span class="rec" class:live={take.id===playing} title="Recording kept"><i></i><i></i><i></i></span>{/if}</span>
        </button>
      {:else}
        <div class="none">{!rows?'Loading dictations…':query?'No matches':show==='Failed'?'No failed dictations':show==='Recorded'?'No recordings kept':'No dictations yet'}</div>
      {/each}
      {#if more}<button class="older" onclick={()=>{limit+=STEP;ask()}}>Show older dictations</button>
      {:else if rows&&matching>rows.length}<div class="none">Showing the newest {rows.length.toLocaleString()}. Search to find older dictations.</div>{/if}
    </div>
    <div class="count"><span>{#if query||show!=='All'}{many(matching,'match','matches')} of {total.toLocaleString()}{:else}{many(total,'dictation')}{/if}</span></div>
  </div>
  <div class="reading">
    {#if active}
      {@const s=condition(active)}
      {@const busy=active.id===retrying}
      <div class="tools">
        <time>{day(active.at)} · {clock(active.at)}</time>
        {#if active.audio}
          <button class="tool" class:on={active.id===playing} aria-pressed={active.id===playing} aria-label={active.id===playing?'Stop the recording':'Play the recording'} title={active.id===playing?'Stop':'Play the recording ('+size(active.audio)+')'} onclick={()=>act(active.id===playing?'stop':'play')}><Icon name={active.id===playing?'stop':'play'} size={15}/></button>
          <button class="tool remove" aria-label="Delete the recording" title="Delete the recording and keep the text" disabled={busy} onclick={e=>question(e,'audio')}><Icon name="micoff" size={16}/></button>
        {/if}
        <button class="tool" aria-label="Copy text" title="Copy the text" disabled={!active.text} onclick={()=>act('copy')}><Icon name="copy" size={16}/></button>
        <button class="tool remove" aria-label="Delete dictation" title="Delete this dictation" disabled={busy} onclick={e=>question(e,'entry')}><Icon name="trash" size={16}/></button>
      </div>
      {#key active.id}
        <div id="take-text" class="paper" role="region" aria-label="Selected dictation" tabindex="-1">
          <div class="facts">
            <span class="chip {s.tone}"><Icon name={s.icon} size={13}/>{s.label}</span>
            <span>{length(active.dur_ms)}</span>
            {#if active.words}<span>{many(active.words,'word')}</span>{/if}
            {#if active.app}<span>{program(active.app)}</span>{/if}
            {#if active.style&&active.text}<span>{active.style} style</span>{/if}
            {#if active.engine}<span>{active.engine}</span>{/if}
          </div>
          {#if active.note}
            <p class="why {s.tone}"><Icon name={s.tone==='bad'?'alert':'note'} size={16}/><span>{@render matched(active.note)}</span></p>
          {/if}
          {#if active.text}
            <div class="texts" class:pair={both}>
              <article>
                <h4>{both?'Written':'Text'}<button class="tool" aria-label="Copy the written text" title="Copy" onclick={()=>act('copy')}><Icon name="copy" size={14}/></button></h4>
                <p>{@render body(active.text,changes?.text,'new')}</p>
              </article>
              {#if both}
                <article class="heard">
                  <h4>Heard<button class="tool" aria-label="Copy the raw text" title="Copy the raw text" onclick={()=>act('copy_raw')}><Icon name="copy" size={14}/></button></h4>
                  <p>{@render body(active.raw,changes?.raw,'cut')}</p>
                </article>
              {/if}
            </div>
            {#if !both}<p class="same">{active.raw?'Cleanup changed nothing: this is what was heard.':'The raw text was not kept for this dictation.'}</p>
            {:else if changes}<p class="same"><span class="new">Added by cleanup</span><span class="cut">Removed by cleanup</span></p>{/if}
          {:else if busy}
            <div class="waiting" role="status"><span class="spin"><Icon name="retry" size={22}/></span>Transcribing the recording again…</div>
          {:else}
            <div class="waiting">
              <Icon name="micoff" size={26}/>
              <p>{active.audio?'This dictation has no text yet. Its recording is kept, so you can try it again.':'This dictation has no text, and no recording was kept to try it again.'}</p>
              {#if !active.audio&&prefs.dictation_audio==='Off'}<button class="add" onclick={()=>onchange({dictation_audio:'Failed'})}>Keep recordings of failed dictations</button>{/if}
            </div>
          {/if}
        </div>
      {/key}
      <div class="actions">
        {#if pending&&pending.id===active.id}
          <p role="alert">{pending.what==='audio'?'Delete this recording? The text stays.':'Delete this dictation'+(active.audio?' and its recording':'')+' from history and the Shelf?'}</p>
          <button class="add" onclick={()=>answer()}>Cancel</button>
          <button class="add danger" onclick={()=>answer(pending?.what==='audio'?'delete_audio':'delete')}>Delete</button>
        {:else}
          <span role="status">{notice||(busy?'Transcribing…':active.audio?'Recording kept · '+size(active.audio):'')}</span>
          {#if active.audio&&active.status==='Failed'&&!active.text}
            <button class="add primary" disabled={retrying!==null} onclick={()=>act('retry')}><span class:spin={busy}><Icon name="retry" size={15}/></span>{busy?'Transcribing':'Retry'}</button>
          {:else if active.audio}
            <button class="add" disabled={retrying!==null} title="Transcribe the recording again with the current model and writing style" onclick={()=>act('retry')}><span class:spin={busy}><Icon name="retry" size={15}/></span>{busy?'Transcribing':'Transcribe again'}</button>
            <button class="add primary" disabled={!active.text} onclick={()=>act('copy')}><Icon name="copy" size={15}/>Copy text</button>
          {:else}
            <button class="add primary" disabled={!active.text} onclick={()=>act('copy')}><Icon name="copy" size={15}/>Copy text</button>
          {/if}
        {/if}
      </div>
    {:else}
      <div class="blank">
        <Icon name="dictation" size={38}/>
        <h3>{!rows?'Opening history…':query||show!=='All'?'No matching dictations':prefs.keep_dictations?'Your next dictation will appear here':'History is paused'}</h3>
        {#if notice}<p role="status">{notice}</p>
        {:else if rows&&(query||show!=='All')}<button class="add" onclick={()=>{query='';show='All';limit=STEP;ask()}}>Clear filters</button>
        {:else if rows}<p>{prefs.keep_dictations?'Hold '+prefs.hotkeys.dictate+' and speak. Each dictation is kept here with what was heard and what was written.':'Turn on saving to keep new dictations here.'}</p>{/if}
      </div>
    {/if}
  </div>
</section>
<h2>Storage</h2>
<section>
  <div class="row" id="s-keep_dictations" class:found={found==='keep_dictations'}>
    <div>Save dictation history<small>Keep what was heard and what was written for each dictation, on this PC. Turning this off keeps existing entries.</small></div>
    <Switch label="Save dictation history" checked={prefs.keep_dictations} onchange={keep_dictations=>onchange({keep_dictations})}/>
  </div>
  <div class="row" id="s-dictation_audio" class:found={found==='dictation_audio'} class:off={!prefs.keep_dictations} inert={!prefs.keep_dictations}>
    <div>Keep recordings<small>{prefs.dictation_audio==='Off'?(counts?.All.recordings?'New dictations keep no recording. Those already here stay until they are deleted.':'Your voice is never written to disk. A dictation that fails cannot be retried.'):prefs.dictation_audio==='Failed'?'Only a dictation that fails keeps its recording, so you can retry it. The recording is deleted once a retry succeeds.':'Every dictation keeps its recording, to play back or transcribe again.'}</small></div>
    <Segmented label="Keep recordings" value={prefs.dictation_audio} options={[{value:'Off',label:'None'},{value:'Failed',label:'Failed only'},{value:'All',label:'Every take'}]} onchange={v=>onchange({dictation_audio:v as Prefs['dictation_audio']})}/>
  </div>
  <div class="row" id="s-dictation_audio_keep" class:found={found==='dictation_audio_keep'} class:off={idle} inert={idle}>
    <div>Delete recordings after<small>{idle?'Applies once recordings are kept.':prefs.dictation_audio_keep==='Forever'?'Recordings stay until you delete them.':'Older recordings are deleted on their own, within the hour. The text stays.'}</small></div>
    <Segmented label="Delete recordings after" value={prefs.dictation_audio_keep} options={[{value:'Week',label:'1 week'},{value:'TwoWeeks',label:'2 weeks'},{value:'Month',label:'1 month'},{value:'Forever',label:'Never'}]} onchange={v=>onchange({dictation_audio_keep:v as Prefs['dictation_audio_keep']})}/>
  </div>
  <div class="row" id="s-dictation_delete" class:found={found==='dictation_delete'}>
    <div>On this PC<small>{#if counts}{many(counts.All.entries,'dictation')}{#if counts.All.recordings} · {many(counts.All.recordings,'recording')}, {size(counts.All.bytes)}{:else} · no recordings{/if}{:else}Reading…{/if}</small></div>
    <button class="add" bind:this={opener} aria-expanded={purging} aria-controls="dictation-purge" disabled={!counts?.All.entries} onclick={toggleSheet}><Icon name="trash" size={15}/>Delete…</button>
  </div>
  <div class="purge" id="dictation-purge" bind:this={sheet} class:open={purging} inert={!purging}>
    <div>
      <div class="row">
        <div>Delete</div>
        <Segmented label="What to delete" bind:value={what} options={[{value:'Audio',label:'Recordings only'},{value:'All',label:'Dictations and recordings'}]}/>
      </div>
      <div class="row">
        <div>Made</div>
        <Segmented label="How old" bind:value={older} options={[{value:'All',label:'Any time'},{value:'Week',label:'Over 1 week ago'},{value:'TwoWeeks',label:'Over 2 weeks ago'},{value:'Month',label:'Over 1 month ago'}]}/>
      </div>
      <div class="row confirm">
        <p role="status">{sentence}</p>
        <button class="add" onclick={closeSheet}>Cancel</button>
        <button class="add danger" disabled={nothing} onclick={purge}>Delete</button>
      </div>
    </div>
  </div>
</section>
<style>
  .reader{height:clamp(355px,calc(var(--vh) * 100 - 250px),820px);display:grid;grid-template-columns:clamp(220px,36%,330px) minmax(0,1fr);margin-top:8px;container-type:inline-size}
  .inbox,.reading{min-width:0;min-height:0;display:grid;grid-template-rows:50px minmax(0,1fr) auto}
  .inbox{border-right:1px solid var(--border);background:var(--bg-well)}
  .tools,.actions,.subject,.tools label,.facts,.chip,.why,.texts h4,.same{display:flex;align-items:center;gap:7px}
  .tools{gap:3px;padding:0 10px;color:var(--text-2);border-bottom:1px solid var(--border-subtle)}
  .tools label{padding:6px;min-width:0;flex:1;border-radius:var(--c-sm)}
  .tools label:focus-within{box-shadow:0 0 0 2px var(--live-border)}
  .tools input{font:inherit;font-size:13px;outline:0;min-width:0;width:100%;color:var(--text);background:none;border:none;user-select:text;caret-color:var(--live)}
  .reader :global(svg){flex:none}
  .tools time,.count,.date,.none,.actions span{color:var(--text-2);font-size:12px}
  .tools time{flex:1;padding-left:8px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-variant-numeric:tabular-nums}
  .tool{position:relative;width:30px;height:30px;flex:none;display:grid;place-items:center;border-radius:var(--c-sm)}
  .tool:hover:not(:disabled),.take:hover,.older:hover{background:var(--rail-row-hover)}
  .tool.on{color:var(--text);background:var(--rail-row-selected)}
  .tool.bad{color:var(--danger);background:color-mix(in srgb,var(--danger) 13%,transparent)}
  .tool.remove:hover:not(:disabled),.danger{color:var(--danger)}
  .failures{position:absolute;top:-3px;right:-2px;padding:0 3px;min-width:13px;border-radius:4px;
    font:700 10px/14px var(--face-mono);color:var(--danger);background:var(--bg-well);box-shadow:inset 0 0 0 1px var(--border-control)}
  .results,.paper{min-height:0;overflow:auto;overscroll-behavior:contain}
  .results{padding:0 7px 8px}
  div.none,.date,.count{padding:13px 10px 6px}
  .date{font-weight:580}
  .take{display:block;text-align:left;width:100%;padding:9px 10px;border-radius:var(--c-md);margin:2px 0}
  .take.selected{background:var(--rail-row-active);box-shadow:inset 0 0 0 1px var(--border)}
  .take:focus-visible{outline-offset:-2px}
  .subject{align-items:flex-start}
  .take b{font-size:13px;line-height:19px;letter-spacing:-.01em;font-weight:560;overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow-wrap:anywhere;min-width:0}
  .take b.none{font-weight:480;color:var(--text-2)}
  .subject time{font-size:10.8px;font-variant-numeric:tabular-nums;color:var(--text-2);flex:none;margin:2px 0 0 auto}
  /* The state of a take: a small round mark in the list, a chip on the page. */
  .mark{display:grid;place-items:center;width:19px;height:19px;flex:none;border-radius:50%;color:var(--text-2);background:var(--rail-row-hover)}
  .mark.ok,.chip.ok{color:var(--ok);background:color-mix(in srgb,var(--ok) 13%,transparent)}
  .mark.bad,.chip.bad{color:var(--danger);background:color-mix(in srgb,var(--danger) 13%,transparent)}
  .excerpt{display:flex;align-items:center;gap:0;color:var(--text-2);font-size:12px;line-height:17px;margin:3px 0 0 26px;font-variant-numeric:tabular-nums;white-space:nowrap;overflow:hidden}
  /* Three bars for a kept recording. They move while it plays. */
  .rec{display:inline-flex;align-items:center;gap:2px;height:11px;margin-left:8px;color:var(--text-3)}
  .rec i{width:2px;height:5px;border-radius:1px;background:currentColor}
  .rec i:nth-child(2){height:10px}
  .rec i:nth-child(3){height:7px}
  .rec.live{color:var(--live)}
  .motion .rec.live i{animation:level .82s var(--ease-out) infinite alternate}
  .motion .rec.live i:nth-child(2){animation-delay:-.31s}
  .motion .rec.live i:nth-child(3){animation-delay:-.57s}
  @keyframes level{from{transform:scaleY(.35)}to{transform:scaleY(1.1)}}
  .older{display:block;width:100%;margin-top:6px;padding:9px 10px;border-radius:var(--c-md);font-size:12.5px;color:var(--text-2);text-align:center}
  .count{display:flex;align-items:center;justify-content:space-between;padding:11px 17px;border-top:1px solid var(--border-subtle);font-variant-numeric:tabular-nums}
  mark{color:inherit;background:color-mix(in srgb,var(--live) 32%,transparent);border-radius:2px}
  .paper mark{box-shadow:inset 0 -1px var(--live)}
  .paper{padding:clamp(16px,2.6cqw,28px);overflow-wrap:anywhere;outline-offset:-3px}
  .motion .paper{animation:read min(.28s,var(--tempo)) var(--ease-out)}
  @keyframes read{from{opacity:.62;transform:translateY(4px)}}
  .facts{flex-wrap:wrap;gap:6px 14px;color:var(--text-2);font-size:12.5px;font-variant-numeric:tabular-nums}
  .chip{gap:5px;padding:3px 9px 3px 7px;border-radius:999px;font-weight:560;color:var(--text);background:var(--rail-row-hover)}
  .why{align-items:flex-start;gap:9px;margin:14px 0 0;padding:10px 12px;border-radius:var(--c-md);font-size:13px;line-height:1.5;color:var(--text);background:var(--rail-row-hover);box-shadow:inset 0 0 0 1px var(--border-subtle)}
  .why.bad{background:color-mix(in srgb,var(--danger) 13%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--danger) 26%,transparent)}
  .why.bad :global(svg){color:var(--danger)}
  .why :global(svg){margin-top:2px}
  /* What was written beside what was heard, once the page is wide enough for two columns. */
  .texts{display:grid;align-items:start;gap:18px 26px;margin-top:20px}
  .texts article{min-width:0}
  .texts h4{justify-content:space-between;margin:0 0 4px;font-size:12.5px;font-weight:600;letter-spacing:-.005em;color:var(--text-2)}
  .texts h4 .tool{width:26px;height:26px;margin:-4px -5px -4px 0}
  .texts p{margin:0;font-size:14.5px;line-height:1.62;white-space:pre-wrap;user-select:text;max-width:68ch}
  .heard p{color:var(--text-2)}
  @container (min-width:760px){.texts.pair{grid-template-columns:minmax(0,1fr) minmax(0,1fr)}}
  .new{background:color-mix(in srgb,var(--ok) 15%,transparent);box-shadow:inset 0 -1px color-mix(in srgb,var(--ok) 62%,transparent);border-radius:2px}
  .cut{color:var(--text-2);background:color-mix(in srgb,var(--danger) 13%,transparent);text-decoration:line-through;text-decoration-color:color-mix(in srgb,var(--danger) 70%,transparent);border-radius:2px}
  .same{gap:14px;margin:18px 0 0;font-size:12px;color:var(--text-2)}
  .same span{padding:1px 5px;text-decoration:none}
  .waiting{display:grid;justify-items:center;gap:12px;margin:38px auto 10px;max-width:360px;text-align:center;color:var(--text-2);font-size:13px;line-height:1.5}
  .waiting p{margin:0}
  .spin{display:inline-grid;place-items:center}
  .motion .spin{animation:turn 1.05s linear infinite}
  @keyframes turn{to{transform:rotate(360deg)}}
  .actions{border-top:1px solid var(--border);padding:12px 16px;justify-content:flex-end;flex-wrap:wrap;min-height:54px}
  .actions span[role=status]{flex:1;min-width:0;font-variant-numeric:tabular-nums}
  .actions p,.blank p{width:100%;font-size:13px;color:var(--text-2);line-height:1.5;margin:0 0 6px;overflow-wrap:anywhere}
  .blank{grid-row:1/-1;align-self:center;justify-self:center;text-align:center;padding:20px;max-width:360px;color:var(--text-2)}
  .blank h3{margin:12px 0;font-size:18px;font-weight:620;letter-spacing:-.02em;color:var(--text);text-transform:none}
  /* The Delete sheet opens in place under its row. */
  .purge{display:grid;grid-template-rows:0fr;scroll-margin-bottom:20px;transition:grid-template-rows min(.26s,var(--tempo)) var(--ease-out)}
  .purge.open{grid-template-rows:1fr}
  .purge>div{min-height:0;overflow:hidden;background:var(--bg-well)}
  .purge.open>div{border-top:1px solid var(--border)}
  .confirm{justify-content:flex-end;gap:8px}
  .confirm p{flex:1;min-width:0;margin:0;font-size:13px;line-height:1.5;color:var(--text-2)}
  .row.off{opacity:.5}
  @container (max-width:560px){.tools{padding:0 4px}.tools time{font-size:11px;padding:0}.tools .tool{width:26px}.actions{padding:10px}.reading .tools{gap:1px}}
</style>
