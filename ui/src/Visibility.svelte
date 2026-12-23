<script lang="ts">
  /** Where each quick control appears, and in what order: the strip of the expanded Notch, the
   *  quick controls in Search, and the Controls drawer. One list sets the order for all three. */
  import Switch from './Switch.svelte'
  import Icon, { glyphFor } from './Icon.svelte'
  import SettingIcon from './SettingIcon.svelte'
  import { brief, type Control, type Placement } from './shell'
  let { controls, places, found, onchange }: {
    controls: Control[]; places: Placement[]; found: string; onchange: (next: Placement[]) => void
  } = $props()

  const STRIP = 3, DRAWER = 6
  const info = (id: string) => controls.find(c => c.id === id)
  const here = $derived(places.filter(p => info(p.id)?.status != null))
  const absent = $derived(places.filter(p => info(p.id)?.status == null).map(p => info(p.id)?.label ?? p.id))
  const count = (where: 'notch' | 'search' | 'drawer') => here.filter(p => p[where]).length
  const set = (id: string, where: 'notch' | 'search' | 'drawer', on: boolean) =>
    onchange(places.map(p => p.id === id ? { ...p, [where]: on } : p))
  /** Move a control one place among the controls this PC has. Hidden ones keep their slots. */
  function move(id: string, by: number) {
    const from = here.findIndex(p => p.id === id), to = here[from + by]
    if (!to) return
    const next = [...places], a = next.findIndex(p => p.id === id), b = next.findIndex(p => p.id === to.id)
    ;[next[a], next[b]] = [next[b], next[a]]
    onchange(next)
  }
  let dragging = $state('')
  function drop(onto: string) {
    if (!dragging || dragging === onto) return
    const next = places.filter(p => p.id !== dragging), at = next.findIndex(p => p.id === onto)
    const from = places.findIndex(p => p.id === dragging), over = places.findIndex(p => p.id === onto)
    next.splice(from < over ? at + 1 : at, 0, places[from])
    dragging = ''
    onchange(next)
  }
</script>

<section id="s-places" class:found={found === 'places'}>
  <div class="grid head" aria-hidden="true">
    <span></span><span>Control</span>
    <span>Expanded Notch<small>{Math.min(count('notch'), STRIP)} of {STRIP} places</small></span>
    <span>Search quick controls<small>{count('search')} placed</small></span>
    <span>Controls drawer<small>{Math.min(count('drawer'), DRAWER)} of {DRAWER} places</small></span>
    <span></span>
  </div>
  {#each here as p, i (p.id)}
    {@const c = info(p.id)!}
    <div class="grid row" class:lifted={dragging === p.id} role="group" aria-label={c.label} draggable="true"
      ondragstart={e => { dragging = p.id; e.dataTransfer?.setData('text/plain', p.id) }} ondragend={() => dragging = ''}
      ondragover={e => e.preventDefault()} ondrop={e => { e.preventDefault(); drop(p.id) }}>
      <SettingIcon name={glyphFor(p.id)} size={26}/>
      <div>{c.label}<small title={c.status}>{c.status ? brief(c.status) : 'Runs when pressed'}</small></div>
      <span><Switch label="{c.label} on the expanded Notch" checked={p.notch} onchange={v => set(p.id, 'notch', v)}/></span>
      <span>{#if c.searchable}<Switch label="{c.label} in Search" checked={p.search} onchange={v => set(p.id, 'search', v)}/>{:else}<em title="Search has no row for an action that runs at once">No row</em>{/if}</span>
      <span><Switch label="{c.label} in the Controls drawer" checked={p.drawer} onchange={v => set(p.id, 'drawer', v)}/></span>
      <span class="order">
        <button aria-label="Move {c.label} up" disabled={i === 0} onclick={() => move(p.id, -1)}><Icon name="up"/></button>
        <button aria-label="Move {c.label} down" disabled={i === here.length - 1} onclick={() => move(p.id, 1)}><Icon name="down"/></button>
      </span>
    </div>
  {/each}
</section>
<p>
  Drag a row or use its arrows to set the order everywhere. Right-click a quick control on the Notch to change the first three.
  {#if absent.length}{absent.join(', ')} {absent.length > 1 ? 'are' : 'is'} left out: this PC has no such hardware.{/if}
</p>

<style>
  .grid {display:grid;grid-template-columns:26px minmax(0,1fr) 138px 138px 138px 70px;align-items:center;gap:12px;padding:8px 18px}
  .head {font-size:12px;font-weight:560;color:var(--text-2);padding-block:12px 10px;border-bottom:1px solid var(--border-subtle)}
  .head span:nth-child(n+3):nth-child(-n+5),.row>span:nth-child(n+3):nth-child(-n+5) {display:grid;justify-items:center;text-align:center}
  .head small {margin:1px 0 0;font:450 11px var(--face-mono);color:var(--text-3)}
  .row {min-height:52px;font-size:13.5px;cursor:grab;display:grid;justify-content:normal}
  .row.lifted {opacity:.45}
  .row>div {min-width:0}
  .row>div small {white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  em {font:500 11px var(--face-ui);font-style:normal;color:var(--text-3)}
  .order {display:flex;gap:2px;justify-content:flex-end;color:var(--text-2)}
  .order button {width:32px;height:32px}
  /* With little room the three places keep their columns and the name takes a line above them. */
  @media(max-width:760px) {
    .grid {grid-template-columns:repeat(3,minmax(0,1fr)) 68px;gap:8px 12px;padding-inline:var(--row-x,16px)}
    .head>span:nth-child(-n+2) {display:none}
    .row>:global(.setting-symbol) {display:none}
    .row>div {grid-column:1 / -1}
  }
  p {margin:12px 2px 0;font-size:12.5px;line-height:19px;color:var(--text-2);max-width:74ch}
</style>
