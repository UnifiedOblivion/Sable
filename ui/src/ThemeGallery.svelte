<script lang="ts">
  /** The themes: whole looks, six colour themes, and the looks saved here. Resting on one stands it
   *  beside the desktop above, and nothing changes until it is chosen. */
  import { tick } from 'svelte'
  import Vista from './Vista.svelte'
  import Icon from './Icon.svelte'
  import Empty from './Empty.svelte'
  import Notice from './Notice.svelte'
  import Segmented from './Segmented.svelte'
  import { ramp, hex } from './accent'
  import { THEMES, capture, freeName, patchOf, printOf, sceneFor, share, themeOf, unshare, wear, worn, type Theme } from './themes'
  import { settings } from './settings'
  import { THEMES_MOST, copyText, tempo, type Prefs, type SavedTheme } from './shell'
  let { trial = $bindable(null) }: { trial?: number | null } = $props()
  const s = settings()
  const prefs = $derived(s.prefs)
  const live = $derived(ramp(prefs.accent).live)
  const current = $derived(prefs.surface_overrides && !Object.values(prefs.looks).every(l => l.inherit) ? undefined : themeOf(prefs, live))
  const light = $derived(prefs.settings_theme === 'Light')
  type Kind = 'All' | Prefs['interface_style']
  let kind = $state<Kind>('All')
  const kinds: Kind[] = ['All', 'Sable', 'Dither', 'Focus']
  const looks = $derived(THEMES.filter(t => t.look && (kind === 'All' || t.set.interface_style === kind))), colours = THEMES.filter(t => !t.look)
  const speed = $derived(tempo[prefs.animation_speed])
  // A look is shown in its own style. A colour theme takes the style in use.
  const drawn = (t: Theme) => t.look
    ? { as: t.set.interface_style!, pattern: t.set.print_pattern ?? 'Dots' as const, strength: t.set.dither_strength ?? 1, paper: t.set.settings_theme === 'Light' }
    : { as: prefs.interface_style, pattern: prefs.print_pattern, strength: prefs.increase_contrast ? 0 : prefs.dither_strength, paper: light }

  // A pointer on its way across the cards tries none of them. Once one is up, its neighbour follows sooner.
  let wait = 0
  function attempt(tone: number | null, at = trial === null ? 170 : 70) {
    clearTimeout(wait)
    if (tone === null || at === 0) trial = tone
    else wait = window.setTimeout(() => trial = tone, at)
  }
  function choose(t: Theme) {
    clearTimeout(wait)
    s.change(patchOf(t, prefs))
    s.say(t.name + ' applied')
    trial = null
  }
  /** One stop for Tab, and the arrows walk the cards the way they are laid out. */
  function walk(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const all = Array.from((e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('.look')), at = all.indexOf(e.target as HTMLButtonElement)
    if (at < 0) return
    const cols = all.filter(b => b.offsetTop === all[0].offsetTop).length
    const to = ({ ArrowRight: at + 1, ArrowLeft: at - 1, ArrowDown: at + cols, ArrowUp: at - cols, Home: 0, End: all.length - 1 } as Record<string, number>)[e.key]
    if (to === undefined) return
    e.preventDefault()
    all[to]?.focus()
  }
  let held = $state<Record<string, string>>({})
  const stop = (list: Theme[], group: string) => list.find(t => t.name === held[group]) ?? list.find(t => t === current) ?? list[0]

  let naming = $state<string | null>(null), importing = $state<string | null>(null), notice = $state(''), failed = $state(false), renaming = $state<string | null>(null)
  let clear = 0
  function say(text: string, bad = false) { notice = text; failed = bad; clearTimeout(clear); clear = window.setTimeout(() => notice = '', bad ? 8000 : 3600) }
  $effect(() => () => { clearTimeout(clear); clearTimeout(wait) })
  const saved = $derived(prefs.saved_themes ?? [])
  const full = $derived(saved.length >= THEMES_MOST)
  function save() {
    const name = freeName(naming ?? '', saved)
    s.change({ saved_themes: [...saved, capture(prefs, name)] })
    naming = null
    say(`Saved “${name}”.`)
  }
  function bring() {
    const look = unshare(importing ?? '')
    if (!look) return say('That is not a Sable look. Copy the whole line and try again.', true)
    const name = freeName(look.name, saved)
    s.change({ saved_themes: [...saved, { ...look, name }], ...wear(look) })
    importing = null
    say(`Added and applied “${name}”.`)
  }
  function copy(t: SavedTheme) {
    if (copyText(share(t))) say(`Copied “${t.name}”. Paste it anywhere to share it.`)
    else { importing = share(t); say('Copy the line above.', true) }
  }
  /** Do one thing from a look's menu, and close it. */
  const act = (e: MouseEvent, run: () => void) => { (e.currentTarget as HTMLElement).closest<HTMLElement>('[popover]')?.hidePopover(); run() }
  async function drop(t: SavedTheme) {
    s.change({ saved_themes: saved.filter(x => x.name !== t.name) })
    say(`Deleted “${t.name}”.`)
    // The button that had the keyboard is gone with its card.
    await tick()
    document.querySelector<HTMLElement>('.kept .wear, .mine-tools button:enabled')?.focus({ preventScroll: true })
  }
  function rename(t: SavedTheme, to: string) {
    // Escape has already closed the field, and leaving it saves nothing.
    if (renaming !== t.name) return
    renaming = null
    if (!to.trim() || to.trim() === t.name) return
    const name = freeName(to, saved.filter(x => x !== t))
    s.change({ saved_themes: saved.map(x => x.name === t.name ? { ...x, name } : x) })
  }
  const focus = (node: HTMLInputElement) => { node.focus(); node.select() }
  /** The Dock of a small desktop, in the material and the corners of its look. */
  function plank(material: string, corners: string) {
    const m = s.snapshot.materials.find(m => m.id === material), colour = (n: number) => `rgb(${n >> 16 & 255} ${n >> 8 & 255} ${n & 255} / ${m?.glass ? .66 : 1})`
    return `--face:linear-gradient(${colour(m?.top ?? 0x121214)},${colour(m?.bottom ?? 0x060608)});--rim:${m?.light ? '#ffffffd9' : '#ffffff3d'};--round:${({ Subtle: 16, Capsule: 50 } as Record<string, number>)[corners] ?? 32}%`
  }
</script>

{#snippet mini(material: string, corners: string, tiles: string[])}
  <i class="cap"></i>
  <i class="dock" style={plank(material, corners)}>{#each tiles as c}<b style:background={c}></b>{/each}</i>
{/snippet}
{#snippet card(t: Theme, first: boolean, group: string)}
  <button class="look" data-theme={t.name} aria-pressed={current === t} aria-label={t.look ? `${t.name}, ${t.set.interface_style}. ${t.note}` : `${t.name}. ${t.note}`} tabindex={first ? 0 : -1}
    onpointerenter={() => attempt(t.tone)} onpointerleave={() => attempt(null)} onfocus={() => { held[group] = t.name; attempt(t.tone) }} onblur={() => attempt(null)} onclick={() => choose(t)}>
    <span class="view"><Vista tone={t.tone} {...drawn(t)} calm={s.still || prefs.balanced_motion} lit={trial === t.tone} {speed}/>{@render mini(String(t.set.material), t.set.corner_style ?? prefs.corner_style, [t.violet, t.light, t.hot, t.deep])}
      {#if t.look}<em>{t.set.interface_style}</em>{/if}{#if current === t}<span class="tick"><Icon name="check" size={13}/></span>{/if}</span>
    <span class="name"><b>{t.name}</b>{#if t.look}<small>{t.note}</small>{/if}</span>
  </button>
{/snippet}

<h2 class="head">Looks<span>A look sets the style, glass, print, corners and color together. Rest on one to compare it</span></h2>
<div class="sift"><Segmented label="Show looks in" value={kind} options={kinds.map(value => ({ value, label: value === 'All' ? 'All styles' : value }))} onchange={v => kind = v}/></div>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="gallery big" id="s-presets" class:found={s.found === 'presets'} role="group" aria-label="Looks" onkeydown={walk}>
  {#each looks as t (t.name)}{@render card(t, stop(looks, 'looks') === t, 'looks')}{/each}
</div>
<h2>Color themes<span>Material and accent only. Your style stays as it is</span></h2>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="gallery small" role="group" aria-label="Color themes" onkeydown={walk}>
  {#each colours as t (t.name)}{@render card(t, stop(colours, 'colours') === t, 'colours')}{/each}
</div>
<h2>Your looks{#if saved.length}<span class="count">{saved.length} of {THEMES_MOST}</span>{/if}
  <span class="mine-tools">
    <button class="add" aria-expanded={importing !== null} onclick={() => { importing = importing === null ? '' : null; naming = null }}><Icon name="download" size={14}/>Import…</button>
    <button class="add" disabled={full} aria-expanded={naming !== null} onclick={() => { naming = naming === null ? current?.look ? current.name + ' mine' : 'My look' : null; importing = null }}><Icon name="plus" size={14}/>Save this look</button>
  </span>
</h2>
<section class="mine" id="s-saved_themes" class:found={s.found === 'saved_themes'}>
  {#if naming !== null}
    <form class="line" onsubmit={e => { e.preventDefault(); save() }}>
      <input type="text" maxlength="32" aria-label="Name for this look" bind:value={naming} use:focus onkeydown={e => { if (e.key === 'Escape') { e.preventDefault(); naming = null } }}/>
      <button type="button" class="add" onclick={() => naming = null}>Cancel</button><button class="add primary">Save</button>
    </form>
  {/if}
  {#if importing !== null}
    <form class="line" onsubmit={e => { e.preventDefault(); bring() }}>
      <input type="text" spellcheck="false" placeholder="Paste a line that starts with sable-look:" aria-label="A shared look" bind:value={importing} use:focus onkeydown={e => { if (e.key === 'Escape') { e.preventDefault(); importing = null } }}/>
      <button type="button" class="add" onclick={() => importing = null}>Cancel</button><button class="add primary" disabled={!importing.trim() || full}>Add</button>
    </form>
  {/if}
  {#if saved.length}
    <div class="gallery small kept">
      {#each saved as t, i (t.name)}
        {@const on = worn(t, prefs, live)}
        {@const r = ramp(t.accent)}
        <div class="card-like" class:on>
          <button class="wear" aria-pressed={on} aria-label="Apply {t.name}" onclick={() => { s.change(wear(t)); s.say(t.name + ' applied') }}>
            <span class="view"><Vista tone={sceneFor(t.accent, t.interface_style)} as={t.interface_style} pattern={printOf(t)} strength={t.dither_strength} paper={light} calm/>{@render mini(t.material, t.corner_style, [r.live, r.pale, r.live2, r.deep].map(hex))}
              {#if on}<span class="tick"><Icon name="check" size={13}/></span>{/if}</span>
          </button>
          <div class="name">
            {#if renaming === t.name}
              <input type="text" maxlength="32" aria-label="New name" value={t.name} use:focus onblur={e => rename(t, e.currentTarget.value)}
                onkeydown={e => { if (e.key === 'Enter') e.currentTarget.blur(); else if (e.key === 'Escape') { e.preventDefault(); renaming = null } }}/>
            {:else}<b>{t.name}</b>{/if}
            <button class="more" aria-label="More for {t.name}" popovertarget="look-{i}" style:anchor-name="--look-{i}"><Icon name="more" size={15}/></button>
          </div>
          <div class="tools" popover="auto" id="look-{i}" role="group" aria-label={t.name} style:position-anchor="--look-{i}">
            <button onclick={e => act(e, () => copy(t))}><Icon name="copy" size={14}/>Copy to share</button>
            <button onclick={e => act(e, () => renaming = t.name)}><Icon name="pen" size={14}/>Rename</button>
            <button onclick={e => act(e, () => { s.change({ saved_themes: saved.map(x => x.name === t.name ? capture(prefs, t.name) : x) }); say(`“${t.name}” now holds what is on screen.`) })}><Icon name="save" size={14}/>Replace with current look</button>
            <button class="danger" onclick={e => act(e, () => drop(t))}><Icon name="trash" size={14}/>Delete</button>
          </div>
        </div>
      {/each}
    </div>
  {:else if naming === null && importing === null}
    <Empty label="Nothing saved yet" hint="Set up the style, material and color you like, then save them here under a name. A saved look can be copied as one line and sent to anyone with Sable."/>
  {/if}
  <Notice text={notice} tone={failed ? 'bad' : 'good'} inset/>
</section>
{#if prefs.surface_overrides}<p class="aside">Applying a theme pauses the per-surface looks. Your own finishes stay saved.</p>{/if}

<style>
  .sift {margin:0 0 12px}
  .gallery {display:grid;gap:16px 12px}
  .big {grid-template-columns:repeat(3,minmax(0,1fr))}
  /* One left over on the last line takes all of it, as a panorama. */
  .big>.look:last-child:nth-child(3n + 1) {grid-column:1 / -1}
  .small {grid-template-columns:repeat(6,minmax(0,1fr))}
  .look,.wear {position:relative;display:grid;grid-template-columns:minmax(0,1fr);align-content:start;gap:0;padding:0;text-align:left;border-radius:var(--r-card);color:var(--text)}
  :is(.look,.wear):hover:not(:disabled) {background:none}
  :is(.look,.wear):active:not(:disabled) {transform:none}
  :is(.look,.wear):active .view {transform:scale(.985)}
  .view {position:relative;display:block;overflow:hidden;border-radius:var(--r-card);isolation:isolate;
    box-shadow:0 0 0 1px var(--border-control);transition:box-shadow var(--dur-std),transform var(--dur-std) var(--ease-out)}
  .big .view {height:clamp(108px,12cqw,152px)}
  .small .view {height:clamp(64px,6.6cqw,88px)}
  .view::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px #ffffff1f;pointer-events:none}
  button:hover>.view {box-shadow:0 0 0 1px var(--border-strong)}
  [aria-pressed=true]>.view,[aria-pressed=true]:hover>.view {box-shadow:0 0 0 2px var(--row-ground,var(--bg-canvas)),0 0 0 4px var(--selection)}
  :is(.look,.wear):focus-visible {outline:none}
  :is(.look,.wear):focus-visible .view {outline:2px solid var(--focus-ring);outline-offset:4px}
  .name {display:grid;gap:0;padding:8px 2px 0;min-width:0}
  .name b {font-size:13px;line-height:18px;font-weight:590;letter-spacing:-.012em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .small .name b {font-size:12.5px;font-weight:530}
  .name small {margin:0;line-height:16px;color:var(--text-3)}
  [aria-pressed=true] .name b {color:var(--live-2)}
  em {position:absolute;right:8px;top:8px;padding:2px 8px;border-radius:var(--c-xs);font:560 11px/16px var(--face-ui);color:#fff;background:#0b0b0fc7;box-shadow:inset 0 0 0 1px #ffffff2e}
  .tick {position:absolute;left:8px;top:8px;display:grid;place-items:center;width:20px;height:20px;border-radius:50%;background:var(--action);color:var(--action-ink);box-shadow:0 0 0 1.5px #fff,0 2px 5px #0006;animation:tick var(--dur-panel) var(--ease-tactile)}
  /* A desktop in miniature: the Notch at the top edge, and the Dock in the look's own material and
     corners with a tile for each of its colours. */
  .cap {position:absolute;top:0;left:50%;width:min(18%,48px);height:8%;translate:-50% 0;background:#040405;border-radius:0 0 5px 5px;box-shadow:0 0 0 .5px #ffffff24}
  .dock {position:absolute;left:50%;bottom:8%;translate:-50% 0;display:flex;align-items:center;gap:7%;padding:0 min(4%,11px);width:min(36%,96px);aspect-ratio:4.4;border-radius:calc(var(--round) * .4) / var(--round);background:var(--face);box-shadow:inset 0 .5px 0 var(--rim),0 0 0 .5px var(--rim),0 5px 10px -4px #000a}
  .dock b {flex:1;aspect-ratio:1;border-radius:calc(var(--round) * .9);box-shadow:inset 0 .5px 0 #ffffff66}

  h2 .count {margin:0 auto 0 0;padding-left:8px}
  h2 .mine-tools {display:flex;gap:8px;margin-left:auto;padding:0;color:var(--text)}
  .mine {overflow:visible}
  .line {display:flex;gap:8px;padding:12px 16px;border-bottom:1px solid var(--border-subtle)}
  .line input,.name input {flex:1;min-width:0;height:32px;padding:0 12px;color:var(--text);background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--c-md);user-select:text}
  .name input {height:24px;padding:0 6px;font-size:12px}
  .kept {grid-template-columns:repeat(4,minmax(0,1fr));padding:16px}
  .kept .view {height:84px}
  .card-like {position:relative;min-width:0}
  .card-like .name {display:flex;align-items:center;gap:8px;padding-top:6px}
  .card-like .name b {flex:1}
  .more {flex:none;width:24px;height:24px;color:var(--text-2)}
  .tools {position:fixed;inset:anchor(bottom) anchor(right) auto auto;margin:4px 0 0;color:var(--text);position-try-fallbacks:flip-block;width:max-content;padding:var(--menu-pad,4px);border-radius:var(--r-card);background:var(--bg-menu);border:1px solid var(--border-control);box-shadow:var(--menu-light);animation:drop var(--dur-panel) var(--ease-out)}
  .tools button {display:flex;width:100%;justify-content:flex-start;gap:8px;padding:0 12px 0 8px;height:32px;font-size:13px;border-radius:calc(var(--r-card) - var(--menu-pad,4px))}
  .tools .danger {color:var(--danger)}
  .aside {margin:12px 2px 0;font-size:12px;color:var(--text-3)}
  @media(max-width:985px) {.small {grid-template-columns:repeat(3,minmax(0,1fr))} .big {grid-template-columns:repeat(2,minmax(0,1fr))} .big>.look:last-child:nth-child(3n + 1) {grid-column:auto} .big>.look:last-child:nth-child(2n + 1) {grid-column:1 / -1} .kept {grid-template-columns:repeat(3,minmax(0,1fr))}}
  @media(max-width:640px) {.kept {grid-template-columns:repeat(2,minmax(0,1fr))} h2.head {flex-wrap:wrap} h2.head span {padding:0;flex-basis:100%;text-align:left}}
  @media(forced-colors:active) {[aria-pressed=true]>.view {outline:3px solid Highlight}}
</style>
