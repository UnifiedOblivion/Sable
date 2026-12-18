<script lang="ts">
  import {onMount,tick} from 'svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import {web,send,type Incoming,type Prefs,type Phrase} from './shell'
  let {prefs,onchange,found,defaults}: {prefs:Prefs;onchange:(patch:Partial<Prefs>)=>void;found:string;defaults:Phrase[]}=$props()
  type Group='dictionary'|'built_in_words'|'snippets'
  type Editor={group:Group; index:number; spoken:string; written:string}
  let group=$state<'words'|'snippets'>('words')
  let query=$state('')
  let filter=$state<'all'|'dictionary'|'built_in_words'>('all')
  let editor=$state<Editor>()
  let field=$state<HTMLInputElement>()
  let restoring=$state(false)
  let undo=$state<{group:Group;previous:Phrase[];label:string}>()
  const norm=(s:string)=>s.trim().replace(/\s+/g,' ').toLowerCase()
  const bytes=(s:string)=>new TextEncoder().encode(s.trim()).length
  const snippet=$derived(group==='snippets')
  const groups=$derived<Group[]>(snippet?['snippets']:filter==='all'?['dictionary','built_in_words']:[filter])
  const items=$derived(groups.flatMap(g=>prefs[g].map((item,index)=>({item,index,g}))).filter(({item})=>
    !query.trim() || norm(item.spoken+' '+item.written).includes(norm(query))))
  const total=$derived(groups.reduce((sum,g)=>sum+prefs[g].length,0))
  const overridden=(s:string)=>[...prefs.dictionary,...prefs.snippets].some(v=>norm(v.spoken)===norm(s))
  const error=$derived.by(()=>{
    if (!editor) return ''
    const {group:g,index,spoken,written}=editor
    const check:Group[]=g==='built_in_words'?[g]:['dictionary','snippets']
    if(check.some(k=>prefs[k].some((v,i)=>(k!==g||index!==i)&&norm(v.spoken)===norm(spoken))))return 'This phrase is already in use.'
    if(bytes(spoken)>120 || bytes(written)>4096)return 'Shorten the phrase or its replacement.'
    if(prefs[g].length>=(g==='built_in_words'?1024:256) && index<0)return 'This list is full.'
    return ''
  })
  const changed=$derived(prefs.built_in_words.length!==defaults.length || defaults.some((v,i)=>v.spoken!==prefs.built_in_words[i]?.spoken || v.written!==prefs.built_in_words[i]?.written))
  async function edit(g:Group,index=-1){
    restoring=false
    editor={group:g,index,spoken:prefs[g][index]?.spoken??'',written:prefs[g][index]?.written??''}
    await tick()
    field?.focus()
  }
  function update(g:Group,next:Phrase[],label:string){
    undo={group:g,previous:prefs[g],label}
    onchange({[g]:next})
    editor=undefined
    restoring=false
  }
  function save(){
    if(!editor || error || !editor.spoken.trim() || !editor.written.trim())return
    const {group:g,index,spoken,written}=editor
    const next=[...prefs[g]]
    const entry={spoken:spoken.trim().replace(/\s+/g,' '),written:written.trim()}
    if(index<0)next.unshift(entry)
    else next[index]=entry
    if(g==='dictionary' && filter==='built_in_words')filter='all'
    query=''
    update(g,next,index<0?'Added':'Saved')
  }
  let sample=$state('')
  let result=$state('')
  let request=0
  onMount(()=>{
    function receive({data}:MessageEvent<Incoming>){
      if(data.phrase_result?.id===request)result=data.phrase_result.text
    }
    web.addEventListener('message',receive)
    return ()=>web.removeEventListener('message',receive)
  })
  $effect(()=>{
    const text=sample.trim()
    const style=prefs.voice_cleanup_style
    // The host evaluates the saved rules locally. Refresh the example on any change.
    void prefs.dictionary
    void prefs.snippets
    void prefs.built_in_words
    const id=++request
    result=''
    if(!text)return
    const timer=setTimeout(()=>send('voice_try_phrase',{text,style,id}),120)
    return ()=>clearTimeout(timer)
  })
</script>
<h2>Dictionary &amp; snippets<span>Applied on this PC</span></h2>
<section id="s-phrases" class:found={found==='phrases'}>
  <div class="toolbar">
    <Segmented label="Phrase type" value={group} options={[{value:'words',label:'Words'},{value:'snippets',label:'Snippets'}]}
      onchange={v=>{group=v;query='';editor=undefined;restoring=false}}/>
    <div class="find">
      <Icon name="search" size={15}/>
      <input type="search" aria-label="Search words and replacements" placeholder={snippet?'Find a snippet':'Find a word'} bind:value={query}/>
    </div>
    <button class="add" onclick={()=>edit(snippet?'snippets':'dictionary')}><Icon name="plus" size={14}/>{snippet?'Add snippet':'Add word'}</button>
  </div>
  {#if editor}
    <form onsubmit={e=>{e.preventDefault();save()}}>
      <div class="pair">
        <label>When I say<input bind:this={field} bind:value={editor.spoken} placeholder={snippet?'my sign off':'eleven labs'}/></label>
        <label>Write
          {#if snippet}<textarea bind:value={editor.written} rows="3" placeholder="Thanks for your time."></textarea>
          {:else}<input bind:value={editor.written} placeholder="ElevenLabs"/>{/if}
        </label>
      </div>
      <div class="actions">
        {#if error}<small role="alert">{error}</small>
        {:else if editor.group==='built_in_words'}<small>Editing a built-in spelling</small>
        {:else if prefs.built_in_words.some(v=>norm(v.spoken)===norm(editor?.spoken??''))}<small>Your phrase takes priority.</small>{/if}
        <button type="button" onclick={()=>editor=undefined}>Cancel</button>
        <button class="add" disabled={!!error || !editor.spoken.trim() || !editor.written.trim()}>Save</button>
      </div>
    </form>
  {:else if restoring}
    <div class="actions">
      <small>Restore all built-in spellings? Your words and snippets will stay.</small>
      <button onclick={()=>restoring=false}>Cancel</button>
      <button class="add" onclick={()=>update('built_in_words',defaults,'Restored')}>Restore</button>
    </div>
  {/if}
  <div class="columns">
    <span>When I say</span><span>Write</span>
    {#if !snippet}
      <select aria-label="Word source" bind:value={filter}>
        <option value="all">All words</option><option value="dictionary">Personal</option><option value="built_in_words">Built-in</option>
      </select>
    {/if}
  </div>
  <div class="list">
    {#each items as {item,index,g}}
      <div class="entry" class:active={editor?.group===g && editor.index===index}>
        <button class="entry-text" aria-label={'Edit '+item.spoken+', written as '+item.written} title={'Edit “'+item.spoken+'”'} onclick={()=>edit(g,index)}>
          <span>{item.spoken}</span><strong title={item.written}>{item.written}</strong>
          <span class="source">{g==='built_in_words'?(overridden(item.spoken)?'Overridden':'Built-in'):snippet?'Snippet':'Personal'}</span>
        </button>
        <button class="trash" title="Remove" aria-label={'Remove '+item.spoken} onclick={()=>update(g,prefs[g].filter((_,i)=>index!==i),'Removed')}><Icon name="trash" size={14}/></button>
      </div>
    {:else}
      <div class="empty">{query?'No matching phrases':snippet?'Add a spoken shortcut for text you use often.':filter==='dictionary'?'Add a spelling for a name you use often.':'No words in this list.'}</div>
    {/each}
  </div>
  <div class="statusbar">
    {#if undo}
      <span role="status">{undo.label}</span><button onclick={()=>{if(undo)onchange({[undo.group]:undo.previous});undo=undefined;editor=undefined}}><Icon name="undo" size={13}/>Undo</button>
    {:else}<span>{query.trim()?items.length+' of '+total:items.length} {snippet?(total===1?'snippet':'snippets'):(total===1?'spelling':'spellings')}</span>{/if}
    {#if !snippet && changed}<button class="restore" onclick={()=>{editor=undefined;restoring=true}}>Restore built-ins</button>{/if}
  </div>
  <div class="try">
    <label>Try a phrase<input id="try-spelling" maxlength="400" placeholder={snippet?'Type a spoken shortcut':'Type “check 11 labs”'} bind:value={sample}/></label>
    {#if sample.trim()}<div class="result" aria-live="polite">{result}</div>{/if}
    <small>{prefs.voice_cleanup_style==='Raw'?'Raw skips all corrections. Choose another style to apply your dictionary.':'Local preview without screen context or AI. Personal entries take priority.'}</small>
  </div>
</section>

<style>
  .toolbar,.find,.pair,.actions,.entry,.statusbar{display:flex;align-items:center;gap:10px}
  .toolbar{padding:14px 16px;flex-wrap:wrap}
  .find{flex:1;min-width:130px;position:relative;color:var(--text-2)}
  .find :global(svg){position:absolute;left:10px;pointer-events:none}
  .find input{width:100%;padding-left:31px!important;font-size:13px;color:var(--text)}
  .pair{align-items:start;padding:14px 17px 0}
  form,.actions,.try{background:var(--bg-well)}
  label{display:grid;gap:6px;flex:1;min-width:0;color:var(--text-2);font-size:12px}
  label+label{flex:1.5}
  label input,textarea{font-size:13.5px!important}
  .actions{padding:12px 17px;font-size:13px;justify-content:flex-end}
  .actions small{margin:0 auto 0 0}
  [role=alert]{color:var(--danger)}
  textarea{resize:vertical}
  .columns,.entry-text{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1.4fr) 114px;gap:10px;align-items:center}
  .columns{min-height:39px;padding:4px 45px 4px 18px;color:var(--text-2);font-size:12px;font-weight:540;border-block:1px solid var(--border);background:rgb(255 255 255 / .018)}
  .columns select{min-width:100px;min-height:27px;gap:6px;white-space:nowrap;padding:2px 7px;font-size:12px;border:1px solid var(--border);box-shadow:var(--bevel-top);background:var(--bg-raised);justify-self:end}
  .columns select:hover{background:var(--bg-pressed)}
  /* Room for a dictionary of a thousand entries, without the list taking the page on a short window. */
  .list{max-height:clamp(218px,40vh,440px);scrollbar-color:var(--border-strong) transparent;overflow-y:auto;overscroll-behavior:contain;scrollbar-gutter:stable;scrollbar-width:thin}
  .entry{gap:0;margin:0 5px;border-radius:var(--c-sm)}
  .entry+.entry{border-top:1px solid var(--border-subtle)}
  .entry:hover,.entry:focus-within{background:var(--rail-row-selected)}
  .entry.active{background:var(--live-wash)}
  .entry-text{flex:1;text-align:left;min-width:0;padding:10px 6px 10px 13px;font-size:13px;line-height:1.55;color:var(--text-2);overflow-wrap:anywhere;white-space:pre-wrap}
  .entry-text:hover:not(:disabled){background:none}
  .entry-text strong{font-weight:550;color:var(--text);max-height:4.65em;overflow:hidden}
  .entry-text .source{font-size:11.5px;text-align:right;color:var(--text-2)}
  .trash{width:29px;height:29px;color:var(--text-3)}
  .trash:hover:not(:disabled){color:var(--danger)}
  .statusbar,.empty{padding:9px 18px;font-size:12px;color:var(--text-2);border-top:1px solid var(--border);min-height:39px}
  .empty{padding:24px 18px;text-align:center;border:0}
  .statusbar button{color:var(--live-pale);gap:5px}
  .restore{margin-left:auto}
  .try{border-top:1px solid var(--border);padding:14px 18px}
  .try label{display:flex;align-items:center;gap:12px;font-size:13px;font-weight:520;color:var(--text)}
  .try input{flex:1}
  .try small{font-size:12px;margin-top:8px}
  .result{white-space:pre-wrap;overflow-wrap:anywhere;user-select:text;color:var(--live-pale);margin-top:10px;max-height:140px;overflow:auto}
</style>
