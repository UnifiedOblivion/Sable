<script lang="ts">
  /** What Ask may do on this PC, what leaves it on the way, and what it has done. What each kind of
   *  act needs is fixed in the shell (`voice::acts::Class`). This page tells it and cannot change it. */
  import { onMount } from 'svelte'
  import Icon from '../Icon.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Segmented from '../Segmented.svelte'
  import Switch from '../Switch.svelte'
  import Empty from '../Empty.svelte'
  import ToolTile from '../ToolTile.svelte'
  import { settings } from '../settings'
  import { everyMinute, type Consent, type Deed, type Prefs } from '../shell'

  const s = settings()
  const prefs = $derived(s.prefs)
  const acts = $derived(prefs.ask_acts)
  // With the local engine speech and model both run here, so most of the second section is moot.
  const cloud = $derived(prefs.voice_mode === 'Cloud')

  const kinds: { name: string; icon: string; say: string; what: [icon: string, label: string, say?: string][] }[] = [
    { name: 'Right away', icon: 'check', say: 'Everyday actions, with Undo when a change can be reversed. An app that asks you something stays open.', what: [
      ['app', 'Open, close and place apps', '“Put Notepad on the left”'],
      ['sound', 'Volume, brightness and media', '“Set Slack to 30%”'],
      ['gear', 'Sable and Windows settings', '“Set hover lift to 75%”'],
      ['bell', 'Notes, reminders and timers', '“Start a timer for 25 minutes”'],
      ['search', 'Search inside an app', '“Search Notepad for release notes”'],
    ] },
    { name: 'Asks first', icon: 'chat', say: 'One prompt in the Notch with the exact target. Approval applies once.', what: [
      ['mail', 'Send or post'], ['trash', 'Delete, or empty Recycle Bin'], ['save', 'Force quit an app'],
      ['power', 'Restart, shut down, sign out'], ['download', 'Install software'], ['pen', 'Replace existing text'],
      ['nib', 'Write text that isn’t word for word yours'],
      ['chat', 'Act after reading a window or page, unless you asked for that exact action'],
    ] },
    { name: 'Never', icon: 'lock', say: 'Sable can open the window, and leaves this part to you.', what: [
      ['key', 'Passwords and security codes'], ['shield', 'Payments and admin prompts'],
      ['code', 'Typing into a terminal'], ['hide', 'Password managers and private windows'],
    ] },
  ]
  const samples: [icon: string, label: string, say: string][] = [
    ['app', 'Apps', '“Open VS Code” · “Minimize this window” · “Quit Discord”'],
    ['sound', 'Volume', '“Turn the volume down” · “Set Slack to 30%” · “Mute Discord”'],
    ['play', 'Media', '“Pause” · “Next song” · “Find photos of London” · “Create a playlist of jazz”'],
    ['gear', 'Sable', '“Set hover lift to 75%” · “Turn on dark mode” · “Undo last setting”'],
    ['nib', 'Writing', '“Set the writing style for Slack to concise”'],
    ['timer', 'Timers', '“Start a timer for 25 minutes” · “Stop my timer”'],
  ]

  const consents: { value: Consent; label: string; desc: string }[] = [
    { value: 'Unasked', label: 'Ask me', desc: 'Sable asks once, the first time a request needs it.' },
    { value: 'Allowed', label: 'Allow', desc: 'Allowed from now on.' },
    { value: 'Refused', label: 'Off', desc: 'Nothing is sent for this.' },
  ]
  const webs: { value: Prefs['voice_web_access']; label: string; desc: string }[] = [
    { value: 'Automatic', label: 'Automatic', desc: 'Ask decides when a question needs the web.' },
    { value: 'WhenAsked', label: 'When asked', desc: 'Only when you say search, look up or research.' },
    { value: 'Off', label: 'Off', desc: 'No web search or research from the Ask shortcut.' },
  ]
  const web = $derived({
    Automatic: 'Ask searches when a question needs current or specific facts, and starts a research report when you ask for one or the question needs multiple sources. Say “stop the research” to cancel a report.',
    WhenAsked: 'Start with “search the web” or “look up” for a quick answer, or “research” or “look into” for a report. Other questions get a direct answer.',
    Off: 'Ask answers from the model alone. Ask with Web Search in the menu still searches.',
  }[prefs.voice_web_access])

  // What goes to the model beside the words (`task::body`, `http::ask_body`).
  const along = ' Matching saved memories, connected tools and their results, and in a follow-up your earlier question and answer are also sent.'

  // ---- What was done ----
  const ends: Record<Deed['how'], [icon: string, says: string]> = {
    done: ['check', 'Done'], unseen: ['alert', 'Not confirmed'], failed: ['close', 'Failed'], stopped: ['stop', 'Stopped'], declined: ['minus', 'Declined'],
  }
  const sent: Record<Deed['sent'], string> = {
    nothing: 'Nothing sent', voice: 'Sent: voice recording for transcription', words: 'Sent: your words',
    controls: 'Sent: your words and one window’s controls', picture: 'Sent: your words and one window’s screenshot',
  }
  const left = (deed: Deed) => {
    const model = sent[deed.sent] ?? sent.words
    return !deed.apple ? model : deed.sent === 'nothing' ? 'Sent to Apple: your music search' : model + '. Sent to Apple: your music search'
  }
  const FEW = 6
  let all = $state(false)
  let now = $state(Date.now())
  const deeds = $derived(s.snapshot.deeds ?? [])
  const listed = $derived(all ? deeds : deeds.slice(0, FEW))
  const clock = $derived(new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit', hour12: prefs.clock_format === 'Hour12' }))
  const date = new Intl.DateTimeFormat(undefined, { weekday: 'short', day: 'numeric', month: 'short' })
  function when(at: number) {
    const minutes = Math.floor((now - at) / 60000)
    if (minutes < 1) return 'Now'
    if (minutes < 60) return minutes + ' min ago'
    return (new Date(at).toDateString() === new Date(now).toDateString() ? '' : date.format(at) + ', ') + clock.format(at)
  }
  // A new entry can be newer than the last minute that was counted.
  $effect(() => { void deeds[0]?.at; now = Date.now() })
  onMount(() => everyMinute(() => now = Date.now()))

  const more: [page: number, id: string, icon: string, label: string][] = [
    [11, 'answers', 'history', 'Ask history'],
    [12, 'memory', 'memory', 'Memory'],
    [4, 'voice_models', 'chip', 'Models'],
    [4, 'voice_speak_replies', 'sound', 'Spoken replies'],
    [4, 'voice_shortcuts', 'keyboard', 'Shortcuts'],
  ]
</script>

<h2>What Ask can do</h2>
<section>
  <div class="row lead" id="s-ask_acts" class:found={s.found === 'ask_acts'}>
    <span class="emblem"><ToolTile name="ask" size={36}/></span>
    <div>Let Ask act on this PC
      <small>{acts ? 'Hold ' + prefs.hotkeys.ask + ' and speak, or type in Search. Press the same keys to stop. Everyday actions run right away, and the ones below ask first.' : 'Ask answers questions without changing anything on this PC.'}</small></div>
    <Switch label="Let Ask act on this PC" checked={acts} onchange={ask_acts => s.change({ ask_acts })}/>
  </div>
  <div class="kinds" class:off={!acts}>
    {#each kinds as kind}
      <div class="kind">
        <h3><Icon name={kind.icon} size={15}/>{kind.name}</h3>
        <p>{kind.say}</p>
        <ul>
          {#each kind.what as [icon, label, say]}
            <li><Icon name={icon} size={16}/><span>{label}{#if say}<small>{say}</small>{/if}</span></li>
          {/each}
        </ul>
      </div>
    {/each}
  </div>
  <details class="tuning">
    <summary>More examples<span></span><Icon name="down" size={15}/></summary>
    <dl>
      {#each samples as [icon, label, say]}<div><dt><Icon name={icon} size={16}/>{label}</dt><dd>{say}</dd></div>{/each}
    </dl>
    <p class="note">Search inside an app needs an accessible Find field. Media searches Pictures and Music by name, folder and tags from the first 600 local files. Playlists save as M3U8 files in Music.</p>
  </details>
</section>

<h2>What leaves this PC</h2>
<section>
  <Row label="Your voice" hint={cloud ? 'The recording goes to your speech model for transcription' + (prefs.voice_send_names ? ', with up to 40 names from your dictionary and open apps' : '') + '. Requests typed in Search send no audio.' : 'Transcribed on this PC.'}>
    <button class="add" onclick={() => s.jump(4, 'voice_mode')}>{cloud ? 'Cloud engine' : 'Local engine'}<Icon name="right" size={13}/></button>
  </Row>
  <Row id="ask_model_acts" label="Your words" off={!acts}
    hint={(prefs.ask_model_acts === 'Refused' ? 'Ask runs only built-in English commands. Questions still go to your Ask model.'
      : 'Sable handles built-in commands in English on this PC. For other phrasing and languages, ' + (cloud ? 'your words go to your Ask model, which picks' : 'your local model picks') + ' from a fixed list of actions and can’t approve prompts.') + along}>
    <Segmented label="Let the model choose actions" value={prefs.ask_model_acts} options={consents} onchange={ask_model_acts => s.change({ ask_model_acts })}/>
  </Row>
  <Row id="ask_inside_apps" label="Work inside apps" off={!acts}
    hint={prefs.ask_inside_apps === 'Refused' ? 'Ask won’t use controls inside apps, including browser tabs, music player windows and Find boxes.'
      : prefs.ask_model_acts === 'Refused' ? 'Used only by built-in commands for browsers, music players and Find boxes while “Your words” is off. Nothing from the window is sent to a model.'
      : 'To work inside an app you named, the model receives its button and field names and list rows (such as mail subjects, chats and file names). It never receives a screenshot.'}>
    <Segmented label="Work inside apps" value={prefs.ask_inside_apps} options={consents} onchange={ask_inside_apps => s.change({ ask_inside_apps })}/>
  </Row>
  <Row label="Text on screen" hint={prefs.screen_context_mode === 'Off' ? 'Questions are sent without screen context.' : 'The app’s name and text near your cursor are sent ' + (cloud ? 'with your question.' : 'to your local model with your question.')}>
    <button class="add" onclick={() => s.jump(4, 'screen_context')}>Screen context<Icon name="right" size={13}/></button>
  </Row>
  <Toggle field="ask_song_search" label="Song lookup" off={!acts} hint={prefs.ask_song_search ? 'Sends the song name, artist (if named) and your PC’s country to Apple’s public search when your player finds no clear match. No account or key needed.' : 'Only your player’s own search is used.'}/>
  {#if cloud}
    <Row id="voice_web_access" label="Web search and research" hint={web + ' Only your question is sent: saved memories, screen context and connected tools stay out. A follow-up also sends your earlier question, and includes the earlier answer only if it contains nothing from this PC. OpenRouter bills each search, and a report runs several.'}>
      <Segmented label="Web search and research" value={prefs.voice_web_access} options={webs} onchange={voice_web_access => s.change({ voice_web_access })}/>
    </Row>
    <Toggle field="ask_private_hosts" label="Only hosts that store nothing" hint={prefs.ask_private_hosts ? 'Your Ask requests and recordings go only to hosts that don’t store them. If a model has no such host, Ask tells you. Dictation recordings, live words and spoken replies aren’t covered.' : 'Any host for your model may answer, including ones that store requests temporarily.'}/>
  {/if}
  <p class="note never"><Icon name="lock" size={15}/><span><b>Never sent:</b> password fields, password managers and private windows. Only an area you select yourself is sent as an image.</span></p>
</section>

<h2>Recent actions{#if deeds.length}<span>Kept until Sable closes</span>{/if}</h2>
<section id="s-deeds" class:found={s.found === 'deeds'}>
  {#if deeds.length}
    <ol>
      {#each listed as deed, i (deed.at + ' ' + deed.says + (deeds.length - i))}
        {@const [sign, end] = ends[deed.how] ?? ends.unseen}
        <li class="row deed {deed.how}">
          <span class="sign"><Icon name={sign} size={15}/></span>
          <div>
            <span class="says">{deed.says}</span>
            <small>{#if deed.how !== 'done'}<b>{end}</b><i></i>{:else}<span class="heard">{end}. </span>{/if}<Icon name={deed.sent === 'nothing' && !deed.apple ? 'lock' : 'globe'} size={12}/>{left(deed)}</small>
          </div>
          <time datetime={new Date(deed.at).toISOString()}>{when(deed.at)}</time>
        </li>
      {/each}
    </ol>
    {#if deeds.length > FEW}
      <button class="all" aria-expanded={all} onclick={() => all = !all}>{all ? 'Show fewer' : 'Show all ' + deeds.length}<Icon name={all ? 'up' : 'down'} size={14}/></button>
    {/if}
  {:else}
    <Empty label="No actions yet" hint="Each action appears here with its result and what was sent."/>
  {/if}
</section>

<h2>More about Ask</h2>
<div class="more">
  {#each more as [page, id, icon, label]}
    <button class="add" onclick={() => s.jump(page, id)}><Icon name={icon} size={15}/>{label}</button>
  {/each}
</div>

<style>
  .lead {justify-content:flex-start}
  .lead>div {flex:1}
  .emblem {line-height:0;flex:none}
  /* The line above a part ends where the lines between rows end. */
  :is(.kinds,.never,.all) {position:relative}
  :is(.kinds,.never,.all)::before {content:"";position:absolute;inset:0 var(--row-x,16px) auto;border-top:1px solid var(--border-subtle)}
  .kinds {display:grid;grid-template-columns:1.12fr 1fr 1fr;transition:opacity var(--dur-std) var(--ease-out)}
  .kinds.off {opacity:.42}
  .kind {padding:16px var(--row-x,16px) 18px;min-width:0}
  .kind+.kind {border-left:1px solid var(--border-subtle)}
  h3 {display:flex;align-items:center;gap:7px;margin:0;font-size:13.5px;line-height:20px;font-weight:600;letter-spacing:-.012em;color:var(--text);text-transform:none}
  h3 :global(svg) {color:var(--live-2)}
  .kind p {margin:4px 0 10px;font-size:12.5px;line-height:18px;color:var(--text-2);text-wrap:pretty}
  ul,ol {list-style:none;margin:0;padding:0}
  ul li {display:flex;gap:10px;padding:5px 0;font-size:13px;line-height:18px}
  ul li :global(svg) {flex:none;margin-top:1px;color:var(--text-3)}
  ul small {margin:1px 0 0;font-size:12px;line-height:17px;color:var(--text-3);user-select:text}

  dl {margin:0;padding:0 var(--row-x,16px)}
  dl>div {display:flex;gap:12px;padding:7px 0;font-size:13px;line-height:18px}
  dt {display:flex;gap:10px;flex:0 0 122px}
  dt :global(svg) {flex:none;margin-top:1px;color:var(--text-3)}
  dd {flex:1;min-width:0;margin:0;color:var(--text-2);user-select:text}
  .note {margin:0;padding:10px var(--row-x,16px) 14px;font-size:12.5px;line-height:18px;color:var(--text-2);text-wrap:pretty}
  .never {display:flex;gap:10px;padding-block:13px}
  .never b {font-weight:560;color:var(--text)}
  .never :global(svg) {flex:none;margin-top:1px;color:var(--live-2)}

  .deed.deed {align-items:flex-start;gap:12px}
  .deed>div {flex:1;min-width:0}
  .sign {display:grid;place-items:center;flex:none;width:20px;height:20px;color:var(--live-2)}
  .failed .sign {color:var(--danger)}
  .unseen .sign {color:color-mix(in srgb,var(--warn) 66%,var(--text))}
  :is(.stopped,.declined) .sign {color:var(--text-2)}
  .says {display:block;line-height:20px;overflow-wrap:anywhere;user-select:text}
  .deed small {display:flex;flex-wrap:wrap;align-items:center;gap:5px;margin:2px 0 0;font-size:12px;line-height:17px;color:var(--text-2)}
  .deed small b {font-weight:560;color:var(--text)}
  .deed small i {width:1px;height:10px;margin:0 3px;background:currentColor;opacity:.4}
  time {flex:none;font-size:12px;line-height:20px;font-variant-numeric:tabular-nums;color:var(--text-2)}
  .all {width:100%;min-height:40px;gap:6px;font-size:12.5px;color:var(--text-2)}
  .all:hover {color:var(--text);background:var(--rail-row-hover)}
  .all:focus-visible {outline-offset:-3px}
  .more {display:flex;flex-wrap:wrap;gap:8px}
  @media(max-width:900px) {
    .kinds {grid-template-columns:1fr}
    .kind+.kind {border-left:0;border-top:1px solid var(--border-subtle)}
  }
</style>
