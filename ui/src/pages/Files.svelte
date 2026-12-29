<script lang="ts">
  /** Sable's own file manager: whether folders open in it, how its windows open, what its lists
   *  show, what it reads of a file, which drives Sable leaves alone, and which programs its menu
   *  has left out. The choices are kept by Files itself and not with Sable's other settings. */
  import { tick } from 'svelte'
  import Row from '../Row.svelte'
  import Switch from '../Switch.svelte'
  import Segmented from '../Segmented.svelte'
  import Pictures from '../Pictures.svelte'
  import SettingIcon from '../SettingIcon.svelte'
  import Notice from '../Notice.svelte'
  import Icon from '../Icon.svelte'
  import SavedFilters from './SavedFilters.svelte'
  import { settings } from '../settings'
  import { answer } from '../motion'
  import { send, type FilesChoices, type FolderOpening } from '../shell'

  let { chapter }: { chapter: string } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot), manager = $derived(snapshot.file_manager)
  const files = $derived(snapshot.files), opening = $derived(snapshot.folder_opening)
  // Folders that are Sable's already have nowhere else to be sent.
  const ours = $derived(!!opening?.on || manager?.name === 'Sable')

  // ---- Who opens folders ----
  // What the switch was moved to, until Windows has answered. It goes back by itself after a refusal.
  let wanted = $state<boolean>()
  $effect(() => { if (opening && !opening.busy) wanted = undefined })
  const take = (on: boolean) => { wanted = on; send('open_folders_here', { on }) }
  /** Another file manager is not named here: it is whichever one Windows has as the default. */
  const opener = (name: string | null | undefined, other: string) => !name ? 'File Explorer' : name === 'Sable' ? 'Sable' : other
  /** "Folders and Drives open in Sable. This PC opens in File Explorer." */
  function openers(who: FolderOpening['who']) {
    const by = new Map<string, string[]>()
    for (const { what, name } of who) { const to = opener(name, 'your default file manager'); by.set(to, [...by.get(to) ?? [], what]) }
    const list = new Intl.ListFormat('en', { type: 'conjunction' })
    return [...by].map(([name, what]) => `${list.format(what)} ${what.length > 1 || what[0].endsWith('s') ? 'open' : 'opens'} in ${name}.`).join(' ')
  }

  // ---- What was chosen ----
  const plain: FilesChoices = { start: 'home', restore: false, tabs: false, ready: true, rows: 'middle', view: 'details', group: 'none',
    hidden: false, system: false, endings: true, windows_icons: false, pictures: true, network: true }
  // What was moved here and is not said back yet, so an answer to an older click never undoes a newer one.
  let mine = $state<Partial<FilesChoices>>({})
  const chosen = $derived({ ...plain, ...files?.choices, ...mine })
  $effect(() => {
    const known = files?.choices
    const left = Object.entries(mine).filter(([name, v]) => known && files.kept && known[name as keyof FilesChoices] !== v)
    if (left.length !== Object.keys(mine).length) mine = Object.fromEntries(left)
  })
  const ask = (what: string, more: object = {}) => send('files', { change: { what, ...more } })
  function choose(patch: Partial<FilesChoices>) {
    mine = { ...mine, ...patch }
    ask('choose', { patch })
    for (const name of Object.keys(patch)) {
      const row = document.getElementById('s-files_' + name)
      if (row) answer(row)
    }
  }
  const trouble = $derived(!files ? '' : !files.kept ? 'Sable couldn’t save your last change. Another app may be using its files. Try again.'
    : files.found === 'held' ? 'Another app is using Files settings. What you see here may be out of date.'
    : files.found === 'lost' ? 'Files settings were damaged and have been reset to defaults. The damaged file was kept alongside them.'
    : files.found === 'copied' ? 'Files settings were damaged. The last good backup is in use.' : '')

  // ---- What a filter takes ----
  /** What can be typed, and what it finds. What stands on one line is tried apart. */
  const terms: [string[], string][] = [
    [['budget 2026'], 'Names with every word in them, in any order.'],
    [['*.pdf', 'plan-??.docx'], 'Whole names. * stands for any text, and ? for one character.'],
    [['ext:jpg,png'], 'Files with any of these extensions.'],
    [['kind:file', 'kind:folder'], 'Only files, or only folders.'],
    [['size:>10MB'], 'Files larger than 10 MB. Size and date also take <, <=, =, and >=.'],
    [['modified:>=2026-01-01'], 'Items changed on or after this date.'],
    [['report ext:pdf'], 'Separate words and filters with spaces. Results match all of them.'],
  ]

  // ---- Drives ----
  // While the list is damaged nothing is sent for a single switch. It is made here, from what is still
  // known of it, and sent as a whole.
  let changed = $state<string[]>()
  const damaged = $derived(files?.list === 'damaged')
  const draft = $derived(changed ?? (files?.drives ?? []).filter(d => d.never).map(d => d.id))
  $effect(() => { if (!damaged) changed = undefined })
  const kinds = { fixed: 'Local drive', removable: 'Removable drive', network: 'Network drive', apart: 'Connected, left alone', away: 'Not connected' }
  function never(id: string, on: boolean) {
    const others = draft.filter(d => d !== id)
    if (damaged) changed = on ? [...others, id] : others
    else ask('never', { id, on })
  }

  // ---- Other programs ----
  /** The button that was pressed goes with its row, so the keyboard moves on to the next one. */
  async function again(id: string | undefined, e: MouseEvent) {
    const section = (e.currentTarget as HTMLElement).closest('section')
    ask('ask_again', id ? { id } : {})
    s.say('It will be asked again the next time you open a menu.')
    await tick()
    setTimeout(() => { if (document.activeElement === document.body) (section?.querySelector<HTMLElement>('button') ?? section?.closest('main'))?.focus({ preventScroll: true }) }, 120)
  }
</script>

<!-- A window of Files, 76 by 48: its lines so far apart, or its pictures so large. -->
{#snippet list(step: number)}
  <svg class="look" viewBox="0 0 76 48">{#each Array(Math.ceil(44 / step)) as _, i}{@const y = 5 + i * step}<path class="sign" d="M7 {y}h4v4h-4z"/><path d="M15 {y + 1}h{[22, 16, 25, 19, 13][i % 5]}v2h-{[22, 16, 25, 19, 13][i % 5]}z"/><path class="more" d="M49 {y + 1}h8v2h-8zM62 {y + 1}h7v2h-7z"/>{/each}</svg>
{/snippet}
{#snippet tiles(size: number)}
  {@const gap = size < 10 ? 5 : 6}{@const across = Math.floor((68 + gap) / (size + gap))}{@const left = (76 - across * (size + gap) + gap) / 2}
  <svg class="look" viewBox="0 0 76 48">{#each Array(across * Math.ceil(44 / (size + gap + 2))) as _, i}{@const x = left + i % across * (size + gap)}{@const y = 5 + Math.floor(i / across) * (size + gap + 2)}<rect class="sign" {x} {y} width={size} height={size} rx={size < 10 ? 1 : 2}/><path d="M{x} {y + size + 2}h{size * .8}v1.5h-{size * .8}z"/>{/each}</svg>
{/snippet}

<!-- A drive may have been plugged in while another window was in use. -->
<svelte:window onfocus={() => ask('look')}/>

<!-- It is about all that follows, so it stands before it. -->
{#if trouble}<section><Notice text={trouble} tone="bad"/></section>{/if}
{#if chapter === 'Folders'}
<h2>File manager</h2>
<section>
  <!-- It opens whatever Windows does with folders, so it can be tried before anything is changed. -->
  <div class="row lead" id="s-sable_files" class:found={s.found === 'sable_files'}>
    <SettingIcon name="folder" size={36}/>
    <div>Sable Files<small>{#if opening?.elevated}Sable Files isn’t available while Sable runs as administrator. Restart Sable normally to use it.{:else}Open Sable’s built-in file manager right away without changing how Windows opens folders.{opening?.on ? '' : ' You can use Sable Files anytime on its own, or turn on Open folders in Sable below to make it your default for folders and Windows + E.'}{/if}</small></div>
    <button class="add primary" disabled={!!opening?.elevated} data-tip={opening?.elevated ? 'Unavailable while running as administrator' : 'Open a Sable Files window without changing your default file manager'} onclick={() => send('open_files')}>Open Sable Files</button>
  </div>
  <!-- Both rows stay readable when they cannot be turned on, because they say why. -->
  <Row id="open_folders" label="Open folders in Sable" off={!snapshot.writable} hint={opening?.why_not
    ?? 'Folders, drives, This PC, the Recycle Bin, and Windows + E open in Sable Files, including when opened by other apps. The desktop, Open and Save dialogs, Control Panel, phones, and ZIP files stay in File Explorer. Turn this off or close Sable to restore your previous file manager.'
      + (opening?.portable ? ' This is a portable copy. If power is lost while it runs, start it once more before deleting it, or no folder will open on this PC.' : '')}>
    <Switch label="Open folders in Sable" disabled={!opening || opening.busy || (!!opening.why_not && !opening.on)} checked={wanted ?? !!opening?.on} onchange={take}/>
  </Row>
  <Notice text={opening?.trouble} tone="bad" inset/>
  <Row id="folder_routes" label="What opens folders now" off={!snapshot.writable} hint={!opening ? 'Checking Windows…' : opening.on ? '' : openers(opening.who)}>
    {#if opening?.repair}<button class="add" data-repair-folders disabled={opening.busy} onclick={() => send('repair_folders')}><Icon name="retry" size={15}/>Repair</button>{/if}
  </Row>
  {#if opening?.on}
    <ul class="routes" aria-label="What opens folders now">
      {#each opening.who as { what, name } (what)}
        {@const here = name === 'Sable'}
        <li class:here><Icon name={here ? 'check' : 'alert'} size={14}/><span>{what}</span><small>{opener(name, 'Another app')}</small></li>
      {/each}
    </ul>
  {/if}
  <Row id="replace_explorer" label="Replace File Explorer" hint={ours
    ? 'Sable Files already opens folders that other apps send to File Explorer. Turn off Open folders in Sable to use another file manager instead.'
    : !manager
    ? 'Windows currently opens folders in File Explorer. Set another default file manager in Windows to use this option.'
    : manager.follows
    ? 'Windows opens folders with your default file manager. Turn this on to send folders that other apps open in File Explorer to it instead. Hold Shift to open a folder in File Explorer. Control Panel, the Recycle Bin, phones, and ZIP files stay in File Explorer.'
    : 'Windows opens folders with your default file manager, but Sable can’t follow its windows. Folders that other apps open in File Explorer will stay in File Explorer.'}>
    <Switch label="Replace File Explorer" disabled={ours || !manager?.follows} checked={!ours && !!manager?.follows && prefs.replace_explorer} onchange={v => s.change({ replace_explorer: v })}/>
  </Row>
</section>

<h2>How folders open</h2>
<section>
  <Row id="files_start" label="Start page" off={!files} hint={chosen.restore ? 'What opens when no folder is specified and there are no tabs to restore.' : 'What opens when no folder is specified, such as with Windows + E.'}>
    <Segmented label="Start page" value={chosen.start} options={[{ value: 'home', label: 'Home' }, { value: 'this_pc', label: 'This PC' }]} onchange={start => choose({ start })}/>
  </Row>
  <Row id="files_restore" label="Restore tabs and splits" off={!files} hint="When no Files window is open, reopen up to 32 local tabs and their split panes from your last window. Opening a specific folder always opens that folder instead.">
    <Switch label="Restore tabs and splits" checked={chosen.restore} onchange={restore => choose({ restore })}/>
  </Row>
  <Row id="files_tabs" label="Open folders in" off={!files} hint={chosen.tabs ? 'Folders opened by other apps open as a tab in your last window. A folder that’s already open comes to the front.' : 'Folders opened by other apps open in a new window. A folder that’s already open comes to the front.'}>
    <Segmented label="Open folders in" value={chosen.tabs ? 'tabs' : 'windows'} options={[{ value: 'windows', label: 'New windows' }, { value: 'tabs', label: 'Tabs' }]} onchange={v => choose({ tabs: v === 'tabs' })}/>
  </Row>
  {#if opening?.on}
    <Row id="files_ready" label="Keep Files ready" off={!files} hint="Keeps Files in memory after its last window closes so the next folder opens right away. Turn this off to free that memory after a minute.">
      <Switch label="Keep Files ready" checked={chosen.ready} onchange={ready => choose({ ready })}/>
    </Row>
  {/if}
</section>

{:else if chapter === 'List'}
<h2>The list</h2>
<section>
  <Row id="files_rows" label="Row height" off={!files} hint="Applies to the file list and sidebar in every window.">
    <span class="looks"><Pictures label="Row height" value={chosen.rows} options={[{ value: 'low', label: 'Compact' }, { value: 'middle', label: 'Regular' }, { value: 'high', label: 'Spacious' }]} onchange={rows => choose({ rows })}>
      {#snippet art(value)}{@render list(({ low: 7, middle: 10, high: 14 })[value])}{/snippet}
    </Pictures></span>
  </Row>
  <Row id="files_view" label="View for new folders" off={!files} hint="Used for folders you haven’t customized. Files remembers the view you set for each folder.">
    <span class="looks"><Pictures label="View for new folders" value={chosen.view} options={[{ value: 'details', label: 'Details' }, { value: 'small', label: 'Small' }, { value: 'medium', label: 'Medium' }, { value: 'large', label: 'Large' }]} onchange={view => choose({ view })}>
      {#snippet art(value)}{#if value === 'details'}{@render list(10)}{:else}{@render tiles(({ small: 8, medium: 14, large: 24 })[value])}{/if}{/snippet}
    </Pictures></span>
  </Row>
  <Row id="files_group" label="Groups in new folders" off={!files} hint="Groups files under headings in folders you haven’t customized.">
    <Segmented label="Groups in new folders" value={chosen.group} options={[{ value: 'none', label: 'None' }, { value: 'type', label: 'Type' }, { value: 'date', label: 'Date' }, { value: 'size', label: 'Size' }]} onchange={group => choose({ group })}/>
  </Row>
  <Row id="files_hidden" label="Show hidden files" off={!files} hint="Shown dimmed. Press Ctrl + H to toggle in any Files window.">
    <Switch label="Show hidden files" checked={chosen.hidden} onchange={hidden => choose({ hidden })}/>
  </Row>
  <Row id="files_system" label="Show Windows’ own files" off={!files} hint={chosen.hidden ? 'Protected files that Windows itself needs. Best left alone.' : 'Turn on Show hidden files first.'}>
    <Switch label="Show Windows’ own files" disabled={!chosen.hidden} checked={chosen.hidden && chosen.system} onchange={system => choose({ system })}/>
  </Row>
  <Row id="files_endings" label="Show file name extensions" off={!files} hint="Shows the ending of a name, such as .docx. Apps always show theirs so none can disguise themselves as a document.">
    <Switch label="Show file name extensions" checked={chosen.endings} onchange={endings => choose({ endings })}/>
  </Row>
  <Row id="files_windows_icons" label="Windows’ folder icons" off={!files} hint="Uses File Explorer’s icons for folders, drives, and places, including any custom icons you set.">
    <Switch label="Windows’ folder icons" checked={chosen.windows_icons} onchange={windows_icons => choose({ windows_icons })}/>
  </Row>
</section>

<h2>Previews</h2>
<section>
  <Row id="files_pictures" label="Pictures instead of icons" off={!files} hint="Shows previews for photos, videos, and documents. Turn this off to show file type icons instead.">
    <Switch label="Pictures instead of icons" checked={chosen.pictures} onchange={pictures => choose({ pictures })}/>
  </Row>
  <Row id="files_network" label="Read files on network drives" off={!files} hint="Reads files on network drives for thumbnails and previews. Turn this off on slow connections; previews will then wait until you ask for them.">
    <Switch label="Read files on network drives" checked={chosen.network} onchange={network => choose({ network })}/>
  </Row>
  <Row id="files_online" label="Online-only files" hint="Not downloaded automatically for thumbnails or previews. They download only when you choose “Download to preview” or open them."><span class="fact"><Icon name="lock" size={14}/>Always</span></Row>
</section>

<h2>Find files</h2>
<section>
  <Row label="Filter a folder" hint="Press Ctrl + F in Files and start typing. Press it again to include subfolders."/>
  <!-- Folded, so the page stays short. A search for it in Settings unfolds it. -->
  <details class="tuning" id="s-files_filters" class:found={s.found === 'files_filters'}>
    <summary>Filters you can type<span>Name, type, size, and date</span><Icon name="down" size={15}/></summary>
    <dl class="terms">
      {#each terms as [typed, finds] (finds)}<div><dt>{#each typed as one (one)}<code>{one}</code>{/each}</dt><dd>{finds}</dd></div>{/each}
    </dl>
  </details>
</section>
<SavedFilters/>

{:else}
<h2>Drives left alone</h2>
<section id="s-files_never" class:found={s.found === 'files_never'}>
  <Row label="Drives Sable leaves alone" hint="For a failing drive or one Sable should stay away from. Sable won’t show, search, read, or change anything on it, in Files or anywhere else. Other apps still can. Matches the drive itself, not its letter."/>
  <Notice inset tone="bad" text={damaged ? `The list of excluded drives was damaged. Any drives Sable can still read from it are still left alone. ${files?.stopped ? 'Until you save a new list, Files won’t change anything on any drive. ' : ''}Choose which drives to leave alone, then save.`
    : files?.list === 'nobody' ? 'The part of Files that changes files isn’t responding, so this list can’t be changed right now.'
    : files?.refused ? 'Sable couldn’t save this list. Your previous list is still in use.' : ''}>
    {#snippet action()}
      {#if damaged}<button class="add" onclick={() => ask('never_only', { ids: draft })}>{draft.length ? 'Save list' : 'Leave none alone'}</button>
      {:else if files?.list === 'nobody'}<button class="add" onclick={() => ask('ask_engine')}><Icon name="retry" size={15}/>Try again</button>{/if}
    {/snippet}
  </Notice>
  {#each files?.drives ?? [] as drive (drive.id)}
    {@const name = drive.name || (/^[A-Z]:$/.test(drive.id) ? drive.id : 'Unnamed drive')}
    {@const ready = !drive.needed && (damaged || files?.list === 'known')}
    <!-- A row that cannot be used stays readable, because it says why. -->
    <Row label={name} hint={drive.needed ? 'Contains Windows, your user folder, or Sable.' : kinds[drive.kind]}>
      <Switch label="Leave {name} alone" disabled={!ready} checked={damaged ? draft.includes(drive.id) : drive.never} onchange={on => never(drive.id, on)}/>
    </Row>
  {:else}
    <Row label={files ? 'Looking for drives…' : 'Drives'} off/>
  {/each}
  {#each files?.alone ?? [] as letter (letter)}
    <Row label="{letter}:" hint="Left alone on every PC."><span class="fact"><Icon name="lock" size={14}/>Always</span></Row>
  {/each}
</section>

<h2>Other apps in the menu</h2>
<section id="s-files_out" class:found={s.found === 'files_out'}>
  {#if files?.out.length}
    <Row label="Left out of the menu" hint="These apps add items to the file context menu, but stopped responding or crashed, so Files skips them. Updating an app lets it back in.">
      {#if files.out.length > 1}<button class="add" onclick={e => again(undefined, e)}>Ask all again</button>{/if}
    </Row>
    {#each files.out as one (one.id)}
      <Row label={one.name} hint={one.file}><button class="add" aria-label="Ask {one.name} again" onclick={e => again(one.id, e)}>Ask again</button></Row>
    {/each}
  {:else}
    <Row label="None left out" hint="Other apps can add items when you right-click a file. Any app that stops responding or crashes is skipped and listed here."/>
  {/if}
</section>
{/if}

<style>
  .routes {display:flex;flex-wrap:wrap;gap:8px 20px;margin:0;padding:0 var(--row-x,16px) 14px;list-style:none;font-size:13px;line-height:20px}
  li {display:flex;align-items:center;gap:7px;min-width:0}
  li :global(svg) {flex:none;color:var(--danger)}
  li.here :global(svg) {color:var(--live-2)}
  li small {margin:0;color:var(--text-3);font-size:12.5px;line-height:20px}
  /* Rows part from one another by themselves, and here something stands between them. */
  section :global(.notice+.row::before),.routes+:global(.row::before) {content:"";position:absolute;inset:0 var(--row-x,16px) auto;border-top:1px solid var(--border-subtle)}
  @media (forced-colors:active) {li :global(svg),li.here :global(svg) {color:CanvasText}}
  /* The words give way, so the picture and the button keep their places beside them. */
  .lead {flex-wrap:nowrap;gap:14px}
  .lead>div {flex:1;min-width:0}
  .lead .add {flex:none;white-space:nowrap}
  /* The words give way before a picture goes to a second line. */
  .looks {flex:none;max-width:100%}
  .look {position:absolute;inset:0;width:100%;height:100%;fill:#8d8d96}
  .look .sign {fill:var(--live)}
  .look .more {fill:#55555d}
  /* All that is typed is as wide as the longest of it, so what it finds lines up. */
  .terms {display:grid;grid-template-columns:max-content minmax(0,1fr);column-gap:24px;margin:0;padding:8px var(--row-x,16px) 12px;border-top:1px solid var(--border-subtle);font-size:12.5px;line-height:18px}
  .terms>div {display:grid;grid-template-columns:subgrid;grid-column:1/-1;align-items:baseline;padding:5px 0}
  dt {display:flex;flex-wrap:wrap;gap:2px 14px;min-width:0}
  code {font:500 12px/18px var(--face-mono);color:var(--text);overflow-wrap:anywhere;user-select:text}
  dd {min-width:0;margin:0;color:var(--text-2);text-wrap:pretty}
  @media(max-width:640px) {
    .terms {grid-template-columns:minmax(0,1fr)}
    .terms>div {row-gap:1px;padding:7px 0}
  }
  .fact {display:inline-flex;align-items:center;gap:6px;flex:none;color:var(--text-2);font-size:13px}
</style>
