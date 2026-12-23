<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    disabled = false,
    onchange,
  }: { checked?: boolean; label: string; disabled?: boolean; onchange?: (v: boolean) => void } = $props();
  // The mark only takes itself apart after a person has moved the switch, never when a page opens.
  let moved = $state(false);
  function toggle() {
    if (disabled) return;
    checked = !checked;
    moved = true;
    onchange?.(checked);
  }
  // Five dots stand in a row while the switch is off and climb into a check when it is on.
  const OFF = [[3, 6], [4.5, 6], [6, 6], [7.5, 6], [9, 6]];
  const ON = [[-.1, .3], [.1, 1.9], [.2, .5], [.3, -.9], [.4, -2.3]];
</script>

<button type="button" role="switch" aria-checked={checked} aria-label={label} {disabled} class="switch" class:on={checked} class:moved onclick={toggle}>
  <span class="ink"></span>
  <span class="thumb">
    <svg viewBox="0 0 12 12" aria-hidden="true">
      {#each OFF as [cx, cy], i}<circle {cx} {cy} r=".92" style:--i={i} style:--dx="{ON[i][0]}px" style:--dy="{ON[i][1]}px"/>{/each}
    </svg>
  </span>
</button>

<style>
  .switch {
    --travel:18px;
    position:relative;flex:none;width:42px;height:24px;border:0;border-radius:var(--c-sm,7px);overflow:visible;
    background:rgb(var(--text-rgb) / .15);box-shadow:inset 0 0 0 1px var(--border-control),var(--recess);
    transition:background-color var(--dur-std),box-shadow var(--dur-std),filter var(--dur-fast)
  }
  .switch::before {content:"";position:absolute;inset:-6px -4px}
  .switch:hover:not(:disabled) {background-color:rgb(var(--text-rgb) / .22)}
  .switch:active:not(:disabled) {transform:none}
  .ink {position:absolute;inset:0;border-radius:inherit;background:var(--switch-light),var(--selection);
    box-shadow:inset 0 0 0 1px #ffffff24,inset 0 1px 2px #0002;opacity:0;transition:opacity var(--dur-std)}
  .on .ink {opacity:1}
  .switch.on:hover:not(:disabled) .ink {filter:brightness(1.08)}
  .thumb {
    position:absolute;inset:3px auto 3px 3px;width:18px;display:grid;place-items:center;border-radius:var(--c-knob,4px);
    background:var(--knob);box-shadow:var(--knob-edge);transform-origin:left;color:#6d6d78;
    transition:translate var(--dur-panel) var(--ease-snap),scale var(--dur-std) var(--ease-out),background-color var(--dur-std),box-shadow var(--dur-std),width var(--dur-std) var(--ease-out)
  }
  .on .thumb {translate:var(--travel);transform-origin:right;color:var(--live-deep)}
  .switch:active:not(:disabled) .thumb {scale:1.14 .96}
  svg {width:12px;height:12px;overflow:visible}
  circle {fill:currentColor;transition:transform var(--dur-panel) var(--ease-snap);transition-delay:calc(var(--i) * var(--dur-fast) * .16)}
  .on circle {transform:translate(var(--dx),var(--dy))}
  .switch:focus-visible {outline-offset:3px}
  .switch:disabled {opacity:.45}

  /* Dither: the track is a small screen. Its points come on from the side the thumb leaves. */
  :global(.dither) .switch {background:var(--bg-well);box-shadow:inset 0 0 0 1px var(--border-control)}
  :global(.dither) .switch::after {content:"";position:absolute;inset:3px;border-radius:inherit;pointer-events:none;
    background:radial-gradient(circle,rgb(var(--text-rgb) / .2) .8px,transparent 1.1px) 0 0 / 3px 3px}
  :global(.dither) .ink {opacity:1;background:rgb(var(--live-rgb) / .3);
    box-shadow:inset 0 0 0 1px rgb(var(--live-rgb) / .6);clip-path:inset(0 100% 0 0);transition:clip-path var(--dur-panel) var(--ease-out)}
  :global(.dither) .ink::before {content:"";position:absolute;inset:1px;border-radius:inherit;background:var(--live-2);mask:var(--tile)}
  :global(.dither) .on .ink {clip-path:inset(0)}
  :global(.dither) .thumb {z-index:1;color:#26262c}
  :global(.dither) .on .thumb {color:#0b0b0e}
  :global(.dither:not(.still,.balanced)) .moved circle {animation:scatter var(--tempo) var(--ease-out)}
  @keyframes scatter {35% {r:.5px;translate:calc((var(--i) - 2) * 1.5px) calc((var(--i) * 7 - 14) * .22px);opacity:.75}}
  :global(.dither.contrast) .ink {background:var(--selection)}
  :global(.dither.contrast) .ink::before {display:none}

  /* Sable: a lens rides in a channel. While it is held it swells past the rim and clears, so the
     channel's colour shows through it. */
  :global(.sable) .switch {--travel:18px;width:50px;height:26px;border-radius:var(--c-track,9px);
    background:rgb(var(--text-rgb) / .16);box-shadow:inset 0 1px 3px rgb(0 0 0 / .34),inset 0 0 0 .5px rgb(255 255 255 / .16),0 .5px 0 rgb(255 255 255 / .1)}
  :global(.sable) .ink {background:linear-gradient(180deg,color-mix(in oklab,var(--live) 86%,#000),var(--live));box-shadow:inset 0 1px 3px rgb(0 0 0 / .3),inset 0 0 0 .5px #ffffff3d}
  :global(.sable) .thumb {width:28px;inset:2.5px auto 2.5px 2px;border-radius:var(--c-lens,7px);
    background:linear-gradient(180deg,#fff,#eeeef3);box-shadow:0 .5px 0 .5px #ffffff,0 3px 7px -1px rgb(0 0 0 / .42),0 0 0 .5px rgb(0 0 0 / .08)}
  :global(.sable) svg {opacity:0}
  :global(.sable:not(.contrast)) .switch:active:not(:disabled) .thumb {scale:1.2 1.42;background:linear-gradient(180deg,rgb(255 255 255 / .3),rgb(255 255 255 / .06) 46%,rgb(255 255 255 / .22));
    box-shadow:inset 0 1px 1px rgb(255 255 255 / .95),inset 0 -1px 1px rgb(255 255 255 / .5),inset 3px 0 5px -4px var(--fringe-a,#9ae8ff),inset -3px 0 5px -4px var(--fringe-b,#ffb3e6),0 5px 12px -3px rgb(0 0 0 / .5)}

  /* Focus: two flat pieces. */
  :global(.focus) .switch {--travel:14px;width:34px;height:20px;box-shadow:none;background:rgb(var(--text-rgb) / .2)}
  :global(.focus) .thumb {inset:2px auto 2px 2px;width:16px;box-shadow:0 1px 2px #0004}
  :global(.focus) .ink {background:var(--selection);box-shadow:none}
  :global(.focus) svg {display:none}
  @media (forced-colors: active) {
    .switch {outline:1px solid CanvasText}
    /* Each style colours its own track and thumb, so all of them give way here. */
    .ink,.switch::after {display:none!important}
    .thumb {background:CanvasText!important}
    .switch.on {background:Highlight!important}
    .on .thumb {background:HighlightText!important}
  }
</style>
