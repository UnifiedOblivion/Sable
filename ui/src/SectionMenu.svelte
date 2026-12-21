<script lang="ts">
  import Icon from './Icon.svelte'

  let { article, title, context, still }: {
    article?: HTMLElement; title: string; context?: string; still: boolean
  } = $props()
  let sections = $state.raw<{node: HTMLElement; label: string}[]>([])
  let list = $state<HTMLDivElement>()
  let current = $state(0)

  // Read the page's own headings. Conditional groups and Voice chapters can
  // change without navigation. Ignore activity inside previews and fields.
  $effect(() => {
    const page = article
    if (!page) return
    const collect = () => {
      const headings = page.querySelectorAll<HTMLElement>(':scope > h2, :scope > .agent-settings > h2, :scope > #s-dictation_activity')
      sections = Array.from(headings, node => ({
        node, label: node.getAttribute('aria-label') || Array.from(node.childNodes).filter(n => n.nodeType === Node.TEXT_NODE)
          .map(n => n.textContent).join('').trim()
      })).filter(s => s.label)
    }
    collect()
    const observer = new MutationObserver(collect)
    observer.observe(page, {childList:true})
    return () => observer.disconnect()
  })

  function locate() {
    const main = article?.closest('main')
    if (!main) return
    const line = main.getBoundingClientRect().top + parseFloat(getComputedStyle(main).scrollPaddingTop) + 8
    current = 0
    sections.forEach(({node},i)=>{ if(node.getBoundingClientRect().top <= line) current=i })
  }

  function jump(node: HTMLElement) {
    list?.hidePopover()
    node.tabIndex = -1
    node.focus({preventScroll:true})
    node.scrollIntoView({behavior:still ? 'auto' : 'smooth', block:'start'})
  }
  function move(e: KeyboardEvent, at: number) {
    const n = sections.length
    const next = e.key === 'ArrowDown' ? (at+1)%n : e.key === 'ArrowUp' ? (at+n-1)%n :
      e.key === 'Home' ? 0 : e.key === 'End' ? n-1 : -1
    if (next < 0 || e.altKey || e.ctrlKey || e.metaKey) return
    e.preventDefault()
    list?.querySelectorAll('button')[next]?.focus()
  }
</script>

<h1>
  {#if context}<span class="context">{context}<Icon name="right" size={13}/></span>{/if}
  {#if sections.length>1}
    <button class="jump" popovertarget="sections" title="Jump to section" aria-label={title+', jump to section'}
      onclick={locate}><span>{title}</span><Icon name="down" size={14}/></button>
  {:else}{title}{/if}
</h1>
{#key title}
  <div popover="auto" id="sections" bind:this={list} role="group" aria-label="Jump to section"
    ontoggle={e=>{if(e.newState==='open')list?.querySelectorAll('button')[current]?.focus()}}
    onfocusout={e=>{if(e.relatedTarget && !list?.contains(e.relatedTarget as Node) && !(e.relatedTarget as Element).closest('.jump'))list?.hidePopover()}}>
    <div class="heading"><Icon name="sections" size={15}/>Jump to section</div>
    {#each sections as {node,label},i}
      <button aria-current={current===i?'location':undefined} onclick={()=>jump(node)} onkeydown={e=>move(e,i)}>
        {label}{#if current===i}<Icon name="check" size={15}/>{/if}
      </button>
    {/each}
  </div>
{/key}

<style>
  h1 {display:flex;align-items:center;min-width:0}
  .context {display:none}
  .jump {anchor-name:--page-title;pointer-events:auto;position:relative;min-width:0;font:inherit;letter-spacing:inherit;
    padding:5px 7px;gap:7px;outline-offset:-2px}
  .jump span {white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .jump :global(svg) {flex:none;color:var(--text-2);transition:rotate var(--dur-std) var(--ease-out)}
  h1:has(+ :popover-open) .jump {background:var(--rail-row-selected)}
  h1:has(+ :popover-open) :global(.jump svg) {rotate:180deg}
  #sections {position:fixed;position-anchor:--page-title;inset:anchor(bottom) auto auto anchor(left);
    margin:5px 0 0;overflow-y:auto;overscroll-behavior:contain;max-height:min(70vh,470px);
    width:max-content;min-width:230px;max-width:380px;padding:5px;color:var(--text);
    border:1px solid var(--border-control);border-radius:var(--r-card);box-shadow:var(--shadow-menu);
    background:var(--bg-menu);transform-origin:top left}
  #sections:popover-open {animation:reveal var(--dur-panel) var(--ease-out)}
  @keyframes reveal {from {opacity:.3;transform:translateY(-4px) scale(.985)}}
  .heading {display:flex;align-items:center;color:var(--text-3);font-size:12px;gap:7px;
    padding:6px 10px 9px;border-bottom:1px solid var(--border);margin-bottom:4px}
  #sections button {display:flex;width:100%;justify-content:space-between;text-align:left;gap:16px;
    font:490 13px/1.4 var(--face-ui);min-height:var(--nav-height);padding:6px 11px;outline-offset:-2px}
  #sections button[aria-current] {color:var(--live-2);font-weight:590}
  #sections button:is(:hover,:focus-visible) {background:var(--rail-row-selected);color:var(--text)}
</style>
