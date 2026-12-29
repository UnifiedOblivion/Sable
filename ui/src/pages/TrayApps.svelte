<script lang="ts">
  /** The apps in the Notch's Tray: which stand first and in what order, and which Sable leaves out.
   *  An app is known by its label alone, so capitals make no difference. It is a favorite, hidden or
   *  neither, and never two of them. One that is saved but not in the tray stays here to be changed. */
  import { tick } from 'svelte'
  import Empty from '../Empty.svelte'
  import Icon from '../Icon.svelte'
  import Notice from '../Notice.svelte'
  import Switch from '../Switch.svelte'
  import { answer } from '../motion'
  import { settings } from '../settings'
  import { send } from '../shell'
  /** The most labels the shell keeps in either list. */
  const MOST = 128
  const s = settings()
  const off = $derived(!s.snapshot.writable)

  const fold = (label: string) => label.trim().toLowerCase()
  /** Each label once, the first spelling of it. */
  function once(labels: string[]) {
    const met = new Set<string>()
    return labels.filter(label => { const key = fold(label); return !!key && !met.has(key) && !!met.add(key) })
  }
  const order = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true }).compare

  const seen = $derived(once(s.snapshot.tray_names ?? []))
  const here = $derived(new Set(seen.map(fold)))
  const hidden = $derived(once(s.prefs.tray_hidden ?? []))
  const gone = $derived(new Set(hidden.map(fold)))
  const favorites = $derived(once(s.prefs.tray_favorites ?? []).filter(label => !gone.has(fold(label))))
  // What was saved when this opened or since. Without its star an app that is not running would leave
  // the list for good, with no way to take that back.
  let kept = $state.raw<string[]>([])
  const others = $derived.by(() => {
    const first = new Set(favorites.map(fold))
    return once([...seen, ...hidden, ...kept]).filter(label => !first.has(fold(label))).sort(order)
  })
  const starsFull = $derived(favorites.length >= MOST), hiddenFull = $derived(hidden.length >= MOST)

  // An app that is also on the Dock brings its icon. The others stand by their first letter.
  const art = $derived(new Map(s.snapshot.dock_pins.filter(p => s.icons[p.id]).map(p => [fold(p.name), s.icons[p.id]])))
  const letter = (label: string) => label.match(/[\p{L}\p{N}]/u)?.[0].toUpperCase() ?? '•'

  let box = $state<HTMLElement>()
  /** Whoever pressed something did it by keyboard, so the page may scroll to where the focus goes. */
  const keyed = () => !!document.activeElement?.matches(':focus-visible')
  type Act = 'star' | 'up' | 'down' | 'show'
  const CONTROL: Record<Act, string> = { star: '.star', up: '[data-step="-1"]', down: '[data-step="1"]', show: '[role=switch]' }
  /** A row that changes lists is drawn again, and one at the end loses an arrow. The keyboard stays
   *  with the app either way. The page follows it only for someone who came by keyboard. */
  async function hold(label: string, act: Act) {
    const preventScroll = !keyed()
    await tick()
    const row = Array.from(box?.querySelectorAll<HTMLElement>('[data-app]') ?? []).find(r => r.dataset.app === fold(label))
    if (!row) return
    const tries: Act[] = [act, act === 'up' ? 'down' : 'up', 'star', 'show']
    for (const name of tries) {
      const control = row.querySelector<HTMLButtonElement>(CONTROL[name])
      if (!control || control.disabled) continue
      control.focus({ preventScroll })
      break
    }
    answer(row)
  }

  let undo = $state.raw<{ tray_favorites: string[]; tray_hidden: string[] } | null>(null)
  /** Both lists go together, so no app is ever in two. */
  function save(tray_favorites: string[], tray_hidden: string[]) {
    kept = once([...kept, ...favorites, ...hidden])
    undo = null
    s.change({ tray_favorites, tray_hidden })
  }
  const without = (list: string[], label: string) => list.filter(l => fold(l) !== fold(label))
  // Where a favorite stood when it was hidden. Shown again in the same visit, it goes back there.
  const places = new Map<string, number>()

  function star(label: string, on: boolean) {
    if (off || (on && starsFull)) return
    places.delete(fold(label))
    save(on ? [...favorites, label] : without(favorites, label), on ? without(hidden, label) : hidden)
    s.say(on ? `${label} is now a favorite` : `${label} is no longer a favorite`)
    hold(label, 'star')
  }
  function show(label: string, on: boolean) {
    if (off || (!on && hiddenFull)) return
    const key = fold(label), at = favorites.findIndex(l => fold(l) === key), back = places.get(key)
    if (!on) {
      if (at >= 0) places.set(key, at)
      save(without(favorites, label), [...hidden, label])
    } else {
      const next = [...favorites]
      if (back !== undefined && !starsFull) next.splice(back, 0, label)
      places.delete(key)
      save(next, without(hidden, label))
    }
    s.say(on ? `${label} is shown in Sable` : `${label} is hidden in Sable`)
    hold(label, 'show')
  }
  function move(label: string, by: 1 | -1) {
    const from = favorites.findIndex(l => fold(l) === fold(label)), to = from + by
    if (off || from < 0 || to < 0 || to >= favorites.length) return
    const next = [...favorites]
    next.splice(to, 0, ...next.splice(from, 1))
    save(next, hidden)
    s.say(`${label} is now ${to + 1} of ${next.length}`)
    hold(label, by < 0 ? 'up' : 'down')
  }

  let resetKey = $state<HTMLButtonElement>(), undoKey = $state<HTMLButtonElement>()
  async function reset() {
    if (off) return
    const was = { tray_favorites: favorites, tray_hidden: hidden }
    const preventScroll = !keyed()
    places.clear()
    save([], [])
    undo = was
    await tick()
    undoKey?.focus({ preventScroll })
  }
  async function restore() {
    if (off || !undo) return
    const preventScroll = !keyed()
    save(undo.tray_favorites, undo.tray_hidden)
    s.say('Tray apps restored')
    await tick()
    resetKey?.focus({ preventScroll })
  }

  // A refresh can succeed without changing a name. Wait for its receipt
  // instead of interpreting a slow or failed read as an unchanged tray.
  let asking = $state(false)
  let before = 0, wait = 0
  let failed = $state(false)
  const revision = $derived(s.snapshot.tray_revision ?? 0)
  function refresh() {
    if (off || asking) return
    asking = true
    failed = false
    before = revision
    send('tray_refresh')
    wait = window.setTimeout(() => settle(true), 10000)
  }
  function settle(unavailable = false) {
    clearTimeout(wait)
    asking = false
    failed = unavailable
    if (!failed) s.say(`Tray apps refreshed, ${seen.length} found`)
  }
  $effect(() => { if (asking && revision !== before) settle(s.snapshot.tray_unavailable) })
  $effect(() => () => clearTimeout(wait))
</script>

{#snippet app(label: string, at: number)}
  {@const key = fold(label)}
  {@const favorite = at >= 0}
  {@const out = gone.has(key)}
  <li class="row app" class:idle={out} data-app={key}>
    {#if art.has(key)}<img class="tile" alt="" draggable="false" src={art.get(key)}/>{:else}<span class="tile letter" aria-hidden="true">{letter(label)}</span>{/if}
    <div class="who"><span title={label.length > 32 ? label : undefined}>{label}</span>{#if here.size && !here.has(key)}<small>Not in the tray now</small>{/if}</div>
    <div class="acts" role="group" aria-label={label}>
      {#if favorite && favorites.length > 1}
        <div class="keys">
          <button type="button" data-step="-1" aria-label="Move {label} up" title="Move up" disabled={off || !at} onclick={() => move(label, -1)}><Icon name="up" size={15}/></button>
          <button type="button" data-step="1" aria-label="Move {label} down" title="Move down" disabled={off || at === favorites.length - 1} onclick={() => move(label, 1)}><Icon name="down" size={15}/></button>
        </div>
      {/if}
      <button type="button" class="star" aria-pressed={favorite} aria-label="Favorite {label}" title={favorite ? 'Remove from favorites' : 'Add to favorites'}
        disabled={off || (!favorite && starsFull)} onclick={() => star(label, !favorite)}><Icon name="star" size={16}/></button>
      <Switch label="Show {label} in Sable" checked={!out} disabled={off || (!out && hiddenFull)} onchange={on => show(label, on)}/>
    </div>
  </li>
{/snippet}

<h2>Tray apps{#if hidden.length}<span class="count">{hidden.length} hidden</span>{/if}<span class="tools">
  <button type="button" class="add" aria-label="Refresh tray apps" aria-busy={asking} disabled={off} onclick={refresh}><span class="turn" class:asking><Icon name="retry" size={14}/></span>Refresh</button>
  <button type="button" class="add" aria-label="Reset tray apps" disabled={off || !(favorites.length || hidden.length)} bind:this={resetKey} onclick={reset}>Reset</button>
</span></h2>
<section id="s-tray_apps" class:found={s.found === 'tray_apps'} bind:this={box}>
  <Notice inset tone="bad" text={failed ? 'Windows tray unavailable' : ''}/>
  {#if favorites.length}
    <div class="shelf" aria-hidden="true">Favorites</div>
    <ul aria-label="Favorites">{#each favorites as label, i (fold(label))}{@render app(label, i)}{/each}</ul>
  {/if}
  {#if others.length}
    {#if favorites.length}<div class="shelf next" aria-hidden="true">Other apps</div>{/if}
    <ul class="pairs" aria-label={favorites.length ? 'Other apps' : 'Tray apps'}>{#each others as label (fold(label))}{@render app(label, -1)}{/each}</ul>
  {/if}
  {#if !favorites.length && !others.length}
    <Empty label={asking ? 'Reading the Windows tray…' : 'No tray apps yet'} hint="Open Tray in the Notch once, or choose Refresh, and your apps are listed here."/>
  {/if}
  <Notice inset text={undo ? 'Favorites and hidden apps cleared.' : ''}>
    {#snippet action()}<button type="button" class="add" disabled={off} bind:this={undoKey} onclick={restore}><Icon name="undo" size={14}/>Undo</button>{/snippet}
  </Notice>
  {#if favorites.length || others.length}
    <div class="row status foot">{starsFull || hiddenFull ? `Sable keeps up to ${MOST} favorites and ${MOST} hidden apps.` : 'Favorites come first in the Notch. Switch an app off to hide it in Sable. Windows still shows it.'}</div>
  {/if}
</section>

<style>
  .tools {display:flex;gap:8px;padding:0}
  .turn {display:grid}
  .asking {animation:round 1.05s linear infinite}
  @keyframes round {to {rotate:360deg}}
  ul {margin:0;padding:0;list-style:none}
  .shelf {padding:10px var(--row-x,16px) 2px;font-size:12px;line-height:18px;font-weight:560;color:var(--text-2)}
  .next,.foot {border-top:1px solid var(--border-subtle)}
  .row.app {flex-wrap:nowrap;justify-content:flex-start;gap:12px}
  /* The last of an odd number has no neighbour to be parted from. */
  .pairs>.row.app:last-child::after {display:none}
  .tile {flex:none;width:26px;height:26px;object-fit:contain}
  .letter {display:grid;place-items:center;font-size:12px;font-weight:600;color:var(--text-2);background:var(--bg-raised);border-radius:var(--c-sm);box-shadow:inset 0 0 0 1px var(--border-control)}
  .who {flex:1;min-width:0}
  .who span {display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;line-clamp:2;overflow:hidden;overflow-wrap:anywhere;line-height:18px}
  .who small {margin:0}
  .idle .who span {color:var(--text-3)}
  .idle .tile {opacity:.45}
  .acts {flex:none;display:flex;align-items:center;gap:10px}
  .keys {display:flex;gap:1px;padding:2px;border:1px solid var(--border);border-radius:var(--c-md);background:var(--track)}
  .keys button {width:28px;height:24px;border-radius:calc(var(--c-md) - 2px);color:var(--text-2)}
  .star {width:30px;height:30px;border-radius:var(--c-md);color:var(--text-3)}
  /* Filled as well as gold, so the state does not rest on colour. The same star as in Ask history. */
  .star[aria-pressed=true] :global(svg) {--tone:1;color:light-dark(#945700,#ffd17a)}
  @media (forced-colors:active) {
    .star[aria-pressed=true] :global(svg) {color:Highlight}
    .idle .tile {opacity:1}
  }
</style>
