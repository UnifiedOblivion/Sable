<script lang="ts">
  /** Where you are: the group, the page, and a menu of everything on it. A page in chapters lists
   *  them all with the headings of the open one under its name, so one list reaches any part. */
  import Icon from './Icon.svelte'
  import type { Chapter } from './settings'

  let { article, title, context, chapters, chapter = '', go, still, zoom = 1, way = 1 }: {
    article?: HTMLElement; title: string; context?: string
    chapters?: Chapter[]; chapter?: string
    /** Open another chapter of this page. */
    go?: (chapter: string) => void
    still: boolean; zoom?: number
    /** 1 when the page lies further down the sidebar than the last one, so its name comes from below. */
    way?: number
  } = $props()
  let sections = $state.raw<{ node: HTMLElement; label: string }[]>([])
  let list = $state<HTMLDivElement>()
  let current = $state(0)
  const many = $derived(!!chapters || sections.length > 1)

  // Read the page's own headings. Conditional groups and Voice chapters can
  // change without navigation. Ignore activity inside previews and fields.
  $effect(() => {
    const page = article
    void chapter
    if (!page) return
    const collect = () => {
      const headings = page.querySelectorAll<HTMLElement>(':scope > h2, :scope > .agent-settings > h2, :scope > #s-dictation_activity, :scope > .voice-section:not([hidden]) > h2')
      sections = Array.from(headings, node => ({
        node, label: node.getAttribute('aria-label') || Array.from(node.childNodes).filter(n => n.nodeType === Node.TEXT_NODE)
          .map(n => n.textContent).join('').trim()
      })).filter(s => s.label)
    }
    collect()
    const observer = new MutationObserver(collect)
    observer.observe(page, { childList: true })
    return () => observer.disconnect()
  })

  function locate() {
    const main = article?.closest('main')
    if (!main) return
    const line = main.getBoundingClientRect().top + (parseFloat(getComputedStyle(main).scrollPaddingTop) + 8) * zoom
    current = 0
    sections.forEach(({ node }, i) => { if (node.getBoundingClientRect().top <= line) current = i })
  }

  function jump(node: HTMLElement) {
    list?.hidePopover()
    node.tabIndex = -1
    node.focus({ preventScroll: true })
    node.scrollIntoView({ behavior: still ? 'auto' : 'smooth', block: 'start' })
  }
  function move(e: KeyboardEvent) {
    const all = Array.from(list?.querySelectorAll('button') ?? []), n = all.length, at = all.indexOf(e.target as HTMLButtonElement)
    const next = e.key === 'ArrowDown' ? (at + 1) % n : e.key === 'ArrowUp' ? (at + n - 1) % n :
      e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1
    if (next < 0 || at < 0 || e.altKey || e.ctrlKey || e.metaKey) return
    e.preventDefault()
    all[next].focus()
  }
</script>

{#snippet headings()}
  {#each sections as { node, label }, i}
    <button class="heading" class:deep={!!chapters} aria-current={current === i ? 'location' : undefined} onclick={() => jump(node)}>
      {label}{#if current === i}<Icon name="check" size={14}/>{/if}
    </button>
  {/each}
{/snippet}

<h1 style:--way={way}>
  {#if context}<span class="context">{context}<Icon name="right" size={12}/></span>{/if}
  {#key title}
    {#if many}
      <button class="jump" popovertarget="sections" data-tip="Everything on this page" aria-label={title + ', everything on this page'}
        onclick={locate}><span class="title">{title}</span><Icon name="down" size={13}/></button>
    {:else}<span class="title alone">{title}</span>{/if}
  {/key}
</h1>
{#key title}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div popover="auto" id="sections" bind:this={list} role="group" aria-label="On this page" onkeydown={move}
    ontoggle={e => { if (e.newState === 'open') list?.querySelector<HTMLElement>('.heading[aria-current],.chapter-name[aria-current]')?.focus() }}
    onfocusout={e => { if (e.relatedTarget && !list?.contains(e.relatedTarget as Node) && !(e.relatedTarget as Element).closest('.jump')) list?.hidePopover() }}>
    {#if chapters}
      {#each chapters as c (c.name)}
        <button class="chapter-name" aria-current={c.name === chapter ? 'true' : undefined} onclick={() => { list?.hidePopover(); go?.(c.name) }}><Icon name={c.icon} size={15}/>{c.name}</button>
        {#if c.name === chapter && sections.length > 1}<div class="within">{@render headings()}</div>{/if}
      {/each}
    {:else}{@render headings()}{/if}
  </div>
{/key}

<style>
  h1 {display:flex;align-items:center;min-width:0}
  .context {display:none}
  .title {white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .alone {padding:4px 8px}
  .jump {anchor-name:--page-title;pointer-events:auto;position:relative;min-width:0;height:28px;font:inherit;letter-spacing:inherit;
    padding:0 8px;gap:6px;outline-offset:-2px;border-radius:var(--c-md)}
  .jump :global(svg) {flex:none;color:var(--text-3);transition:rotate var(--dur-std) var(--ease-out)}
  .jump:hover :global(svg) {color:var(--text)}
  h1:has(+ :popover-open) .jump {background:var(--rail-row-selected)}
  h1:has(+ :popover-open) .jump :global(svg) {rotate:180deg}
  /* The name turns the way the sidebar moved. */
  .title {animation:title-turn var(--dur-panel) var(--ease-out)}
  @keyframes title-turn {from {opacity:0;transform:translateY(calc(var(--way) * 9px))}}
  :global(.focus) .title {animation-name:title-show}
  @keyframes title-show {from {opacity:.2}}
  /* The first step is taken at once, so the window is never without a title. */
  :global(.dither) .title {animation-timing-function:steps(4,jump-start)}
  :global(.balanced.dither) .title {animation-timing-function:steps(3,jump-start)}

  #sections {position:fixed;position-anchor:--page-title;inset:anchor(bottom) auto auto anchor(left);
    margin:6px 0 0;overflow-y:auto;overscroll-behavior:contain;max-height:min(calc(var(--vh,1vh) * 76),560px);
    width:max-content;min-width:232px;max-width:380px;padding:var(--menu-pad,5px);color:var(--text);
    border:1px solid var(--border-control);border-radius:var(--r-card);box-shadow:var(--menu-light);
    background:var(--bg-menu);transform-origin:top left}
  #sections:popover-open {animation:reveal var(--dur-panel) var(--ease-out)}
  @keyframes reveal {from {opacity:.3;transform:translateY(-4px) scale(.985)}}
  #sections button {display:flex;width:100%;justify-content:flex-start;text-align:left;gap:10px;
    font:480 13px/20px var(--face-ui);min-height:32px;padding:6px 12px 6px 10px;outline-offset:-2px;border-radius:calc(var(--r-card) - var(--menu-pad,5px))}
  #sections .chapter-name :global(svg) {color:var(--text-3)}
  #sections .chapter-name[aria-current] {font-weight:570}
  #sections .chapter-name[aria-current] :global(svg) {color:var(--live-2)}
  .heading :global(svg) {margin-left:auto;color:var(--live-2)}
  .within {position:relative;margin:0 0 4px;padding-left:25px}
  .within::before {content:"";position:absolute;left:17px;top:2px;bottom:4px;width:1px;background:var(--border-control)}
  #sections .deep {min-height:28px;padding-block:4px;font-size:12.5px;color:var(--text-2)}
  #sections .heading[aria-current] {color:var(--text);font-weight:560}
  #sections button:is(:hover,:focus-visible) {background:var(--rail-row-selected);color:var(--text)}
</style>
