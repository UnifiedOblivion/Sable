<script lang="ts">
  /** How far something has come. A lit channel in Sable, a row of cells that fill in Dither and a
   *  line with a dot at its head in Focus. It moves only when the value does. */
  let { value, max = 100, label }: { value: number; max?: number; label: string } = $props()
  const share = $derived(max > 0 ? Math.max(0, Math.min(1, value / max)) : 0)
</script>

<div class="progress" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(share * 100)} style:--share={share}>
  <i></i>
</div>

<style>
  .progress {position:relative;width:100%;height:8px;border-radius:var(--c-xs);background:rgb(var(--text-rgb) / .13);overflow:hidden}
  i {position:absolute;inset:0;transform-origin:0 50%;border-radius:inherit;background:var(--selection);clip-path:inset(0 calc((1 - var(--share)) * 100%) 0 0 round 99px);transition:clip-path var(--dur-panel) var(--ease-out)}
  :global(.sable) .progress {border-radius:99px;box-shadow:inset 0 1px 2px rgb(0 0 0 / .34),0 .5px 0 rgb(255 255 255 / .12)}
  :global(.sable) i {background:linear-gradient(180deg,rgb(255 255 255 / .3),transparent 60%),linear-gradient(90deg,var(--live-deep),var(--live) calc(var(--share) * 80%),var(--live-2) calc(var(--share) * 100%))}
  /* Hollow cells wait and filled ones are done. */
  :global(.dither) .progress {height:10px;border-radius:0;
    background:linear-gradient(90deg,rgb(var(--text-rgb) / .34) 1px,transparent 1px 7px,rgb(var(--text-rgb) / .34) 7px 8px,transparent 8px) 0 1px / 10px 8px repeat-x,
      repeating-linear-gradient(90deg,rgb(var(--text-rgb) / .34) 0 8px,transparent 8px 10px) 0 1px / 100% 1px no-repeat,
      repeating-linear-gradient(90deg,rgb(var(--text-rgb) / .34) 0 8px,transparent 8px 10px) 0 8px / 100% 1px no-repeat}
  :global(.dither) i {border-radius:0;background:repeating-linear-gradient(90deg,var(--live-2) 0 8px,transparent 8px 10px) 0 1px / 100% 8px no-repeat;
    clip-path:inset(0 calc(100% - round(down,calc(var(--share) * 100%),10px)) 0 0)}
  :global(.focus) .progress {height:8px;background:linear-gradient(rgb(var(--text-rgb) / .2),rgb(var(--text-rgb) / .2)) 0 50% / 100% 2px no-repeat}
  :global(.focus) i {background:radial-gradient(circle at calc(var(--share) * 100% - 4px) 50%,var(--selection) 3.6px,transparent 4px),linear-gradient(var(--selection),var(--selection)) 0 50% / 100% 2px no-repeat}
  @media (forced-colors:active) {.progress {border:1px solid CanvasText} i {forced-color-adjust:none;background:Highlight!important}}
</style>
