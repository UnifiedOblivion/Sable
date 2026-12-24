<script lang="ts">
  import DisplayRow from '../DisplayRow.svelte'
  import Icon from '../Icon.svelte'
  import Select from '../Select.svelte'
  import ShortcutsCard from '../ShortcutsCard.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Range from '../Range.svelte'
  import Choice from '../Choice.svelte'
  import { px, settings } from '../settings'
  import { SEARCH_GROUPS, send, type HotkeyCapture, type HotkeyKey, type Prefs } from '../shell'
  let { chapter, capture, startCapture, cancelCapture, resetKeys, resetKey }: {
    chapter: string; capture: HotkeyCapture | null
    startCapture: (action: HotkeyKey) => void; cancelCapture: () => void; resetKeys: () => void; resetKey: (action: HotkeyKey) => void
  } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), snapshot = $derived(s.snapshot)
  const many = $derived(snapshot.displays.length > 1)
  const about: Record<string, string> = { All: 'Everything, best match first', Apps: 'Installed and open apps', Files: 'Your indexed folders', Actions: 'Things Sable and Windows can do', Settings: 'Sable and Windows settings', Shelf: 'Captures, text and links you kept' }
  const scopes = [['Quick', 'Quick', 'Desktop, Documents and Downloads.'], ['Standard', 'Standard', 'Adds Pictures, Projects, Music and Videos.'], ['Deep', 'Deep', 'Choose your own folders and drives.']]
  const depth = $derived(snapshot.search_depths[prefs.search_scope])
  const paths = $derived([...new Set([...snapshot.folders, ...snapshot.fixed_drives, ...snapshot.custom])])
  function root(path: string) {
    const active = snapshot.roots
    s.change({ search_scope: 'Deep', search_roots: active.includes(path) ? active.filter(p => p !== path) : [...active, path] })
  }
</script>

{#if chapter === 'Bar'}
  <h2>Search bar</h2>
  <section>
    <Toggle field="search_compact" label="Open as a single line" hint={prefs.search_compact ? 'Search opens as one line and grows once you type.' : 'Search opens with suggestions and recent items below the field.'}/>
    <Choice field="search_layout" label="Search layout" items={[['Streamlined', 'Streamlined'], ['Classic', 'Classic']]} hint={prefs.search_layout === 'Streamlined' ? 'One filter menu, single-line results and a compact action bar.' : 'Keep category icons, detailed rows and keyboard hints in view.'}/>
    <Choice field="launcher_density" label="Result spacing" items={[['Comfortable', 'Comfortable'], ['Compact', 'Compact']]}/>
    {#if many}<DisplayRow id="s-search_screen" what="Search" all={false} value={prefs.search_screen} displays={snapshot.displays} found={s.found === 'search_screen'} onchange={v => s.change({ search_screen: v })}/>{/if}
  </section>
  <h2>Categories</h2>
  <section>
    <Row id="search_category" label="Opening category" hint="Start every new search here. Press Esc to return to All.">
      <Select id="search-group" label="Opening category" value={prefs.search_category} onchange={v => s.change({ search_category: v as Prefs['search_category'] })}
        options={SEARCH_GROUPS.map(([value, icon], i) => ({ value, icon, label: value, desc: about[value], keys: 'Ctrl ' + i }))}/>
    </Row>
    <Toggle field="search_filters" label="Always show categories" hint="Ctrl + / opens filters. Ctrl + 1–5 selects a category. Ctrl + 0 clears it. When off, filters appear only after you choose one."/>
    {#if prefs.search_category === 'Shelf'}<Row label="Find text inside a screenshot" hint="Choose Screenshots from the filter menu. Search uses text already recognized on your Shelf."/>{/if}
  </section>
{:else if chapter === 'Results'}
  <h2>Before you type</h2>
  <section>
    <Toggle field="show_suggested" label="Show suggested apps"/>
    <Toggle field="show_recent" label="Show recently opened"/>
  </section>
  <h2>In the list</h2>
  <section>
    <Toggle field="search_type_labels" label="Show result types" hint="In Streamlined, show labels such as Application and Command. Turn off for longer titles."/>
    <Toggle field="search_file_details" label="File type and size" hint="Show both beside each filename. Turn off to move them to the preview pane."/>
  </section>
{:else if chapter === 'Preview'}
  <h2>Preview pane<button class="add" onclick={() => s.change({ preview_width: 390, preview_icon_size: 72, preview_light: 'Icon', preview_intensity: 32, preview_rows: 'Tinted' })}>Reset appearance</button></h2>
  <section>
    <Toggle field="preview_pane" label="Open with preview pane" hint="Press Ctrl + P to show or hide it during a search."/>
    <div class="finish">
      <Range field="preview_width" label="Preview width" min={360} max={490} step={5} format={v => Math.round(v / 9.6) + '%'} hint="You can also drag the divider in Search."/>
      <Range field="preview_icon_size" label="Preview icon size" min={48} max={88} step={2} format={px} hint="Artwork at the top of the pane."/>
    </div>
  </section>
  <h2>Light and detail</h2>
  <section>
    <Choice field="preview_light" label="Icon lighting" items={[['Off', 'Off'], ['Neutral', 'Neutral'], ['Icon', 'Icon color'], ['Accent', 'Accent']]} hint="Choose the light behind the selected icon."/>
    <Range field="preview_intensity" label="Glow intensity" off={prefs.preview_light === 'Off'}/>
    <Choice field="preview_rows" label="Detail rows" items={[['Plain', 'Plain'], ['Rules', 'Lines'], ['Tinted', 'Tinted']]}/>
  </section>
  <h2>Privacy</h2>
  <section>
    <Toggle field="preview_paths" label="Show paths in previews" hint="Show app and file locations in the right pane."/>
    <Toggle field="preview_pictures" label="Preview local images" hint="Show a thumbnail for supported images up to 32 MB. Skip cloud placeholders."/>
  </section>
{:else if chapter === 'Files'}
  <h2>Search scope
    {#if depth !== undefined}<button class="add" data-reset-depth disabled={prefs.max_depth === depth} onclick={() => s.change({ max_depth: depth })}>Reset depth to {depth}</button>{/if}
  </h2>
  <div class="cards" id="s-search_scope" class:found={s.found === 'search_scope'}>
    {#each scopes as [key, title, detail]}
      {@const chosen = prefs.search_scope === key}
      {@const levels = chosen ? prefs.max_depth : snapshot.search_depths[key]}
      <button aria-pressed={chosen} class="card" data-set={'search_scope:' + key} onclick={() => s.change({ search_scope: key })}>
        <div class="scope">{#each Array(12) as _, j}<i aria-hidden="true" class:lit={j < (levels || 12)}></i>{/each}<span>{levels ? levels + (levels === 1 ? ' level' : ' levels') : 'Unlimited'}</span></div>
        <div class="caption">{title}{#if chosen}<Icon name="check" size={16}/>{/if}</div>
        <small>{detail}</small>
      </button>
    {/each}
  </div>
  <section>
    <Range field="max_depth" label="Max folder depth" min={1} max={13} value={prefs.max_depth || 13} format={v => v === 13 ? 'Unlimited' : String(v)} set={v => s.change({ max_depth: v === 13 ? 0 : v })}
      hint={prefs.max_depth === 0 ? 'Search all subfolders. Large drives can take longer.' : prefs.max_depth === 1 ? 'Only files directly in each selected folder.' : 'Each selected folder counts as level 1. Fewer levels speed up searches.'}/>
  </section>
  <h2>Indexed folders and drives<button class="add" onclick={() => send('pick_folder')}><Icon name="plus" size={15}/>Add folder…</button></h2>
  <section class="roots" id="s-roots" class:found={s.found === 'roots'}>
    {#each paths as path}
      {@const drive = snapshot.fixed_drives.includes(path)}
      <label title={path}><input type="checkbox" checked={snapshot.roots.includes(path)} onchange={() => root(path)}/><Icon name={drive ? 'drive' : 'folder'}/><span>{drive ? path.slice(0, 2) : snapshot.folders.includes(path) ? path.split('\\').at(-1) : path}</span></label>
    {/each}
    {#if snapshot.left_alone?.length}<small>{snapshot.left_alone.length > 1 ? 'Drives' : 'Drive'} {new Intl.ListFormat('en', { type: 'conjunction' }).format(snapshot.left_alone.map(l => l + ':'))} {snapshot.left_alone.length > 1 ? 'are' : 'is'} never indexed.</small>{/if}
  </section>
  <section>
    <Toggle field="everything" label="Everything integration" hint={snapshot.everything_running ? 'Everything is running.' : 'Everything is not running. Search uses local folders.'}/>
  </section>
{:else}
  <ShortcutsCard hotkeys={prefs.hotkeys} statuses={snapshot.hotkey_status ?? {}} writable={!!snapshot.writable} {capture} mode="all" found={s.found}
    onstart={startCapture} oncancel={cancelCapture} onreset={resetKeys} onrestore={resetKey}/>
{/if}
