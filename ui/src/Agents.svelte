<script lang="ts">
  import Optic from './Optic.svelte'
  import Icon from './Icon.svelte'
  import Switch from './Switch.svelte'
  import Segmented from './Segmented.svelte'
  import Select from './Select.svelte'
  import { agentHosts, harnesses, send, type AgentTools, type Harness, type Host, type Prefs } from './shell'
  import SignalLight from './SignalLight.svelte'

  let { prefs, tools, writable, found, onchange, sideSettings }: {
    sideSettings:()=>void
    prefs: Prefs; tools: AgentTools; writable: boolean; found: string
    onchange: (patch: Partial<Prefs>) => void
  } = $props()
  const labels: Record<Harness | Host, string> = {
    Claude: 'Claude Code', Codex: 'Codex', OpenCode: 'OpenCode', Kiro: 'Kiro', Cursor: 'Cursor',
    T3Code: 'T3 Code', WindowsTerminal: 'Windows Terminal', Orca: 'Orca', DesktopApp: 'Desktop app',
  }
  const HOSTS: Record<Host, { mark?: string; icon?: string; desc: string }> = {
    T3Code: { mark: 'T3Code', desc: 'In a project already open there' }, WindowsTerminal: { icon: 'command', desc: 'The agent’s command line' },
    Orca: { mark: 'Orca', desc: 'In the project’s worktree' }, DesktopApp: { icon: 'app', desc: 'A draft in the agent’s own app' },
  }
  let drawer = $state(false)
  let harness = $state<Harness>('Claude')
  let host = $state<Host>('T3Code')
  let project = $state('')
  let prompt = $state('')
  let provider = $state('')
  let model = $state('')
  let submitted = $state<typeof tools.notice | undefined>(undefined)
  let opened = $state<Harness | null>(null)
  const ready = $derived(host !== 'T3Code' || !!model.trim() === !!provider.trim())
  const t3 = $derived(tools.tools.find(t => t.name === 'T3Code'))
  const sessions = $derived(tools.sessions ?? [])
  const agentCount = $derived(sessions.reduce((n, s) => n + Number(s.state !== null) + (s.children?.length ?? 0), 0))
  let limit = $state(6)
  let mode = $state<'all'|'attention'|'active'>('all')
  const filtered = $derived(sessions.filter(s => mode === 'all' || (mode === 'attention' ? s.state === 'Waiting' || s.state === 'Error' || s.children?.some(c => c.state === 'Waiting' || c.state === 'Error') : s.state === 'Working' || s.children?.some(c => c.state === 'Working'))))
  function open(h: Harness, where: Host) {
    harness = h
    host = where
    drawer = true
    provider = ''
    model = ''
  }
  $effect(() => {
    if (tools.draft && tools.draft !== opened) open(tools.draft, prefs.default_agent_host)
    opened = tools.draft
  })
  $effect(() => {
    if (submitted !== undefined && submitted !== tools.notice && tools.notice?.[0] && tools.notice[1].startsWith('Dispatched')) {
      prompt = ''
      drawer = false
      submitted = undefined
    }
  })
  function dispatch(e: SubmitEvent) {
    e.preventDefault()
    submitted = tools.notice
    send('dispatch_agent_task', { task: { project: project.trim(), prompt, harness, host, provider:provider.trim(), model:model.trim() } })
  }
</script>

{#snippet mark(status:string,size:number)}
  <span data-attention={prefs.agent_attention_style}>
    <SignalLight state={status==='Working'?'Coding':status==='Completed'?'Done':status==='Error'?'Error':'Attention'}
      {size} active={status==='Working' || (status==='Waiting' && prefs.agent_attention_style!=='Quiet')} preview/>
  </span>
{/snippet}

{#snippet toggle(key: 'monitor_agents' | 'dock_agent_badges' | 'agent_activity' | 'agent_attention_chime' | 'agent_approvals', label: string)}
  <div class="row" class:found={found === key} id={'s-' + key}>
    {label}<Switch {label} checked={prefs[key]} onchange={v => onchange({[key]: v})}/>
  </div>
{/snippet}
{#snippet harnessSelect(value: Harness, change: (val: Harness) => void)}
  <Select label="Harness" {value} onchange={change} options={harnesses.map(h => ({ value: h, label: labels[h], mark: h }))}/>
{/snippet}
{#snippet hostSelect(value: Host, change: (val: Host) => void)}
  <Select label="Launch host" {value} onchange={change} options={agentHosts.map(h => ({ value: h, label: labels[h], ...HOSTS[h] }))}/>
{/snippet}
<div class="agent-settings">
  <div class="lead">
    <small>{!prefs.monitor_agents ? 'Monitoring paused' : tools.watching ? 'Watching for local agent updates' : writable ? 'Agent monitoring unavailable' : 'Agent preview'}</small>
    <button onclick={sideSettings} title="Customize the Side Notch"><Icon name="sidebar" size={15}/>Side Notch</button>
    <button onclick={() => drawer ? drawer = false : open(prefs.default_agent_harness, prefs.default_agent_host)} aria-expanded={drawer}>
      <Icon name={drawer ? 'close' : 'plus'} size={14}/>{drawer ? 'Close' : 'Dispatch'}
    </button>
  </div>
  {#if drawer}
    <form onsubmit={dispatch}>
      <label>Project folder<input required placeholder="Local project path" bind:value={project}/></label>
      <label>Task<textarea required maxlength="8192" rows="3" placeholder="Describe what the agent should do" bind:value={prompt}></textarea></label>
      <div class="pair">
        <label>Launch host{@render hostSelect(host, v => host = v)}</label>
        {#if host !== 'T3Code'}<label>Harness{@render harnessSelect(harness, h => harness=h)}</label>{/if}
      </div>
      {#if host === 'T3Code'}
        <div class="pair">
          <label>T3 provider ID<input placeholder="Project default" bind:value={provider}/></label>
          <label>Model ID<input placeholder="Project default" bind:value={model}/></label>
        </div>
        <small>Use a project already open in T3 Code. Leave both IDs blank for its default or enter both to override it.</small>
      {:else if host === 'DesktopApp'}
        <small>Opens a draft in the registered app where supported. Otherwise starts the CLI in its own window.</small>
      {/if}
      <button class="primary" disabled={!writable || !ready || !project.trim() || !prompt.trim()}>Dispatch task</button>
    </form>
  {/if}
  {#if tools.notice}
    <p role="status" class:error={!tools.notice[0]}>{tools.notice[1]}</p>
  {/if}
  {#if tools.outdated}
    <p role="status" class="error">An agent is reporting through a different copy of Sable, so its status can be out of date. Under Apps on this PC, choose Refresh, then Enable hooks.</p>
  {/if}
  <section class="t3" id="s-monitor_t3" class:found={found==='monitor_t3'}>
    <div class="row tool">
      <Optic name="T3Code" size={34}/>
      <div class="name">
        <b>T3 Code</b>
        <small>{prefs.monitor_t3 ? prefs.monitor_agents ? tools.t3_status || 'Connecting…' : 'Monitoring paused' : t3?.cli || t3?.desktop ? 'Follow local threads across all providers' : 'Open T3 Code to start a local thread'}</small>
      </div>
      <button class:connect={!prefs.monitor_t3} aria-pressed={prefs.monitor_t3} disabled={!writable}
        onclick={() => onchange(prefs.monitor_t3 ? {monitor_t3:false} : {monitor_t3:true,monitor_agents:true})}>{prefs.monitor_t3?'Disconnect':'Enable activity'}</button>
    </div>
    <small class="privacy">Read-only access to thread and sub-agent titles, project folders, models and status{prefs.agent_activity ? ', and the name of the step a thread is on' : ''}. Answer requests in T3 Code.</small>
  </section>
  {#if prefs.monitor_agents && sessions.length}
    <h2>Recent activity<span>{agentCount} {agentCount===1?'agent':'agents'}</span></h2>
    {#if agentCount>3 || mode!=='all'}
      <div class="filters">
        <Segmented label="Show agents" value={mode} options={[{value:'all',label:'All'},{value:'attention',label:'Attention'},{value:'active',label:'Working'}]} onchange={v => {mode=v as typeof mode; limit=6}}/>
      </div>
    {/if}
    <section aria-label="Recent agent activity">
      {#each filtered.slice(0,limit) as session (session.id)}
        {@const heading = session.title || session.project || labels[session.harness]}
        {@const place = session.project && session.worktree ? session.project+' / '+session.worktree : session.project}
        {@const detail = [session.parent && 'Sub-agent of '+session.parent,session.title && place,session.provider || (session.host==='T3 Code'?'':labels[session.harness]),session.model,session.host!==labels[session.harness] && session.host].filter(Boolean).join(' · ')}
        <button class="row tool session" title={'Open '+heading+' in '+session.host} disabled={!writable} onclick={() => send('agent_focus',{id:session.id})}>
          <Optic name={session.host==='T3 Code'?'T3Code':session.host==='Orca'?'Orca':session.harness} size={27}/>
          <span class="name"><b>{heading}</b><small title={detail}>{detail}</small></span>
          <span class="status" data-state={session.state}>
            {#if session.state === null}
              Waiting
            {:else}
              {@render mark(session.state,21)}
              {session.state==='Working' && session.activity ? session.activity : session.state}
            {/if}
          </span>
        </button>
        {#if session.children?.length}
          <ul class="helpers" aria-label={'Sub-agents of '+heading}>
            {#each session.children as helper, i (helper.id || `${helper.title}-${i}`)}
              <li><span class="name"><b>{helper.title}</b>{#if helper.model}<small>{helper.model}</small>{/if}</span>
                <span class="status" data-state={helper.state}>
                  {@render mark(helper.state,16)}
                  {helper.state==='Working' && prefs.agent_activity && helper.activity ? helper.activity : helper.state==='Completed'?'Done':helper.state==='Error'?'Failed':helper.state}
                </span>
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <div class="row"><small>No matching agents</small></div>
      {/each}
      {#if filtered.length>limit}<button class="more" onclick={() => limit+=6}>Show more · {filtered.length-limit} remaining</button>{/if}
    </section>
  {/if}
  <h2>Monitoring</h2>
  <section>
    {@render toggle('monitor_agents','Monitor agents in Notch')}
    <div class="row" class:found={found === 'agent_ear_priority'} id="s-agent_ear_priority">
      Agent Side Ears
      <Segmented label="Agent Side Ears" value={prefs.agent_ear_priority} options={[{value:'AttentionFirst',label:'Attention first'}, {value:'AlwaysShow',label:'Always show'}, {value:'Off',label:'Off'}]} onchange={v => onchange({agent_ear_priority:v})}/>
    </div>
    <div class="row" class:found={found === 'agent_attention_style'} id="s-agent_attention_style">
      Attention style
      <Segmented label="Attention style" value={prefs.agent_attention_style} options={[{value:'SoftTint',label:'Soft Tint'}, {value:'Quiet',label:'Quiet'}]} onchange={v => onchange({agent_attention_style:v})}/>
    </div>
    <div class="row" class:found={found === 'agent_rows'} id="s-agent_rows">
      <span class="name">Agents per page<small>Compact puts each agent on one line.</small></span>
      <Segmented label="Agents per page" value={prefs.agent_rows} options={[{value:'Comfortable',label:'Three'}, {value:'Compact',label:'Five'}]} onchange={v => onchange({agent_rows:v})}/>
    </div>
    <div class="row" class:found={found === 'agent_activity'} id="s-agent_activity">
      <span class="name">Show what agents are doing<small>Names the current step, such as a tool or a file. Never a command, a search or a message.</small></span>
      <Switch label="Show what agents are doing" checked={prefs.agent_activity} onchange={v => onchange({agent_activity: v})}/>
    </div>
    {@render toggle('dock_agent_badges','Dock agent badges')}
    {@render toggle('agent_attention_chime','Attention chime')}
    {@render toggle('agent_approvals','Review requests in the Notch')}
  </section>
  <small class="note">{prefs.agent_approvals ? 'Claude Code and Codex can wait up to five minutes for a decision in Sable. Confirm each approval before it runs.' : 'Claude Code and Codex keep approvals in their own windows. Sable can notify you without holding up the request.'}</small>
  <h2>Dispatch</h2>
  <section>
    <div class="row" id="s-default_agent_harness" class:found={found === 'default_agent_harness'}>
      Default harness
      {@render harnessSelect(prefs.default_agent_harness, v => onchange({default_agent_harness:v}))}
    </div>
    <div class="row" id="s-default_agent_host" class:found={found === 'default_agent_host'}>
      Default launch host
      {@render hostSelect(prefs.default_agent_host, v => onchange({default_agent_host:v}))}
    </div>
  </section>
  <h2>Apps on this PC<button onclick={() => send('agent_refresh')}>Refresh</button></h2>
  <section id="s-agent_tools" class:found={found === 'agent_tools'}>
    {#each tools.tools.filter(tool=>tool.name!=='T3Code') as tool}
      {@const installed = tool.cli || tool.desktop}
      {@const enabled = tools.installed.some(name => name === tool.name)}
      <div class="row tool">
        {#if tool.name === 'WindowsTerminal'}<span class="terminal"><Icon name="agents" size={23}/></span>
        {:else}<Optic name={tool.name} size={34}/>{/if}
        <div class="name">
          <b title={installed ?? undefined}>{labels[tool.name]}</b>
          <small title={tool.config ?? undefined}>{enabled ? (installed?'Hooks added · '+(sessions.some(s=>!s.observed && s.harness===tool.name)?'Activity received':!prefs.monitor_agents?'Monitoring paused':tool.name==='Codex'?'Check trust in /hooks':'Awaiting first event'):'App missing · Remove hooks') : !installed ? 'Not detected' : tool.config ? 'Available for activity updates' : tool.name==='Cursor'?'Launch only':'Launch host'}</small>
        </div>
        {#if tool.config}
          <div class="actions">
            <button class:connect={!enabled && !!installed} title={(enabled?'Remove Sable from ':'Add Sable to ')+tool.config} disabled={!writable || (!installed && !enabled)} onclick={() => {if(!enabled && !prefs.monitor_agents) onchange({monitor_agents:true}); send(enabled?'agent_hooks_remove':'agent_hooks_enable',{harness:tool.name})}}>{enabled?'Remove hooks':'Enable hooks'}</button>
          </div>
        {/if}
      </div>
    {/each}
  </section>
  <small class="note">Hooks report activity from supported apps. Start a new session after setup and review any trust prompt in the app. Hover over the button to see the configuration path.</small>
</div>

<style>
  .agent-settings {margin-top:4px}
  .lead,.actions,.pair,button {display:flex;align-items:center;gap:8px}
  .lead,h2 {justify-content:space-between}
  .lead>small {flex:1}
  .tool {gap:12px;min-height:62px}
  .name,.pair label {flex:1;min-width:0}
  b {font-weight:580}
  small {display:block;font-size:12px}
  .t3 {margin-top:16px}
  .privacy {margin:0 16px 13px;line-height:1.5}
  .name b,.name small {display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .name small {margin-top:3px}
  .filters {display:flex;margin:0 0 10px}
  button.session {width:100%;text-align:left;white-space:normal;background:transparent;border-radius:0;border-width:0 0 1px;font-size:13px}
  button.session:disabled {opacity:1}
  button.more {display:block;margin:10px auto}
  /* Sub-agents hang from their session on a thin rail, under its icon. */
  .helpers {list-style:none;margin:0 16px 0 29px;padding:2px 0 8px 23px;border-left:1px solid var(--border);border-bottom:1px solid var(--border-subtle)}
  .helpers li {display:flex;align-items:center;gap:12px;min-height:30px;font-size:12.5px}
  .helpers .name {display:flex;align-items:baseline;gap:9px}
  .helpers .name b {font-weight:500;flex:0 1 auto}
  .helpers .name small {margin:0;flex:0 2 auto;color:var(--text-2)}
  .status [data-attention] {display:flex;flex:none}
  .status {white-space:nowrap}
  @media(max-width:720px){.pair {flex-wrap:wrap}.pair label {min-width:145px}.tool {gap:7px}.row.tool {flex-wrap:wrap}.status {white-space:normal;max-width:105px}}
  .status {display:flex;gap:7px;align-items:center;font-size:12px;color:var(--text-2)}
  .status[data-state=Waiting] {color:#ffc56b}
  .status[data-state=Error] {color:#ff839b}
  :global(.window.light) .status[data-state=Waiting] {color:#87500b}
  :global(.window.light) .status[data-state=Error] {color:#9c1b3a}
  button.connect {color:var(--live);background:var(--live-wash)}
  button:hover:enabled {background:var(--rail-row-active);border-color:var(--border-strong)}
  button {transition:background .18s,border-color .18s}
  .terminal {width:34px;display:grid;place-items:center}
  button,input,textarea {font:inherit;color:inherit;background:var(--ground-light);border:1px solid var(--border-control);border-radius:var(--r-soft);padding:7px 10px}
  button {font:550 12px var(--face-ui);white-space:nowrap}
  button:disabled {opacity:.48}
  input,textarea {min-width:0;width:100%;box-sizing:border-box}
  .primary {justify-self:end;color:var(--live);border-color:var(--live)}
  form,label {display:grid;gap:8px;font-size:13px}
  form {gap:15px;margin-top:20px}
  input,textarea {user-select:text;caret-color:var(--live);resize:vertical}
  .note,p {margin:10px 4px;overflow-wrap:anywhere;user-select:text}
  .error {color:#ffa596}
  @media (max-width:940px) {.actions {flex-wrap:wrap;justify-content:flex-end;max-width:150px}}
</style>
