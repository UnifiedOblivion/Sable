<script lang="ts" module>
  /** The windows of the example, the one in use first: the size of each, whether it is on the second
   *  display, whether it is minimized, and which app it is of. Two apps have two, apart from each other. */
  const WINDOWS = [[1600, 1000, 0, 0, 0], [1280, 900, 0, 0, 1], [1000, 1000, 1, 0, 2], [1600, 1000, 0, 1, 0], [1720, 860, 1, 0, 3], [1280, 900, 0, 0, 1]]
  const APPS = 4
  /** How long the choice stays on a window. */
  const STAY = 1100
  /** As much of the keys as the foot has room for: `KEYS` in `switcher/face.rs`. */
  const KEYS = ['Release Alt to switch · Space to find · Arrows to move · Esc to cancel',
    'Release Alt to switch · Space to find · Esc cancels', 'Release Alt to switch · Esc cancels']
  const SAYS = { Grid: 'Show window thumbnails in rows.', Strip: 'Keep every window in one horizontal row.', List: 'Show app icons and full titles in a vertical list.' }
  let ruler: CanvasRenderingContext2D | null | undefined
  function measure(text: string, size: number) {
    ruler ??= document.createElement('canvas').getContext('2d')
    if (!ruler) return Infinity
    ruler.font = `450 ${size}px "Geist Variable", "Segoe UI", sans-serif`
    return ruler.measureText(text).width
  }
</script>
<script lang="ts">
  /** The window switcher as Alt+Tab opens it, laid out and drawn as the shell does it (`switching.ts`
   *  and `crates/host/src/switcher/face.rs`), with sample windows of the user's own apps. It opens after
   *  the delay that is set, the choice steps through it as Tab does, and a pointer chooses as it does
   *  on the desktop. The stage is a display seen from as far away as the largest size needs, so a
   *  smaller size is seen to be smaller. */
  import Icon from './Icon.svelte'
  import Sheet from './Sheet.svelte'
  import { contrast, hex, over as mix, ramp } from './accent'
  import { restOf } from './rest'
  import { cornerRadius, type Snapshot, type sheet } from './shell'
  import { FOOT, HEAD, INSET, MAT, SIDE, emblem, layoutOf, thumb } from './switching'
  let { snapshot, icons, look, width, height, calm = false }: {
    snapshot: Snapshot; icons: Record<string, string>; look: ReturnType<typeof sheet>
    /** The room there is for it on the stage. */
    width: number; height: number
    calm?: boolean
  } = $props()
  const prefs = $derived(snapshot.preferences)
  const layout = $derived(prefs.switcher_layout), size = $derived(prefs.switcher_size), wait = $derived(prefs.switcher_delay_ms)
  const hidden = $derived(prefs.switcher_private || prefs.preview_private)
  // `Palette::for_preferences`: a desktop that keeps out of Focus is drawn as in Sable.
  const style = $derived(prefs.interface_style === 'Focus' && !prefs.focus_desktop ? 'Sable' : prefs.interface_style)

  // ---- The windows ----
  // Apps that run come first. With none on the Dock a window has no name but its number.
  const apps = $derived(snapshot.dock_pins.filter(p => !p.kind || p.kind === 'App').sort((a, b) => +!!b.windows - +!!a.windows).slice(0, APPS))
  /** A window of no known app is not put together with any other. */
  const appOf = (i: number) => apps.length ? WINDOWS[i][4] % apps.length : i
  let order = $state(WINDOWS.map((_, i) => i))
  const several = $derived(snapshot.displays.length > 1), grouped = $derived(prefs.switcher_grouped)
  // Apps, and the windows of each, keep the order they were used in: `start` in `switcher.rs`.
  const shown = $derived.by(() => {
    const seen = order.filter(i => (prefs.switcher_minimized || !WINDOWS[i][3]) && (prefs.switcher_scope === 'All' || !several || !WINDOWS[i][2]))
    const place = (i: number) => seen.findIndex(other => appOf(other) === appOf(i))
    return grouped ? [...seen].sort((a, b) => place(a) - place(b)) : seen
  })

  // ---- Where they stand ----
  /** How far away the display is: as near as it can be with the largest cards at the size they ask for. */
  const k = $derived.by(() => {
    const asks = layout === 'List' ? 680 : hidden ? 164 : layout === 'Strip' ? 290 : 326
    for (let k = 1; k > (layout === 'Grid' ? .22 : .36); k -= .01) {
      const { slots, kind, columns } = layoutOf(WINDOWS.length, [width / k, height / k], { layout, size: 'Large', hidden })
      // A low stage has room for one row before it has room for two. A display has both.
      const grid = layout !== 'Grid' || kind !== 'card' || columns < WINDOWS.length
      if (grid && slots.length === WINDOWS.length && slots[0].w >= asks) return k
    }
    // A row too long to be read from there turns its pages, as it does on a small display.
    return .5
  })
  const plan = $derived(layoutOf(shown.length, [width / k, height / k], { layout, size, hidden }))
  const slot = $derived(plan.slots[0]), page = $derived(plan.slots.length)
  const outline = $derived.by(() => {
    const { w, h } = plan, r = 18, a = `a${r} ${r} 0 0 1`
    return `M${r} 0h${w - 2 * r}${a} ${r} ${r}v${h - 2 * r}${a} ${-r} ${r}h${2 * r - w}${a} ${-r} ${-r}v${2 * r - h}${a} ${r} ${-r}Z`
  })
  /** A window keeps its own shape inside the box of its picture. */
  function shape(w: number, h: number) {
    const bw = slot.w - 2 * SIDE, bh = slot.h - HEAD - SIDE, k = Math.min(bw / w, bh / h)
    return `width:${w * k}px;height:${h * k}px`
  }

  // ---- What it does ----
  // Alt+Tab begins on the window that was used before this one. With the windows of an app together it
  // begins on the next app, where there is one.
  const start = $derived(grouped ? Math.max(1, shown.findIndex(i => appOf(i) !== appOf(shown[0]))) : 1)
  let at = $state(1), up = $state(false), over = $state(false), gesture = $state(0)
  const chosen = $derived(Math.min(at, shown.length - 1)), first = $derived(Math.floor(chosen / page) * page)
  const rest = restOf()
  $effect(() => {
    void gesture
    at = start
    if (calm) { up = true; return }
    up = false
    const timer = setTimeout(() => up = true, wait)
    return () => clearTimeout(timer)
  })
  $effect(() => {
    if (!up || calm || over || rest.on) return
    const timer = setInterval(() => at = (chosen + 1) % shown.length, STAY)
    return () => clearInterval(timer)
  })
  const under = (e: PointerEvent) => (e.target as Element).closest<HTMLElement>('[data-window]')?.dataset.window
  function point(e: PointerEvent) {
    over = true
    const id = under(e)
    if (id) at = shown.indexOf(+id)
  }
  /** The window that was pressed is the one in use when the switcher opens again. */
  function press(e: PointerEvent) {
    const id = under(e)
    if (!id) return
    order = [+id, ...order.filter(i => i !== +id)]
    gesture++
  }

  // ---- How it looks ----
  /** The panel has no blur of its own behind it, so a glass is drawn thick: `window_preview::thick`. */
  const thick = $derived(look.glass ? { ...look, style: `${look.style};--alpha:${Math.max(look.alpha, .92)}` } : look)
  const accent = $derived(ramp(prefs.accent).live)
  /** `edge` in the shell: the accent, moved toward ink until it can be seen on the sheet. */
  const edge = $derived.by(() => {
    const toward = look.light ? 0x0a0a0d : 0xffffff, ground = mix(toward, look.material.top, .16)
    for (let i = look.light ? 0 : 2; i <= 10; i++) { const ink = mix(toward, accent, i / 10); if (contrast(ink, ground) >= 3.2) return hex(ink) }
    return hex(toward)
  })
  const round = $derived(Math.min(cornerRadius(prefs.corner_style, slot.h), 10))
  /** Written no smaller than `least` on the stage, however far away the display is. */
  const type = (px: number, least: number, most: number) => Math.min(most, Math.max(px, least / k))
  const small = $derived(type(11.5, 6.5, 18)), place = $derived(`${chosen + 1} of ${shown.length}`)
  const keys = $derived.by(() => {
    const space = plan.w - 2 * INSET - 20 - measure(place, small + .5) - 2 - (page < shown.length ? plan.kind === 'row' ? 0 : 84 : 0)
    return KEYS.find(text => measure(text, small) + 1 <= space)
  })
</script>

{#snippet art(id: string | undefined, px: number)}
  {#if id && icons[id]}<img src={icons[id]} alt="" draggable="false" style="width:{px}px;height:{px}px"/>{:else}<span class="blank" style="width:{px}px;height:{px}px"><Icon name="app" size={px}/></span>{/if}
{/snippet}
{#snippet minus()}<i class="minus"></i>{/snippet}
<!-- `dock_sample::window`: one with a list and a text, and one with pictures. -->
{#snippet picture(pale: boolean)}
  <svg viewBox="0 0 320 200" preserveAspectRatio="xMidYMid slice">
    <path fill={pale ? '#f4f5f8' : '#1c1f29'} d="M0 0h320v200H0z"/><path fill={pale ? '#e2e5ec' : '#252936'} d="M0 0h320v18H0z"/>
    {#if pale}
      {#each ['#8fb8e8', '#e8b88f', '#9fcfae', '#c3a6de', '#e59aa8', '#e3cf86'] as hue, i}
        {@const x = 14 + i % 3 * 99}{@const y = 32 + Math.floor(i / 3) * 80}
        <rect {x} {y} width="92" height="58" rx="5" fill={hue}/><rect {x} y={y + 65} width="58" height="5" rx="2.5" fill="#5a6172" opacity=".5"/>
      {/each}
    {:else}
      <path fill="#14161d" d="M0 18h72v182H0z"/>
      {#each { length: 6 } as _, i}<rect x="12" y={32 + i * 18} width={48 - i * 17 % 20} height="6" rx="3" fill="#7d8cb0" opacity=".42"/>{/each}
      {#each { length: 8 } as _, i}<rect x="92" y={34 + i * 19} width={204 - i * 37 % 90} height="7" rx="3" fill="#9aa7c6" opacity=".6"/>{/each}
    {/if}
  </svg>
{/snippet}

<div class="switcher {style}" data-kind={plan.kind} class:light={look.light} class:firm={look.contrast} class:calm
  role="img" aria-label="Window switcher. {SAYS[layout]}{grouped ? ' Windows of the same app are side by side.' : ''}" onpointermove={point} onpointerleave={() => over = false} onpointerdown={press}
  style="{look.style};--hue:{hex(accent)};--edge-ink:{edge};--px:{1 / k}px;--round:{round}px;--print:{look.contrast ? 0 : prefs.dither_strength};--title:{type(plan.kind !== 'row' ? 12.5 : slot.h < 40 ? 12.5 : slot.h < 50 ? 13.5 : 14.5, 7.25, plan.kind === 'private' ? 15 : 22)}px;--small:{small}px;width:{plan.w}px;height:{plan.h}px;left:{width / 2}px;top:{height / 2}px;transform:translate(-50%,-50%) scale({k})">
  {#if up}
    <!-- Every choice opens it anew, as the next Alt+Tab would. -->
    {#key [layout, size, shown.length, hidden, grouped].join()}
      <div class="panel">
        <Sheet d={outline} w={plan.w} h={plan.h} look={thick}/>
        <i class="lamp"></i>
        {#each shown.slice(first, first + page) as id, i (id)}
          {@const [w, h, , minimized] = WINDOWS[id]}
          {@const app = apps[appOf(id)]}
          {@const number = 'Window ' + (first + i + 1)}
          {@const { x, y } = plan.slots[i]}
          <div class="slot" class:on={first + i === chosen} data-window={id} style="left:{x}px;top:{y}px;width:{slot.w}px;height:{slot.h}px">
            {#if plan.kind === 'row'}
              {@const s = Math.round(slot.h * .14) * 4}
              <span class="mark" style="margin:0 12px 0 {(slot.h - s) / 2}px">{@render art(app?.id, s)}</span><span class="title">{app?.name ?? number}</span>
              {#if minimized}<span class="tag">{@render minus()}Minimized</span>{/if}
              {#if hidden && app}<span class="other" style:width="{Math.round(slot.w * .26)}px">{number}</span>{/if}
            {:else if plan.kind === 'private'}
              {@render art(app?.id, emblem(slot.w))}
              <span class="title">{#if minimized && !app}{@render minus()}{/if}{app?.name ?? number}</span>
              {#if app}<span class="other">{#if minimized}{@render minus()}{/if}{number}</span>{/if}
            {:else}
              <div class="head" style:height="{HEAD - MAT}px">{@render art(app?.id, 18)}<span class="title">{app?.name ?? number}</span></div>
              <div class="mat">
                {#if minimized}
                  {@const tall = slot.h - HEAD - SIDE}
                  <div class="absent">{@render art(app?.id, Math.min(12, Math.floor(tall * .09)) * 4)}<span class="tag">{@render minus()}Minimized</span></div>
                {:else}<div class="picture" style={shape(w, h)}>{@render picture(appOf(id) % 2 === 1)}</div>{/if}
              </div>
            {/if}
          </div>
        {/each}
        <div class="foot" style="height:{FOOT}px;padding:0 {INSET}px">
          <span class="keys">{keys ?? ''}</span>
          {#if page < shown.length}
            {@const [from, long] = thumb(first, page, shown.length, 40)}
            <span class="pages"><span class:out={!first}><Icon name="previous" size={12}/></span><span class="track"><i style="left:{from}px;width:{long}px"></i></span><span class:out={first + page >= shown.length}><Icon name="right" size={12}/></span></span>
          {/if}
          <span class="count">{place}</span>
        </div>
      </div>
    {/key}
  {/if}
</div>

<style>
  .switcher {position:absolute;color:var(--ink);cursor:default;touch-action:none}
  .panel {position:absolute;inset:0;animation:open 110ms cubic-bezier(.33,1,.68,1)}
  @keyframes open {from {opacity:.24}}
  .calm .panel {animation:none}
  .lamp {position:absolute;inset:0;border-radius:18px;background:radial-gradient(70% 120px at 50% 0,rgb(255 255 255 / .05),transparent)}
  .Focus .lamp {opacity:.25}

  .slot {position:absolute;border-radius:var(--round);isolation:isolate}
  /* The plate lies under what stands on the card. */
  .on::before {content:"";position:absolute;z-index:-1;inset:0;border-radius:inherit}
  [data-kind=row] .on::before {inset:1px 0}
  .slot :global(img),.blank {display:block;flex:none}
  .title,.other {min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .title {font:500 var(--title)/1.3 var(--face-ui);opacity:.76}
  .other {display:flex;align-items:center;font:450 var(--small)/1.3 var(--face-ui);color:var(--ink-2)}
  .on .title,.firm .title {opacity:1}

  /* What the chosen window stands on: a thumb of glass, a lit cell or a quiet face. `lozenge.rs`. */
  .on::before {box-shadow:inset 0 0 0 var(--px) rgb(255 255 255 / .13),inset 0 var(--px) 0 rgb(255 255 255 / .34),0 4px 10px -3px rgb(0 0 0 / .5);
    background:radial-gradient(62% 78% at 50% 112%,rgb(from var(--hue) r g b / .2),rgb(from var(--hue) r g b / .08) 50%,transparent),linear-gradient(rgb(255 255 255 / .2),rgb(255 255 255 / .115) 42%,rgb(255 255 255 / .085))}
  .light .on::before {box-shadow:inset 0 0 0 var(--px) rgb(16 26 60 / .15),0 4px 10px -3px rgb(16 26 60 / .3);
    background:radial-gradient(62% 78% at 50% 112%,rgb(from var(--hue) r g b / .15),transparent),linear-gradient(rgb(255 255 255 / .92),rgb(255 255 255 / .74) 50%,rgb(255 255 255 / .84))}
  .Dither .on::before {background:rgb(var(--ink-rgb) / .09);box-shadow:inset 0 0 0 var(--px) rgb(var(--ink-rgb) / .4)}
  .Dither .on::after {content:"";position:absolute;z-index:-1;inset:auto 8px calc(var(--px) * 2);height:calc(var(--px) * 4);opacity:clamp(.5,var(--print),1);
    background:radial-gradient(circle,color-mix(in srgb,var(--hue) 80%,var(--ink)) calc(var(--px) * 1.1),transparent calc(var(--px) * 1.4)) 50% 100% / calc(var(--px) * 4) calc(var(--px) * 4);
    mask:linear-gradient(90deg,transparent,#000 30% 70%,transparent)}
  .Focus .on::before {background:rgb(var(--ink-rgb) / .105);box-shadow:inset 0 0 0 var(--px) rgb(var(--ink-rgb) / .15)}
  .Focus.light .on::before {background:rgb(var(--ink-rgb) / .075)}
  .firm .on::before {background:rgb(var(--ink-rgb) / .14);box-shadow:inset 0 0 0 var(--px) rgb(var(--ink-rgb) / .75)}
  .firm .on::after {display:none}

  /* A card with a picture. The picture lies on a mat, which has the rounded edge and the accent. */
  .head {display:flex;align-items:center;gap:8px;padding:0 8px}
  .mat {position:absolute;inset:33px 8px 8px;display:grid;place-items:center;border-radius:3px;background:linear-gradient(rgb(0 0 0 / .46),rgb(0 0 0 / .3) 35%,rgb(0 0 0 / .22));box-shadow:inset 0 0 0 var(--px) rgb(var(--ink-rgb) / .12)}
  .light .mat {background:linear-gradient(rgb(0 0 0 / .12),rgb(0 0 0 / .06) 35%,rgb(0 0 0 / .045))}
  .firm .mat {box-shadow:inset 0 0 0 var(--px) rgb(var(--ink-rgb) / .45)}
  .on .mat {box-shadow:0 0 0 max(2px,var(--px) * 1.5) var(--edge-ink)}
  .Focus .on .mat {box-shadow:0 0 0 max(2px,var(--px) * 1.5) rgb(var(--ink-rgb) / .72)}
  .firm .on .mat {box-shadow:0 0 0 max(2px,var(--px) * 1.5) var(--ink)}
  .picture {overflow:hidden}
  .picture svg {display:block;width:100%;height:100%}
  .absent {display:grid;justify-items:center;gap:8px}
  .Dither .mat:has(.absent)::after {content:"";position:absolute;inset:auto 6% 3px;height:13%;opacity:var(--print);background:radial-gradient(circle,rgb(var(--ink-rgb) / .6) calc(var(--px) * .8),transparent calc(var(--px) * 1.1)) 50% 100% / calc(var(--px) * 4) calc(var(--px) * 4);
    mask:linear-gradient(transparent,#000),linear-gradient(90deg,transparent,#000,transparent);mask-composite:intersect}
  .tag {display:flex;align-items:center;gap:5px;height:20px;padding:0 8px;border-radius:6px;font:500 min(var(--small),15px)/1 var(--face-ui);white-space:nowrap;color:var(--ink-2);background:rgb(var(--ink-rgb) / .09)}
  .minus {display:inline-block;vertical-align:middle;flex:none;width:9px;height:max(1.4px,var(--px));margin-right:1px;background:currentColor}

  /* A private card: which app it is and which of the windows, and no more. */
  [data-kind=private] .slot {display:flex;flex-direction:column;align-items:center;padding:14px 8px 0}
  [data-kind=private] .title {margin-top:8px;max-width:100%}
  [data-kind=private] .other {gap:4px;font-size:min(var(--small),13px);line-height:17px}

  [data-kind=row] .slot {display:flex;align-items:center;padding-right:14px}
  [data-kind=row] .tag {margin-left:auto;flex:none}
  [data-kind=row] .other {flex:none;margin-left:14px}
  [data-kind=row] .title+.other {margin-left:auto}

  .foot {position:absolute;inset:auto 0 0;display:flex;align-items:center;gap:20px;font:450 var(--small)/1 var(--face-ui);white-space:nowrap;color:var(--ink-2)}
  .foot::before {content:"";position:absolute;inset:0 16px auto;height:var(--px);background:linear-gradient(90deg,rgb(var(--ink-rgb) / .03),rgb(var(--ink-rgb) / .17),rgb(var(--ink-rgb) / .03))}
  .keys {flex:1}
  .count {font-weight:500;color:color-mix(in srgb,var(--ink) 86%,transparent)}
  .pages {display:flex;align-items:center;gap:4px;margin-right:-8px}
  .pages :global(svg) {display:block}
  .out {opacity:.32}
  .track {position:relative;width:40px;height:3px;border-radius:1.5px;overflow:hidden;background:rgb(var(--ink-rgb) / .16)}
  .Dither .track {border-radius:0}
  .firm .track {background:rgb(var(--ink-rgb) / .4)}
  .track i {position:absolute;top:0;bottom:0;background:rgb(var(--ink-rgb) / .85)}
</style>
