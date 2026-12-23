<script lang="ts" module>
  /** What to do once a node comes near the part of the page that can be seen. One watch for all. */
  const waiting = new Map<Element, () => void>()
  let watch: IntersectionObserver | undefined
  function nears(node: Element, then: () => void) {
    const leave = () => { waiting.delete(node); watch!.unobserve(node) }
    watch ??= new IntersectionObserver(seen => {
      for (const { target, isIntersecting } of seen) if (isIntersecting) { waiting.get(target)?.(); waiting.delete(target); watch!.unobserve(target) }
    }, { scrollMargin: '480px' } as IntersectionObserverInit)
    waiting.set(node, then)
    watch.observe(node)
    return leave
  }
</script>
<script lang="ts">
  /** A widget as it really looks, in the style, material and face the user has. Until its picture
   *  is there its sheet stands in for it, with a drawing of the face where there is room to see one. */
  import { untrack } from 'svelte'
  import Face from './Face.svelte'
  import { change } from './motion'
  import { drawn } from './drawn.svelte'
  import { extent, SHEET, type Size } from './place'
  import { settings } from './settings'
  import { CARD_WIDTH, WIDGET_FACES, type WidgetKind } from './shell'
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
  let tall = $state(280)
  const [w, h] = $derived(tile ? [190, 88] : card ? [CARD_WIDTH, tall] : extent(size))
  // The time is a part of the order, so that a new minute is a new picture.
  const moment = $derived(clocked && (kind === 'Clock' || kind === 'Calendar') ? s.time : '')
  // Nothing is asked for until it is about to come into view.
  let host = $state<HTMLElement>(), near = $state(false)
  $effect(() => host && nears(host, () => near = true))
  const picture = drawn(() => near ? { kind, size, face: worn, tile, half, card, moment } : undefined, () => ({ text: s.look, snapshot: s.snapshot, opaque: s.opaque }))
  const url = $derived(picture.now?.url)
  // The picture stays until the next one has come. A new face takes over in the style's own way.
  let shown = $state.raw<{ url: string; face: string; w: number; h: number }>()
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
    const now = host?.querySelector('img')
    if (!now || !was || was.face === next.face || was.w !== w || was.h !== h) return
    const gone = now.cloneNode() as HTMLImageElement
    gone.src = was.url
    change(now, gone)
  })
</script>

<span class="worn" class:tile bind:this={host} style:--w={w} style:--h={h} aria-hidden="true">
  {#if !tile}<i class="body" class:bare={!shown} class:blurred style="{veil ? `background-image:${veil};` : ''}{veilAt}"></i>{/if}
  {#if shown}<img src={shown.url} alt="" draggable="false" style="{tile ? '' : `--p:${PAD};--r:${SHEET}`}"/>
  {:else if !half || picture.now === null}<span class="wait"><Face {kind} face={WIDGET_FACES[kind][worn]} width={size === 'Small' ? 84 : 108}/></span>{/if}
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
