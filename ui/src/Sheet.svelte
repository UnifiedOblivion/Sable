<script lang="ts" module>
  let uid = 0
</script>
<script lang="ts">
  import type { Behind } from './shell'
  /** One material painted inside one outline, as `Canvas::material` and `material_edge` paint it
   *  on the desktop: an even tint (over a live, saturated blur when the material is a glass, dimmed
   *  where it is bright as the compositor dims it), the sheet's thickness as a polished upper edge
   *  and a shaded foot, one light from the upper left that catches the near corner and returns at
   *  the far lower one, a fine rim, and for a pale glass the dark keyline that keeps its edge on
   *  any wallpaper. */
  let { d, w, h, look, cast = true, box, lift = 0, lean = 0 }: {
    d: string; w: number; h: number
    look: { style: string; light: boolean; glass: boolean; contrast?: boolean; back: Behind }
    cast?: boolean
    /** Left, top, width and height of the outline, when it does not fill the drawing. */
    box?: [number, number, number, number]
    /** How far above the outline the polished edge sits: a docked Notch keeps it off screen. */
    lift?: number
    /** How far along the upper edge the light stands, nought to one: a pointer draws it there. */
    lean?: number
  } = $props()
  const id = 'sheet' + uid++
  // The fill is cut to the outline with a mask. A clip-path would only cut a live blur to the
  // outline's bounding box.
  const mask = $derived(`url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 ${w} ${h}'><path d='${d}'/></svg>`)}")`)
  // Punch the outline out of the blurred shadow, as Canvas::cast_shadow does.
  // Leave space outside the drawing for the blur and its vertical offset.
  const outside = $derived(`path(evenodd, "M-48 -48H${w + 48}V${h + 48}H-48Z ${d}")`)
  const [bx, by, bw, bh] = $derived(box ?? [0, 0, w, h])
  // Each glint is held to its corner and sized by the sheet's height: a wide panel is not
  // outlined end to end, and a long dock keeps a short one.
  const near = $derived(Math.min(150, Math.max(14, bh * .6)))
  // Where the light meets the sheet and where it leaves, and how much further it runs along the
  // straight than round a corner: `lights` and `spread` in the renderer.
  const enters = $derived(bx + bw * lean), leaves = $derived(bx + bw * (1 - lean)), long = $derived(1 + 7.6 * lean * (1 - lean))
  // The thickness of the sheet is measured in pixels, so a tall panel and a low dock show the
  // same depth of glass.
  const lit = $derived.by(() => {
    const top = by - lift, tall = bh + lift
    const bevel = Math.min(18, tall * .5), reach = Math.min(40, tall * .6), foot = by + bh
    const n = (v: number) => v.toFixed(2)
    return [
      `--glare:${n(bw * .78)}px ${n(tall * 1.25)}px at ${n(bx + bw * (.22 + .56 * lean))}px ${n(top - tall * .35)}px`,
      `--b0:${n(top)}px`, `--b1:${n(top + bevel * .22)}px`, `--b2:${n(top + bevel)}px`,
      `--f0:${n(foot - reach)}px`, `--f1:${n(foot)}px`, `--shade:${look.light ? .04 : .11}`,
      // The furthest a lens band may reach into the sheet, and its light all the way round.
      `--bt:${n(bh * .22)}px`, `--round:${look.light ? .7 : .5}`,
    ].join(';')
  })
  // The sheet's wall, where the desktop shows brighter and richer toward the rim: a soft line
  // along the inside of the outline. A docked Notch has none at the edge of the screen.
  const wall = $derived.by(() => {
    const deep = Math.min(6.6, bh * .22), clear = Math.min(1, lift / 18)
    return `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 ${w} ${h}'><clipPath id='c'><path d='${d}'/></clipPath><filter id='b' x='-20%' y='-20%' width='140%' height='140%'><feGaussianBlur stdDeviation='${deep * .3}'/></filter><linearGradient id='g' gradientUnits='userSpaceOnUse' x1='0' x2='0' y1='${by + deep * .6}' y2='${by + deep * 2}'><stop stop-opacity='${1 - clear}'/><stop offset='1'/></linearGradient><g clip-path='url(#c)'><path d='${d}' fill='none' stroke='url(#g)' stroke-width='${deep * 1.3}' filter='url(#b)'/></g></svg>`)}")`
  })
  const LUMA = '.2126 .7152 .0722 0 0 .2126 .7152 .0722 0 0 .2126 .7152 .0722 0 0 0 0 0 1 0'
  // The lens edge, as `Canvas::thickness` paints it: a band of gathered light that follows the
  // outline round the upper corners. An ellipse of light rests on the upper edge, gone a bevel's
  // depth below it. It is measured from the lifted top, so a docked Notch keeps it off screen with
  // the polished edge.
  const depth = $derived(Math.max(1, Math.min(18, (bh + lift) * .5)))
  // A band's fall from the rim inwards: how much of its width each stroke covers, its share of the
  // light that is there all the way round, and of the light at the two shoulders. `LENS_FALLOFF`
  // in the renderer.
  const FALL = [[1, .06, .2], [.72, .13, 0], [.5, .2, .34], [.32, .26, 0], [.16, .35, .46]]
  const SHOULDERS = FALL.filter(([, , share]) => share)
</script>

<!-- What Windows does to the desktop behind the sheet, in the same steps: the light of each place,
     what a place that bright may keep, and the product. A pale sheet lifts what is dark instead. -->
{#snippet back(name: string, light: number)}
  {@const [cap, fall] = look.back.dim}
  {@const [amplitude, exponent, offset] = look.back.tone}
  <filter id={name} x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">
    {#if fall}
      <feComponentTransfer>
        <feFuncR type="gamma" exponent="2.2"/><feFuncG type="gamma" exponent="2.2"/><feFuncB type="gamma" exponent="2.2"/>
      </feComponentTransfer>
      <feColorMatrix values={LUMA}/>
      <feComponentTransfer result="keep">
        <feFuncR type="gamma" amplitude={Math.min(1, cap * light)} exponent={-fall}/>
        <feFuncG type="gamma" amplitude={Math.min(1, cap * light)} exponent={-fall}/>
        <feFuncB type="gamma" amplitude={Math.min(1, cap * light)} exponent={-fall}/>
      </feComponentTransfer>
      <feBlend mode="multiply" in="SourceGraphic" in2="keep"/>
    {:else}
      <feComponentTransfer>
        <feFuncR type="gamma" amplitude={Math.min(1 - offset, amplitude * light)} {exponent} {offset}/>
        <feFuncG type="gamma" amplitude={Math.min(1 - offset, amplitude * light)} {exponent} {offset}/>
        <feFuncB type="gamma" amplitude={Math.min(1 - offset, amplitude * light)} {exponent} {offset}/>
      </feComponentTransfer>
    {/if}
  </filter>
{/snippet}

<div class="sheet" class:glass={look.glass} class:lensed={look.glass && !look.contrast} style="{look.style};{lit};width:{w}px;height:{h}px">
  <!-- A pale sheet's keyline lies under the fill, which covers the half inside the outline. -->
  {#if look.light && !look.contrast}<svg viewBox="0 0 {w} {h}" aria-hidden="true"><path {d} class="key"/></svg>{/if}
  {#if look.glass}
    <svg aria-hidden="true"><defs>{@render back(id + 'b', 1)}{#if !look.contrast}{@render back(id + 'w', 1.9)}{/if}</defs></svg>
  {/if}
  <div class="fill" style:mask-image={mask} style:--back={look.glass ? `url(#${id}b)` : null}></div>
  {#if look.glass && !look.contrast}<div class="wall" style:mask-image={wall} style:--back="url(#{id}w)"></div>{/if}
  <!-- Paint after the backdrop so it cannot sample its own shadow. -->
  {#if cast}
    <svg class="cast" class:pale={look.light} viewBox="0 0 {w} {h}" aria-hidden="true" style:clip-path={outside}>
      <path {d}/>
    </svg>
  {/if}
  <svg viewBox="0 0 {w} {h}" aria-hidden="true">
    <defs>
      <linearGradient id={id} x2="0" y2="1">
        <stop stop-color="#fff" style="stop-opacity:var(--rim-top)"/>
        <stop offset=".55" stop-color="#fff" style="stop-opacity:calc((var(--rim-top) + var(--rim-foot)) / 2.4)"/>
        <stop offset="1" stop-color="#fff" style="stop-opacity:var(--rim-foot)"/>
      </linearGradient>
      <radialGradient id="{id}g" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({enters} {by}) scale({near * long * 1.7} {near})">
        <stop stop-color="#fff" stop-opacity=".86"/>
        <stop offset=".45" stop-color="#fff" stop-opacity=".4"/>
        <stop offset="1" stop-color="#fff" stop-opacity="0"/>
      </radialGradient>
      <radialGradient id="{id}f" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({leaves} {by + bh}) scale({near * long * 1.36} {near * .8})">
        <stop stop-color="#fff" stop-opacity=".86"/>
        <stop offset=".45" stop-color="#fff" stop-opacity=".4"/>
        <stop offset="1" stop-color="#fff" stop-opacity="0"/>
      </radialGradient>
      {#if look.glass && !look.contrast}
        <!-- Strokes inside this clip show their inner half only, so a band follows the outline
             round a corner without lighting the desktop beside it. -->
        <clipPath id="{id}c"><path {d}/></clipPath>
        <radialGradient id="{id}s" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({enters} {by - lift}) scale({Math.max(1, bw) * (2.1 - .4 * long)} {depth})">
          <stop stop-color="#fff"/>
          <stop offset=".28" stop-color="#fff" stop-opacity=".6"/>
          <stop offset=".62" stop-color="#fff" stop-opacity=".22"/>
          <stop offset="1" stop-color="#fff" stop-opacity="0"/>
        </radialGradient>
        <linearGradient id="{id}q" gradientUnits="userSpaceOnUse" x1={bx} y1={by - lift} x2={bx + bw * .36} y2={by + bh}>
          <stop stop-color="#fff"/>
          <stop offset=".4" stop-color="#fff" stop-opacity=".42"/>
          <stop offset=".7" stop-color="#fff" stop-opacity=".34"/>
          <stop offset="1" stop-color="#fff" stop-opacity=".8"/>
        </linearGradient>
        <radialGradient id="{id}h" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({enters} {by}) scale({near * long * .8} {near * .46})">
          <stop stop-color="#fff" stop-opacity=".9"/>
          <stop offset=".5" stop-color="#fff" stop-opacity=".3"/>
          <stop offset="1" stop-color="#fff" stop-opacity="0"/>
        </radialGradient>
        <radialGradient id="{id}k" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({leaves} {by + bh}) scale({near * long * .62} {near * .36})">
          <stop stop-color="#fff" stop-opacity=".9"/>
          <stop offset=".5" stop-color="#fff" stop-opacity=".3"/>
          <stop offset="1" stop-color="#fff" stop-opacity="0"/>
        </radialGradient>
      {/if}
    </defs>
    {#if look.contrast}
      <path {d} class="key firm" class:pale={look.light}/>
    {:else}
      {#if look.glass}
        <!-- The lens edge. Light that rises toward the rim all the way round, the band of it at the
             near shoulder, and its fainter return at the far lower corner. -->
        <g class="lens" clip-path="url(#{id}c)">
          {#each FALL as [reach, share]}
            <path {d} class="round" stroke="url(#{id}q)" style="--reach:{reach};--share:{share}"/>
          {/each}
          {#each SHOULDERS as [reach, , share]}
            <path {d} class="shoulder" stroke="url(#{id}s)" style="--reach:{reach};--share:{share}"/>
          {/each}
          {#each SHOULDERS as [reach, , share]}
            <path {d} class="return" stroke="url(#{id}f)" style="--reach:{reach};--share:{share}"/>
          {/each}
        </g>
        <path {d} fill="none" stroke-width="1" stroke="url(#{id}g)" style="opacity:min(1, calc(var(--rim-top) / .75))"/>
        <path {d} fill="none" stroke-width="1" stroke="url(#{id}f)" style="opacity:calc(.58 * min(1, calc(var(--rim-top) / .75)))"/>
        <!-- A glint on a curved edge swells at its centre. A pale sheet keeps the hairline: a
             wider white would cross its keyline. -->
        {#if !look.light}
          <path {d} class="core" stroke="url(#{id}h)" style="--hot:.6"/>
          <path {d} class="core" stroke="url(#{id}k)" style="--hot:.34"/>
        {/if}
      {/if}
      <path {d} class="rim" class:even={look.glass} fill="none" stroke="url(#{id})"/>
    {/if}
  </svg>
</div>

<style>
  /* `--lens` is the lens depth this sheet is drawn with, nought to one. Only a glass has one.
     Increased contrast takes it away with the rest of the decorative rim, and Focus on the desktop
     keeps it quiet beside its single edge. A deeper lens moves some of the flat light of the
     polished edge into the rolled shoulder, so the top does not burn out. */
  .sheet {position:absolute;left:0;top:0;pointer-events:none;--edge:calc(var(--rim-top) * .22 + var(--spec) * .4);
    --lens:0;--near:min(1, calc(var(--rim-top) / .75));--bevel:calc(var(--edge) * (1 - .3 * var(--lens)))}
  .sheet.lensed {--lens:var(--glass-lens, 0)}
  :global(.window.desktop-focus) .sheet.lensed {--lens:calc(var(--glass-lens, 0) * .6)}
  .lens path,.core {fill:none;stroke-linejoin:round;stroke-linecap:round}
  .round,.shoulder,.return {stroke-width:calc(min(3px + 7px * var(--lens), var(--bt)) * 2 * var(--reach))}
  .round {opacity:calc(var(--lens) * var(--near) * var(--round) * var(--share))}
  .shoulder {opacity:calc(var(--edge) * 1.45 * var(--lens) * var(--share))}
  .return {opacity:calc(var(--near) * var(--lens) * .26 * var(--share))}
  .core {stroke-width:calc(1px + 1.2px * var(--lens));opacity:calc(var(--near) * var(--lens) * var(--hot))}
  svg {position:absolute;inset:0;width:100%;height:100%;overflow:visible}
  .cast {--depth:calc(.7 + .3 * var(--cast, 1));--strength:.5;
    filter:blur(calc(8px * var(--depth)));opacity:calc(var(--strength) * min(1, var(--cast, 1)))}
  .cast.pale {--strength:.25}
  .cast path {fill:#000;transform:translateY(calc(5px * var(--depth)))}
  .fill {position:absolute;inset:0;mask-size:100% 100%;mask-repeat:no-repeat;
    background:linear-gradient(rgb(255 255 255 / calc(var(--spec) * .42)),transparent 48%),
      linear-gradient(color-mix(in srgb,var(--top) calc(var(--alpha) * 100%),transparent),color-mix(in srgb,var(--bottom) calc(var(--alpha) * 100%),transparent))}
  /* One even tint. Light arrives from the upper left as a single broad wash. The polished upper
     edge and the shaded foot sit inside the outline, and the middle stays clear for the desktop
     behind it. */
  .wall {position:absolute;inset:0;mask-size:100% 100%;mask-repeat:no-repeat;opacity:min(.92, calc(var(--lens) * 1.7));
    backdrop-filter:blur(calc(var(--blur) * .5)) saturate(calc(var(--sat, 1.4) * 1.4)) var(--back)}
  .glass .fill {backdrop-filter:blur(var(--blur)) saturate(var(--sat, 1.4)) var(--back);
    background:linear-gradient(rgb(255 255 255 / var(--body, 0)) 0 0),
      radial-gradient(var(--glare),rgb(255 255 255 / calc(var(--spec) * .46)),rgb(255 255 255 / calc(var(--spec) * .12)) 55%,transparent),
      linear-gradient(transparent var(--f0),rgb(0 0 0 / var(--shade)) var(--f1)),
      linear-gradient(rgb(255 255 255 / var(--bevel)) var(--b0),rgb(255 255 255 / calc(var(--bevel) * .4)) var(--b1),transparent var(--b2)),
      linear-gradient(color-mix(in srgb,var(--top) calc(var(--alpha) * 100%),transparent),color-mix(in srgb,var(--bottom) calc(var(--alpha) * 100%),transparent))}
  .rim {stroke-width:1}
  .rim.even {opacity:.62}
  .key {fill:none;stroke:rgb(0 0 0 / .17);stroke-width:2}
  .key.firm {stroke:rgb(255 255 255 / .46)}
  .key.firm.pale {stroke:rgb(0 0 0 / .62)}
</style>
