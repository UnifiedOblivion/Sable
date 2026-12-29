<script lang="ts">
  import {onDestroy,untrack} from 'svelte'
  import Cleanup from './Cleanup.svelte'
  import Icon from './Icon.svelte'
  import Optic from './Optic.svelte'
  import {send,type Prefs} from './shell'
  import Switch from './Switch.svelte'
  let {active,prefs,onchange,found,fallback,apps,icons,suggestions}: {active:boolean;prefs:Prefs;onchange:(p:Partial<Prefs>)=>void;found:string;fallback:boolean;apps:Record<string,string>;icons:Record<string,string>;suggestions:Record<string,Prefs['voice_cleanup_style']>}=$props()
  type Style = Prefs['voice_cleanup_style']
  /** Where an app can be sent: a style, the main style, or back to what Sable would choose. */
  type Dest = Style|'Auto'|'Reset'
  /** The shell keeps at most this many assignments, and this many apps held to the main style. */
  const LIMIT=256
  const styles: {value:Style;label:string;icon:string;hint:string;example:string}[]=[
    {value:'Clean',label:'Default',icon:'wave',hint:'Remove filler, false starts and repeated points while keeping your phrasing.',example:'Let’s check the ElevenLabs update before Friday.'},
    {value:'Code',label:'Coding',icon:'code',hint:'Keep paths, identifiers and symbols intact.',example:'Run npm test before changing src/lib.rs.'},
    {value:'ConciseCode',label:'Concise coding',icon:'code',hint:'Lead with the request. Keep conditions, names, paths and flags.',example:'Check parseRow in src/table.ts before merging.'},
    {value:'Email',label:'Email',icon:'mail',hint:'Break greetings, body and sign-offs into paragraphs.',example:'Hi Jo,\n\nCould you review the update by Friday?'},
    {value:'Casual',label:'Casual',icon:'chat',hint:'Keep contractions and skip the last period in short chats.',example:'Looks good, let’s check on Friday'},
    {value:'Concise',label:'Concise',icon:'concise',hint:'Trim repetition and focus on the request.',example:'Check the update by Friday.'},
    {value:'Formal',label:'Formal',icon:'nib',hint:'Write complete sentences in a professional tone.',example:'Please review the update before Friday.'},
    {value:'Notes',label:'Notes',icon:'notes',hint:'Organize separate thoughts into bullets.',example:'• Check the update.\n• Follow up on Friday.'},
    {value:'Raw',label:'Raw',icon:'mic',hint:'Skip cleanup, screen corrections, dictionary and snippets.',example:'um let’s let’s check the update before Friday'}
  ]
  /** The name the shell files a style's instructions under: `CleanupStyle::label`. */
  const keyOf=(v:Style)=>styles.find(s=>s.value===v)?.label??v
  const selected=$derived(styles.find(s=>s.value===prefs.voice_cleanup_style) ?? styles[0])
  const assisted=$derived(prefs.voice_mode==='Cloud'||prefs.local_llm_mode==='LocalServer')
  const key=$derived(keyOf(selected.value))
  const saved=$derived(prefs.style_instructions[key]??'')

  // What the field holds while it differs from what is saved. Saving waits for the field to lose
  // focus, so the shell's reply never rewrites text under the caret.
  let typed=$state<string|null>(null)
  let unfolded=$state(false)
  let area=$state<HTMLTextAreaElement>()
  let last={key:'',saved:''}
  $effect(()=>{last={key,saved}})
  // Each style opens with its own text, unfolded when it has some.
  $effect(()=>{void key;typed=null;unfolded=untrack(()=>!!saved)})
  const length=$derived((typed??saved).length)
  function saveInstruction(text:string,to=key){
    typed=null
    const value=text.trim()
    if(value===(prefs.style_instructions[to]??''))return
    const next={...prefs.style_instructions}
    if(value)next[to]=value
    else delete next[to]
    onchange({style_instructions:next})
  }
  function clearInstruction(){
    if(area)area.value=''
    saveInstruction('')
    area?.focus()
  }
  /** Arrow keys walk the grid of styles: across a row, and up or down a column. */
  function styleKey(e:KeyboardEvent){
    if(e.altKey||e.ctrlKey||e.metaKey||!(e.currentTarget instanceof HTMLElement))return
    const list=Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('[role=radio]'))
    const i=list.findIndex(b=>b===e.target),n=list.length
    if(i<0)return
    const cols=list.filter(b=>b.offsetTop===list[0].offsetTop).length
    const to=e.key==='ArrowRight'?(i+1)%n:e.key==='ArrowLeft'?(i+n-1)%n
      :e.key==='ArrowDown'?(i+cols)%n:e.key==='ArrowUp'?(i+n-cols)%n
      :e.key==='Home'?0:e.key==='End'?n-1:-1
    if(to<0)return
    e.preventDefault()
    list[to].focus()
    list[to].click()
  }

  let app=$state('')
  let style=$state<Style>('Code')
  let only=$state('')
  let extra=$state(0)
  // The app being dragged. `lifted` is set at once; `drag` follows a frame later, because
  // Chromium ends a drag whose source is restyled inside dragstart.
  let drag=$state('')
  let over=$state('')
  let lifted=''
  let browse=$state<HTMLInputElement>()
  let search=$state<HTMLInputElement>()
  let note=$state<{text:string;undo?:{rules:Prefs['app_writing_styles'];defaults:string[];applied:string}}>()
  let timer=0
  /** A name, an executable or a pasted path, as the stem the shell matches. */
  const stem=(v:string)=>v.trim().replace(/^"|"$/g,'').split(/[\\/]/).pop()?.trim().toLowerCase().replace(/\.exe$/,'')??''
  const rules=$derived(prefs.app_writing_styles)
  const defaults=$derived(prefs.default_style_apps)
  const query=$derived(stem(app))
  const manual=$derived(new Map(rules.map(r=>[r.app,r.style])))
  const known=$derived([...new Set([...Object.keys(apps),...manual.keys(),...defaults])].sort((a,b)=>name(a).localeCompare(name(b))))
  // The desktop and command-line clients sometimes share an executable.
  const aliases:Record<string,string>={claude:'claude code',chatgpt:'openai chatgpt',codex:'openai codex',t3code:'t3 code','t3 code (nightly)':'t3code nightly'}
  const match=$derived(query?known.filter(k=>k.includes(query)||name(k).toLowerCase().includes(query)||aliases[k]?.includes(query)):[])
  const visible=$derived(query?match.slice(0,32):known)
  const buckets=$derived([{value:'Auto' as const,label:'Main style',icon:'star'},...styles]
    .map(s=>({value:s.value,label:s.label,icon:s.icon,keys:visible.filter(k=>assignment(k)===s.value)})))
  // Keep the apps with a specific style first. Unclassified executables
  // remain discoverable in Main style without mounting hundreds of rows.
  const shown=$derived([...buckets.slice(1),buckets[0]].filter(b=>b.keys.length&&(!only||b.value===only))
    .map(b=>{
      const limit=b.value==='Auto'&&!query?(only?32:8)+extra:b.keys.length
      const all=b.value==='Auto'&&!query?[...b.keys.filter(chosen),...b.keys.filter(k=>!chosen(k))]:b.keys
      return {...b,keys:all.slice(0,limit),total:all.length}
    }))
  const available=$derived(query.length>0&&query.length<=96&&!query.includes('..')&&!/[\\/:*?"<>|]/.test(query))
  // Offer a name the list does not hold: when nothing matches, or when what was typed is plainly a file.
  const offer=$derived(!!query&&!known.includes(query)&&(!match.length||/[\\/]|\.exe"?\s*$/i.test(app)))
  const count=$derived(query
    ? match.length>32?'First 32 of '+match.length+' matches':visible.length+(visible.length===1?' match':' matches')
    : visible.length+(visible.length===1?' app':' apps'))
  // Ask for missing icons after a search settles. Only list changes restart the debounce.
  const stems=$derived(shown.flatMap(b=>b.keys).filter(k=>Object.hasOwn(apps,k)).join('|'))
  $effect(()=>{
    // Keep drafts when another chapter opens, but stop requesting shell icons.
    if(!active)return
    const current=stems.split('|')
    const missing=untrack(()=>current.filter(k=>k&&!icons['writer:'+k]))
    if(!missing.length)return
    const id=setTimeout(()=>send('writing_icons',{stems:missing.slice(0,512)}),180)
    return ()=>clearTimeout(id)
  })
  onDestroy(()=>{
    clearTimeout(timer)
    // Leaving the page with the field in focus must not drop what was typed.
    const text=untrack(()=>typed)
    if(text!==null&&text.trim()!==last.saved)saveInstruction(text,last.key)
  })
  function name(k:string){return apps[k] || k+'.exe'}
  function suggestion(k:string):Style|undefined{
    return prefs.concise_coding&&suggestions[k]==='Code'?'ConciseCode':suggestions[k]
  }
  function assignment(k:string):Style|'Auto'{
    return manual.get(k)??(prefs.automatic_styles&&!defaults.includes(k)?suggestion(k):undefined)??'Auto'
  }
  function chosen(k:string){return manual.has(k)||defaults.includes(k)}
  function tell(next:typeof note){
    note=next
    clearTimeout(timer)
    timer=window.setTimeout(()=>note=undefined,9000)
  }
  function assign(k:string,dest:Dest){
    if(!k||(dest!=='Reset'&&dest===assignment(k)&&!offer))return
    const next=rules.filter(r=>r.app!==k)
    const follow=defaults.filter(a=>a!==k)
    // Only an app Sable would style on its own needs holding to the main style.
    if(dest==='Auto'){if(suggestions[k])follow.push(k)}
    else if(dest!=='Reset')next.push({app:k,style:dest})
    if(next.length>LIMIT||follow.length>LIMIT){tell({text:'The list holds '+LIMIT+' apps. Reset one to add another.'});return}
    const undo={rules:$state.snapshot(rules),defaults:$state.snapshot(defaults),applied:JSON.stringify([next,follow])}
    const title=name(k)
    onchange({app_writing_styles:next,default_style_apps:follow})
    tell({undo,text:dest==='Reset'?title+' is back to '+(assignment(k)==='Auto'?'your main style.':'its automatic style.')
      :dest==='Auto'?title+' follows your main style.':title+' now uses '+styles.find(s=>s.value===dest)?.label+'.'})
    app=''
  }
  function revert(){
    if(note?.undo){
      if(note.undo.applied!==JSON.stringify([rules,defaults])){tell({text:'Assignments have changed since that move.'});return}
      onchange({app_writing_styles:note.undo.rules,default_style_apps:note.undo.defaults})
    }
    clearTimeout(timer)
    note=undefined
  }
  function choose(v:string){
    app=v
    only='';extra=0
    style=suggestion(stem(v))??prefs.voice_cleanup_style
  }
  function findKey(e:KeyboardEvent){
    if(e.key==='Escape'&&app){e.preventDefault();app=''}
    else if(e.key==='Enter'&&offer&&available&&rules.length<LIMIT)assign(query,style)
  }
  function picked(){
    const file=browse?.files?.[0]
    if(file)choose(file.name)
    if(browse)browse.value=''
    search?.focus()
  }
  function lift(e:DragEvent,k:string){
    lifted=k
    if(e.dataTransfer){e.dataTransfer.setData('text/plain',k);e.dataTransfer.effectAllowed='move'}
    requestAnimationFrame(()=>{if(lifted===k)drag=k})
  }
  function settle(){lifted='';drag='';over=''}
  function hover(e:DragEvent,dest:string){
    if(!lifted)return
    e.preventDefault()
    if(e.dataTransfer)e.dataTransfer.dropEffect='move'
    over=dest
  }
  function leave(e:DragEvent){
    if(!(e.currentTarget instanceof Node)||!(e.relatedTarget instanceof Node)||!e.currentTarget.contains(e.relatedTarget))over=''
  }
  function drop(e:DragEvent,dest:Dest){
    e.preventDefault()
    const k=lifted
    settle()
    assign(k,dest)
  }
</script>

<h2>Writing style<span>Your main style · Dictation only</span></h2>
<section id="s-voice_cleanup_style" class:found={found==='voice_cleanup_style'}>
  <div class="styles" role="radiogroup" tabindex="-1" aria-label="Main dictation style" onkeydown={styleKey}>
    {#each styles as item}
      {@const custom=!!prefs.style_instructions[keyOf(item.value)]}
      <button role="radio" aria-checked={selected===item} tabindex={selected===item?0:-1}
        title={item.hint+(custom?' Has your instructions.':'')} onclick={()=>onchange({voice_cleanup_style:item.value})}>
        <Icon name={item.icon} size={16}/><span>{item.label}</span>{#if custom}<i title="Custom instructions"><Icon name="nib" size={12}/></i>{/if}
      </button>
    {/each}
  </div>
  <div class="example">
    <div class="heading"><Optic name="quill" size={20}/>Example<span>{assisted&&selected.value!=='Raw'&&(selected.value!=='Clean'||saved||(prefs.voice_polish&&prefs.voice_mode==='Cloud')||prefs.voice_mode!=='Cloud')?(prefs.voice_mode==='Cloud'?'Cloud cleanup':'Local model'):selected.value==='Raw'?'As transcribed':'On-device cleanup'}</span></div>
    {#key selected.value}
      <div class="copy" class:animate={!prefs.reduced_motion} class:mono={selected.value==='Code'||selected.value==='ConciseCode'}>{selected.example}</div>
    {/key}
    <small>{selected.hint}</small>
    {#if fallback}<small>Windows Offline is handling transcription.</small>{/if}
  </div>
  {#if selected.value==='Clean'}
    <div class="row" id="s-voice_polish" class:found={found==='voice_polish'} class:off={prefs.voice_mode!=='Cloud'} inert={prefs.voice_mode!=='Cloud'}>
      <div>Polish with the cleanup model<small>{prefs.voice_mode!=='Cloud'?'Cloud mode only. A local language model already cleans Default on this PC.'
        :prefs.voice_polish?'Rephrase tangled sentences and merge repeated points. Short replies use local cleanup. Usage charges apply.'
        :'On-device cleanup removes filler sounds, repeated phrases and common false starts.'}</small></div>
      <Switch label="Polish with the cleanup model" checked={prefs.voice_polish} onchange={v=>onchange({voice_polish:v})}/>
    </div>
  {/if}
  {#if selected.value!=='Raw'}
    <details class="tuning" id="s-style_instructions" class:found={found==='style_instructions'} bind:open={unfolded}>
      <summary>Instructions for {selected.label}<span>{saved?'Customized':'Optional'}</span><Icon name="down" size={15}/></summary>
      <div class="directions">
        {#key key}
          <textarea bind:this={area} rows="3" maxlength="1200" aria-label={'Instructions for '+selected.label} aria-describedby="style-note"
            placeholder="Keep project names unchanged. Use short paragraphs and spell dates in full." value={saved}
            oninput={e=>typed=e.currentTarget.value} onchange={e=>saveInstruction(e.currentTarget.value)}></textarea>
        {/key}
        <div class="foot">
          <small id="style-note" class:warn={!assisted}>{!assisted?'Instructions need cloud cleanup or a local language model. Until then '+selected.label+' uses on-device cleanup.'
            :prefs.voice_mode==='Cloud'?'Sent with your draft to the cleanup model whenever '+selected.label+' runs. Usage charges apply.'
            :'Applied by your local language model whenever '+selected.label+' runs.'}</small>
          <output>{length} / 1200</output>
          <button class="add" disabled={!saved&&!typed} onclick={clearInstruction}>Reset</button>
        </div>
      </div>
    </details>
  {/if}
</section>
<Cleanup raw={selected.value==='Raw'}/>
<h2>Styles by app<span>{count}</span></h2>
<section class="byapp" id="s-app_styles" class:found={found==='app_styles'}>
  <div class="row" id="s-automatic_styles" class:found={found==='automatic_styles'}>
    <div>Automatic styles<small>{prefs.automatic_styles?'Work chats use Concise and mail apps use Email.':'Automatic matches are paused.'} Unassigned apps use {selected.label}. Your choices take priority.</small></div>
    <Switch label="Automatic styles" checked={prefs.automatic_styles} onchange={v=>onchange({automatic_styles:v})}/>
  </div>
  <div class="row" id="s-concise_coding" class:found={found==='concise_coding'} class:off={!prefs.automatic_styles} inert={!prefs.automatic_styles}>
    <div>Use Concise coding in coding apps<small>Switch editors, terminals and coding agents from Coding to Concise coding. Your app assignments stay the same.</small></div>
    <Switch label="Use Concise coding in coding apps" checked={prefs.concise_coding} onchange={v=>onchange({concise_coding:v})}/>
  </div>
  <div class="findApp">
    <div class="find">
      <Icon name="search" size={15}/>
      <input bind:this={search} type="search" autocomplete="off" spellcheck="false" aria-label="Find an app by name, executable or full path"
        placeholder="Find an app by name, .exe or full path" value={app} oninput={e=>choose(e.currentTarget.value)} onkeydown={findKey}/>
      {#if app}<button aria-label="Clear" onclick={()=>{app='';search?.focus()}}><Icon name="close" size={12}/></button>{/if}
    </div>
    <input hidden type="file" accept=".exe" tabindex="-1" aria-hidden="true" bind:this={browse} onchange={picked}/>
    <button class="add" onclick={()=>browse?.click()}><Icon name="folder" size={14}/>Browse…</button>
  </div>
  {#if offer}
    <div class="manual">
      <small>{available?'Sable doesn’t list '+query+'.exe. Add it to use a style whenever you dictate into it.':'Enter an executable name, such as notes.exe.'}</small>
      <select aria-label="Style for the new app" bind:value={style}>{#each styles as s}<option value={s.value}>{s.label}</option>{/each}</select>
      <button class="add" disabled={!available||rules.length>=LIMIT} onclick={()=>assign(query,style)}><Icon name="plus" size={13}/>Add app</button>
    </div>
  {/if}
  <div class="targets" class:dragging={!!drag}>
    <div class="chips" role="group" aria-label="Styles. Choose one to show its apps, or drop an app on it.">
      {#each buckets as b (b.value)}
        <button class:over={over===b.value} aria-pressed={only===b.value}
          title={b.value==='Auto'?'Apps that use your main style, '+selected.label:'Apps that use '+b.label}
          onclick={()=>{only=only===b.value?'':b.value;extra=0}}
          ondragover={e=>hover(e,b.value)} ondragleave={leave} ondrop={e=>drop(e,b.value)}>
          <Icon name={b.icon} size={13}/>{b.label}<b>{b.keys.length}</b>
        </button>
      {/each}
    </div>
    <div class="guide" role="status">
      {#if note}<span>{note.text}</span>{#if note.undo}<button onclick={revert}><Icon name="undo" size={13}/>Undo</button>{/if}
      {:else}<span>Drag an app onto a style, or use its menu. A style applies to every app with that executable name.</span>{/if}
    </div>
  </div>
  {#each shown as bucket (bucket.value)}
    <div class="bucket" class:over={over===bucket.value} role="group" aria-label={bucket.label}
      ondragover={e=>hover(e,bucket.value)} ondragleave={leave} ondrop={e=>drop(e,bucket.value)}>
      <div class="shelf"><Icon name={bucket.icon} size={14}/>{bucket.label}{#if bucket.value==='Auto'}<span>{selected.label}</span>{/if}<b>{bucket.total}</b></div>
      {#each bucket.keys as k (k)}
        {@const mine=chosen(k)}
        <div class="client" class:lifting={drag===k} role="group" aria-label={name(k)} draggable="true"
          ondragstart={e=>lift(e,k)} ondragend={settle}>
          <svg class="grip" viewBox="0 0 8 14" width="8" height="14" aria-hidden="true">
            {#each [2,7,12] as y}<circle cx="2" cy={y} r="1.1"/><circle cx="6" cy={y} r="1.1"/>{/each}
          </svg>
          {#if icons['writer:'+k]}<img alt="" draggable="false" src={icons['writer:'+k]}/>{:else}<span class="initial" aria-hidden="true">{name(k)[0].toUpperCase()}</span>{/if}
          <div class="who"><span>{name(k)}</span><small>{k}.exe{mine?' · Your choice':assignment(k)==='Auto'?'':' · Automatic'}</small></div>
          <select value={assignment(k)} aria-label={'Writing style in '+name(k)} onchange={e=>{const menu=e.currentTarget;assign(k,menu.value as Dest);menu.value=assignment(k)}}>
            <option value="Auto">Main style · {selected.label}</option>
            {#each styles as s}<option value={s.value}>{s.label}</option>{/each}
          </select>
          <button class="reset" title={suggestions[k]&&prefs.automatic_styles?'Reset to automatic':'Reset to main style'} disabled={!mine} aria-label={'Reset '+name(k)} onclick={()=>assign(k,'Reset')}><Icon name="close" size={13}/></button>
        </div>
      {/each}
      {#if bucket.keys.length<bucket.total}
        <button class="more" onclick={()=>extra+=32}>Show {Math.min(32,bucket.total-bucket.keys.length)} more apps<Icon name="down" size={13}/></button>
      {/if}
    </div>
  {:else}
    <div class="empty">
      {#if query}{offer?'No app in the list matches. Add it by name above.':'No app matches “'+app.trim()+'”.'}
      {:else if only}No app uses {buckets.find(b=>b.value===only)?.label} yet. Drag one onto the style, or choose it from an app’s menu.
      {:else}Apps you assign appear here. Find one by name, paste its path, or browse for its .exe.{/if}
    </div>
  {/each}
</section>
<style>
  .styles{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:4px;padding:10px}
  .styles button{position:relative;min-height:36px;min-width:0;padding:0 10px;font-size:13px;font-weight:500;color:var(--text-2);border-radius:var(--c-md)}
  .styles button span{min-width:0;white-space:normal;text-wrap:balance}
  .styles [aria-checked=true]{color:var(--live-pale);background:var(--live-wash);box-shadow:inset 0 0 0 1px rgb(var(--live-rgb)/.32),var(--bevel-top)}
  /* A style that carries its own instructions. */
  .styles i{position:absolute;top:4px;right:5px;display:flex;color:var(--live-2)}
  .example{padding:14px 18px 16px;background:linear-gradient(110deg,rgb(var(--live-rgb)/.048),transparent 65%),var(--bg-well);border-top:1px solid var(--border)}
  .heading{display:flex;align-items:center;gap:8px;font-size:12px;font-weight:530;color:var(--text-2)}
  .heading span{margin-left:auto;font-size:11.5px}
  .copy{margin:10px 0 6px;font-size:16px;letter-spacing:-.015em;line-height:1.45;white-space:pre-line;overflow-wrap:anywhere;user-select:text}
  .mono{font:14px/1.6 var(--face-mono)}
  .animate{animation:place .21s var(--ease-out)}
  @keyframes place{from{opacity:.25;transform:translateY(4px)}}
  .directions{padding:0 16px 14px}
  /* The sheet's own rule in app.css draws the field. */
  .directions textarea{display:block;width:100%;resize:vertical}
  .foot{display:flex;align-items:center;gap:12px;margin-top:9px}
  .foot small{flex:1;min-width:0;margin:0}
  .foot output{flex:none;min-width:0;color:var(--text-3)}
  .foot .add{flex:none}
  /* Amber fails on the light sheet, so the caution is carried by the ink. */
  .warn{color:var(--text)}

  .byapp{overflow:clip}
  .findApp,.manual{display:flex;align-items:center;gap:10px;padding:12px 16px;border-top:1px solid var(--border)}
  .find{position:relative;display:flex;align-items:center;flex:1;min-width:0;color:var(--text-2)}
  .find>:global(svg){position:absolute;left:10px;pointer-events:none}
  .find input{width:100%;min-height:32px;padding:6px 30px 6px 32px;font-size:13px;color:var(--text);caret-color:var(--live);user-select:text;
    background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--c-md);box-shadow:var(--recess);transition:border-color .16s,box-shadow .16s}
  .find input:focus-visible{outline:2px solid var(--focus-ring);outline-offset:-1px}
  .find button{position:absolute;right:4px;width:24px;height:24px;border-radius:var(--c-xs);background:var(--rail-row-selected)}
  input[hidden]{display:none!important}
  .findApp>.add,.manual>.add{flex:none}
  .manual{flex-wrap:wrap;background:var(--bg-well)}
  .manual small{flex:1 1 220px;min-width:0;margin:0;overflow-wrap:anywhere}

  /* The styles stay in reach while the list scrolls, so a drag always has somewhere to land. */
  .targets{position:sticky;top:46px;z-index:1;display:grid;gap:8px;padding:10px 16px;background:var(--panel);border-block:1px solid var(--border)}
  .targets b,.shelf b{font:500 11px var(--face-mono);color:var(--text-2)}
  .more{margin:4px auto;padding:6px 12px;gap:6px;color:var(--live-pale);font-size:12px}
  .targets .chips{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(154px,100%),1fr))}
  .targets .chips button{justify-content:flex-start;min-width:0}
  .targets .chips button b{margin-left:auto}
  .targets .chips button{transition:background-color .15s,border-color .15s,color .15s}
  .dragging .chips button{color:var(--text);border-style:dashed;border-color:var(--border-strong)}
  .targets .chips button.over{color:var(--live-pale);border-style:solid;border-color:var(--live);background:var(--live-wash)}
  .guide{display:flex;align-items:center;gap:10px;min-height:22px;font-size:12px;line-height:17px;color:var(--text-3)}
  .guide button{flex:none;gap:5px;padding:2px 6px;font-size:12px;color:var(--live-pale)}

  .bucket{padding:8px 0;transition:background-color .16s}
  .bucket+.bucket{border-top:1px solid var(--border)}
  .bucket.over{background:var(--live-wash);box-shadow:inset 0 0 0 1px var(--live-border)}
  .shelf{display:flex;align-items:center;gap:7px;padding:3px 16px 5px;font-size:12px;font-weight:560;color:var(--text-2)}
  .shelf span{font-weight:450;color:var(--text-3)}
  .shelf b{margin-left:auto}
  .client{display:flex;align-items:center;gap:10px;padding:6px 16px 6px 6px;cursor:grab;transition:background-color .15s,opacity .15s;animation:place .2s var(--ease-out)}
  .client:hover{background:var(--rail-row-hover)}
  .client:active{cursor:grabbing}
  .client.lifting{opacity:.4}
  .grip{flex:none;fill:var(--text-3);opacity:.35;transition:opacity .15s}
  .client:hover .grip{opacity:1}
  .client img,.initial{flex:none;width:28px;height:28px;object-fit:contain}
  .initial{display:grid;place-items:center;font-size:12.5px;font-weight:600;color:var(--text-2);border-radius:var(--c-sm);background:var(--bg-raised);box-shadow:inset 0 0 0 1px var(--border-control)}
  .who{flex:1;min-width:0}
  .who span,.who small{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .who small{margin:1px 0 0}
  .client select{flex:none;min-width:118px}
  .reset{flex:none;width:26px;height:26px;color:var(--text-3)}
  .reset:disabled{visibility:hidden}
  .empty{padding:22px 18px;text-align:center;font-size:12.5px;color:var(--text-2)}
  @media(max-width:700px){.styles{grid-template-columns:repeat(2,minmax(0,1fr))}}
  @media(max-width:860px){
    .foot{flex-wrap:wrap}
    .foot small{flex-basis:100%}
    .client select{min-width:104px}
  }
</style>
