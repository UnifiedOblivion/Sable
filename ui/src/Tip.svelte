<script lang="ts">
  /** The one tooltip of the window. Anything with `data-tip` shows its line here once the pointer
   *  has rested on it, or at once when the keyboard reaches it. `data-keys` adds a shortcut. It
   *  stands in the top layer, so no pane can cut it, and it keeps inside the window. */
  let { zoom = 1 }: { zoom?: number } = $props()
  let box = $state<HTMLElement>()
  let text = $state(''), keys = $state('')
  let x = $state(0), y = $state(0), below = $state(true)
  let owner: HTMLElement | null = null, wait = 0, warm = 0

  // A plain `title` is shown the same way. It is lifted off the element meanwhile, so Windows does
  // not draw its own over this one, and put back after for anyone who reads the page.
  let lifted = ''
  const TIPS = '[data-tip],[title]:not(svg *,iframe)'
  const words = (at: HTMLElement) => at.title || at.dataset.tip || ''
  function show(at: HTMLElement) {
    text = words(at) || lifted; keys = at.dataset.keys ?? ''
    if (at.title) { lifted = at.title; at.removeAttribute('title') }
    if (!text || !box) return
    box.showPopover()
    requestAnimationFrame(() => {
      if (!box || owner !== at) return
      const a = at.getBoundingClientRect(), b = box.getBoundingClientRect()
      const rail = at.closest('nav')
      below = !rail && a.bottom + b.height + 12 < innerHeight
      const left = rail ? a.right + 10 : a.left + a.width / 2 - b.width / 2
      x = Math.max(8, Math.min(innerWidth - b.width - 8, left)) / zoom
      y = Math.max(8, rail ? a.top + (a.height - b.height) / 2 : below ? a.bottom + 7 : a.top - b.height - 7) / zoom
    })
  }
  function hide() {
    clearTimeout(wait)
    if (owner && box?.matches(':popover-open')) { box.hidePopover(); warm = performance.now() }
    if (owner && lifted && !owner.title) owner.title = lifted
    lifted = ''
    owner = null
  }
  function over(e: PointerEvent) {
    const at = (e.target as Element).closest?.<HTMLElement>(TIPS) ?? null
    if (at === owner) return
    hide()
    if (!at || e.pointerType === 'touch') return
    owner = at
    if (at.title) { lifted = at.title; at.removeAttribute('title') }
    // Moving from one tip to its neighbour does not ask for the wait again.
    if (performance.now() - warm < 400) show(at)
    else wait = window.setTimeout(() => { if (owner === at) show(at) }, 480)
  }
  function focus(e: FocusEvent) {
    const at = (e.target as Element).closest?.<HTMLElement>(TIPS)
    // Someone who writes looks at the words, and not at what the field is for.
    if (!at || !(e.target as Element).matches(':focus-visible:not(input:not([type=range]),textarea)')) return
    hide()
    owner = at
    // A menu that closes hands the focus back while it still closes, and nothing else can open until it has.
    wait = window.setTimeout(() => { if (owner === at) show(at) })
  }
</script>

<svelte:window onpointerover={over} onpointerdown={hide} onfocusin={focus} onfocusout={hide} onscrollcapture={hide}
  onkeydown={e => { if (e.key === 'Escape') hide() }} onblur={hide}/>

<div class="tip" class:below popover="manual" role="tooltip" bind:this={box} style:left="{x}px" style:top="{y}px">{text}{#if keys}<kbd>{keys}</kbd>{/if}</div>

<style>
  .tip {position:fixed;inset:auto;margin:0;padding:5px 9px;max-width:280px;width:max-content;font:500 12px/16px var(--face-ui);color:var(--text);text-wrap:pretty;
    background:var(--bg-menu);border:1px solid var(--border-control);border-radius:min(var(--c-md),10px);box-shadow:var(--menu-light);pointer-events:none;overflow:visible}
  .tip:popover-open {animation:tip var(--dur-fast) var(--ease-out)}
  @keyframes tip {from {opacity:0;transform:translateY(-2px)}}
  kbd {margin:0 -3px 0 8px;padding:0 5px;min-width:0;font-size:11px;color:var(--text-2)}
  :global(.window.sable) .tip {border-color:transparent}
  :global(.window.sable.contrast) .tip {border-color:var(--border-control)}
</style>
