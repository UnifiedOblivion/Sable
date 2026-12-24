<script lang="ts">
  /** Sable's own file manager: whether folders open in it, how its windows open, what its lists
   *  show, what it reads of a file, which drives Sable leaves alone, and which programs its menu
   *  has left out. The choices are kept by Files itself and not with Sable's other settings. */
  import { tick } from 'svelte'
  import Row from '../Row.svelte'
  import Switch from '../Switch.svelte'
  import Segmented from '../Segmented.svelte'
  import Notice from '../Notice.svelte'
  import Icon from '../Icon.svelte'
  import { settings } from '../settings'
  import { answer } from '../motion'
  import { send, type FilesChoices, type FolderOpening } from '../shell'

  let { chapter }: { chapter: string } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot), manager = $derived(snapshot.file_manager)
  const files = $derived(snapshot.files), opening = $derived(snapshot.folder_opening)

  // ---- Who opens folders ----
  // What the switch was moved to, until Windows has answered. It goes back by itself after a refusal.
  let wanted = $state<boolean>()
  $effect(() => { if (opening && !opening.busy) wanted = undefined })
  const take = (on: boolean) => { wanted = on; send('open_folders_here', { on }) }
  /** "Folders and Drives open in Sable. This PC opens in File Explorer." */
  function openers(who: FolderOpening['who']) {
    const by = new Map<string, string[]>()
    for (const { what, name } of who) by.set(name || 'File Explorer', [...by.get(name || 'File Explorer') ?? [], what])
    const list = new Intl.ListFormat('en', { type: 'conjunction' })
    return [...by].map(([name, what]) => `${list.format(what)} ${what.length > 1 || what[0].endsWith('s') ? 'open' : 'opens'} in ${name}.`).join(' ')
  }

  // ---- What was chosen ----
  const plain: FilesChoices = { start: 'home', tabs: false, ready: true, rows: 'middle', view: 'details', group: 'none',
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
    : files.found === 'held' ? 'Another app is holding the settings of Files. What you see here may be out of date.'
    : files.found === 'lost' ? 'The settings of Files were damaged. They are back to how they came. The damaged file is kept beside them.'
    : files.found === 'copied' ? 'The settings of Files were damaged. The last good copy is in use.' : '')

  // ---- Drives ----
  // While the list is damaged nothing is sent for a single switch. It is made here, from what is still
  // known of it, and sent as a whole.
  let changed = $state<string[]>()
  const damaged = $derived(files?.list === 'damaged')
  const draft = $derived(changed ?? (files?.drives ?? []).filter(d => d.never).map(d => d.id))
  $effect(() => { if (!damaged) changed = undefined })
  const kinds = { fixed: 'Drive in or on this PC', removable: 'Removable drive', network: 'Network drive', apart: 'Connected, and left alone', away: 'Not connected now' }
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
    s.say('It is asked again the next time you open a menu.')
    await tick()
    setTimeout(() => { if (document.activeElement === document.body) (section?.querySelector<HTMLElement>('button') ?? section?.closest('main'))?.focus({ preventScroll: true }) }, 120)
  }
</script>

<!-- A drive may have been plugged in while another window was in use. -->
<svelte:window onfocus={() => ask('look')}/>

<!-- It is about all that follows, so it stands before it. -->
{#if trouble}<section><Notice text={trouble} tone="bad"/></section>{/if}
{#if chapter === 'Folders'}
<h2>File manager</h2>
<section>
  <!-- Both rows stay readable when they cannot be turned on, because they say why. -->
  <Row id="open_folders" label="Open folders in Sable" off={!snapshot.writable} hint={opening?.why_not
    ?? 'Folders, drives, This PC, the Recycle Bin and Windows + E open in Sable, also when another app opens them. The desktop, Open and Save windows, Control Panel, phones and ZIP files stay with File Explorer. While Sable is closed, and once you turn this off or remove Sable, folders open as they did before.'
      + (opening?.portable ? ' This copy is portable. If the power fails while it runs, start it once more before you delete it, or no folder will open.' : '')}>
    <Switch label="Open folders in Sable" disabled={!opening || opening.busy || (!!opening.why_not && !opening.on)} checked={wanted ?? !!opening?.on} onchange={take}/>
  </Row>
  <Notice text={opening?.trouble} tone="bad" inset/>
  <Row id="folder_routes" label="What opens them now" off={!snapshot.writable} hint={!opening ? 'Asking Windows…' : opening.on ? '' : openers(opening.who)}>
    {#if opening?.repair}<button class="add" data-repair-folders disabled={opening.busy} onclick={() => send('repair_folders')}><Icon name="retry" size={15}/>Repair</button>{/if}
  </Row>
  {#if opening?.on}
    <ul class="routes" aria-label="What opens them now">
      {#each opening.who as { what, name } (what)}
        {@const here = name === 'Sable'}
        <li class:here><Icon name={here ? 'check' : 'alert'} size={14}/><span>{what}</span><small>{name || 'File Explorer'}</small></li>
      {/each}
    </ul>
  {/if}
  <Row id="replace_explorer" label="Replace File Explorer" off={!!opening?.on} hint={opening?.on
    ? 'Sable already opens the folders that other apps send to File Explorer.'
    : !manager
    ?'Windows opens your folders with File Explorer. Set another file manager as your default for folders to turn this on.'
    : manager.follows
    ? `Windows opens your folders with ${manager.name}. Turn this on to send folders other apps open in File Explorer to ${manager.name} instead. Hold Shift to open a folder in File Explorer. Control Panel, the Recycle Bin, phones and zip files stay in File Explorer.`
    : `Windows opens your folders with ${manager.name}, but Sable can’t detect its windows. Folders that other apps open in File Explorer will stay in File Explorer.`}>
    <Switch label="Replace File Explorer" disabled={!manager?.follows} checked={!!manager?.follows && prefs.replace_explorer} onchange={v => s.change({ replace_explorer: v })}/>
  </Row>
</section>

<h2>How folders open</h2>
<section>
  <Row id="files_start" label="Start page" off={!files} hint="What opens when no folder is asked for, as with Windows + E.">
    <Segmented label="Start page" value={chosen.start} options={[{ value: 'home', label: 'Home' }, { value: 'this_pc', label: 'This PC' }]} onchange={start => choose({ start })}/>
  </Row>
  <Row id="files_tabs" label="Open folders in" off={!files} hint={chosen.tabs ? 'A folder from another app becomes a tab in the window you used last. One that is open already comes to the front.' : 'A folder from another app gets a window of its own. One that is open already comes to the front.'}>
    <Segmented label="Open folders in" value={chosen.tabs ? 'tabs' : 'windows'} options={[{ value: 'windows', label: 'New windows' }, { value: 'tabs', label: 'Tabs' }]} onchange={v => choose({ tabs: v === 'tabs' })}/>
  </Row>
  {#if opening?.on}
    <Row id="files_ready" label="Keep Files ready" off={!files} hint="Files stays in memory after its last window closes, so the next folder opens at once. Turn this off to free that memory after a minute.">
      <Switch label="Keep Files ready" checked={chosen.ready} onchange={ready => choose({ ready })}/>
    </Row>
  {/if}
</section>

{:else if chapter === 'List'}
<h2>The list</h2>
<section>
  <Row id="files_rows" label="Row height" off={!files} hint="In the list and at the side of every window.">
    <Segmented label="Row height" value={chosen.rows} options={[{ value: 'low', label: 'Compact' }, { value: 'middle', label: 'Regular' }, { value: 'high', label: 'Spacious' }]} onchange={rows => choose({ rows })}/>
  </Row>
  <Row id="files_view" label="View for new folders" off={!files} hint="For folders you haven’t set up yourself. Files remembers the view you give a folder.">
    <Segmented label="View for new folders" value={chosen.view} options={[{ value: 'details', label: 'Details' }, { value: 'small', label: 'Small' }, { value: 'medium', label: 'Medium' }, { value: 'large', label: 'Large' }]} onchange={view => choose({ view })}/>
  </Row>
  <Row id="files_group" label="Groups in new folders" off={!files} hint="Puts files under headings, in folders you haven’t set up yourself.">
    <Segmented label="Groups in new folders" value={chosen.group} options={[{ value: 'none', label: 'None' }, { value: 'type', label: 'Type' }, { value: 'date', label: 'Date' }, { value: 'size', label: 'Size' }]} onchange={group => choose({ group })}/>
  </Row>
  <Row id="files_hidden" label="Show hidden files" off={!files} hint="Shown paler than the others. Ctrl + H does the same in every window of Files.">
    <Switch label="Show hidden files" checked={chosen.hidden} onchange={hidden => choose({ hidden })}/>
  </Row>
  <Row id="files_system" label="Show Windows’ own files, too" off={!files} hint={chosen.hidden ? 'Hidden files that Windows itself needs. Best left alone.' : 'Turn on hidden files first.'}>
    <Switch label="Show Windows’ own files, too" disabled={!chosen.hidden} checked={chosen.hidden && chosen.system} onchange={system => choose({ system })}/>
  </Row>
  <Row id="files_endings" label="Show file name extensions" off={!files} hint="The ending of a name, such as .docx. Programs always show theirs, so none can pass for a document.">
    <Switch label="Show file name extensions" checked={chosen.endings} onchange={endings => choose({ endings })}/>
  </Row>
  <Row id="files_windows_icons" label="Windows’ folder icons" off={!files} hint="Draws folders, drives and places as File Explorer does, with the icons you gave them.">
    <Switch label="Windows’ folder icons" checked={chosen.windows_icons} onchange={windows_icons => choose({ windows_icons })}/>
  </Row>
</section>

<h2>Previews</h2>
<section>
  <Row id="files_pictures" label="Pictures instead of icons" off={!files} hint="Photos, videos and documents show what is in them. Turn this off to show the icon of their type.">
    <Switch label="Pictures instead of icons" checked={chosen.pictures} onchange={pictures => choose({ pictures })}/>
  </Row>
  <Row id="files_network" label="Look into files on the network" off={!files} hint="Reads files on network drives for their pictures and previews. Turn this off for a slow connection. A preview then waits until you ask for it.">
    <Switch label="Look into files on the network" checked={chosen.network} onchange={network => choose({ network })}/>
  </Row>
  <Row id="files_online" label="Files that are only online" hint="Never downloaded for a picture or a preview. They download when you open them."><span class="fact"><Icon name="lock" size={14}/>Always</span></Row>
</section>

{:else}
<h2>Drives left alone</h2>
<section id="s-files_never" class:found={s.found === 'files_never'}>
  <Row label="Drives Sable leaves alone" hint="For a drive that is failing, or one that Sable should keep away from. Sable doesn’t show, search, read or change anything on it, in Files or anywhere else. Other apps still can. It goes by the drive and not by its letter."/>
  <Notice inset tone="bad" text={damaged ? `The list of these drives was damaged. Those Sable still knows of are left alone. ${files?.stopped ? 'Until you make the list again, Files changes nothing on any drive. ' : ''}Choose the drives, then save the list.`
    : files?.list === 'nobody' ? 'The part of Files that changes files doesn’t answer, so this list can’t be changed now.'
    : files?.refused ? 'Sable couldn’t save this list. It is as it was before.' : ''}>
    {#snippet action()}
      {#if damaged}<button class="add" onclick={() => ask('never_only', { ids: draft })}>{draft.length ? 'Save the list' : 'Leave none alone'}</button>
      {:else if files?.list === 'nobody'}<button class="add" onclick={() => ask('ask_engine')}><Icon name="retry" size={15}/>Try again</button>{/if}
    {/snippet}
  </Notice>
  {#each files?.drives ?? [] as drive (drive.id)}
    {@const name = drive.name || (/^[A-Z]:$/.test(drive.id) ? drive.id : 'A drive without a name')}
    {@const ready = !drive.needed && (damaged || files?.list === 'known')}
    <!-- A row that cannot be used stays readable, because it says why. -->
    <Row label={name} hint={drive.needed ? 'Windows, your own folder or Sable is on it.' : kinds[drive.kind]}>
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
    <Row label="Left out of the menu" hint="These apps add entries to the menu of a file. They stopped answering or crashed, so Files goes on without them. An update of the app lets it back in.">
      {#if files.out.length > 1}<button class="add" onclick={e => again(undefined, e)}>Ask all again</button>{/if}
    </Row>
    {#each files.out as one (one.id)}
      <Row label={one.name} hint={one.file}><button class="add" aria-label="Ask {one.name} again" onclick={e => again(one.id, e)}>Ask again</button></Row>
    {/each}
  {:else}
    <Row label="None is left out" hint="Right-click a file, and other apps can add entries of their own. One that stops answering or crashes is left out from then on, and stands here."/>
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
  .fact {display:inline-flex;align-items:center;gap:6px;flex:none;color:var(--text-2);font-size:13px}
</style>
