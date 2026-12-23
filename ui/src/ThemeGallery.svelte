<script lang="ts">
  /** The themes: six whole looks, six colour themes, and the looks saved here. Pointing at one
   *  tries it on the desktop above. */
  import Vista from './Vista.svelte'
  import Icon from './Icon.svelte'
  import { ramp, hex } from './accent'
  import { THEMES, capture, freeName, patchOf, printOf, sceneFor, share, themeOf, unshare, wear, worn, type Theme } from './themes'
  import { percent, settings } from './settings'
  import { THEMES_MOST, copyText, tempo, type SavedTheme } from './shell'
  let { trial = $bindable(null) }: { trial?: number | null } = $props()
  const s = settings()
  const prefs = $derived(s.prefs)
  const live = $derived(ramp(prefs.accent).live)
  const current = $derived(prefs.surface_overrides && !Object.values(prefs.looks).every(l => l.inherit) ? undefined : themeOf(prefs, live))
  const light = $derived(prefs.settings_theme === 'Light')
  const looks = THEMES.filter(t => t.look), colours = THEMES.filter(t => !t.look)
  const speed = $derived(tempo[prefs.animation_speed])
  // A look is shown in its own style. A colour theme takes the style in use.
  const drawn = (t: Theme) => t.look
    ? { as: t.set.interface_style!, pattern: t.set.print_pattern ?? 'Dots' as const, strength: t.set.dither_strength ?? 1, paper: t.set.settings_theme === 'Light' }
    : { as: prefs.interface_style, pattern: prefs.print_pattern, strength: prefs.increase_contrast ? 0 : prefs.dither_strength, paper: light }

  let naming = $state<string | null>(null), importing = $state<string | null>(null), notice = $state(''), renaming = $state<string | null>(null)
  let clear = 0
  function say(text: string) { notice = text; clearTimeout(clear); clear = window.setTimeout(() => notice = '', 3600) }
  $effect(() => () => clearTimeout(clear))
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
    if (!look) return say('That is not a Sable look. Copy the whole line and try again.')
    const name = freeName(look.name, saved)
    s.change({ saved_themes: [...saved, { ...look, name }], ...wear(look) })
    importing = null
    say(`Added and applied “${name}”.`)
  }
  function copy(t: SavedTheme) {
    if (copyText(share(t))) say(`Copied “${t.name}”. Paste it anywhere to share it.`)
    else { importing = share(t); say('Copy the line above.') }
  }
  /** Do one thing from a look's menu, and close it. */
  const act = (e: MouseEvent, run: () => void) => { (e.currentTarget as HTMLElement).closest<HTMLElement>('[popover]')?.hidePopover(); run() }
  function rename(t: SavedTheme, to: string) {
    // Escape has already closed the field, and leaving it saves nothing.
    if (renaming !== t.name) return
    renaming = null
    if (!to.trim() || to.trim() === t.name) return
    const name = freeName(to, saved.filter(x => x !== t))
    s.change({ saved_themes: saved.map(x => x.name === t.name ? { ...x, name } : x) })
  }
  const focus = (node: HTMLInputElement) => { node.focus(); node.select() }
</script>

{#snippet mini(material: string, colour: string)}
  {@const pale = material === 'LightLiquidGlass'}
  <i class="cap"></i>
  <i class="dock" class:pale class:clear={material.includes('Glass')} style:--dot={colour}><b></b><b></b><b></b><b></b></i>
{/snippet}

<h2>Looks<span>Each sets the style, glass, print, corners and color together</span></h2>
<div class="gallery big" id="s-presets" class:found={s.found === 'presets'}>
  {#each looks as t}
    <button aria-pressed={current === t} onpointerenter={() => trial = t.tone} onpointerleave={() => trial = null} onfocus={() => trial = t.tone} onblur={() => trial = null}
      onclick={() => { s.change(patchOf(t, prefs)); trial = null }}>
      <span class="view"><Vista tone={t.tone} {...drawn(t)} calm={s.still || prefs.balanced_motion} lit={trial === t.tone} {speed}/>{@render mini(String(t.set.material), t.violet)}</span>
      <span class="name"><b>{t.name}</b><small>{t.note}</small></span>
      <em>{t.set.interface_style}</em>{#if current === t}<span class="tick"><Icon name="check" size={13}/></span>{/if}
    </button>
  {/each}
</div>
<h2>Color themes<span>Material and accent only. Your style stays as it is</span></h2>
<div class="gallery small">
  {#each colours as t}
    <button data-theme={t.name} aria-pressed={current === t} onpointerenter={() => trial = t.tone} onpointerleave={() => trial = null} onfocus={() => trial = t.tone} onblur={() => trial = null}
      onclick={() => { s.change(patchOf(t, prefs)); trial = null }}>
      <span class="view"><Vista tone={t.tone} {...drawn(t)} calm={s.still || prefs.balanced_motion} lit={trial === t.tone} {speed}/>{@render mini(String(t.set.material), t.violet)}</span>
      <span class="name"><b>{t.name}</b></span>
      {#if current === t}<span class="tick"><Icon name="check" size={13}/></span>{/if}
    </button>
  {/each}
</div>
<h2>Your looks{#if saved.length}<span class="count">{saved.length} of {THEMES_MOST}</span>{/if}
  <button class="add" aria-expanded={importing !== null} onclick={() => { importing = importing === null ? '' : null; naming = null }}><Icon name="download" size={14}/>Import…</button>
  <button class="add" disabled={full} onclick={() => { naming = naming === null ? current?.look ? current.name + ' mine' : 'My look' : null; importing = null }}><Icon name="plus" size={14}/>Save this look</button>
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
        <div class="card-like" class:on>
          <button class="wear" aria-pressed={on} aria-label="Apply {t.name}" onclick={() => s.change(wear(t))}>
            <span class="view"><Vista tone={sceneFor(t.accent, t.interface_style)} as={t.interface_style} pattern={printOf(t)} strength={t.dither_strength} paper={light} calm/>{@render mini(t.material, hex(ramp(t.accent).live))}</span>
            {#if on}<span class="tick"><Icon name="check" size={13}/></span>{/if}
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
            <button class="danger" onclick={e => act(e, () => { s.change({ saved_themes: saved.filter(x => x.name !== t.name) }); say(`Deleted “${t.name}”.`) })}><Icon name="trash" size={14}/>Delete</button>
          </div>
        </div>
      {/each}
    </div>
  {:else if naming === null && importing === null}
    <div class="row blank"><div>Nothing saved yet<small>Set up the style, material and color you like, then save them here under a name. A saved look can be copied as one line and sent to anyone with Sable.</small></div></div>
  {/if}
  <p class="notice" role="status">{notice}</p>
</section>
{#if prefs.surface_overrides}<p class="aside">Applying a theme pauses the per-surface looks. Your own finishes stay saved.</p>{/if}

<style>
  .gallery {display:grid;gap:12px}
  .big {grid-template-columns:repeat(3,minmax(0,1fr))}
  .small {grid-template-columns:repeat(6,minmax(0,1fr));gap:9px}
  .gallery>button,.wear {position:relative;display:grid;grid-template-columns:minmax(0,1fr);align-content:start;gap:0;padding:0;text-align:left;border-radius:var(--r-card);color:var(--text)}
  .gallery>button:hover:not(:disabled),.wear:hover:not(:disabled) {background:none}
  .gallery>button:active:not(:disabled) {transform:scale(.985)}
  .view {position:relative;display:block;overflow:hidden;border-radius:var(--r-card);isolation:isolate;
    box-shadow:0 0 0 1px var(--border-control);transition:box-shadow var(--dur-std),transform var(--dur-panel) var(--ease-out)}
  .big .view {height:clamp(104px,11.5vw,146px)}
  .small .view {height:clamp(62px,6.6vw,88px)}
  .view::after {content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 1px 0 #ffffff2b,inset 0 0 0 .5px #ffffff24;pointer-events:none}
  button:hover>.view {box-shadow:0 0 0 1px var(--border-strong),0 12px 24px -14px #000}
  [aria-pressed=true]>.view {box-shadow:0 0 0 2px var(--bg-canvas),0 0 0 4px var(--selection)}
  .name {display:flex;align-items:center;gap:0 8px;flex-wrap:wrap;padding:9px 3px 0;min-width:0}
  .name b {font-size:13px;font-weight:590;letter-spacing:-.012em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .small .name b {font-size:12px;font-weight:530}
  .name small {flex-basis:100%;margin:0;color:var(--text-3)}
  [aria-pressed=true] .name b {color:var(--live-2)}
  em {position:absolute;right:9px;top:9px;padding:2px 7px;border-radius:var(--c-xs);font:560 10.5px/15px var(--face-ui);color:#fff;background:#0b0b0fa8;box-shadow:inset 0 0 0 .5px #ffffff40}
  .tick {position:absolute;left:8px;top:8px;display:grid;place-items:center;width:20px;height:20px;border-radius:50%;background:var(--action);color:var(--action-ink);box-shadow:0 0 0 1.5px #fff,0 2px 5px #0006;animation:tick var(--dur-panel) var(--ease-tactile)}
  .small .tick {width:18px;height:18px;left:6px;top:6px}
  /* A desktop in miniature: the Notch at the top edge and the Dock in the theme's own material. */
  .cap {position:absolute;top:0;left:50%;width:17%;height:7%;translate:-50% 0;background:#040405;border-radius:0 0 5px 5px;box-shadow:0 0 0 .5px #ffffff24}
  .dock {position:absolute;left:50%;bottom:8%;translate:-50% 0;display:flex;align-items:center;gap:7%;padding:0 5%;width:38%;height:15%;border-radius:6px;background:#08080a;box-shadow:inset 0 .5px 0 #ffffff5c,0 0 0 .5px #ffffff2e,0 4px 9px -3px #0009}
  .clear {background:#101016a6}
  .pale {background:#f7f7fbd1;box-shadow:inset 0 .5px 0 #fff,0 0 0 .5px #ffffffb0,0 4px 9px -3px #0006}
  .dock b {flex:1;aspect-ratio:1;border-radius:26%;background:var(--dot);opacity:.9}
  .dock b:nth-child(2n) {opacity:.5}

  h2 .count {margin:0 auto 0 0;padding-left:8px}
  h2 .add:first-of-type {margin-left:auto}
  h2 .count+.add {margin-left:0}
  .mine {overflow:visible}
  .line {display:flex;gap:8px;padding:12px 14px;border-bottom:1px solid var(--border-subtle)}
  .line input,.name input {flex:1;min-width:0;height:32px;padding:0 11px;color:var(--text);background:var(--bg-well);border:1px solid var(--border-control);border-radius:var(--c-md);user-select:text}
  .name input {height:24px;padding:0 6px;font-size:12px}
  .kept {grid-template-columns:repeat(4,minmax(0,1fr));padding:14px}
  .kept .view {height:84px}
  .card-like {position:relative;min-width:0}
  .card-like .name {flex-wrap:nowrap;padding-top:6px}
  .card-like .name b {flex:1}
  .more {flex:none;width:24px;height:24px;color:var(--text-2)}
  .tools {position:fixed;inset:anchor(bottom) anchor(right) auto auto;margin:5px 0 0;color:var(--text);position-try-fallbacks:flip-block;width:max-content;padding:5px;border-radius:var(--r-card);background:var(--bg-menu);border:1px solid var(--border-control);box-shadow:var(--shadow-menu);animation:drop var(--dur-panel) var(--ease-out)}
  .tools button {display:flex;width:100%;justify-content:flex-start;gap:9px;padding:0 12px 0 9px;height:30px;font-size:12.5px;border-radius:var(--c-sm)}
  .tools .danger {color:var(--danger)}
  .blank small {max-width:64ch}
  .notice {margin:0;padding:0 16px;font-size:12px;color:var(--live-2)}
  .notice:not(:empty) {padding-block:9px;border-top:1px solid var(--border-subtle)}
  .aside {margin:10px 2px 0;font-size:12px;color:var(--text-3)}
  @media(max-width:985px) {.small {grid-template-columns:repeat(3,minmax(0,1fr))} .big {grid-template-columns:repeat(2,minmax(0,1fr))} .kept {grid-template-columns:repeat(3,minmax(0,1fr))}}
  @media(forced-colors:active) {[aria-pressed=true]>.view {outline:3px solid Highlight}}
</style>
