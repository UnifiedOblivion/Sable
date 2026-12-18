<script lang="ts">
  import {onMount,tick} from 'svelte'
  import {send,web,type Incoming,type MemoryEntry,type MemoryState} from './shell'
  import Switch from './Switch.svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'

  let {found,cloudAsk,hasTools}:{found:string;cloudAsk:boolean;hasTools:boolean}=$props()
  let book=$state<MemoryState>(), query=$state(''), draft=$state<Pick<MemoryEntry,'id'|'body'|'topics'|'cloud'>>()
  let confirming=$state<number|'clear'>(), busy=$state(''), alert=$state(''), error=$state('')
  let spoken=$state(''), field=$state<HTMLTextAreaElement>(), add=$state<HTMLButtonElement>()
  let timer:ReturnType<typeof setTimeout>, watchdog:ReturnType<typeof setTimeout>
  const list=$derived((book?.rows??[]).filter(r=>query.trim().toLowerCase().split(/\s+/).every(w=>(r.body+' '+r.topics).toLowerCase().includes(w))))
  const active=$derived(book?.rows.filter(r=>r.enabled)??[])
  const permitted=$derived(active.filter(r=>r.cloud).length)
  const choices=[
    {value:'Manual',label:'Off',desc:'Only add memories you write or dictate. Clears pending suggestions.'},
    {value:'Suggest',label:'Review',desc:'Choose which preferences to save.'},
    {value:'Repeated',label:'After two Asks',desc:'Save a supported preference locally when you mention it in two separate Asks.'},
  ] as const
  function request(action:string,props:object={}){
    if(busy)return
    busy=action;error='';alert=''
    clearTimeout(watchdog)
    watchdog=setTimeout(()=>{busy='';error='No response from Sable. Reopen Memory to check your changes.'},5000)
    send('memory',{op:{action,...props}})
  }
  async function edit(entry?:MemoryEntry,body=''){
    confirming=undefined;error='';alert=''
    draft=entry?{body:entry.body,topics:entry.topics,cloud:entry.cloud,id:entry.id}:
      {id:0,body,topics:'',cloud:!!book?.cloud_default}
    await tick()
    field?.focus()
    field?.setSelectionRange(draft?.body.length??0,draft?.body.length??0)
  }
  function close(){
    if(busy)return
    draft=undefined;error=''
    tick().then(()=>add?.focus({preventScroll:true}))
  }
  function editorKey(e:KeyboardEvent){
    if(e.key==='Escape'){e.preventDefault();e.stopPropagation();close()}
    if(e.key==='Enter'&&e.ctrlKey){e.preventDefault();save()}
  }
  function save(){
    if(draft?.body.trim())request('save',{...draft})
  }
  onMount(()=>{
    function listen({data}:MessageEvent<Incoming>){
      const value=data.memory
      if(!value)return
      book=value
      if(value.draft){
        if(draft)spoken=value.draft
        else void edit(undefined,value.draft)
      }
      if(value.message?.startsWith('Preference ') && busy)return
      clearTimeout(watchdog)
      if(!value.error){
        if(busy==='save'){draft=undefined;query='';tick().then(()=>add?.focus({preventScroll:true}))}
        confirming=undefined
      }
      busy=''
      error=value.error??''
      alert=value.message??''
      clearTimeout(timer)
      timer=setTimeout(()=>alert='',3500)
    }
    web.addEventListener('message',listen)
    request('list')
    return ()=>{clearTimeout(timer);clearTimeout(watchdog);web.removeEventListener('message',listen)}
  })
</script>

<div class="memories" id="s-memory" class:found={found==='memory'}>
  {#if !book}
    <section><div class="row" role="status">{error||'Opening Memory…'}</div></section>
  {:else if !book.available}
    <section><div class="row"><div>Memory is unavailable<small>Sable couldn’t open the encrypted file. Your saved data is untouched.</small></div></div></section>
  {:else}
    <section class="summary">
      <div class="row">
        <span class="emblem">
          <svg width="44" height="44" viewBox="0 0 44 44" fill="none" aria-hidden="true">
            <path d="M17 7q0-3 3-3h14q3 0 3 3v25l-9-5-11 5Z" fill="currentColor" fill-opacity=".25" stroke="currentColor" stroke-opacity=".55" transform="rotate(12 25 20)"/>
            <path d="M7.5 12q0-3 3-3h16q3 0 3 3v27l-11-6-11 6Z" fill="var(--panel)" stroke="currentColor" stroke-width="1.5"/>
            <path d="M8.2 12q0-2.3 2.3-2.3h16q2.3 0 2.3 2.3v26l-10.3-5.7L8.2 38Z" fill="currentColor" fill-opacity=".1"/>
            <path d="M13.5 17h10m-10 5h6.5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/>
          </svg>
        </span>
        <div class="lead"><strong>{book.paused?'Memory paused':'Use memory in Ask'}</strong>
          <small>{book.paused?'Ask won’t use saved details or learn new preferences.':hasTools?'Start with “Using my memories…” to ask without connected tools or screen context.':cloudAsk?
            (permitted?`Cloud Ask can use ${permitted} of ${active.length} active memories when relevant.`:'Memories stay on this PC until you allow one in cloud Ask.'):
            'Local Ask uses matching details from this PC.'}</small>
        </div>
        <Switch label="Use memory in Ask" checked={!book.paused} disabled={!!busy} onchange={v=>request('pause',{value:!v})}/>
      </div>
    </section>
    <div class="heading">
      <h2>{#if draft}Memory details{:else}Saved <span>{book.rows.length}</span>{/if}</h2>
      <div class="tools">
        {#if book.rows.length && !draft}
          <label class="search"><Icon name="search" size={14}/><input type="search" placeholder="Find a memory" aria-label="Find a memory" bind:value={query}/></label>
        {/if}
        {#if !draft}
          <button class="add primary" disabled={!!busy} bind:this={add} onclick={()=>edit()}><Icon name="plus" size={14}/>Add memory</button>
        {/if}
      </div>
    </div>
    {#if spoken && !draft}
      <section><div class="row"><div>A spoken draft is waiting</div>
        <div class="tools"><button class="add" onclick={()=>spoken=''}>Discard</button><button class="add" onclick={()=>{void edit(undefined,spoken);spoken=''}}>Review</button></div>
      </div></section>
    {/if}
    {#if draft}
      <section class="editor">
        <form onsubmit={e=>{e.preventDefault();save()}}>
          <label class="write" for="memory-body">{draft.id?'Edit memory':'What should Sable remember?'}<span>{draft.body.length} / 320</span></label>
          <textarea onkeydown={editorKey} bind:this={field} bind:value={draft.body} maxlength="320" rows="3" id="memory-body" placeholder="I use Rust for desktop projects. Show examples for Windows."></textarea>
          <label class="write" for="memory-topics">Only when I mention <span>Optional</span></label>
          <input onkeydown={editorKey} id="memory-topics" bind:value={draft.topics} placeholder="Rust, desktop projects, Sable" maxlength="100"/>
          <p>Use up to five topics separated by commas. Leave blank for any new Ask.</p>
          <div class="consent">
            <Icon name={draft.cloud?'globe':'lock'} size={16}/>
            <div>Allow in cloud Ask<small>{draft.cloud?'Your configured provider can receive this text with a matching question.':'Only local Ask can use this memory.'}</small></div>
            <Switch label="Allow in cloud Ask" checked={draft.cloud} onchange={v=>{if(draft)draft.cloud=v}}/>
          </div>
          <div class="tools end">
            <button type="button" class="add" disabled={!!busy} onclick={close}>Cancel</button>
            <button type="submit" class="add primary" disabled={!draft.body.trim()||!!busy} title="Ctrl+Enter">{draft.id?'Save changes':'Save memory'}</button>
          </div>
        </form>
      </section>
    {/if}
    <div class="feedback" role="status" class:error={!!error}>{error||alert}</div>
    {#if !draft}
      <section class="entries">
        {#each list as row (row.id)}
          <div class="entry" class:paused={!row.enabled||book.paused}>
            <button class="item" title="Edit memory" disabled={!!draft||!!busy} onclick={()=>edit(row)}>
              <span class="body">{row.body}</span>
              <span class="context"><Icon name={row.cloud?'globe':'lock'} size={12}/>{row.cloud?'Cloud allowed':'Local only'}<i></i>{row.topics||'Any topic'}{row.automatic?' · Learned':''}{!row.enabled?' · Paused':''}</span>
            </button>
            {#if confirming===row.id}
              <div class="tools"><button class="add" onclick={()=>confirming=undefined}>Cancel</button><button class="add warning" disabled={!!busy} onclick={()=>request('forget',{id:row.id})}>Forget</button></div>
            {:else}
              <div class="tools">
                <button class="quiet" aria-label="Edit memory" title="Edit memory" disabled={!!draft||!!busy} onclick={()=>edit(row)}><Icon name="nib" size={16}/></button>
                <button class="quiet" aria-label="Forget memory" title="Forget memory" disabled={!!draft||!!busy} onclick={()=>confirming=row.id}><Icon name="bin" size={15}/></button>
                <Switch label={'Use memory · '+row.body} disabled={!!busy||!!draft} checked={row.enabled} onchange={value=>request('enable',{id:row.id,value})}/>
              </div>
            {/if}
          </div>
        {:else}
          <div class="empty">
            <strong>{book.rows.length?'No matching memories':'Give Ask a little context'}</strong>
            <p>{book.rows.length?'Try another word or topic.':'Add a project, a routine or how you like answers written. You can also say “Remember that…” in Ask and review the draft here.'}</p>
          </div>
        {/each}
      </section>
    {/if}
    {#if book.pending.length && !draft}
      <h2>For review <span>{book.pending.length}</span></h2>
      <section>
        {#each book.pending as item (item.key)}
          <div class="row suggestion">
            <Icon name="memory" size={18}/>
            <div>{item.body}<small>From a preference you stated in Ask</small></div>
            <div class="tools"><button class="quiet" disabled={!!busy} onclick={()=>request('dismiss',{key:item.key})}>Dismiss</button><button class="add" disabled={!!busy} onclick={()=>request('accept',{key:item.key})}>Save locally</button></div>
          </div>
        {/each}
      </section>
    {/if}
    <h2>Learning &amp; privacy</h2>
    <section>
      <div class="row learning" id="s-learning" class:found={found==='learning'}>
        <div>Learn preferences<small>{book.learn==='Manual'?'Only save what you add.':
        book.learn==='Suggest'?'Review suggestions before Sable uses them.':'Save locally after the same preference comes up in two separate Asks.'}</small></div>
        <Segmented label="Learn preferences" value={book.learn} options={[...choices]} onchange={value=>request('learn',{value})}/>
      </div>
      <div class="row" id="s-cloud_default" class:found={found==='cloud_default'}>
        <div>Allow cloud Ask for new entries<small>Preselect cloud access when you add a memory. Existing entries and learned preferences stay as they are.</small></div>
        <Switch label="Allow cloud Ask for new entries" checked={book.cloud_default} disabled={!!busy} onchange={value=>request('cloud_default',{value})}/>
      </div>
      <details>
        <summary>What can Sable learn?</summary>
        <p>Only clear statements about answer length, bullet points, units or time format. For example, “I prefer metric units.” Sable stores the preference itself. Names and project details need your approval.</p>
        <p>Start with “Using my memories…” to skip screen context and connected tools. New voice questions can use up to six matching memories. Topic matches come first, then the newest general entries. Dictation, Edit, web, image, follow-up and connected tool requests skip memory.</p>
        <p>Personalized replies use your Windows voice. Windows encrypts memories for your account. A reply may repeat details in Ask history. Forgetting a memory leaves those earlier replies intact.</p>
        {#if book.dismissed}<button class="add" onclick={()=>request('reset_dismissed')}>Allow dismissed suggestions again</button>{/if}
      </details>
    </section>
    <div class="tail">
      <span><Icon name="lock" size={13}/>Encrypted on this PC</span>
      {#if confirming==='clear'}
        <div class="tools"><span>Clear all and turn learning off?</span><button class="add" onclick={()=>confirming=undefined}>Cancel</button><button class="add warning" disabled={!!busy} onclick={()=>request('clear')}>Clear all</button></div>
      {:else if book.rows.length||book.pending.length||book.dismissed}
        <button class="quiet" disabled={!!busy||!!draft} onclick={()=>confirming='clear'}>Clear memories…</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .memories{font-size:13.5px;container-type:inline-size}
  .summary .row{padding-block:14px;gap:12px}
  .emblem{line-height:0;color:color-mix(in oklab,var(--live-2) 65%,var(--text))}
  .lead,.suggestion>div:first-of-type,.consent>div{flex:1}
  strong{font-size:14px;font-weight:610;letter-spacing:-.015em}
  .heading,.tools,.entry,.context,.tail,.tail span,.search,.write,.consent,.quiet{display:flex;align-items:center;gap:8px}
  .heading,.tail,.write{justify-content:space-between}
  .heading{margin:18px 1px 8px}
  .memories .heading h2{margin:0}
  .memories h2{display:flex;justify-content:flex-start;gap:2px}
  .memories h2 span{font-variant-numeric:tabular-nums;font-weight:460;margin-left:5px}
  input,textarea,.search{box-sizing:border-box;background:var(--rail-row-hover);border:1px solid var(--border-control);border-radius:var(--c-md);padding:8px 10px;color:var(--text);font:inherit;width:100%;outline:none}
  textarea{resize:vertical;min-height:68px;line-height:1.5}
  .search{width:clamp(138px,29cqw,225px);height:30px;padding:0 9px;color:var(--text-2)}
  .search input{min-width:0;padding:0;font-size:12.5px;background:none;border:none}
  .search:focus-within,textarea:focus,form input:focus{border-color:var(--focus-ring);box-shadow:0 0 0 2px color-mix(in srgb,var(--focus-ring) 20%,transparent)}
  .entry{padding:0 16px;gap:14px}
  .entry+.entry,details{border-top:1px solid var(--border)}
  .entry:hover{background:var(--rail-row-hover)}
  .entry .tools{gap:4px}
  .entry :global(.switch){margin-left:9px}
  .entry button.item{display:block;min-height:0;flex:1;min-width:0;text-align:left;padding:14px 0;line-height:1.45;font:inherit;color:inherit}
  .body{display:block;white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.45}
  .paused .body{color:var(--text-3)}
  .context,.tail,.write span,.feedback,small,p{font-size:12px;line-height:1.45;color:var(--text-2)}
  .entry .context{justify-content:flex-start;margin-top:5px;gap:6px;overflow-wrap:anywhere;flex-wrap:wrap;color:var(--text-3)}
  .context i{width:3px;height:3px;border-radius:50%;background:currentColor;opacity:.65;margin:0 2px}
  .quiet{color:var(--text-2);min-height:28px;padding:0 7px;border-radius:var(--c-sm);font-size:12.5px}
  .quiet:hover:enabled{background:var(--rail-row-selected);color:var(--text)}
  .empty{padding:26px 18px;text-align:center}
  .empty p{margin:6px auto 0;max-width:48ch;text-wrap:balance}
  .editor{margin-bottom:10px;padding:16px}
  .write{margin-bottom:6px;font-weight:560}
  .write span{font-weight:410}
  textarea+.write{margin-top:10px}
  p{margin:6px 0}
  .consent{margin:14px 0;gap:11px}
  small{display:block;margin-top:3px;font-weight:410}
  .end{justify-content:flex-end}
  details{padding:12px 16px}
  summary{font-size:12.5px;cursor:pointer;color:var(--text-2);width:fit-content}
  details p{max-width:78ch;margin-top:10px}
  .tail{margin:9px 7px;flex-wrap:wrap}
  .tail span{gap:5px}
  .feedback:not(:empty){padding:6px 2px 10px}
  .warning,.error{color:color-mix(in srgb,#ed615a 82%,var(--text))}
  @container(max-width:560px){
    .learning{flex-wrap:wrap}
    .entry{padding-inline:10px}
    .entry .tools{gap:1px}
    .search{width:140px}
    .context{gap:4px}
    .heading{flex-wrap:wrap}
  }
</style>
