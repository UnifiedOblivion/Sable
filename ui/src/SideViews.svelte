<script lang="ts">
  import type {Prefs} from './shell'
  import Segmented from './Segmented.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
  import SignalLight from './SignalLight.svelte'

  let {prefs,found,onchange}:{prefs:Prefs;found:string;onchange:(v:Partial<Prefs>)=>void}=$props()
  type View=Prefs['side_notch_view']
  const views: View[]=['Live','Ask','Notes','Tools']
  const view=$derived(prefs.side_notch_view)
  const hints={
    Live:'Jump to an agent or stop a timer. Activity lights stay on the edge when the panel closes.',
    Ask:'Read recent questions and open the full reply in Ask history. Only saved exchanges appear.',
    Notes:'See upcoming reminders first, followed by your latest notes. Select a row to find it in Notes & Alerts.',
    Tools:'Open Search or the Shelf, set a timer, or go straight to dictation history, memory or voice settings.'
  }
  const agents=$derived(prefs.monitor_agents && prefs.side_notch_agents)
  const samples=$derived({
    Live:agents?['agents','Review the release notes','Codex · Sable','Needs you']:
      prefs.side_notch_timers?['timer','Focus timer','25:00 countdown','18:24']:['sidebar','Nothing running','Enable agents or timers',''],
    Ask:['reply','When is the design review?',prefs.side_notch_excerpts?'Friday at 10 AM in the studio.':'Open answer',''],
    Notes:['alarm','Bring the new samples','Reminder',''],
    Tools:['search','Search','Find apps, files and actions',''],
  })
</script>

<div id="s-side_notch_view" class="row views" class:found={found==='side_notch_view'}>
  <div class="explanation">
    Opening view
    <small>{hints[view]}</small>
    <small>The preview uses sample content.</small>
  </div>
  <div class="example" style:--width="{prefs.side_notch_width}px">
    <Segmented label="Side Notch opening view" value={view} options={views.map(value=>({value,label:value}))}
      onchange={side_notch_view=>onchange({side_notch_view})}/>
    {#key view}
      {@const [icon,title,detail,status]=samples[view]}
      <div class="sample" aria-label="Example">
        {#if view==='Live' && agents}
          <span data-attention={prefs.agent_attention_style}><SignalLight state="Attention" active={false} size={26} preview/></span>
        {:else if view==='Live' && prefs.side_notch_timers}
          <SignalLight state="Timer" share={18.4/25} size={26}/>
        {:else}<WidgetIcon name={icon}/>{/if}
        <div class="copy"><b>{title}</b><small>{detail}</small></div>
        {#if status}<span class="status">{status}</span>{/if}
      </div>
    {/key}
  </div>
</div>

<style>
  .views {align-items:center;flex-wrap:wrap;background:var(--control-face)}
  .explanation {flex:1 1 190px;min-width:0}
  .explanation small+small {margin-top:6px}
  .example {width:clamp(260px,var(--width),58%);max-width:100%;padding:8px;
    border:1px solid var(--border-control);border-radius:var(--r-sheet);background:var(--bg-menu);box-shadow:var(--control-light);
    transition:width var(--dur-panel) var(--ease-out)}
  .example :global(.seg) {display:flex;width:100%}
  .example :global(.seg button[role=radio]) {flex:1;padding:0 5px}
  .sample {display:flex;align-items:center;gap:9px;padding:10px 5px 3px;animation:arrive var(--dur-panel) var(--ease-out)}
  .copy {flex:1;min-width:0}
  .copy b,.copy small {white-space:nowrap;display:block;overflow:hidden;text-overflow:ellipsis;margin:0}
  .copy b {font-size:13px;font-weight:590}
  .status {font-size:11px;color:var(--live-2)}
  @keyframes arrive {from{opacity:.2;translate:0 2px}}
</style>
