<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    disabled = false,
    onchange,
  }: { checked?: boolean; label: string; disabled?: boolean; onchange?: (v: boolean) => void } = $props();
  function toggle() {
    if (disabled) return;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<button type="button" role="switch" aria-checked={checked} aria-label={label} {disabled} class="switch" class:on={checked} onclick={toggle}>
  <span class="thumb"></span>
</button>

<style>
  /* Use the same edge light on the thumb and the slider. A checked switch
     also carries a mark so its state never depends on the fill colour. */
  .switch {
    position:relative;flex:none;width:39px;height:22px;border:0;border-radius:var(--c-sm,7px);
    background:linear-gradient(180deg,#0001,transparent 70%),rgb(var(--text-rgb) / .17);
    box-shadow:inset 0 0 0 1px var(--border-control),var(--recess);
    transition:background-color var(--dur-std),box-shadow var(--dur-std),filter var(--dur-fast)
  }
  .switch::before {content:"";position:absolute;inset:-5px -3px}
  .switch:hover:not(:disabled) {background-color:rgb(var(--text-rgb) / .25)}
  .switch.on,.switch.on:hover:not(:disabled) {
    background:var(--switch-light),var(--selection);
    box-shadow:inset 0 0 0 1px #ffffff26,inset 0 1px 2px #0002,0 1px 2px #0002
  }
  .switch.on:hover:not(:disabled) {filter:brightness(1.08)}
  .switch:active:not(:disabled) {transform:none;filter:brightness(.94)}
  .thumb {
    position:absolute;inset:3px auto 3px 3px;width:16px;border-radius:var(--c-knob,4px);
    background:var(--knob);box-shadow:var(--knob-edge);transform-origin:left;
    transition:translate var(--dur-panel) var(--ease-snap),scale var(--dur-fast) var(--ease-out)
  }
  .switch:active:not(:disabled) .thumb {scale:1.17 .97}
  .on .thumb {translate:17px;transform-origin:right}
  .switch::after {content:"";position:absolute;left:8px;top:6px;width:3px;height:7px;
    border:solid var(--switch-ink);border-width:0 1.6px 1.6px 0;rotate:45deg;opacity:0;
    transition:opacity var(--dur-fast)}
  .on::after {opacity:1;transition-delay:calc(var(--dur-fast) * .54)}
  :global(.focus) .switch::after {display:none}
  .switch:focus-visible {outline-offset:3px}
  .switch:disabled {opacity:.45}
  @media (forced-colors: active) {
    .switch {
      outline:1px solid CanvasText;
    }
    .thumb {
      background: CanvasText;
    }
    .on {
      background: Highlight;
    }
    .on .thumb {
      background: HighlightText;
    }
  }
</style>
