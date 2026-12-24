<script lang="ts">
  import Icon from './Icon.svelte'
  import Notice from './Notice.svelte'
  import Progress from './Progress.svelte'
  import SignalLight from './SignalLight.svelte'
  import { send, type UpdateInfo } from './shell'
  let { update:u, writable }:{ update:UpdateInfo;writable:boolean }=$props()
  let confirming=$state(false)
  const when=$derived(u.checked?new Date(u.checked*1000).toLocaleString(undefined,{month:'short',day:'numeric',hour:'numeric',minute:'2-digit'}):'')
  const status=$derived(u.waits?'Waiting for your files':u.busy?u.available?'Downloading update…':'Checking GitHub…':u.ready?'Ready to install':u.available?'Update available':u.error?'Check failed':u.checked?'Sable is up to date':'Software update')
  // Render headings and bullets as text. Never interpret release HTML
  // or open a URL supplied by release notes.
  const lines=$derived((u.available?.notes||'').split(/\r?\n/).map(line=>({
    heading:/^#{1,6}\s/.test(line),
    text:line.replace(/^#{1,6}\s+/,'').replace(/^[-*]\s+/,'• ').replace(/\[([^\]]+)\]\(https?:\/\/[^)]+\)/g,'$1').replace(/\*\*|\x60/g,'')
  })).filter(line=>line.text.trim()).slice(0,6))
  function act(action:string){confirming=false;send('update',{action})}
</script>
<div class="software">
  <span class="app-icon"><Icon name="brand" size={50}/></span>
  <div aria-live="polite"><h2>{#if u.busy || u.ready || u.error}<SignalLight state={u.busy||u.waits?'Syncing':u.ready?'Done':'Error'} active={u.busy||u.waits}/>{/if}{status}</h2>
    <small>Sable {u.current} for Windows{when ? ' · Checked ' + when : ''}</small>
  </div>
  {#if !u.available}<button data-update="check" class="add" disabled={!writable || u.busy} onclick={()=>act('check')}><span class:busy={u.busy&&!u.available}><Icon name="updates" size={16}/></span>Check now</button>{/if}
</div>
{#if u.available}
  <div class="release">
    <div class="line"><strong>Sable {u.available.tag.replace(/^v/,'')}</strong><small>{(u.available.size/1048576).toFixed(1)} MB</small></div>
    {#if lines.length}
      <div class="notes">
        {#each lines as line}<div class:heading={line.heading}>{line.text}</div>{/each}
      </div>
    {/if}
    <div class="links">
      <button disabled={u.busy} onclick={()=>act('notes')}>Full release notes on GitHub <Icon name="right" size={13}/></button>
      {#if !u.ready && !u.busy}<button onclick={()=>act('check')}>Check again</button>{/if}
    </div>
    {#if u.busy}
      <Progress value={u.progress} label="Update download"/>
    {:else if u.waits}
      <div class="line">
        <small>Sable is still changing files. It restarts by itself at the next safe moment, and goes on with them after that.</small>
        <button data-update="stay" class="add" disabled={!writable} onclick={()=>act('stay')}>Not now</button>
      </div>
    {:else if u.ready}
      <div class="line">
        <small>{confirming ? 'Sable will close and reopen. A backup stays beside the app.' : 'SHA-256 verified against the GitHub release.'}</small>
        <div class="actions">
          {#if confirming}
            <button class="add" onclick={()=>confirming=false}>Cancel</button>
            <button data-update="install" class="primary" disabled={!writable} onclick={()=>act('install')}>Install and restart</button>
          {:else}
            <button class="add" onclick={()=>act('discard')}>Discard</button>
            <button data-update="confirm" class="primary" disabled={!writable} onclick={()=>confirming=true}>Restart to update…</button>
          {/if}
        </div>
      </div>
    {:else}
      <div class="line"><small>From UnifiedOblivion/Sable on GitHub</small>
        <button data-update="download" class="primary" disabled={!writable} onclick={()=>act('download')}>Download update</button>
      </div>
    {/if}
  </div>
{/if}
<Notice text={u.error} tone="bad"/>
<style>
  .software,.line{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
  .software{padding:21px;gap:18px;border-bottom:1px solid var(--border-subtle)}
  .software button,.line>:last-child{margin-left:auto}
  .actions{display:flex;align-items:center;gap:8px;flex-wrap:wrap;justify-content:flex-end}
  .app-icon{display:grid;place-items:center;height:66px;width:66px;border-radius:17px;background:radial-gradient(ellipse at 45% -20%,#70688f,#282735 56%,#15151e);
    box-shadow:inset 0 1px 1px #ffffff50,0 4px 8px -3px #0005}
  h2{margin:0;font-size:17px;letter-spacing:-.022em;justify-content:flex-start}
  .release{padding:18px 21px;border-bottom:1px solid var(--border-subtle)}
  small{margin:0}
  .links {display:flex;align-items:center;gap:18px;margin:4px 0 13px}
  .links button{min-height:24px;color:var(--live-2);font:500 12.5px var(--face-ui);gap:2px}
  .links button:hover {text-decoration:underline}
  .notes .heading {font-weight:610;color:var(--text);margin-block:6px 2px}
  .notes{white-space:pre-line;overflow-wrap:anywhere;user-select:text;max-height:230px;overflow:auto;font-size:13px;line-height:1.55;color:var(--text-2);margin:12px 0 18px}
  button span{display:flex}
  .busy{animation:revolve 1.5s linear infinite}
  @keyframes revolve{to{rotate:360deg}}
</style>
