<script lang="ts">
  import Optic from './Optic.svelte'
  import Icon from './Icon.svelte'
  import Switch from './Switch.svelte'
  import Segmented from './Segmented.svelte'
  import { agentHosts, harnesses, send, type AgentTools, type Harness, type Host, type Prefs } from './shell'

  let { prefs, tools, writable, found, onchange }: {
    prefs: Prefs; tools: AgentTools; writable: boolean; found: string
    onchange: (patch: Partial<Prefs>) => void
  } = $props()
  const labels: Record<Harness | Host, string> = {
    Claude: 'Claude Code', Codex: 'Codex', OpenCode: 'OpenCode', Kiro: 'Kiro', Cursor: 'Cursor',
    T3Code: 'T3 Code', WindowsTerminal: 'Windows Terminal', Orca: 'Orca', DesktopApp: 'Desktop app',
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
  const ready = $derived(host === 'T3Code' ? !!model.trim() && !!provider.trim() : true)
  function open(h: Harness, where: Host) {
    harness = h
    host = where
    drawer = true
    provider = h.toLowerCase()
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
    send('dispatch_agent_task', { task: { project: project.trim(), prompt, harness, host, provider, model } })
  }
</script>

{#snippet toggle(key: 'monitor_agents' | 'dock_agent_badges' | 'agent_attention_chime', label: string)}
  <div class="row" class:found={found === key} id={'s-' + key}>
    {label}<Switch {label} checked={prefs[key]} onchange={v => onchange({[key]: v})}/>
  </div>
{/snippet}
{#snippet harnessSelect(value: Harness, change: (val: Harness) => void)}
  <select aria-label="Harness" {value} onchange={e => change(e.currentTarget.value as Harness)}>
    {#each harnesses as h}<option value={h}>{labels[h]}</option>{/each}
  </select>
{/snippet}
{#snippet hostSelect(value: Host, change: (val: Host) => void)}
  <select aria-label="Launch host" {value} onchange={e => change(e.currentTarget.value as Host)}>
    {#each agentHosts as h}<option value={h}>{labels[h]}</option>{/each}
  </select>
{/snippet}
<div class="agent-settings">
  <div class="lead">
    <small>{!prefs.monitor_agents ? 'Monitoring paused' : tools.watching ? 'Watching for local session updates' : writable ? 'Session monitoring unavailable' : 'Session preview'}</small>
    <button onclick={() => drawer ? drawer = false : open(prefs.default_agent_harness, prefs.default_agent_host)} aria-expanded={drawer}>
      <Icon name={drawer ? 'close' : 'plus'} size={14}/>{drawer ? 'Close' : 'Dispatch'}
    </button>
  </div>
  {#if drawer}
    <form onsubmit={dispatch}>
      <label>Project folder<input required placeholder="Local project path" bind:value={project}/></label>
      <label>Task<textarea required maxlength="8192" rows="3" placeholder="Describe what the agent should do" bind:value={prompt}></textarea></label>
      <div class="pair">
        <label>Harness{@render harnessSelect(harness, h => { harness = h; provider = h.toLowerCase(); model = '' })}</label>
        <label>Launch host{@render hostSelect(host, v => host = v)}</label>
      </div>
      {#if host === 'T3Code'}
        <div class="pair">
          <label>T3 provider ID<input required bind:value={provider}/></label>
          <label>Model ID<input required placeholder="Configured model" bind:value={model}/></label>
        </div>
      {:else if host === 'DesktopApp'}
        <small>Opens a draft in the registered app where supported. Otherwise starts the CLI in its own window.</small>
      {/if}
      <button class="primary" disabled={!writable || !ready || !project.trim() || !prompt.trim()}>Dispatch task</button>
    </form>
  {/if}
  {#if tools.notice}
    <p role="status" class:error={!tools.notice[0]}>{tools.notice[1]}</p>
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
      <Segmented label="Attention style" value={prefs.agent_attention_style} options={[{value:'AccentRail',label:'Accent Rail'}, {value:'SoftTint',label:'Soft Tint'}, {value:'Quiet',label:'Quiet'}]} onchange={v => onchange({agent_attention_style:v})}/>
    </div>
    {@render toggle('dock_agent_badges','Dock agent badges')}
    {@render toggle('agent_attention_chime','Attention chime')}
  </section>
  <h2>Dispatch</h2>
  <section>
    <div class="row" id="s-default_agent_harness" class:found={found === 'default_agent_harness'}>
      Default harness
      <div class="choice"><Optic name={prefs.default_agent_harness} size={26}/>{@render harnessSelect(prefs.default_agent_harness, v => onchange({default_agent_harness:v}))}</div>
    </div>
    <div class="row" id="s-default_agent_host" class:found={found === 'default_agent_host'}>
      Default launch host
      <div class="choice">
        {#if ['T3Code','Orca'].includes(prefs.default_agent_host)}<Optic name={prefs.default_agent_host} size={26}/>{/if}
        {@render hostSelect(prefs.default_agent_host, v => onchange({default_agent_host:v}))}
      </div>
    </div>
  </section>
  <h2>Harnesses &amp; Hosts<button onclick={() => send('agent_refresh')}>Refresh</button></h2>
  <section id="s-agent_tools" class:found={found === 'agent_tools'}>
    {#each tools.tools as tool}
      {@const installed = tool.cli || tool.desktop}
      {@const enabled = tools.installed.some(name => name === tool.name)}
      <div class="row tool">
        {#if tool.name === 'WindowsTerminal'}<span class="terminal"><Icon name="agents" size={23}/></span>
        {:else}<Optic name={tool.name} size={34}/>{/if}
        <div class="name">
          <b title={installed ?? undefined}>{labels[tool.name]}</b>
          <small>{installed ? enabled ? 'Hooks installed by Sable' : tool.config || tool.name === 'Cursor' ? 'Installed, passive read-only' : 'Installed' : 'Not found'}</small>
          {#if tool.config}<code>{tool.config}</code>{/if}
        </div>
        {#if tool.config}
          <div class="actions">
            <button disabled={!writable || !installed || enabled} onclick={() => send('agent_hooks_enable',{harness:tool.name})}>Enable Live Hooks</button>
            <button disabled={!writable} onclick={() => send('agent_hooks_remove',{harness:tool.name})}>Remove Hooks</button>
          </div>
        {/if}
      </div>
    {/each}
  </section>
  <small class="note">Hooks report session activity to Sable. Review and trust new hooks in your harness if prompted.</small>
</div>

<style>
  .agent-settings {margin-top:-8px}
  .lead,.choice,.actions,.pair,button {display:flex;align-items:center;gap:8px}
  .lead,h2 {justify-content:space-between}
  .tool {gap:12px;min-height:62px}
  .name,.pair label {flex:1;min-width:0}
  b {font-weight:580}
  small,code {display:block;font-size:12px}
  code {font:11px/1.5 var(--face-mono);color:var(--text-2);overflow-wrap:anywhere;user-select:text}
  .terminal {width:34px;display:grid;place-items:center}
  button,select,input,textarea {font:inherit;color:inherit;background:var(--ground-light);border:1px solid var(--border-control);border-radius:var(--r-soft);padding:7px 10px}
  button {font:550 12px var(--face-ui);white-space:nowrap}
  button:disabled {opacity:.48}
  select {width:172px;font-size:13px;color-scheme:dark}
  .primary {justify-self:end;color:var(--live);border-color:var(--live)}
  form,label {display:grid;gap:8px;font-size:13px}
  form {gap:15px;margin-top:20px}
  input,textarea {user-select:text;caret-color:var(--live);resize:vertical}
  .note,p {margin:10px 4px;overflow-wrap:anywhere;user-select:text}
  .error {color:#ffa596}
  @media (max-width:940px) {.actions {flex-wrap:wrap;justify-content:flex-end;max-width:150px}}
</style>
