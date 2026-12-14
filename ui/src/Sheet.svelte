<script lang="ts" module>
  let uid = 0
</script>
<script lang="ts">
  /** One material painted inside one outline: the tinted fill (a live blur of whatever is behind
   *  it when the material is a glass), the rim light, and for a pale glass the two-tone keyline,
   *  white inside and dark outside, that keeps its edge on any wallpaper. */
  let { d, w, h, look, cast = true }: {
    d: string; w: number; h: number
    look: { style: string; light: boolean; glass: boolean }
    cast?: boolean
  } = $props()
  const id = 'sheet' + uid++
  // The fill is cut to the outline with a mask. A clip-path would only cut a live blur to the
  // outline's bounding box.
  const mask = $derived(`url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 ${w} ${h}'><path d='${d}'/></svg>`)}")`)
</script>

<div class="sheet" class:glass={look.glass} style="{look.style};width:{w}px;height:{h}px">
  {#if cast}<svg class="cast" viewBox="0 0 {w} {h}" aria-hidden="true"><path {d}/></svg>{/if}
  <div class="fill" style:mask-image={mask}></div>
  <svg viewBox="0 0 {w} {h}" aria-hidden="true">
    <defs>
      <linearGradient id={id} x2="0" y2="1">
        <stop stop-color="#fff" style="stop-opacity:var(--rim-top)"/>
        <stop offset=".55" stop-color="#fff" style="stop-opacity:calc((var(--rim-top) + var(--rim-foot)) / 2.4)"/>
        <stop offset="1" stop-color="#fff" style="stop-opacity:var(--rim-foot)"/>
      </linearGradient>
      <clipPath id="{id}c"><path {d}/></clipPath>
    </defs>
    {#if look.light}
      <path {d} class="inner" clip-path="url(#{id}c)" stroke="url(#{id})"/>
      <path {d} class="outer"/>
    {:else}
      <path {d} fill="none" stroke="url(#{id})"/>
    {/if}
  </svg>
</div>

<style>
  .sheet {position:absolute;left:0;top:0;pointer-events:none}
  svg {position:absolute;inset:0;width:100%;height:100%;overflow:visible}
  .cast {filter:blur(8px);opacity:.5;transform:translateY(5px)}
  .cast path {fill:#000}
  .fill {position:absolute;inset:0;mask-size:100% 100%;mask-repeat:no-repeat;
    background:linear-gradient(rgb(255 255 255 / calc(var(--spec) * .42)),transparent 48%),
      linear-gradient(color-mix(in srgb,var(--top) calc(var(--alpha) * 100%),transparent),color-mix(in srgb,var(--bottom) calc(var(--alpha) * 100%),transparent))}
  .glass .fill {backdrop-filter:blur(var(--blur)) saturate(1.45)}
  .inner {fill:none;stroke-width:3}
  .outer {fill:none;stroke:rgb(0 0 0 / .42);stroke-width:1}
</style>
