<script lang="ts">
  /** The cockpit: this PC's sound, microphone, displays, theme, network and power, read from
   *  Windows and changed in place. A control for hardware this PC does not have is not drawn. */
  import Switch from './Switch.svelte'
  import Slider from './Slider.svelte'
  import Segmented from './Segmented.svelte'
  import Icon from './Icon.svelte'
  import SettingIcon from './SettingIcon.svelte'
  import { adapter, brief, type Hardware } from './shell'
  let { hw, meter, icons, found, act, open }: {
    hw: Hardware; meter: number; icons: Record<string, string>; found: string
    act: (action: object) => void; open: (page: string) => void
  } = $props()

  // A value the user has just set shows until Windows reports it back, so a slider never
  // jumps to an older reading in the middle of a drag.
  let held = $state<Record<string, { v: number | boolean | string; at: number }>>({})
  let now = $state(Date.now())
  function hold(key: string, v: number | boolean | string, action: object) {
    held[key] = { v, at: Date.now() }
    now = Date.now()
    act(action)
  }
  function seen<T extends number | boolean | string>(key: string, read: T): T {
    const h = held[key]
    return h && now - h.at < 2600 ? h.v as T : read
  }
  $effect(() => { void hw; now = Date.now() })

  let scope = $state<'Apps' | 'Windows' | 'Both'>('Both')
  const dark = $derived(scope === 'Apps' ? seen('dark_apps', hw.dark_apps) : scope === 'Windows' ? seen('dark_windows', hw.dark_windows)
    : seen('dark_apps', hw.dark_apps) && seen('dark_windows', hw.dark_windows))
  function theme(on: boolean) {
    if (scope !== 'Windows') held.dark_apps = { v: on, at: Date.now() }
    if (scope !== 'Apps') held.dark_windows = { v: on, at: Date.now() }
    now = Date.now()
    act({ action: 'dark_mode', scope, dark: on })
  }

  // Sleep, Restart and Empty Recycle Bin ask twice. The second button is live for a few seconds.
  let asking = $state('')
  let timer = 0
  const power: [kind: string, label: string, icon: string, hint: string][] = [
    ['Lock', 'Lock', 'lock', 'Lock this PC now'],
    ['DisplayOff', 'Display off', 'displayoff', 'Turn the screens off until you move the mouse'],
    ['Sleep', 'Sleep', 'moon', 'Put this PC to sleep'],
    ['Restart', 'Restart', 'restart', 'Close everything and restart'],
    ['EmptyBin', 'Empty Recycle Bin', 'bin', 'Delete everything in the Recycle Bin'],
  ]
  const twice = (kind: string) => kind === 'Sleep' || kind === 'Restart' || kind === 'EmptyBin'
  function run(kind: string) {
    clearTimeout(timer)
    if (twice(kind) && asking !== kind) {
      asking = kind
      timer = window.setTimeout(() => asking = '', 5000)
      return
    }
    asking = ''
    act({ action: 'power', kind, confirmed: twice(kind) })
  }
  const off = $derived(!hw.armed)
  const volume = $derived(seen('volume', hw.volume ?? 0))
  const muted = $derived(seen('muted', hw.muted ?? false))
  const micMuted = $derived(seen('mic_muted', hw.mic_muted ?? false))
</script>

{#if off}<p class="note"><Icon name="eye" size={15}/>Read-only session: devices are listed, and changes are switched off.</p>{/if}

<h2>Sound</h2>
<section id="s-output" class:found={found === 'output'}>
  {#if hw.outputs.length}
    <div class="row top"><div>Output device<small>Where Windows plays sound.</small></div>
      <div class="devices" role="radiogroup" aria-label="Output device">
        {#each hw.outputs as d (d.id)}
          {@const on = seen('output', hw.outputs.find(x => x.default)?.id ?? '') === d.id}
          <button role="radio" aria-checked={on} disabled={off} onclick={() => hold('output', d.id, { action: 'output_device', id: d.id })}>
            <Icon name="headphones" size={15}/><span title={d.name}>{brief(d.name)}<i>{adapter(d.name)}</i></span>{#if on}<Icon name="check" size={15}/>{/if}
          </button>
        {/each}
      </div>
    </div>
  {:else}<div class="row">No sound output is connected.</div>{/if}
  {#if hw.volume !== null}
    <div class="row" id="s-volume" class:found={found === 'volume'}><div>Master volume</div>
      <div class="range">
        <button class="icon" class:lit={muted} aria-pressed={muted} aria-label={muted ? 'Unmute' : 'Mute'} title={muted ? 'Unmute' : 'Mute'} disabled={off}
          onclick={() => hold('muted', !muted, { action: 'mute', on: !muted })}><Icon name={muted ? 'mute' : 'sound'}/></button>
        <span class:dim={muted || off} inert={off}><Slider label="Master volume" value={volume} min={0} max={100} step={1} format={v => v + '%'} onchange={v => hold('volume', v, { action: 'volume', level: v })}/></span>
        <output>{volume}%</output>
      </div>
    </div>
  {/if}
</section>
{#if hw.sessions.length}
  <section id="s-mixer" class:found={found === 'mixer'}>
    {#each hw.sessions as s (s.pid)}
      {@const level = seen('app' + s.pid, s.volume)}
      {@const quiet = seen('appmute' + s.pid, s.muted)}
      <div class="row lead">
        {#if s.icon && icons[s.icon]}<img class="app" src={icons[s.icon]} alt=""/>{:else}<SettingIcon name="app" size={26}/>{/if}
        <div class="name">{s.name}<small>{s.active ? 'Playing' : 'Open'}{s.device ? ' on ' + brief(s.device) : ''}</small></div>
        <div class="range">
          <button class="icon" class:lit={quiet} aria-pressed={quiet} aria-label="{quiet ? 'Unmute' : 'Mute'} {s.name}" disabled={off}
            onclick={() => hold('appmute' + s.pid, !quiet, { action: 'app_mute', pid: s.pid, on: !quiet })}><Icon name={quiet ? 'mute' : 'sound'}/></button>
          <span class:dim={quiet || off} inert={off}><Slider label="{s.name} volume" value={level} min={0} max={100} step={1} width={190} format={v => v + '%'} onchange={v => hold('app' + s.pid, v, { action: 'app_volume', pid: s.pid, level: v })}/></span>
          <output>{level}%</output>
        </div>
      </div>
    {/each}
  </section>
{:else}
  <section><div class="row quiet">No app has sound open. Apps appear here while they play.</div></section>
{/if}

<h2>Microphone</h2>
<section id="s-input" class:found={found === 'input'}>
  {#if hw.inputs.length}
    <div class="row top"><div>Input device<small>The microphone apps listen to.</small></div>
      <div class="devices" role="radiogroup" aria-label="Input device">
        {#each hw.inputs as d (d.id)}
          {@const on = seen('input', hw.inputs.find(x => x.default)?.id ?? '') === d.id}
          <button role="radio" aria-checked={on} disabled={off} onclick={() => hold('input', d.id, { action: 'input_device', id: d.id })}>
            <Icon name="mic" size={15}/><span title={d.name}>{brief(d.name)}<i>{adapter(d.name)}</i></span>{#if on}<Icon name="check" size={15}/>{/if}
          </button>
        {/each}
      </div>
    </div>
    {#if hw.mic_muted !== null}
      <div class="row"><div>Mute microphone<small>Silences the default microphone for every app.</small></div>
        <Switch label="Mute microphone" checked={micMuted} disabled={off} onchange={v => hold('mic_muted', v, { action: 'mic_mute', on: v })}/>
      </div>
    {/if}
    <div class="row"><div>Input level<small>{micMuted ? 'Muted.' : 'Moves while an app is listening.'}</small></div>
      <div class="meter" role="meter" aria-label="Microphone level" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(meter * 100)}>
        <i style:transform="scaleX({micMuted ? 0 : Math.min(1, meter)})"></i>
      </div>
    </div>
  {:else}<div class="row quiet">No microphone is connected.</div>{/if}
</section>

<h2>Displays</h2>
<section id="s-displays" class:found={found === 'displays'}>
  {#each hw.monitors as m (m.device)}
    {@const level = seen('b' + m.device, m.brightness ?? 0)}
    <div class="row lead">
      <SettingIcon name="monitor" size={26}/>
      <div class="name">{m.name}{#if m.primary}<em>Main</em>{/if}<small>{m.detail}</small></div>
      {#if m.ddc && m.brightness !== null}
        <div class="range">
          <Icon name="sun" size={16}/>
          <span class:dim={off} inert={off}><Slider label="{m.name} brightness" value={level} min={0} max={100} step={1} format={v => v + '%'} onchange={v => hold('b' + m.device, v, { action: 'brightness', monitor: m.device, level: v })}/></span>
          <output>{level}%</output>
        </div>
      {:else}
        <span class="quiet">Brightness is set on the monitor itself</span>
      {/if}
    </div>
  {:else}<div class="row quiet">No display answered.</div>{/each}
  <div class="row"><div>Dark mode<small>Apps, the taskbar and Start can differ.</small></div>
    <div class="range">
      <Segmented label="Dark mode applies to" value={scope} onchange={v => scope = v} options={[{ value: 'Apps', label: 'Apps' }, { value: 'Windows', label: 'Windows' }, { value: 'Both', label: 'Both' }]}/>
      <Switch label="Dark mode for {scope.toLowerCase()}" checked={dark} disabled={off} onchange={theme}/>
    </div>
  </div>
  <div class="row"><div class="quiet">Scaling, HDR and arrangement</div><button class="link" onclick={() => open('ms-settings:display')}>Windows display settings<Icon name="external" size={14}/></button></div>
</section>

<h2>Network</h2>
<section id="s-network" class:found={found === 'network'}>
  {#if hw.ethernet}
    <div class="row lead"><SettingIcon name="ethernet" size={26}/>
      <div class="name">{hw.ethernet.name}
        <small>{hw.ethernet.connected ? 'Connected' : 'Cable unplugged'}{#if hw.ipv4}<span>IPv4 {hw.ipv4}</span>{/if}</small>
      </div>
      <span class="speed">{hw.ethernet.speed}</span>
      <button class="link" onclick={() => open('ms-settings:network-ethernet')}>Ethernet settings<Icon name="external" size={14}/></button>
    </div>
  {/if}
  {#if hw.has_wifi}<div class="row lead"><SettingIcon name="wifi" size={26}/><div class="name">Wi-Fi<small>Adapter present</small></div></div>{/if}
  {#if hw.has_bluetooth}<div class="row lead"><SettingIcon name="bluetooth" size={26}/><div class="name">Bluetooth<small>Radio present</small></div></div>{/if}
  {#if !hw.ethernet && !hw.has_wifi && !hw.has_bluetooth}<div class="row quiet">No network adapter answered.</div>{/if}
</section>

<h2>Focus and power</h2>
<section id="s-power" class:found={found === 'power'}>
  <div class="row"><div>Media keys<small>Sent to whichever app is playing.</small></div>
    <div class="keys">
      {#each [['Prev', 'prev', 'Previous track'], ['PlayPause', 'play', 'Play or pause'], ['Next', 'next', 'Next track']] as [key, icon, label]}
        <button class="icon" aria-label={label} title={label} disabled={off} onclick={() => act({ action: 'media', key })}><Icon name={icon}/></button>
      {/each}
    </div>
  </div>
  <div class="row top"><div>This PC<small>Sleep, Restart and Empty Recycle Bin ask first.</small></div>
    <div class="power">
      {#each power as [kind, label, icon, hint]}
        <button class:ask={asking === kind} title={hint} disabled={off} onclick={() => run(kind)}>
          <Icon name={icon} size={15}/>{asking === kind ? 'Confirm: ' + label.toLowerCase() : label}
        </button>
      {/each}
      {#if asking}<button class="cancel" onclick={() => { asking = ''; clearTimeout(timer) }}>Cancel</button>{/if}
    </div>
  </div>
</section>

<style>
  .note {display:flex;align-items:center;gap:9px;margin:0 0 14px;padding:9px 13px;font-size:12.5px;color:var(--text-2);border:1px solid var(--border);border-radius:var(--r-md);background:var(--bg-surface)}
  .top {align-items:flex-start}
  .top>div:first-child {padding-top:5px}
  .devices {display:grid;grid-template-columns:minmax(0,1fr);gap:4px;flex:none;width:58%}
  .devices button {justify-content:flex-start;gap:10px;min-width:0;height:34px;padding:0 11px;font-size:13px;color:var(--text-2);border:1px solid transparent;border-radius:var(--r-md)}
  /* A read-only list is still a list to read. */
  .devices button:disabled {opacity:1}
  .devices span {flex:1;min-width:0;text-align:left;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .devices i {margin-left:8px;font-style:normal;font-size:12px;color:var(--text-3)}
  .name small {white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .name small span,.speed {font:500 11.5px var(--face-mono);color:var(--text-2)}
  .name small span {margin-left:10px;padding-left:10px;border-left:1px solid var(--border-control)}
  .devices [aria-checked=true] {color:var(--text);background:var(--bg-raised);border-color:var(--border-control);box-shadow:var(--bevel-top)}
  .devices [aria-checked=true] :global(svg:last-child) {color:var(--live-2)}
  .icon {width:30px;height:30px;color:var(--text-2);border:1px solid var(--border)}
  .icon.lit {color:var(--text-inv);background:var(--primary-bg);border-color:transparent}
  .dim {opacity:.45}
  .range :global(svg) {color:var(--text-2);flex:none}
  .range .icon.lit :global(svg) {color:inherit}
  .name {flex:1;min-width:0}
  .name em {margin-left:8px;font:600 10.5px var(--face-mono);font-style:normal;color:var(--text-2);padding:1px 6px;border:1px solid var(--border-control);border-radius:5px}
  .app {flex:none;width:26px;height:26px}
  .quiet {color:var(--text-2);font-size:13px}
  .meter {width:240px;height:8px;border-radius:4px;background:var(--bg-well);box-shadow:var(--recess);overflow:hidden}
  .meter i {display:block;height:100%;background:linear-gradient(90deg,var(--live-deep),var(--live),var(--live-2));transform-origin:0 50%;transition:transform 90ms linear}
  .link {gap:7px;height:30px;padding:0 11px;font-size:12.5px;color:var(--text);border:1px solid var(--border-control);background:var(--sheen) var(--bg-raised);box-shadow:var(--bevel-top)}
  .keys {display:flex;gap:6px}
  .power {display:flex;flex-wrap:wrap;justify-content:flex-end;gap:6px;max-width:66%}
  .power button {gap:8px;height:32px;padding:0 12px;font-size:12.5px;font-weight:520;border:1px solid var(--border-control);background:var(--sheen) var(--bg-raised);box-shadow:var(--bevel-top)}
  .power .ask {color:#fff;background:var(--danger-solid);border-color:transparent}
  .power .ask:hover:not(:disabled) {background:var(--danger)}
  .power .cancel {background:none;box-shadow:none;border-color:transparent;color:var(--text-2)}
</style>
