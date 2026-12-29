<script lang="ts">
  /** Search across Settings. What it finds opens over the page as a grid of two columns: the
   *  setting, which Enter opens where it lives, and its own control where one simple control is
   *  enough, which Tab reaches. The field keeps the keyboard while the arrows move the choice. */
  import { tick } from 'svelte'
  import Icon from './Icon.svelte'
  import SettingIcon from './SettingIcon.svelte'
  import Segmented from './Segmented.svelte'
  import Select from './Select.svelte'
  import Slider from './Slider.svelte'
  import Switch from './Switch.svelte'
  import { quickFor, type Quick } from './quick'
  import { CHAPTERS, PAGES, chapterFor, options, percent, settings, type Find } from './settings'
  import type { Prefs } from './shell'
  let { query = $bindable(''), field = $bindable(), finds, open }: {
    query?: string; field?: HTMLInputElement; finds: Find[]
    /** Open the page a setting lives on. `keyed` when the keyboard asked, so focus can follow. */
    open: (find: Find, keyed: boolean) => void
  } = $props()
  const s = settings()
  let host = $state<HTMLElement>()
  let pick = $state(0)
  const asked = $derived(query.trim())
  const chosen = $derived(finds[pick])
  const chosenQuick = $derived(chosen && quickFor(chosen[1], s.prefs, s.snapshot))
  $effect(() => { void query; pick = 0 })

  function mark(label: string) {
    const q = asked.split(/\s+/)[0] ?? '', at = label.toLowerCase().indexOf(q.toLowerCase())
    return at < 0 || !q ? [label, '', ''] : [label.slice(0, at), label.slice(at, at + q.length), label.slice(at + q.length)]
  }
  /** Where a result lives: its page, and its chapter on a page that has them. */
  const whereabouts = ([to, id]: Find) => id === 'page' ? ['Page'] : id.startsWith('chapter:') ? [PAGES[to].title] : [PAGES[to].title, ...(CHAPTERS[to] ? [chapterFor(to, id)] : [])]
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (finds.length) pick = (pick + (e.key === 'ArrowDown' ? 1 : finds.length - 1)) % finds.length
      tick().then(() => document.getElementById('find-' + pick)?.scrollIntoView({ block: 'nearest' }))
    } else if (e.key === 'Enter' && chosen) open(chosen, true)
  }
  /** Escape in a control goes back to the field. In the field it clears the search. */
  function back(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || (e.target as Element).matches?.('option,select:open')) return
    e.preventDefault(); e.stopPropagation()
    field?.focus()
  }
  function leave(e: FocusEvent) {
    // A drop-down in a result takes the focus into its own list for a moment.
    if (!host?.contains(e.relatedTarget as Node)) query = ''
  }
</script>

{#snippet control(quick: Quick, id: string, label: string)}
  {#if quick.kind === 'switch'}
    <Switch {label} checked={!!s.prefs[id as keyof Prefs]} onchange={v => s.change({ [id]: v })}/>
  {:else if quick.kind === 'range'}
    {@const raw = s.prefs[id as keyof Prefs] as number}
    {@const shown = quick.share ? percent(raw) : raw}
    {@const format = (v: number) => !v && quick.zero || v + (quick.unit ?? '')}
    <Slider {label} value={shown} min={quick.min} max={quick.max} step={quick.step ?? 1} width={112} {format} onchange={v => s.change({ [id]: quick.share ? v / 100 : v })}/>
    <output aria-hidden="true">{format(shown)}</output>
  {:else}
    {@const value = quick.get?.(s.prefs) ?? String(s.prefs[id as keyof Prefs])}
    {@const set = (v: string) => s.change(quick.set?.(v) ?? { [id]: v })}
    {#if quick.items.length < 3 && quick.items.every(i => i[1].length < 12)}<Segmented {label} {value} options={options(quick.items)} onchange={set}/>
    {:else}<Select {label} {value} options={options(quick.items)} onchange={set}/>{/if}
  {/if}
{/snippet}

<div class="filter" class:searching={!!asked} role="search" bind:this={host} onfocusout={leave}>
  <Icon name="search" size={16}/>
  <input bind:this={field} type="search" role="combobox" aria-haspopup="grid" aria-expanded={!!asked} aria-controls="finds" aria-autocomplete="list" aria-keyshortcuts="Control+F"
    aria-activedescendant={finds.length ? 'find-' + pick : undefined} placeholder="Search settings" aria-label="Search settings" bind:value={query} onkeydown={key}/>
  {#if !query && s.prefs.show_shortcut_hints}<kbd aria-hidden="true">Ctrl F</kbd>{:else if query}<button class="clear" tabindex="-1" aria-label="Clear search" onclick={() => { query = ''; field?.focus() }}><Icon name="close" size={12}/></button>{/if}
  {#if asked}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="finds" onkeydown={back}>
      <div id="finds" role="grid" aria-label="Matching settings">
        {#each finds as find, i (find[0] + find[1] + find[2])}
          {@const [before, hit, after] = mark(find[2])}
          {@const [on, part] = whereabouts(find)}
          {@const quick = quickFor(find[1], s.prefs, s.snapshot)}
          <div class="find" class:picked={i === pick} role="row" tabindex="-1" onpointermove={() => pick = i}>
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div class="open" role="gridcell" tabindex="-1" id={'find-' + i} aria-selected={i === pick} onpointerdown={e => e.preventDefault()} onclick={() => open(find, false)}>
              <SettingIcon name={PAGES[find[0]].icon} size={24}/>
              <span class="what"><span>{before}<mark>{hit}</mark>{after}</span><small>{on}{#if part}<Icon name="right" size={10}/>{part}{/if}</small></span>
            </div>
            {#if quick}<div class="quick" role="gridcell" tabindex="-1" inert={i !== pick}>{@render control(quick, find[1], find[2])}</div>{/if}
          </div>
        {:else}<div class="none" role="row"><div role="gridcell">No setting matches “{asked}”<small>Try one word, or the name of a page.</small></div></div>{/each}
      </div>
      {#if finds.length}<div class="keys" aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd>Move<kbd>↵</kbd>Open{#if chosenQuick}<kbd>Tab</kbd>Change it here{/if}<kbd>Esc</kbd>Clear</div>{/if}
    </div>
    <p class="heard" role="status">{finds.length ? finds.length + (finds.length === 1 ? ' setting' : ' settings') + (chosenQuick ? '. Press Tab to change the selected setting here.' : '') : 'No setting matches'}</p>
  {/if}
</div>

<style>
  .finds {position:absolute;top:calc(100% + 6px);left:-1px;width:min(560px,calc(100cqw - 24px));padding:var(--menu-pad,5px);color:var(--text);background:var(--bg-menu);
    border:1px solid var(--border-control);border-radius:var(--r-card);box-shadow:var(--menu-light);transform-origin:16px 0;animation:drop var(--dur-panel) var(--ease-out)}
  #finds {max-height:calc(var(--vh,1vh) * 100 - 160px);overflow:auto}
  .find {display:flex;align-items:center;gap:12px;min-height:48px;padding-right:12px;border-radius:calc(var(--r-card) - var(--menu-pad,5px));outline:none}
  .find.picked {background:var(--rail-row-active)}
  .open {display:flex;flex:1;min-width:0;align-items:center;gap:12px;align-self:stretch;padding:4px 0 4px 10px;cursor:pointer;outline:none}
  .what {display:grid;min-width:0;font-size:13px;line-height:18px;font-weight:500}
  .what>span {white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .what small {display:flex;align-items:center;gap:4px;margin:0;font-size:12px;line-height:16px;font-weight:450;color:var(--text-3);white-space:nowrap}
  .picked .what small {color:var(--text-2)}
  mark {background:none;color:var(--live-2);font-weight:640}
  .quick {display:flex;align-items:center;gap:8px;flex:none;outline:none}
  .quick output {min-width:40px;font-size:12px}
  .none {padding:12px;color:var(--text);font-size:13px;overflow-wrap:anywhere}
  .keys {display:flex;align-items:center;gap:5px;margin:var(--menu-pad,5px) calc(-1 * var(--menu-pad,5px)) calc(-1 * var(--menu-pad,5px));padding:8px 12px;border-top:1px solid var(--border-subtle);font-size:12px;color:var(--text-3)}
  .keys kbd {min-width:20px;text-align:center;padding:1px 5px;font-size:11px;color:var(--text-2)}
  .keys kbd:not(:first-child):not(kbd + kbd) {margin-left:10px}
  .heard {position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);margin:0}
  @container page (max-width:560px) {.quick:has(:global(.seg),:global(.slider)) {display:none} .keys {display:none}}
  @media(forced-colors:active) {.find.picked {outline:2px solid Highlight;outline-offset:-2px}}
</style>
