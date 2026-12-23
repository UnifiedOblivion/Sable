<script lang="ts" module>
  /** The pictures of widgets the window has been sent, by what they show. They come from the
   *  shell's own widget code (`crates/host/src/widgets/pictures.rs`), one at a time. */
  import { SvelteMap } from 'svelte/reactivity'
  import { send, web, type Prefs, type Snapshot, type WidgetKind } from './shell'
  import type { Size } from './place'

  /** What a widget's look does not depend on: where widgets stand, and faces, which are asked for
   *  by name. */
  const APART = new Set<string>(['desk_widgets', 'desk_widgets_locked', 'desk_widgets_hidden', 'dock_widgets', 'hub_widgets', 'widget_faces', 'saved_themes', 'connectors', 'hub_items', 'dictionary', 'snippets', 'search_roots'])
  type Order = { key: string; kind: WidgetKind; size: Size; face: number; tile: boolean; half: boolean; card: boolean }
  const kept = new SvelteMap<string, string | null>()
  const asked = new Set<string>()
  let look = 0, wearing = '', orders: Order[] = [], due = false

  // The clock's picture is due each minute, but not in a window nobody can see.
  let seen = $state(!document.hidden)
  document.addEventListener('visibilitychange', () => seen = !document.hidden)
  if (web) web.addEventListener('message', ({ data }) => {
    const picture = data.widget_picture
    if (picture && asked.has(picture.key)) kept.set(picture.key, picture.url)
  })
  /** Everything the pictures depend on, written out. The window does it once for all of them. */
  export const describe = (prefs: Prefs, weather: Snapshot['weather'], opaque: boolean) =>
    JSON.stringify([Object.entries(prefs).filter(([k]) => !APART.has(k)), weather, opaque])
  /** The number of the look the settings describe now. Another look starts the pictures again. */
  function lookOf(described: string, scale: number) {
    const now = scale + described
    if (now !== wearing) { wearing = now; look++ }
    return look
  }
  /** Ask for everything wanted in this turn at once. */
  function ask(order: Order, from: Snapshot, opaque: boolean, scale: number) {
    if (asked.has(order.key)) return
    asked.add(order.key)
    orders.push(order)
    if (due) return
    due = true
    queueMicrotask(() => {
      due = false
      const { weather, glass, writable, preferences } = from
      send('widget_pictures', { ask: { look, scale, orders, glass: glass.available, fixed: writable === false,
        preferences: { ...$state.snapshot(preferences), reduce_transparency: opaque },
        weather: weather && { sky: weather.sky, c: weather.c, city: weather.city } } })
      orders = []
      // Pictures of a look nobody can see any more.
      for (const key of [...kept.keys()]) if (parseInt(key) < look - 1) { kept.delete(key); asked.delete(key) }
    })
  }
</script>
<script lang="ts">
  /** A widget as it really looks, in the style, material and face the user has. Until its picture
   *  is there its sheet stands in for it, with a drawing of the face where there is room to see one. */
  import { devicePixelRatio } from 'svelte/reactivity/window'
  import { untrack } from 'svelte'
  import Face from './Face.svelte'
  import { change } from './motion'
  import { extent, SHEET } from './place'
  import { settings } from './settings'
  import { CARD_WIDTH, WIDGET_FACES } from './shell'
  let { kind, size = 'Medium', face, tile = false, half = false, card = false, clocked = false, blurred = false, veil = '', veilAt = '' }: {
    kind: WidgetKind; size?: Size
    /** Without one it wears the face of its kind. */
    face?: number | null
    /** As a tile of the Hub, without the tile's own body. */
    tile?: boolean
    /** Drawn half as large, where it is shown small. */
    half?: boolean
    /** As the card above the Dock. How tall that is comes with its picture. */
    card?: boolean
    /** Keep its clock right. A small picture for choosing by does not need to. */
    clocked?: boolean
    /** Soften what is on the page behind it, where that is what its glass lies over. */
    blurred?: boolean
    /** What a glass lies over: a picture that is already soft, and its size and place. */
    veil?: string; veilAt?: string
  } = $props()
  const s = settings()
  const PAD = 14
  const worn = $derived(face ?? s.prefs.widget_faces?.[kind] ?? 0)
  const scale = $derived(Math.round(Math.min(3, Math.max(1, (devicePixelRatio.current ?? 1) * s.prefs.settings_text / 100)) * 100) / 100)
  let tall = $state(280)
  const [w, h] = $derived(tile ? [190, 88] : card ? [CARD_WIDTH, tall] : extent(size))
  const moment = $derived(clocked && (kind === 'Clock' || kind === 'Calendar') ? s.time : '')
  const key = $derived([lookOf(s.look, scale), kind, card ? 'card' : tile ? 'tile' : size, half ? 'half' : 'whole', worn, moment].join(' '))
  $effect(() => { if (!seen) return; const order = { key, kind, size, face: worn, tile, half, card }; untrack(() => ask(order, s.snapshot, s.opaque, scale)) })
  const url = $derived(kept.get(key))
  // The picture stays until the next one has come. A new face takes over in the style's own way.
  let shown = $state.raw<{ url: string; face: string; w: number; h: number }>()
  let host = $state<HTMLElement>()
  $effect(() => {
    if (!url || url === untrack(() => shown?.url)) return
    const was = untrack(() => shown), next = { url, face: [kind, size, worn].join(), w, h }
    if (card) {
      // Only the picture knows how tall the card is.
      const image = new Image()
      image.src = url
      image.decode().then(() => {
        tall = image.naturalHeight / image.naturalWidth * (CARD_WIDTH + 2 * PAD) - 2 * PAD
        shown = { ...next, h: tall }
      }, () => {})
      return
    }
    shown = next
    if (host && was && was.face !== next.face && was.w === w && was.h === h) change(host, was.url)
  })
</script>

<span class="worn" class:tile bind:this={host} style:--w={w} style:--h={h} aria-hidden="true">
  {#if !tile}<i class="body" class:bare={!shown} class:blurred style="{veil ? `background-image:${veil};` : ''}{veilAt}"></i>{/if}
  {#if shown}<img src={shown.url} alt="" draggable="false" style="{tile ? '' : `--p:${PAD};--r:${SHEET}`}"/>
  {:else if !half || url === null}<span class="wait"><Face {kind} face={WIDGET_FACES[kind][worn]} width={size === 'Small' ? 84 : 108}/></span>{/if}
</span>

<style>
  /* Everything is a share of the widget's own size, so one picture serves every scale. */
  .worn {position:relative;display:block;width:100%;aspect-ratio:var(--w) / var(--h);container-type:inline-size;pointer-events:none;user-select:none}
  .worn :global(:is(img,.gone)) {position:absolute;max-width:none;--u:calc(100cqw / var(--w));left:calc(var(--p,0) * -1 * var(--u));top:calc(var(--p,0) * -1 * var(--u));
    width:calc((var(--w) + 2 * var(--p,0)) * var(--u));height:calc((var(--h) + 2 * var(--p,0)) * var(--u))}
  .body {position:absolute;inset:0;border-radius:calc(24 * 100cqw / var(--w));background-repeat:no-repeat;overflow:hidden}
  .blurred {backdrop-filter:blur(var(--blur)) saturate(var(--sat,1.4))}
  .bare {background-color:rgb(var(--text-rgb) / .05);box-shadow:inset 0 0 0 1px var(--border)}
  .wait {position:absolute;inset:0;display:grid;place-items:center;opacity:.5}
  .wait :global(svg) {max-width:70cqw;height:auto}
</style>
