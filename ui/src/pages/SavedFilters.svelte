<script lang="ts">
  /** Filters kept for Files, one each for Alt + 1 to Alt + 9. A filter keeps its number when another
   *  is removed, and a new one takes the first number that is free. Nothing is kept until Save. */
  import { tick } from 'svelte'
  import Icon from '../Icon.svelte'
  import Notice from '../Notice.svelte'
  import { answer } from '../motion'
  import { settings } from '../settings'
  /** The numbers there are, and the most UTF-16 units the shell keeps of one filter. */
  const MOST = 9, LONGEST = 256
  const s = settings()
  const off = $derived(!s.snapshot.writable)
  const slots = $derived(Array.from({ length: MOST }, (_, at) => s.prefs.files_filters?.[at] ?? ''))

  // What is being typed stands apart from what is saved, so a new state from the shell never undoes
  // it. Each number has its own, so a second one can be opened without losing the first.
  type Draft = { text: string; /** What was saved when it was opened. Empty for a new filter. */ was: string }
  let drafts = $state<Record<number, Draft | undefined>>({})
  const shown = $derived(slots.map((_, at) => at).filter(at => slots[at] || drafts[at]))
  const begun = $derived(shown.find(at => drafts[at]?.was === '') ?? -1)
  const free = $derived(slots.findIndex((text, at) => !text && !drafts[at]))
  const full = $derived(slots.every(Boolean))

  /** The shell drops a filter with a tab or a line break in it, so they become spaces here. */
  const clean = (text: string) => text.replace(/[\p{Cc}\u2028\u2029]+/gu, ' ').trim()
  const problem = (at: number, draft: Draft) => clean(draft.text).length > LONGEST ? `Use ${LONGEST} characters or fewer.`
    : !draft.was && slots[at] && free < 0 ? 'All nine numbers are in use. Remove a filter first.' : ''

  let box = $state<HTMLElement>(), adder = $state<HTMLButtonElement>(), undoKey = $state<HTMLButtonElement>()
  const row = (at: number) => box?.querySelector<HTMLElement>(`[data-slot="${at + 1}"]`)
  const pen = (at: number) => row(at)?.querySelector<HTMLButtonElement>('.edit')
  /** Whoever pressed something did it by keyboard, so the page may scroll to where the focus goes. */
  const keyed = () => !!document.activeElement?.matches(':focus-visible')

  let undo = $state.raw<{ at: number; text: string } | null>(null)
  // Its number may have been given away since.
  const back = $derived(undo && !slots[undo.at] && !drafts[undo.at] ? undo : null)
  function put(at: number, text: string) {
    const next = [...slots]
    next[at] = text
    while (next.length && !next[next.length - 1]) next.pop()
    undo = null
    s.change({ files_filters: next })
  }

  async function open(at: number) {
    if (off || at < 0) return
    drafts[at] ??= { text: slots[at], was: slots[at] }
    await tick()
    const field = row(at)?.querySelector('input')
    field?.focus()
    field?.setSelectionRange(field.value.length, field.value.length)
  }
  /** The focus goes back to the button that opened the field, or to the nearest one still in use. */
  async function close(at: number, to = at) {
    const fresh = !drafts[at]?.was, preventScroll = !keyed()
    delete drafts[at]
    await tick()
    const tries = fresh ? [adder, pen(to)] : [pen(to), adder]
    tries.find(key => key && !key.disabled)?.focus({ preventScroll })
  }
  async function save(at: number) {
    const draft = drafts[at]
    if (off || !draft) return
    const text = clean(draft.text)
    if (!text || problem(at, draft)) return
    // Its number may have been filled from elsewhere while this was typed. What stands there stays.
    const to = !draft.was && slots[at] ? free : at, changed = text !== slots[to]
    if (changed) {
      put(to, text)
      s.say(`Filter saved as Alt + ${to + 1}`)
    }
    await close(at, to)
    const kept = row(to)
    if (changed && kept) answer(kept)
  }
  async function remove(at: number) {
    if (off) return
    const text = slots[at], preventScroll = !keyed()
    put(at, '')
    undo = { at, text }
    await tick()
    undoKey?.focus({ preventScroll })
  }
  async function restore() {
    if (off || !back) return
    const { at, text } = back, preventScroll = !keyed()
    put(at, text)
    s.say(`Alt + ${at + 1} restored`)
    await tick()
    pen(at)?.focus({ preventScroll })
    const kept = row(at)
    if (kept) answer(kept)
  }
  /** Without this, Esc on one of the buttons would close Settings. */
  function leave(e: KeyboardEvent, at: number) {
    if (e.key !== 'Escape') return
    e.preventDefault()
    close(at)
  }
</script>

<section id="s-files_saved" class:found={s.found === 'files_saved'} bind:this={box}>
  <div class="row head">
    <div>Saved filters<small>{full ? 'In Files, press Ctrl + F, then Alt and a number. All nine numbers are in use, so remove a filter to add another.'
      : 'Save up to nine filters. In Files, press Ctrl + F, then Alt + 1 through Alt + 9 to load one. Press Ctrl + F again to include subfolders.'}</small></div>
    <button type="button" class="add" disabled={off || (free < 0 && begun < 0)} bind:this={adder} onclick={() => open(begun < 0 ? free : begun)}><Icon name="plus" size={14}/>Add filter</button>
  </div>
  <Notice inset tone="plain" text={off ? 'Saved filters are read-only in this preview.' : ''}/>
  {#if shown.length}
    <ul aria-label="Saved filters">
      {#each shown as at (at)}
        {@const draft = drafts[at]}
        <li class="row filter-row" data-slot={at + 1}>
          <span class="keys"><kbd>Alt</kbd><kbd>{at + 1}</kbd></span>
          {#if draft}
            {@const wrong = problem(at, draft)}
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <form novalidate autocomplete="off" onsubmit={e => { e.preventDefault(); save(at) }} onkeydown={e => leave(e, at)}>
              <input type="text" spellcheck="false" autocapitalize="off" placeholder="report ext:pdf" aria-label="Filter for Alt + {at + 1}" readonly={off}
                aria-invalid={!!wrong} aria-describedby={wrong ? `filter-problem-${at + 1}` : undefined} bind:value={draft.text}/>
              <span class="done">
                <button type="button" class="add" onclick={() => close(at)}>Cancel</button>
                <button type="submit" class="add primary" disabled={off || !clean(draft.text) || !!wrong}>Save</button>
              </span>
              {#if wrong}<small class="wrong" id="filter-problem-{at + 1}" role="alert">{wrong}</small>{/if}
            </form>
          {:else}
            <code>{slots[at]}</code>
            <span class="acts">
              <button type="button" class="edit" aria-label="Edit Alt + {at + 1}" title="Edit" disabled={off} onclick={() => open(at)}><Icon name="pen" size={15}/></button>
              <button type="button" class="drop" aria-label="Remove Alt + {at + 1}" title="Remove" disabled={off} onclick={() => remove(at)}><Icon name="trash" size={15}/></button>
            </span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <Notice inset text={back ? `Alt + ${back.at + 1} removed.` : ''}>
    {#snippet action()}<button type="button" class="add" disabled={off} bind:this={undoKey} onclick={restore}><Icon name="undo" size={14}/>Undo</button>{/snippet}
  </Notice>
</section>

<style>
  /* The words give way, so the button keeps its place beside them. */
  .row.head {flex-wrap:nowrap}
  .head>div {flex:1}
  .head .add {flex:none;white-space:nowrap}
  ul {margin:0;padding:0;list-style:none;border-top:1px solid var(--border-subtle)}
  /* Never so low that the section cuts the ring round a field in the last one. Not named "filter":
     that is the search field in the sidebar, whose styles reach the whole window and fold it to a
     glyph when the sidebar is narrow. */
  .row.filter-row {flex-wrap:nowrap;justify-content:flex-start;gap:12px;min-height:calc(var(--line-height) - 8px);padding-block:max(5px,calc(var(--row-pad) - 4px))}
  .keys {flex:none;display:flex;gap:4px}
  .keys kbd {min-width:0;padding:2px 6px;font-size:11.5px;line-height:16px;color:var(--text)}
  /* All of it is shown, on as many lines as it takes, with the spaces it was saved with. */
  code {flex:1;min-width:0;font:500 12.5px/18px var(--face-mono);color:var(--text);overflow-wrap:anywhere;white-space:pre-wrap;user-select:text}
  .row .acts {flex:none;display:flex;gap:2px;margin-right:-6px}
  .acts button {width:30px;height:30px;border-radius:var(--c-md);color:var(--text-2)}
  .acts .drop:hover:not(:disabled) {color:var(--danger)}
  /* Where there is no room beside the field, its buttons stand under it. */
  form {flex:1;display:flex;flex-wrap:wrap;align-items:center;gap:8px 12px;min-width:0}
  input {flex:1 1 180px;min-width:0;height:32px;padding:0 10px;font:500 12.5px var(--face-mono);color:var(--text);background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--c-md);user-select:text}
  input:read-only {color:var(--text-2)}
  input[aria-invalid=true] {border-color:var(--danger)}
  .done {flex:none;display:flex;gap:8px;margin-left:auto}
  .row .wrong {flex:1 0 100%;margin:0;color:var(--danger)}
</style>
