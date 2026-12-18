<script lang="ts">
  import Segmented from './Segmented.svelte'
  import SignalLight from './SignalLight.svelte'
  import Optic from './Optic.svelte'
  import Icon from './Icon.svelte'
  import {send, type ConnectorConfig, type ConnectorJob, type Snapshot, type Prefs} from './shell'

  let {snapshot, found, onchange, job = $bindable()}: {
    snapshot: Snapshot; found: string; onchange: (patch: Partial<Prefs>) => void; job?: ConnectorJob
  } = $props()
  const prefs = $derived(snapshot.preferences)
  const custom = $derived(prefs.connectors.filter(c => !c.preset))
  const locked = $derived(prefs.connector_write_safety === 'ReadOnlyOnly')
  let draft = $state<ConnectorConfig>()
  let argumentsText = $state('')
  let secret = $state<HTMLInputElement>()
  const saved = $derived(prefs.connectors.find(c => c.id === draft?.id))
  const busy = $derived(!!job?.busy)
  const canTest = $derived(!!draft?.name.trim() && (draft.transport === 'StreamableHttp'
    ? /^https?:\/\/[a-z0-9.-]+(:\d+)?(\/[a-z0-9/_.-]*)?$/i.test(draft.url) && !draft.url.includes('..')
    : /^[a-ce-z]:[\\/].+\.exe$/i.test(draft.command) && !/d:|\.\./i.test(draft.command + '\n' + argumentsText)))

  function open(config?: ConnectorConfig) {
    if (secret) secret.value = ''
    draft = config && config.id !== draft?.id ? $state.snapshot(config) : undefined
    argumentsText = draft?.args.join('\n') ?? ''
    if (!busy) job = undefined
  }
  function add() {
    const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2,'0')).join('')
    open({id:'custom-' + id,name:'',preset:null,enabled:false,transport:'StreamableHttp',url:'',command:'',args:[],access:'DefaultPolicy',cached_tools:[]})
  }
  function test() {
    if (!draft || !canTest || busy || !snapshot.writable) return
    const http = draft.transport === 'StreamableHttp'
    const config = {...$state.snapshot(draft),name:draft.name.trim(),cached_tools:[],
      url:http ? draft.url.trim() : '',command:http ? '' : draft.command.trim(),
      args:http ? [] : argumentsText.split(/\r?\n/).filter(Boolean)}
    job = {id:draft.id,busy:true,message:'Discovering tools…'}
    send('connector_test',{config,token:http ? secret?.value ?? '' : ''})
    if (secret) secret.value = ''
  }
  function policy(access: ConnectorConfig['access']) {
    if (!draft) return
    draft.access = access
    if (saved && snapshot.writable && !busy) send('connector_policy',{id:saved.id,access})
  }
</script>

<section id="s-connector_write_safety" class:found={found === 'connector_write_safety'}>
  <div class="row">
    <div><b>Write safety</b><small>{locked ? 'Write tools are hidden from Voice Ask.' : 'Approve each write before Sable sends it.'}</small></div>
    <Segmented label="Write safety" value={prefs.connector_write_safety}
      options={[{value:'ConfirmInNotch',label:'Confirm in Notch'},{value:'ReadOnlyOnly',label:'Read-only only'}]}
      onchange={v => onchange({connector_write_safety:v})}/>
  </div>
</section>

{#snippet drawer(config: ConnectorConfig, auth: string)}
  <form inert={busy} onsubmit={e => {e.preventDefault(); test()}} autocomplete="off">
    {#if !config.preset}
      <label>Server name<input maxlength="64" placeholder="Build notes" required bind:value={config.name}/></label>
    {/if}
    <div class="field">Transport
      <Segmented label="Transport" value={config.transport} options={[{value:'StreamableHttp',label:'Streamable HTTP'},{value:'LocalStdio',label:'Local stdio'}]} onchange={v => config.transport = v}/>
    </div>
    {#if config.transport === 'StreamableHttp'}
      <label>Endpoint URL<input type="url" required placeholder="https://example.com/mcp" spellcheck="false" bind:value={config.url}/></label>
      <label>Token<input type="password" autocomplete="new-password" spellcheck="false" bind:this={secret}
        placeholder={snapshot.has_token[config.id] && saved?.url === config.url ? 'Saved in Credential Manager' : 'Stored only in Windows Credential Manager'}/></label>
      <small>{auth} Use the token field only. Keep credentials out of URLs.</small>
    {:else}
      <label>Command<input required spellcheck="false" placeholder={'C:\\Tools\\notes-mcp.exe'} bind:value={config.command}/></label>
      <label>Arguments<textarea rows="2" spellcheck="false" placeholder="One argument per line, no credentials" bind:value={argumentsText}></textarea></label>
      <small>Use a trusted local .exe. Its folder becomes the working directory. D: paths and parent directory references are blocked.</small>
    {/if}
    <div class="field">Access policy
      <Segmented label="Access policy" value={config.access}
        options={[{value:'DefaultPolicy',label:'Default'},{value:'ReadOnly',label:'Read-only'},{value:'ConfirmWrites',label:'Confirm writes',disabled:locked},{value:'Disabled',label:'Disabled'}]}
        onchange={policy}/>
    </div>
    <div class="actions">
      {#if saved}
        <button type="button" disabled={busy || !snapshot.writable} onclick={() => {send('connector_remove',{id:config.id}); open()}}>{config.preset ? 'Disconnect' : 'Remove'}</button>
      {:else if !config.preset}
        <button type="button" onclick={() => open()}>Cancel</button>
      {/if}
      {#if job?.id === config.id}
        <span role="status" class:error={job.error}><SignalLight state={job.busy?'Searching':job.error?'Attention':'Done'} active={!!job.busy}/>{job.message}</span>
      {:else if saved}
        {@const reads = saved.cached_tools.filter(t => t.read_only).length}
        {@const writes = saved.cached_tools.length - reads}
        <span>{reads} read tool{reads === 1 ? '' : 's'}, {writes} write tool{writes === 1 ? '' : 's'}</span>
      {/if}
      <button class="test" disabled={!snapshot.writable || !canTest || busy}>{config.preset ? 'Test & Discover Tools' : 'Test & Connect'}</button>
    </div>
  </form>
{/snippet}

{#snippet row(base: ConnectorConfig, description: string, auth: string)}
  {@const current = prefs.connectors.find(c => c.id === base.id)}
  {@const status = current ? current.enabled ? 'Connected' : 'Disabled' : 'Ready'}
  {@const expanded = draft?.id === base.id}
  <div class="entry" id={'s-connector-' + base.id} class:found={found === 'connector-' + base.id}>
    <button class="row" aria-expanded={expanded} onclick={() => open(current ?? base)}>
      <Optic name={base.preset ?? 'CustomMcp'} size={34}/>
      <span class="grow"><b>{base.name}</b><small>{description}</small></span>
      {#if current?.enabled}<span class="mode">{locked || current.access === 'ReadOnly' ? 'Read-only' : 'Read + confirm'}</span>{/if}
      <span class="state"><Optic name={status === 'Connected' ? 'AgentCompleted' : status === 'Ready' ? 'guard' : 'AgentError'} size={17}/>{status}</span>
      <Icon name={expanded ? 'up' : 'down'} size={14}/>
    </button>
    {#if draft && expanded}{@render drawer(draft,auth)}{/if}
  </div>
{/snippet}

<h2>Curated connectors<span>Voice Ask</span></h2>
<section>
  {#each snapshot.catalog as item (item.config.id)}
    {@render row(item.config,item.description,item.auth)}
  {/each}
</section>
<h2>Custom MCP servers<span>Zero idle processes</span></h2>
<section id="s-custom_mcp" class:found={found === 'custom_mcp'}>
  {#each custom as c (c.id)}
    {@render row(c,c.transport === 'StreamableHttp' ? c.url : c.command,'Use a bearer token if your server requires one.')}
  {/each}
  <div class="entry">
    <button class="row add-server" aria-expanded={!!draft && !draft.preset && !saved} onclick={() => draft && !draft.preset && !saved ? open() : add()}>
      <Optic name="CustomMcp" size={34}/><span class="grow">Add MCP server</span><Icon name="plus" size={16}/>
    </button>
    {#if draft && !draft.preset && !saved}{@render drawer(draft,'Use a bearer token if your server requires one.')}{/if}
  </div>
</section>
{#if job?.error && draft?.id !== job.id}<small role="alert" class="error">{job.message}</small>{/if}

<style>
  .entry {position:relative}
  .entry+.entry::before {content:'';position:absolute;inset:0 18px auto;border-top:1px solid var(--border-subtle)}
  button.row {display:flex;width:100%;text-align:left;min-height:64px;gap:13px;border-radius:0}
  b,.add-server {font-weight:570}
  .grow small {margin:1px 0 0;text-overflow:ellipsis;white-space:nowrap;overflow:hidden}
  .state,.mode,.field,label,.actions {display:flex;align-items:center;gap:8px}
  .state,.mode,.actions {font-size:12px;color:var(--text-2)}
  .state {width:100px}
  .mode {margin-right:10px}
  .add-server {color:var(--live)}
  form {display:grid;padding:5px 18px 20px 65px;gap:13px;font-size:13px}
  label,.field {justify-content:space-between;gap:14px}
  input,textarea {width:76%;font:12.5px/18px var(--face-mono);user-select:text;caret-color:var(--live);resize:vertical}
  input,textarea,.actions button {background:var(--ground-light);color:var(--text);border:1px solid var(--border-control);border-radius:var(--r-soft);padding:7px 10px}
  form small {margin-top:-6px;font-size:12px}
  .actions {gap:14px;justify-content:flex-end;padding-top:2px}
  .actions button {white-space:nowrap;font-weight:550}
  .actions button:first-child:not(.test) {margin-right:auto}
  .actions .test {color:var(--text);background:rgb(var(--live-rgb)/.16);border-color:rgb(var(--live-rgb)/.5)}
  .actions button:disabled {opacity:.55}
  .error {color:#ffa596}
  @media(max-width:940px) {.mode {display:none} form {padding-left:18px}.field,.actions {flex-wrap:wrap}}
</style>
