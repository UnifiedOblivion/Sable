<script lang="ts" module>
  const blank={body:'',kind:'Note',time:'',editing:0,minutes:5,seconds:0}
  // What was being written survives a visit to another page.
  let stash=blank
</script>
<script lang="ts">
  import {onMount,untrack,tick} from 'svelte'
  import Icon from './Icon.svelte'
  import Segmented from './Segmented.svelte'
  import Switch from './Switch.svelte'
  import {send,web,everyMinute,countdownText,type NotebookEntry,type Incoming} from './shell'
  let {entries,enabled,found='',onchange}:{entries:NotebookEntry[];enabled:boolean;found?:string;onchange:(v:boolean)=>void}=$props()
  let body=$state(stash.body),kind=$state(stash.kind),time=$state(stash.time),query=$state(''),error=$state('')
  let editing=$state(stash.editing),removing=$state(0),pending=$state(false),now=$state(Date.now())
  let area=$state<HTMLTextAreaElement>()
  // What the list must show for the change in flight to count as stored.
  let expect:((list:NotebookEntry[])=>boolean)|undefined
  let timer=0,saving=false,back=0,snoozing=false
  let minutes=$state(stash.minutes),seconds=$state(stash.seconds)
  const duration=$derived((minutes*60+seconds)*1000)
  const counting=$derived(entries.some(n=>n.timer_ms&&!n.done))
  $effect(()=>{stash={body,kind,time,editing,minutes,seconds}})
  $effect(()=>{
    if(!counting)return
    now=Date.now()
    const tick=window.setInterval(()=>now=Date.now(),500)
    return ()=>clearInterval(tick)
  })
  const presets:[label:string,minutes:number][]=[['In 10 min',10],['In 30 min',30],['In 1 hour',60],['Tomorrow morning',0]]
  const samples=[
    ['note','Notes','“Take a note: try the new build on Monday”'],
    ['bell','Reminders','“Remind me to check the build in 20 minutes”'],
    ['alarm','Alarms','“Set an alarm for 8:30 AM”'],
    ['timer','Timers','“Start a timer for 25 minutes” · “Stop my timer”'],
    ['gear','Sable','“Set hover lift to 75%” · “Turn on dark mode” · “Undo last setting”'],
    ['wave','Writing','“Set the writing style for Slack to concise”'],
    ['app','Apps','“Open VS Code” · “Minimize this window” · “Quit Discord”'],
    ['sound','Volume','“Turn the volume down” · “Set Slack to 30%” · “Mute Discord”'],
    ['search','Find','“Search Notepad for release notes”'],
    ['play','Media','“Pause” · “Next song” · “Find photos of London” · “Create a playlist of jazz”'],
  ]
  const stamp=new Intl.DateTimeFormat(undefined,{dateStyle:'medium',timeStyle:'short'})
  const relative=new Intl.RelativeTimeFormat(undefined,{numeric:'auto'})
  /** A moment as a `datetime-local` field writes it. */
  const local=(ms:number)=>new Date(ms-new Date(ms).getTimezoneOffset()*60000).toISOString().slice(0,16)
  const kindOf=(n:NotebookEntry)=>n.timer_ms?'Timer':n.due?(n.alarm?'Alarm':'Reminder'):'Note'
  const results=$derived.by(()=>{
    const q=query.trim().toLowerCase()
    return q?entries.filter(n=>n.body.toLowerCase().includes(q)):entries
  })
  const groups=$derived([
    {name:'Upcoming',rows:results.filter(n=>n.due&&!n.done).sort((a,b)=>a.due-b.due)},
    {name:'Notes',rows:results.filter(n=>!n.due)},
    {name:'Past alerts',rows:results.filter(n=>n.due&&n.done)},
  ])
  function until(due:number){
    const minutes=Math.round((due-now)/60000)
    if(minutes<60)return relative.format(Math.max(minutes,0),'minute')
    const hours=Math.round(minutes/60)
    return hours<48?relative.format(hours,'hour'):relative.format(Math.round(hours/24),'day')
  }
  /** A note's id is the moment it was written. */
  const when=(n:NotebookEntry)=>n.due?stamp.format(n.due)+(n.done?'':' · '+until(n.due)):n.id>1e12?stamp.format(n.id):''
  function reset(){editing=0;time='';body='';kind='Note';error='';removing=0}
  /** `waiting` keeps watching the list after a silent shell, in case the change lands late. */
  function settle(ok:boolean,waiting=false){
    if(snoozing){snoozing=false;pending=false;clearTimeout(timer);expect=undefined;if(!ok)error='Couldn’t snooze this alert.';return}
    if(!pending)return
    pending=false;saving=false
    if(!waiting)expect=undefined
    clearTimeout(timer)
    if(!ok)error='Couldn’t save. Check the time, free disk space and the 500-entry limit.'
    else if(removing&&editing!==removing)removing=0
    else reset()
  }
  // The list confirms a change: the shell sends it again once the entry is stored. Its own
  // answer settles the change as well, whichever arrives first.
  $effect(()=>{
    const list=entries
    untrack(()=>{
      if(!expect?.(list))return
      pending=true
      settle(true)
    })
  })
  onMount(()=>{
    if(editing&&!entries.some(n=>n.id===editing))editing=0
    function listen({data}:MessageEvent<Incoming>){
      if(data.notebook_saved!==undefined)settle(data.notebook_saved)
    }
    web.addEventListener('message',listen)
    const stop=everyMinute(()=>now=Date.now())
    return ()=>{
      web.removeEventListener('message',listen)
      stop()
      clearTimeout(timer)
      // A save still in flight is on its way to the list. Returning must not offer it twice.
      if(saving)stash=blank
    }
  })
  export async function revealNote(id:number){
    query=''
    await tick()
    const item=document.getElementById('memo-'+id)
    item?.focus({preventScroll:true})
    item?.scrollIntoView({block:'center'})
  }
  export function selectTimer(){
    if(!editing&&!pending&&!body.trim())kind='Timer'
    area?.focus()
  }
  function stopTimer(n:NotebookEntry){
    if(pending||!n.timer_ms||n.done)return
    removing=n.id
    save(true)
  }
  function save(remove=false){
    if(pending)return
    const id=remove?removing:editing,alarm=kind==='Alarm'
    const countdown=!remove&&kind==='Timer'
    const stopping=remove&&entries.some(n=>n.id===id&&n.timer_ms&&!n.done)
    const text=remove?'':body.trim()||(alarm?'Alarm':countdown?'Timer':'')
    const due=kind==='Note'||countdown||remove?0:new Date(time).getTime()
    if(!remove){
      if(!text)return
      if(countdown&&(!Number.isInteger(minutes)||!Number.isInteger(seconds)||minutes<0||seconds<0||seconds>59||duration<1000||duration>86400000)){
        error='Choose a duration from one second to 24 hours.';return
      }
      if(kind!=='Note'&&!countdown&&(!due||due<=Date.now())){error='Pick a time in the future.';return}
      const old=entries.find(n=>n.id===id)
      if(old&&!old.done&&old.body===text&&old.due===due&&old.alarm===alarm){reset();return}
      removing=0
    }
    error=''
    const had=new Set(entries.map(n=>n.id))
    expect=remove?list=>!list.some(n=>n.id===id)
      :id?list=>list.some(n=>n.id===id&&n.body===text&&n.due===due&&!n.done)
      :list=>list.some(n=>!had.has(n.id)&&n.body===text)
    pending=true
    saving=!remove
    timer=window.setTimeout(()=>settle(false,true),4000)
    if(countdown||stopping)send('timer',{id,duration:stopping?0:duration,body:text})
    else send('notebook',{body:text,due,id,alarm,remove})
  }
  function snooze(n:NotebookEntry){
    if(pending)return
    const due=Date.now()+600000
    expect=list=>list.some(e=>e.id===n.id&&!e.done&&e.due===due)
    pending=true
    snoozing=true
    error=''
    timer=window.setTimeout(()=>settle(false,true),4000)
    send('notebook',{id:n.id,body:n.body,due,alarm:n.alarm,remove:false})
  }
  function edit(n:NotebookEntry){
    reset()
    editing=n.id;body=n.body;kind=kindOf(n)
    if(n.due)time=local(n.due)
    area?.focus()
  }
  function soon(minutes:number){
    if(minutes){time=local(Math.ceil((Date.now()+minutes*60000)/60000)*60000);return}
    const morning=new Date()
    morning.setDate(morning.getDate()+1)
    morning.setHours(9,0,0,0)
    time=local(morning.getTime())
  }
  // Asking to remove a row swaps its button for two. Focus follows the swap both ways.
  function grab(node:HTMLElement){node.focus()}
  function regain(node:HTMLElement,id:number){if(back===id){back=0;node.focus()}}
</script>
<section id="s-notebook" class="composer" class:found={found==='notebook'}>
  <form novalidate onsubmit={e=>{e.preventDefault();save()}}>
    <div class="kinds">
      <Segmented label="Entry type" value={kind} options={(editing?['Note','Reminder','Alarm']:['Note','Reminder','Alarm','Timer']).map(value=>({value,label:value}))} onchange={v=>{if(!pending){kind=v;error=''}}}/>
      {#if editing}<span>Editing a saved entry</span>{/if}
    </div>
    <textarea disabled={pending} bind:this={area} aria-label={kind==='Timer'?'Timer label':kind==='Alarm'?'Alarm label':kind==='Reminder'?'Reminder':'Note'} bind:value={body} maxlength="8000" class:brief={kind==='Timer'} rows={kind==='Note'?4:kind==='Timer'?1:2}
      placeholder={kind==='Timer'?'Timer label (optional)':kind==='Alarm'?'Alarm label (optional)':kind==='Reminder'?'What should Sable remind you about?':'Write a note…'}
      onkeydown={e=>{if(e.key==='Enter'&&e.ctrlKey){e.preventDefault();save()}}}></textarea>
    {#if kind==='Timer'}
      <div class="when duration">
        <label><input type="number" min="0" max="1440" step="1" bind:value={minutes}/> min</label>
        <label><input type="number" min="0" max="59" step="1" bind:value={seconds}/> sec</label>
        <div class="chips" role="group" aria-label="Timer presets">
          {#each [1,5,15,25] as m}
            <button type="button" aria-pressed={minutes===m&&seconds===0} onclick={()=>{minutes=m;seconds=0;error=''}}>{m} min</button>
          {/each}
        </div>
      </div>
    {:else if kind!=='Note'}
      <div class="when">
        <label for="note-time">When</label>
        <input id="note-time" type="datetime-local" min={local(now)} bind:value={time}/>
        <div class="chips" role="group" aria-label="Quick times">
          {#each presets as [label,minutes]}<button type="button" title={minutes?undefined:'Tomorrow at 9:00'} onclick={()=>soon(minutes)}>{label}</button>{/each}
        </div>
      </div>
    {/if}
    <div class="actions">
      <small>Saved on this PC. Alerts need Sable running and your PC awake. Missed alerts appear when you return.</small>
      {#if editing}<button type="button" class="add" onclick={reset}>Cancel</button>{/if}
      <button class="add primary" title="Ctrl+Enter" disabled={pending||(!body.trim()&&kind!=='Alarm'&&kind!=='Timer')}>{editing?'Save changes':kind==='Note'?'Save note':kind==='Reminder'?'Add reminder':kind==='Timer'?'Start timer':'Set alarm'}</button>
    </div>
    {#if error}<small class="error" role="alert">{error}</small>{/if}
  </form>
</section>
{#if entries.length}
  <div class="find">
    <Icon name="search" size={15}/>
    <input type="search" placeholder="Search notes and alerts" aria-label="Search notes and alerts" bind:value={query}/>
  </div>
  {#each groups as group (group.name)}
    {#if group.rows.length}
      <h2>{group.name}<span>{group.rows.length}</span></h2>
      <section>
        {#each group.rows as n (n.id)}
          <div class="row memo" id={'memo-'+n.id} tabindex="-1" class:past={n.done}>
            <Icon name={n.timer_ms?'timer':n.due?(n.alarm?'alarm':'bell'):'note'} size={16}/>
            {#if n.timer_ms}
              <div class="content">
                <span>{n.body}</span>
                <small>{n.done?'Finished':'Ends'} · {stamp.format(n.due)}</small>
              </div>
            {:else}
            <button class="content" disabled={pending} title="Edit" onclick={()=>edit(n)}>
              <span>{n.body}</span>
              <small>{kindOf(n)}{when(n)?' · '+when(n):''}</small>
            </button>
            {/if}
            {#if !n.timer_ms&&n.done&&removing!==n.id}<button class="add" title="Alert me again in 10 minutes" disabled={pending} onclick={()=>snooze(n)}>Snooze 10 min</button>{/if}
            {#if n.timer_ms&&!n.done}
              <span class="remaining" role="timer">
                <svg width="16" height="16" viewBox="0 0 20 20" aria-hidden="true">
                  <circle cx="10" cy="10" r="8" opacity=".22"/>
                  <circle cx="10" cy="10" r="8" pathLength="100" stroke-dasharray="{Math.min(100,Math.max(0,(n.due-now)/n.timer_ms*100))} 100"/>
                </svg>{countdownText(n,now)}
              </span>
              <button class="add" disabled={pending} aria-label={'Stop '+n.body} onclick={()=>stopTimer(n)}>Stop</button>
            {:else if removing===n.id}
              <button class="add" use:grab onclick={()=>{back=n.id;removing=0}}>Cancel</button>
              <button class="add delete" disabled={pending} onclick={()=>save(true)}>Delete</button>
            {:else}
              <button class="remove" use:regain={n.id} title="Remove" aria-label={'Remove '+kindOf(n).toLowerCase()} onclick={()=>removing=n.id}><Icon name="trash" size={14}/></button>
            {/if}
          </div>
        {/each}
      </section>
    {/if}
  {/each}
  {#if !results.length}<p class="none">No note or alert matches “{query.trim()}”.</p>{/if}
{:else}
  <p class="none">Nothing saved yet. Notes, reminders, timers and alarms you add here or by voice appear below.</p>
{/if}
<h2>Ask Sable<span>Say these with the Ask shortcut</span></h2>
<section id="s-desktop_actions" class:found={found==='desktop_actions'}>
  <div class="row"><div>Sable and Windows actions<small>Use a new Ask to change settings or control apps. An app that asks you something stays open. Only “Force quit” needs your approval. Say “Undo last setting” to reverse your last voice change.</small></div><Switch label="Windows actions" checked={enabled} onchange={onchange}/></div>
  {#each samples as [icon,label,say]}
    <div class="row sample" class:off={!enabled}><Icon name={icon} size={16}/><span>{label}</span><small>{say}</small></div>
  {/each}
  <p>Find works in apps with an accessible search field. Media searches Pictures and Music by name, folder and the first 600 local files’ tags. Playlists are saved as M3U8 files in Music.</p>
</section>
<style>
  form{padding:14px 16px 16px}
  .kinds{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
  .kinds span{font-size:12px;color:var(--live-pale)}
  textarea{display:block;width:100%;resize:vertical;margin:8px 0 6px;padding:8px 0;color:var(--text);font:inherit;font-size:15px;line-height:1.55;
    background:transparent;border:0;outline:none;user-select:text;caret-color:var(--live)}
  textarea.brief{resize:none;field-sizing:content;min-height:40px;max-height:110px}
  /* The sheet is the field: it takes the ring its textarea would. */
  .composer{transition:border-color .16s,box-shadow .16s}
  .composer:has(textarea:focus-visible){border-color:var(--focus-ring);box-shadow:0 0 0 1px var(--focus-ring)}
  .when,.actions{display:flex;align-items:center;gap:10px;padding-top:10px;border-top:1px solid var(--border-subtle)}
  .when{flex-wrap:wrap;padding-bottom:10px}
  .when label{font-size:12.5px;color:var(--text-2)}
  .when .chips{margin-left:auto}
  .when .chips button{padding:0 9px}
  .when input,.find input{min-height:32px;font-size:13px;color:var(--text);caret-color:var(--live);user-select:text;background:var(--bg-well);
    border:1px solid var(--border-control);border-radius:var(--c-md);box-shadow:var(--recess);transition:border-color .16s,box-shadow .16s}
  .when input{padding:4px 9px}
  .duration input{width:78px;font-variant-numeric:tabular-nums}
  .duration label,.remaining{display:inline-flex;align-items:center;gap:7px}
  .duration .chips button[aria-pressed=true]{background:var(--live-wash);box-shadow:inset 0 0 0 1px var(--live-border)}
  .remaining{font-size:15px;font-weight:550;font-variant-numeric:tabular-nums;margin-top:9px}
  .remaining svg{transform:rotate(-90deg);stroke:#e99424;stroke-width:2.3;fill:none;stroke-linecap:round}
  .when input:focus-visible,.find input:focus-visible{outline:2px solid var(--focus-ring);outline-offset:-1px}
  .actions small{flex:1;min-width:0;margin:0}
  .actions .add{flex:none}
  .error{margin-top:10px;color:var(--danger)}
  .find{position:relative;display:flex;align-items:center;margin:16px 0 2px;color:var(--text-2)}
  .find :global(svg){position:absolute;left:10px;pointer-events:none}
  .find input{width:100%;padding:6px 10px 6px 32px}
  .row.memo{justify-content:flex-start;align-items:flex-start;gap:10px}
  .row.memo:focus {outline:2px solid var(--focus-ring);outline-offset:-3px;border-radius:var(--c-md);background:var(--live-wash)}
  .memo>:global(svg){flex:none;margin-top:8px;color:var(--text-3)}
  .content{display:block;flex:1;min-width:0;padding:5px 7px;margin:0 -7px;text-align:left;line-height:1.45;overflow-wrap:anywhere;border-radius:var(--c-sm)}
  .content span{white-space:pre-wrap;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:4;line-clamp:4;overflow:hidden}
  .past .content span{color:var(--text-2)}
  .memo .add{flex:none;margin-top:3px}
  .remove{flex:none;width:30px;height:30px;margin-top:1px;color:var(--text-3)}
  .remove:hover:not(:disabled),.delete,.delete:hover:not(:disabled){color:var(--danger)}
  .row.sample{justify-content:flex-start;gap:12px;min-height:40px}
  .sample>:global(svg){flex:none;color:var(--text-3)}
  .sample span{flex:0 0 96px}
  .sample small{flex:1;min-width:0;margin:0;user-select:text}
  p{margin:0;padding:12px 16px;font-size:12px;line-height:1.6;color:var(--text-3)}
  section p{border-top:1px solid var(--border-subtle)}
  .none{padding:26px 16px;text-align:center;color:var(--text-2)}
  @media(max-width:860px){
    .actions{flex-wrap:wrap}
    .actions small{flex-basis:100%}
    .when .chips{margin-left:0}
    .sample span{flex-basis:84px}
  }
</style>
