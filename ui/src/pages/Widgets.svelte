<script lang="ts">
  /** Widgets: the user's desktop with the widgets on it, every kind there is in the face it wears,
   *  and which of them stand in the Dock and the Hub. The pictures are the widgets themselves. */
  import { tick } from 'svelte'
  import Arrange from '../Arrange.svelte'
  import DeskMap from '../DeskMap.svelte'
  import Faces from '../Faces.svelte'
  import Icon from '../Icon.svelte'
  import Range from '../Range.svelte'
  import Segmented from '../Segmented.svelte'
  import Select from '../Select.svelte'
  import Worn from '../Worn.svelte'
  import { veil } from '../backdrop'
  import { picture } from '../print'
  import { GAP, INSET, LONG, extent, nearest, seated, share, standsOn, type Box, type Pair, type Size } from '../place'
  import { WIDGETS, settings } from '../settings'
  import { DESK_WIDGETS_MOST, DOCK_WIDGETS, HUB_WIDGETS, HUB_WIDGETS_MOST, WIDGET_FACES, WIDGET_NAMES, type DeskWidget, type WidgetKind } from '../shell'
  let { wallpaper, tone, item, tall }: {
    wallpaper?: string | null; tone: number
    /** The widget a menu on the desktop asked to change. */
    item?: number
    /** The height of the page, for the map to leave room for what is under it. */
    tall: number
  } = $props()
  const s = settings()
  const prefs = $derived(s.prefs), displays = $derived(s.snapshot.displays)
  const kinds = Object.keys(WIDGET_FACES) as WidgetKind[]
  const glyphs: Record<WidgetKind, string> = { Clock: 'clock', Weather: 'weather', Calendar: 'calendar', Timer: 'timer', Media: 'music', System: 'vitals', Battery: 'battery', Storage: 'drive', Agents: 'agents', Notes: 'memo' }
  /** Where the rest of what a kind shows is set. */
  const elsewhere: Partial<Record<WidgetKind, [page: number, id: string, name: string]>> = {
    Clock: [1, 'clock_format', 'Format'], Weather: [1, 'weather_location', 'City and units'], Calendar: [10, 'notebook', 'Notes & Alerts'],
    Timer: [WIDGETS, 'focus_goal_hours', 'Weekly goal'], Agents: [7, 'monitor_agents', 'Agents settings'], Notes: [10, 'notebook', 'Notes & Alerts'],
  }
  const sizes: [Size, string][] = [['Small', 'sizeSmall'], ['Medium', 'sizeMedium'], ['Large', 'sizeLarge']]

  // ---- The desktop ----
  const widgets = $derived(prefs.desk_widgets ?? [])
  const places = $derived(seated(widgets, displays))
  const locked = $derived(prefs.desk_widgets_locked), hidden = $derived(prefs.desk_widgets_hidden)
  const full = $derived(widgets.length >= DESK_WIDGETS_MOST)
  let picked = $state(0), target = $state(-1), section = $state<HTMLElement>()
  $effect(() => { if (item) picked = item })
  const chosen = $derived(widgets.find(w => w.id === picked) ?? widgets[0])
  const on = $derived(target >= 0 && target < displays.length ? target : Math.max(0, displays.findIndex(d => d.primary)))
  const put = (list: DeskWidget[]) => s.change({ desk_widgets: list })
  const edit = (id: number, patch: Partial<DeskWidget>) => put(widgets.map(w => w.id === id ? { ...w, ...patch } : w))
  const taken = (list: DeskWidget[], at: number, except = 0) => { const map = seated(list, displays); return list.filter(w => w.id !== except && map.get(w.id)?.on === at).map(w => map.get(w.id)!.box) }
  function land(id: number, at: number, to: Pair) {
    const w = widgets.find(w => w.id === id)
    if (!w) return
    const [x, y] = share(to, extent(w.size), displays[at].room)
    edit(id, { screen: displays[at].key, x, y })
  }
  /** A widget with an id of its own, at the free place nearest to `want`. */
  function made(list: DeskWidget[], kind: WidgetKind, size: Size, at: number, want?: Pair): DeskWidget {
    const { room, key } = displays[at], shape = extent(size), corner: Pair = want ?? [room[0], 0]
    let id = 1
    while (list.some(w => w.id === id)) id++
    const [x, y] = share(nearest(corner, shape, taken(list, at), room) ?? corner, shape, room)
    return { id, kind, size, face: null, screen: key, x, y }
  }
  /** From the right upper corner down, as the desktop's own menu does it. */
  function add(kind: WidgetKind) {
    if (full) return
    const one = made(widgets, kind, size, on)
    s.change({ desk_widgets: [...widgets, one], desk_widgets_hidden: false })
    picked = one.id
    ghosts = []
    gone = undefined
    fresh = kind
    clearTimeout(settle)
    settle = window.setTimeout(() => fresh = undefined, 1600)
    s.say(`${WIDGET_NAMES[kind]} added to ${displays.length > 1 ? displays[on].name : 'your desktop'}. ${widgets.length} of ${DESK_WIDGETS_MOST}`)
  }
  let fresh = $state<WidgetKind>(), settle = 0
  let gone = $state.raw<{ w: DeskWidget; at: number }>()
  async function remove(id: number) {
    const at = widgets.findIndex(w => w.id === id)
    if (at < 0) return
    const w = widgets[at], held = section?.contains(document.activeElement)
    gone = { w: { ...w }, at }
    put(widgets.filter(v => v.id !== id))
    picked = widgets[Math.min(at, widgets.length - 1)]?.id ?? 0
    s.say(WIDGET_NAMES[w.kind] + ' removed')
    await tick()
    if (held) (section?.querySelector<HTMLElement>(`[data-widget="${picked}"]`) ?? section?.querySelector<HTMLElement>('button'))?.focus({ preventScroll: true })
  }
  function restore() {
    if (!gone || full) return
    const list = [...widgets], id = gone.w.id
    list.splice(gone.at, 0, list.some(w => w.id === id) ? { ...gone.w, id: Math.max(0, ...list.map(w => w.id)) + 1 } : gone.w)
    put(list)
    picked = list[gone.at].id
    gone = undefined
  }
  /** It keeps its place, and the others make room: it comes first in the list from here on. */
  const resize = (w: DeskWidget, size: Size) => put([{ ...w, size }, ...widgets.filter(v => v.id !== w.id)])
  function send(w: DeskWidget, at: number) {
    const { room } = displays[at], shape = extent(w.size), box = places.get(w.id)?.box
    land(w.id, at, nearest([box?.[0] ?? room[0], box?.[1] ?? 0], shape, taken(widgets, at, w.id), room) ?? [room[0], 0])
    target = at
  }
  const thirds = ['Top left', 'Top', 'Top right', 'Left', 'Center', 'Right', 'Bottom left', 'Bottom', 'Bottom right']
  /** Which of the nine places it stands in, or -1 for one of its own. */
  const nook = $derived.by(() => {
    const p = chosen && places.get(chosen.id)
    if (!p) return -1
    const [x, y] = share([p.box[0], p.box[1]], [p.box[2], p.box[3]], displays[p.on].room).map(v => [0, .5, 1].findIndex(t => Math.abs(v - t) < .012))
    return x < 0 || y < 0 ? -1 : y * 3 + x
  })
  function tuck(w: DeskWidget, n: number) {
    const p = places.get(w.id), at = p?.on ?? on, { room } = displays[at], shape = extent(w.size)
    const want = [n % 3, Math.floor(n / 3)].map((t, i) => [INSET, (room[i] - shape[i]) / 2, room[i] - shape[i] - INSET][t]) as Pair
    land(w.id, at, nearest(want, shape, taken(widgets, at, w.id), room) ?? want)
    s.say(`${WIDGET_NAMES[w.kind]}, ${thirds[n].toLowerCase()}`)
  }

  // ---- What the map shows before it is done ----
  let ghosts = $state.raw<DeskWidget[]>([])
  const sets: { name: string; about: string; stand: [WidgetKind, Size][] }[] = [
    { name: 'Every day', about: 'Time, weather, the month and your music', stand: [['Clock', 'Small'], ['Weather', 'Small'], ['Calendar', 'Large'], ['Media', 'Medium']] },
    { name: 'Focus', about: 'A timer, your notes and the time', stand: [['Timer', 'Large'], ['Notes', 'Medium'], ['Clock', 'Medium']] },
    { name: 'This PC', about: 'Load, drives and charge', stand: [['System', 'Large'], ['Storage', 'Medium'], ['Battery', 'Small'], ['Clock', 'Small']] },
  ]
  /** A set as it stands in one column, with small ones in pairs. */
  function column(stand: [WidgetKind, Size][]): Box[] {
    let y = 0, half = false
    return stand.map(([, size]) => {
      const [w, h] = extent(size), box: Box = [half && size === 'Small' ? w + GAP : 0, y, w, h]
      half = size === 'Small' && !half
      if (!half) y += h + GAP
      return box
    })
  }
  function setOf(stand: [WidgetKind, Size][]) {
    const [w] = displays[on].room
    return column(stand).reduce<DeskWidget[]>((list, [x, y], i) => [...list, made(list, stand[i][0], stand[i][1], on, [w - LONG - INSET + x, INSET + y])], [])
  }
  function start(set: typeof sets[number]) {
    ghosts = []
    s.change({ desk_widgets: setOf(set.stand), desk_widgets_hidden: false })
    s.say(set.name + ' is on your desktop')
    tick().then(() => section?.querySelector<HTMLElement>('[data-widget]')?.focus({ preventScroll: true }))
  }

  // ---- The gallery ----
  let size = $state<Size>('Medium')
  let trying = $state<{ kind: WidgetKind; face: number } | null>(null)
  /** The size beside the chosen one, where a case has room for two. */
  const other = $derived<Size>(size === 'Medium' ? 'Small' : 'Medium')
  const worn = (kind: WidgetKind) => prefs.widget_faces?.[kind] ?? 0
  const wear = (kind: WidgetKind, face: number) => s.change({ widget_faces: { ...prefs.widget_faces, [kind]: face } })
  const count = (kind: WidgetKind) => widgets.filter(w => w.kind === kind).length
  // The light each widget stands in: the user's own picture, out of focus.
  let light = $state('')
  $effect(() => {
    if (prefs.interface_style !== 'Sable' || s.opaque || prefs.increase_contrast) { light = ''; return }
    let left = false
    veil(wallpaper || picture(tone), 1.4).then(url => { if (!left) light = url })
    return () => { left = true }
  })

  // ---- In the Dock and the Hub ----
  const switches: Partial<Record<WidgetKind, 'show_clock' | 'show_weather'>> = { Clock: 'show_clock', Weather: 'show_weather' }
  const inDock = (kind: WidgetKind) => { const by = switches[kind]; return prefs.dock_widgets.includes(kind) && (!by || prefs[by]) }
  const dock = $derived(prefs.dock_widgets.filter(inDock)), hub = $derived(prefs.hub_widgets ?? [])
  const moved = <T,>(list: T[], from: number, to: number) => { const next = [...list]; next.splice(to, 0, ...next.splice(from, 1)); return next }
  /** The clock and the weather keep their place while they are switched off. */
  function dockSet(kind: WidgetKind, show: boolean) {
    const by = switches[kind], has = prefs.dock_widgets.includes(kind)
    if (by) s.change({ [by]: show, ...(show && !has ? { dock_widgets: [...prefs.dock_widgets, kind] } : {}) })
    else s.change({ dock_widgets: show ? [...prefs.dock_widgets, kind] : prefs.dock_widgets.filter(k => k !== kind) })
  }
  const dockMove = (from: number, to: number) => s.change({ dock_widgets: [...moved(dock, from, to), ...prefs.dock_widgets.filter(k => !inDock(k))] })

  let across = $state(800)
  // A desktop about as wide as one display leaves room beside it. A row of them takes the whole
  // width, and an empty one has the sets under it.
  const aspect = $derived(displays[0]?.aspect || 16 / 9)
  const beside = $derived(across >= 680 && aspect < 2.4 && !!chosen)
  const broad = $derived(across >= 1100)
  const high = $derived(Math.max(200, Math.min(440, tall * (beside ? .5 : .42))))
</script>

<h2 class="dock-items" id="s-desk_widgets">On your desktop<span class="count">{widgets.length} of {DESK_WIDGETS_MOST}</span>
  <span class="acts">{#if gone}<button class="add" onclick={restore} disabled={full}><Icon name="undo" size={15}/>Undo</button>{/if}
  <button class="add" id="s-desk_widgets_locked" class:found={s.found === 'desk_widgets_locked'} aria-pressed={locked} disabled={!widgets.length && !locked} data-tip="Hold every widget where it is" onclick={() => s.change({ desk_widgets_locked: !locked })}><Icon name={locked ? 'lock' : 'unlock'} size={15}/>Lock all</button>
  <button class="add" id="s-desk_widgets_hidden" class:found={s.found === 'desk_widgets_hidden'} aria-pressed={hidden} disabled={!widgets.length && !hidden} data-tip="Clear the desktop and keep the widgets" onclick={() => s.change({ desk_widgets_hidden: !hidden })}><Icon name={hidden ? 'hide' : 'eye'} size={15}/>Hide all</button></span>
</h2>
<section class="desk" class:beside bind:this={section} bind:clientWidth={across} class:found={s.found === 'desk_widgets'}>
  <DeskMap {widgets} {ghosts} bind:picked={() => chosen?.id ?? 0, id => picked = id} bind:target={() => on, at => target = at} {wallpaper} {tone} {high} {locked} {hidden} onland={land} onremove={remove}/>
  {#if chosen}
    {@const w = chosen}
    {@const at = standsOn(w, displays)}
    <div class="about" role="group" aria-label="The chosen widget">
      <div class="who-size"><div class="title">
        <Icon name={glyphs[w.kind]} size={20}/><div><b>{WIDGET_NAMES[w.kind]}</b><small>{at < 0 ? `${w.screen.name || 'Its display'} is unplugged` : hidden ? 'Hidden with the others' : locked ? 'Locked in place' : displays[at].name}</small></div>
        <button class="out" aria-label="Remove {WIDGET_NAMES[w.kind]}" data-tip="Remove" data-keys="Delete" onclick={() => remove(w.id)}><Icon name="trash" size={16}/></button>
      </div>
      <div class="set"><Segmented icons label="Size of {WIDGET_NAMES[w.kind]}" value={w.size} options={sizes.map(([value, icon]) => ({ value, label: value, icon }))} onchange={v => resize(w, v)}/></div></div>
      <div class="set face"><span>Face{#if w.face !== null}<button class="link" onclick={() => edit(w.id, { face: null })}>Match the gallery</button>{/if}</span>
        <Faces kind={w.kind} value={w.face ?? worn(w.kind)} label="Face of {WIDGET_NAMES[w.kind]}" width={52} named onpick={face => edit(w.id, { face })}/>
      </div>
      <div class="set place"><span>Place</span>
        <div class="nine" role="group" aria-label="Place of {WIDGET_NAMES[w.kind]}">
          {#each thirds as name, n}<button aria-label={name} aria-pressed={nook === n} data-tip={name} disabled={locked || hidden} onclick={() => tuck(w, n)}><i></i></button>{/each}
        </div>
        {#if displays.length > 1}<Select label="Display of {WIDGET_NAMES[w.kind]}" value={String(at)} options={[...(at < 0 ? [{ value: '-1', label: w.screen.name || 'Unplugged' }] : []), ...displays.map((d, i) => ({ value: String(i), label: d.name }))]} onchange={v => +v >= 0 && send(w, +v)}/>{/if}
      </div>
    </div>
  {:else}
    <div class="sets">
      <p><b>Your desktop is clear</b>Start with a set, or add widgets one by one from the gallery.</p>
      <div>
        {#each sets as set (set.name)}
          {@const boxes = column(set.stand)}
          {@const foot = Math.max(...boxes.map(b => b[1] + b[3]))}
          <button class="set-card" aria-label="{set.name}. {set.about}" onclick={() => start(set)} onpointerenter={() => ghosts = setOf(set.stand)} onpointerleave={() => ghosts = []} onfocus={() => ghosts = setOf(set.stand)} onblur={() => ghosts = []}>
            <span class="mini" style:--foot={foot}>{#each set.stand as [kind, size], i}<span style="left:{boxes[i][0] / 3.4}%;top:{boxes[i][1] / foot * 100}%;width:{boxes[i][2] / 3.4}%"><Worn {kind} {size} half/></span>{/each}</span>
            <span class="what"><b>{set.name}</b><small>{set.about}</small></span>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</section>

<h2 class="dock-items">Gallery<span class="count">Pick a face for each. Every widget of that kind wears it.</span>
  <Segmented icons label="Size in the gallery" value={size} options={sizes.map(([value, icon]) => ({ value, label: value, icon }))} onchange={v => size = v}/>
</h2>
<div class="gallery" class:broad id="s-widget_faces" class:found={s.found === 'widget_faces'}>
  {#each kinds as kind, i (kind)}
    {@const name = WIDGET_NAMES[kind]}
    {@const face = trying?.kind === kind ? trying.face : worn(kind)}
    {@const n = count(kind)}
    {@const more = elsewhere[kind]}
    <div class="kind" role="group" aria-label={name}>
      <div class="case" style={light ? `background-image:url(${light});background-position:${i % 3 * 50}% ${i * 37 % 100}%` : undefined}>
        <div class="life" style:--most="{extent(size)[0]}px"><Worn {kind} {size} {face} clocked/></div>
        {#if broad && (!i || i === kinds.length - 1)}<div class="life" style:--most="{extent(other)[0]}px"><Worn {kind} size={other} {face} clocked/></div>{/if}
      </div>
      <div class="foot">
        <Icon name={glyphs[kind]} size={20}/>
        <div class="who"><b>{name}</b><small>{WIDGET_FACES[kind][face]}{#if more}<button class="link" onclick={() => s.jump(more[0], more[1])}>{more[2]}</button>{/if}</small></div>
        <Faces {kind} value={worn(kind)} label="{name} face" width={40} onpick={face => wear(kind, face)} onpeek={face => trying = face === null ? null : { kind, face }}/>
        <button class="plus" class:done={fresh === kind} disabled={full} aria-label="Add {name} to your desktop{n ? `, ${n} there now` : ''}" data-tip={full ? 'The desktop holds sixteen' : n ? `Add another. ${n} on your desktop` : 'Add to your desktop'}
          onclick={() => add(kind)} onpointerenter={() => { if (!full && !hidden) ghosts = [{ ...made(widgets, kind, size, on), id: -1 }] }} onpointerleave={() => ghosts = []}><Icon name={fresh === kind ? 'check' : 'plus'} size={16}/>{#if n}<i aria-hidden="true">{n}</i>{/if}</button>
      </div>
    </div>
  {/each}
</div>

{#snippet chips(all: WidgetKind[], has: (kind: WidgetKind) => boolean, most: boolean, turn: (kind: WidgetKind, on: boolean) => void)}
  <div class="chips">{#each all as kind}<button aria-pressed={has(kind)} disabled={most && !has(kind)} onclick={() => turn(kind, !has(kind))}><Icon name={has(kind) ? 'check' : 'plus'} size={13}/>{WIDGET_NAMES[kind]}</button>{/each}</div>
{/snippet}
<div class="trays">
  <div>
    <h2>In the Dock<span><button class="link" onclick={() => s.jump(1, 'dock_widget_style')}>Dock settings</button></span></h2>
    <section id="s-dock_widgets" class:found={s.found === 'dock_widgets'}>
      {#if dock.length}
        <Arrange items={dock} key={k => k} name={k => WIDGET_NAMES[k]} label="Instruments in the Dock" still={s.still} onmove={dockMove} onremove={k => dockSet(k, false)}>
          {#snippet tile(kind)}<span class="instrument"><Icon name={glyphs[kind]} size={20}/>{WIDGET_NAMES[kind]}</span>{/snippet}
        </Arrange>
      {:else}<p class="none">Nothing yet. Choose what stands beside your apps.</p>{/if}
      <div class="more">{@render chips(DOCK_WIDGETS, inDock, false, dockSet)}</div>
    </section>
  </div>
  <div>
    <h2>In the Hub<span class="count">{hub.length} of {HUB_WIDGETS_MOST}</span><span><button class="link" onclick={() => s.jump(2, 'hub_shortcuts')}>Hub settings</button></span></h2>
    <section id="s-hub_widgets" class:found={s.found === 'hub_widgets'}>
      {#if hub.length}
        <Arrange items={hub} key={k => k} name={k => WIDGET_NAMES[k]} label="Widgets in the Hub" still={s.still} wrap={3} onmove={(from, to) => s.change({ hub_widgets: moved(hub, from, to) })} onremove={k => s.change({ hub_widgets: hub.filter(h => h !== k) })}>
          {#snippet tile(kind)}<span class="hub-tile"><Worn {kind} tile clocked/></span>{/snippet}
        </Arrange>
      {:else}<p class="none">Nothing yet. The Notch's Hub has room for three.</p>{/if}
      <div class="more">{@render chips(HUB_WIDGETS, k => hub.includes(k), hub.length >= HUB_WIDGETS_MOST, (k, show) => s.change({ hub_widgets: show ? [...hub, k] : hub.filter(h => h !== k) }))}</div>
    </section>
  </div>
</div>

<h2>Focus timer</h2>
<section>
  <Range field="focus_goal_hours" label="Weekly goal" max={80} format={v => v ? v + (v === 1 ? ' hour' : ' hours') : 'No goal'} hint="The large focus timer shows how much of it you have done."/>
</section>

<style>
  .acts {display:flex;gap:8px;margin-left:auto;font-size:inherit;color:var(--text)}
  .desk {display:grid;gap:16px;padding:16px}
  .desk.beside {grid-template-columns:minmax(0,1fr) 272px;gap:20px}
  /* Under the map in one line, or beside it in one column. */
  .about {display:flex;flex-wrap:wrap;align-items:flex-start;justify-content:space-between;gap:16px 24px;min-width:0}
  .beside .about {flex-direction:column;flex-wrap:nowrap;justify-content:flex-start;gap:14px}
  .who-size {display:grid;gap:12px}
  .beside .who-size {align-self:stretch;gap:14px}
  .title {display:flex;align-items:center;gap:12px}
  .title>:global(svg) {color:var(--text-2)}
  .title>div {flex:1;min-width:0}
  .title b {display:block;font-size:15px;line-height:20px;font-weight:600;letter-spacing:-.012em}
  .title small {margin:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .out {width:32px;height:32px;color:var(--text-2);border-radius:var(--c-md)}
  .out:hover:not(:disabled) {color:var(--danger)}
  .set {display:grid;justify-items:start;gap:7px}
  .set>span {display:flex;gap:12px;font-size:12px;line-height:16px;color:var(--text-3)}
  .set.place {grid-template-columns:auto auto;align-items:start;column-gap:12px}
  .set.place :global(select) {min-width:132px}
  .set.place>span {grid-column:1 / -1}
  /* As tall as a finger needs, without pushing its line apart. */
  .link {min-height:24px;margin-block:-4px;padding:0;font-size:12px;line-height:16px;font-weight:520;color:var(--live-2);background:none;text-decoration:underline;text-decoration-color:transparent;text-underline-offset:3px;border-radius:3px}
  :global(.window.light) .link {color:var(--live-deep)}
  :global(.window.sable:not(.light)) .link {color:color-mix(in oklab,var(--live-2),#fff 24%)}
  .link:hover:not(:disabled) {background:none;text-decoration-color:currentColor}
  .nine {display:grid;grid-template-columns:repeat(3,28px);grid-auto-rows:24px;padding:3px;border-radius:var(--c-md);background:var(--track);box-shadow:inset 0 0 0 1px var(--border)}
  .nine button {border-radius:calc(var(--c-md) - 3px)}
  .nine i {width:10px;height:7px;border-radius:2px;background:rgb(var(--text-rgb) / .34);transition:background-color var(--dur-fast),scale var(--dur-std) var(--ease-out)}
  .nine [aria-pressed=true] i {background:var(--selection);scale:1.3}
  .nine button:hover:not(:disabled) i {background:var(--text)}

  .sets {min-width:0;display:grid;align-content:start;gap:14px}
  .sets p {margin:0;color:var(--text-2);font-size:13px;line-height:19px;text-wrap:pretty}
  .sets p b {display:block;font-size:15px;font-weight:600;color:var(--text);letter-spacing:-.012em}
  .sets>div {display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:8px}
  .set-card {display:flex;align-items:center;justify-content:flex-start;gap:14px;padding:10px;text-align:left;border-radius:var(--c-lg);background:var(--track)}
  .mini {position:relative;flex:none;width:56px;aspect-ratio:340 / var(--foot)}
  .mini>span {position:absolute}
  .what {min-width:0}
  .what b {display:block;font-size:13.5px;font-weight:570}
  .what small {color:var(--text-2);margin:2px 0 0;font-size:12px;line-height:16px;white-space:normal}

  .gallery {display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}
  .kind {container:kind / inline-size;min-width:0;border-radius:var(--r-card);background:var(--pane);box-shadow:var(--well-shadow);overflow:hidden}
  .case {position:relative;display:flex;align-items:center;justify-content:center;gap:28px;padding:28px 20px;background:var(--bg-well) no-repeat 0 0 / 340% 420%}
  /* A widget here is as large as it is on the desktop, wherever the page is wide enough. */
  .life {flex:0 1 var(--most)}
  .foot {display:flex;align-items:center;gap:12px;padding:12px 12px 12px 16px}
  .foot>:global(svg) {flex:none;color:var(--text-2)}
  /* In a narrow case the faces take a line of their own. */
  @container kind (max-width:379px) {
    .foot {flex-wrap:wrap}
    .foot :global(.faces) {order:1;width:100%}
  }
  .who {flex:1;min-width:0}
  .who b {display:block;font-size:14px;line-height:19px;font-weight:580;letter-spacing:-.01em;white-space:nowrap}
  .who small {display:flex;flex-wrap:wrap;gap:0 10px;margin:0}
  /* How many of this kind stand on the desktop. */
  .plus i {position:absolute;right:-5px;top:-5px;min-width:18px;height:18px;padding:0 5px;font:570 11px/18px var(--face-ui);color:var(--action-ink);background:var(--action);border-radius:9px;box-shadow:0 0 0 2px var(--row-ground)}
  .plus {position:relative;flex:none;width:36px;height:36px;border-radius:var(--c-lg);color:var(--text);background:var(--track);box-shadow:var(--control-light)}
  .plus:hover:not(:disabled) {background:var(--rail-row-active)}
  .plus.done {color:var(--action-ink);background:var(--action)}

  .trays {display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:0 16px}
  :global(.window.focus) .trays {column-gap:48px}
  .trays section {display:flex;flex-direction:column}
  .instrument {display:flex;align-items:center;gap:8px;padding:6px 8px;font-size:13px;font-weight:520;white-space:nowrap}
  .hub-tile {flex:1;min-width:0;border-radius:12px;background:#101014;box-shadow:inset 0 0 0 1px #ffffff1f}
  .none {flex:1;margin:0;padding:22px 16px;font-size:13px;color:var(--text-2)}
  .more {margin-top:auto;padding:12px 16px 14px;border-top:1px solid var(--border-subtle)}
  .more :global(svg) {color:var(--text-3)}
  .more [aria-pressed=true] :global(svg) {color:var(--live-2)}

  /* Three to a row, with the first and the last twice as wide, so that ten fill four rows. */
  .gallery.broad {grid-template-columns:repeat(3,minmax(0,1fr))}
  .broad .kind:is(:first-child,:last-child) {grid-column:span 2}
  @media(min-width:1500px) {.desk:not(.beside) .about {justify-content:flex-start;column-gap:64px}}
  @media(max-width:1024px) {.trays {grid-template-columns:minmax(0,1fr)}}
  @media(max-width:760px) {.gallery {grid-template-columns:minmax(0,1fr)}}
</style>
