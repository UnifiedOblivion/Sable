<script lang="ts" module>
  let uid = 0
</script>
<script lang="ts">
  /** One material painted inside one outline, as `Canvas::material` and `material_edge` paint it
   *  on the desktop: an even tint (over a live, saturated blur when the material is a glass), the
   *  sheet's thickness as a polished upper edge and a shaded foot, one light from the upper left
   *  that catches the near corner and returns at the far lower one, a fine rim, and for a pale
   *  glass the dark keyline that keeps its edge on any wallpaper. */
  let { d, w, h, look, cast = true, box, lift = 0 }: {
    d: string; w: number; h: number
    look: { style: string; light: boolean; glass: boolean; contrast?: boolean }
    cast?: boolean
    /** Left, top, width and height of the outline, when it does not fill the drawing. */
    box?: [number, number, number, number]
    /** How far above the outline the polished edge sits: a docked Notch keeps it off screen. */
    lift?: number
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
  // The thickness of the sheet is measured in pixels, so a tall panel and a low dock show the
  // same depth of glass.
  const lit = $derived.by(() => {
    const top = by - lift, tall = bh + lift
    const bevel = Math.min(18, tall * .5), reach = Math.min(40, tall * .6), foot = by + bh
    const n = (v: number) => v.toFixed(2)
    return [
      `--glare:${n(bw * .78)}px ${n(tall * 1.25)}px at ${n(bx + bw * .22)}px ${n(top - tall * .35)}px`,
      `--b0:${n(top)}px`, `--b1:${n(top + bevel * .22)}px`, `--b2:${n(top + bevel)}px`,
      `--f0:${n(foot - reach)}px`, `--f1:${n(foot)}px`, `--shade:${look.light ? .04 : .11}`,
    ].join(';')
  })
</script>

<div class="sheet" class:glass={look.glass} style="{look.style};{lit};width:{w}px;height:{h}px">
  <!-- A pale sheet's keyline lies under the fill, which covers the half inside the outline. -->
  {#if look.light && !look.contrast}<svg viewBox="0 0 {w} {h}" aria-hidden="true"><path {d} class="key"/></svg>{/if}
  <div class="fill" style:mask-image={mask}></div>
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
      <radialGradient id="{id}g" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({bx} {by}) scale({near * 1.7} {near})">
        <stop stop-color="#fff" stop-opacity=".86"/>
        <stop offset=".45" stop-color="#fff" stop-opacity=".4"/>
        <stop offset="1" stop-color="#fff" stop-opacity="0"/>
      </radialGradient>
      <radialGradient id="{id}f" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({bx + bw} {by + bh}) scale({near * 1.36} {near * .8})">
        <stop stop-color="#fff" stop-opacity=".86"/>
        <stop offset=".45" stop-color="#fff" stop-opacity=".4"/>
        <stop offset="1" stop-color="#fff" stop-opacity="0"/>
      </radialGradient>
    </defs>
    {#if look.contrast}
      <path {d} class="key firm" class:pale={look.light}/>
    {:else}
      {#if look.glass}
        <path {d} fill="none" stroke-width="1" stroke="url(#{id}g)" style="opacity:min(1, calc(var(--rim-top) / .75))"/>
        <path {d} fill="none" stroke-width="1" stroke="url(#{id}f)" style="opacity:calc(.58 * min(1, calc(var(--rim-top) / .75)))"/>
      {/if}
      <path {d} class="rim" class:even={look.glass} fill="none" stroke="url(#{id})"/>
    {/if}
  </svg>
</div>

<style>
  .sheet {position:absolute;left:0;top:0;pointer-events:none;--edge:calc(var(--rim-top) * .22 + var(--spec) * .4)}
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
  .glass .fill {backdrop-filter:blur(var(--blur)) saturate(var(--sat, 1.4));
    background:radial-gradient(var(--glare),rgb(255 255 255 / calc(var(--spec) * .46)),rgb(255 255 255 / calc(var(--spec) * .12)) 55%,transparent),
      linear-gradient(transparent var(--f0),rgb(0 0 0 / var(--shade)) var(--f1)),
      linear-gradient(rgb(255 255 255 / var(--edge)) var(--b0),rgb(255 255 255 / calc(var(--edge) * .4)) var(--b1),transparent var(--b2)),
      linear-gradient(color-mix(in srgb,var(--top) calc(var(--alpha) * 100%),transparent),color-mix(in srgb,var(--bottom) calc(var(--alpha) * 100%),transparent))}
  .rim {stroke-width:1}
  .rim.even {opacity:.62}
  .key {fill:none;stroke:rgb(0 0 0 / .17);stroke-width:2}
  .key.firm {stroke:rgb(255 255 255 / .46)}
  .key.firm.pale {stroke:rgb(0 0 0 / .62)}
</style>
