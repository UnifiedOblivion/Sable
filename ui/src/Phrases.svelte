<script lang="ts">
  import {onMount,tick} from 'svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import BuiltInWords from './BuiltInWords.svelte'
  import {web,send,type Incoming,type Prefs,type Phrase,type WordGroup} from './shell'
  let {prefs,onchange,found,groups}: {prefs:Prefs;onchange:(patch:Partial<Prefs>)=>void;found:string;groups:WordGroup[]}=$props()
  type Group='dictionary'|'built_in_words'|'snippets'
  type Editor={group:Group; index:number; spoken:string; written:string}
  let group=$state<'words'|'snippets'>('words')
  let query=$state('')
  let editor=$state<Editor>()
  let field=$state<HTMLInputElement>()
  let search=$state<HTMLInputElement>()
  let undo=$state<{group:Group;previous:Phrase[];label:string}>()
  const norm=(s:string)=>s.trim().replace(/\s+/g,' ').toLowerCase()
  const bytes=(s:string)=>new TextEncoder().encode(s.trim()).length
  const snippet=$derived(group==='snippets')
  const personal=$derived(snippet?'snippets':'dictionary')
  const items=$derived(prefs[personal].map((item,index)=>({item,index})).filter(({item})=>
    !query.trim() || [item.spoken,item.written].some(s=>norm(s).includes(norm(query)))))
  const error=$derived.by(()=>{
    if (!editor) return ''
    const {group:g,index,spoken,written}=editor
    const check:Group[]=g==='built_in_words'?[g]:['dictionary','snippets']
    if(check.some(k=>prefs[k].some((v,i)=>(k!==g||index!==i)&&norm(v.spoken)===norm(spoken))))return 'This phrase is already in use.'
    if(bytes(spoken)>120 || bytes(written)>4096)return 'Shorten the phrase or its replacement.'
    if(prefs[g].length>=(g==='built_in_words'?1024:256) && index<0)return 'This list is full.'
    return ''
  })
  async function edit(g:Group,index=-1){
    editor={group:g,index,spoken:prefs[g][index]?.spoken??query.trim(),written:prefs[g][index]?.written??''}
    await tick()
    field?.focus()
    field?.scrollIntoView({block:'nearest'})
  }
  function update(g:Group,next:Phrase[],label:string){
    undo={group:g,previous:prefs[g],label}
    onchange({[g]:next})
    editor=undefined
  }
  function save(){
    if(!editor || error || !editor.spoken.trim() || !editor.written.trim())return
    const {group:g,index,spoken,written}=editor
    const next=[...prefs[g]]
    const entry={spoken:spoken.trim().replace(/\s+/g,' '),written:written.trim()}
    if(index<0)next.unshift(entry)
    else next[index]=entry
    query=g==='built_in_words'?entry.written:''
    update(g,next,index<0?'Added':'Saved')
  }
  let sample=$state('')
  let sampleStyle=$state<Prefs['voice_cleanup_style']|''>('')
  const previewStyle=$derived(sampleStyle || prefs.voice_cleanup_style)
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
    const style=previewStyle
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
    <Segmented label="Phrase type" value={group} options={[{value:'words',label:'Words · '+prefs.dictionary.length},{value:'snippets',label:'Snippets · '+prefs.snippets.length}]}
      onchange={v=>{group=v;query='';editor=undefined}}/>
    <div class="find">
      <Icon name="search" size={15}/>
      <input type="search" aria-label="Search words and replacements" placeholder={snippet?'Find a snippet':'Find a word'} bind:this={search} bind:value={query} spellcheck="false"/>
      {#if query}<button aria-label="Clear search" onclick={()=>{query='';search?.focus()}}><Icon name="close" size={14}/></button>{/if}
    </div>
    <button class="add" onclick={()=>edit(personal)}><Icon name="plus" size={14}/>{snippet?'Add snippet':'Add word'}</button>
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
        {:else if editor.group==='built_in_words'}<small>Changes apply to this spoken form only.</small>
        {:else if prefs.built_in_words.some(v=>norm(v.spoken)===norm(editor?.spoken??''))}<small>Your phrase takes priority.</small>{/if}
        <button type="button" onclick={()=>editor=undefined}>Cancel</button>
        <button class="add" disabled={!!error || !editor.spoken.trim() || !editor.written.trim()}>Save</button>
      </div>
    </form>
  {/if}
  {#if items.length}
    <div class="columns">
      <span>When I say</span><span>Write</span>
      <span>{snippet?'Your snippets':'Your words'} · {items.length}</span>
    </div>
    <div class="list">
      {#each items as {item,index}}
        <div class="entry" class:active={editor?.group===personal && editor.index===index}>
          <button class="entry-text" aria-label={'Edit '+item.spoken+', written as '+item.written} title={'Edit “'+item.spoken+'”'} onclick={()=>edit(personal,index)}>
            <span>{item.spoken}</span><strong title={item.written}>{item.written}</strong>
          </button>
          <button class="trash" title="Remove" aria-label={'Remove '+item.spoken} onclick={()=>update(personal,prefs[personal].filter((_,i)=>index!==i),'Removed')}><Icon name="trash" size={14}/></button>
        </div>
      {/each}
    </div>
  {:else if !editor && (snippet || !query.trim())}
    <div class="empty">{query.trim()?'No matching snippets.':snippet?'Add a spoken shortcut for text you use often.':'Add a word to teach Sable how to spell a name or phrase.'}</div>
  {/if}
  {#if undo && (undo.group==='snippets')===snippet}
    <div class="statusbar">
      <span role="status">{undo.label}</span><button onclick={()=>{if(undo)onchange({[undo.group]:undo.previous});undo=undefined;editor=undefined}}><Icon name="undo" size={13}/>Undo</button>
    </div>
  {/if}
  {#if !snippet}
    <BuiltInWords {prefs} {groups} {query} editing={!!editor}
      edit={index=>edit('built_in_words',index)}
      update={(words,label)=>update('built_in_words',words,label)}/>
  {/if}
  <div class="try">
    <label>Try a phrase<input id="try-spelling" maxlength="400" placeholder={snippet?'Type a spoken shortcut':'Type “check 11 labs”'} bind:value={sample}/></label>
    {#if sample.trim()}
      <div class="result" aria-live="polite">{result}</div>
      <label class="preview-style">Preview only
        <select aria-label="Preview writing style" bind:value={sampleStyle}>
          <option value="">Current style</option>
          {#each ['Clean','Code','ConciseCode','Email','Casual','Concise','Formal','Notes','Raw'] as value}
            <option {value}>{value==='Clean'?'Default':value==='Code'?'Coding':value==='ConciseCode'?'Concise coding':value}</option>
          {/each}
        </select>
      </label>
    {/if}
    <small>{previewStyle==='Raw'?'Raw skips all corrections. Choose another style to apply your dictionary.':'Local preview without screen context or AI. Personal entries take priority.'}</small>
  </div>
</section>

<style>
  section{container-type:inline-size}
  .toolbar,.find,.pair,.actions,.entry,.statusbar{display:flex;align-items:center;gap:10px}
  .toolbar{padding:14px 16px;flex-wrap:wrap}
  .find{flex:1;min-width:140px;position:relative;color:var(--text-2)}
  .find > :global(svg){position:absolute;left:10px;pointer-events:none}
  .find input{width:100%;padding-inline:31px!important;font-size:13px;color:var(--text)}
  .find button{position:absolute;right:5px;width:25px;height:25px}
  .pair{align-items:start;padding:14px 17px 0}
  form,.actions,.try{background:var(--bg-well)}
  label{display:grid;gap:6px;flex:1;min-width:0;color:var(--text-2);font-size:12px}
  label+label{flex:1.5}
  label input,textarea{font-size:13.5px!important}
  .actions{padding:12px 17px;font-size:13px;justify-content:flex-end}
  .actions small{margin:0 auto 0 0}
  [role=alert]{color:var(--danger)}
  textarea{resize:vertical}
  .columns,.entry-text{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1.4fr);gap:10px;align-items:center}
  .columns span:last-child{grid-area:1/2;justify-self:end}
  .columns{min-height:39px;padding:4px 45px 4px 18px;color:var(--text-2);font-size:12px;font-weight:540;border-block:1px solid var(--border);background:rgb(255 255 255 / .018)}
  .columns span:nth-child(2){grid-area:1/2}
  .list{max-height:clamp(218px,calc(var(--vh) * 40),440px);scrollbar-color:var(--border-strong) transparent;overflow-y:auto;overscroll-behavior:contain;scrollbar-gutter:stable;scrollbar-width:thin}
  .entry{gap:0;margin:0 5px;border-radius:var(--c-sm)}
  .entry+.entry{border-top:1px solid var(--border-subtle)}
  .entry:hover,.entry:focus-within{background:var(--rail-row-selected)}
  .entry.active{background:var(--live-wash)}
  .entry-text{flex:1;text-align:left;min-width:0;padding:10px 6px 10px 13px;font-size:13px;line-height:1.55;color:var(--text-2);overflow-wrap:anywhere;white-space:pre-wrap}
  .entry-text:hover:not(:disabled){background:none}
  .entry-text strong{font-weight:550;color:var(--text);max-height:4.65em;overflow:hidden}
  .trash{width:29px;height:29px;color:var(--text-3)}
  .trash:hover:not(:disabled){color:var(--danger)}
  .statusbar,.empty{padding:9px 18px;font-size:12px;color:var(--text-2);border-top:1px solid var(--border);min-height:39px}
  .statusbar span{white-space:nowrap;text-overflow:ellipsis;overflow:hidden}
  .empty{padding:17px 18px;text-align:center}
  .statusbar button{color:var(--live-pale);gap:5px}
  .try{border-top:1px solid var(--border);padding:14px 18px}
  .try label{display:flex;align-items:center;gap:12px;font-size:13px;font-weight:520;color:var(--text)}
  .try input{flex:1}
  .try .preview-style{font-size:12px;color:var(--text-2);margin-top:10px}
  .preview-style select{font:inherit;color:var(--text);background:var(--ground-light);border:1px solid var(--border-control);border-radius:var(--c-sm);padding:5px 9px}
  .try small{font-size:12px;margin-top:8px}
  .result{white-space:pre-wrap;overflow-wrap:anywhere;user-select:text;color:var(--live-pale);margin-top:10px;max-height:140px;overflow:auto}
  @container(max-width:490px){
    .toolbar{justify-content:space-between}
    .find{order:1;flex-basis:100%}
    .actions{flex-wrap:wrap}
    .actions small{width:100%}
  }
  @container(max-width:375px){
    .columns span:last-child{display:none}
  }
</style>
