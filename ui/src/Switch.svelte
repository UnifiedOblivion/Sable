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
  /* A rounded track and a thumb concentric with it: the thumb's radius is the
     track's less the 2px between them, so the two corners share a centre. */
  /* The track is a shallow well with a hairline of its own, so an off switch
     keeps its outline on any panel. Hover firms the line, a press seats it. */
  .switch {
    position:relative;flex:none;width:36px;height:21px;border:0;border-radius:var(--c-sm,6.5px);
    background:rgb(var(--text-rgb) / .17);box-shadow:inset 0 0 0 1px var(--border-control,rgb(var(--text-rgb) / .12)),inset 0 1px 2px #0003;
    transition:background-color .19s var(--ease-out),box-shadow .19s,filter .16s;
  }
  .switch::before {content:"";position:absolute;inset:-6px -4px}
  .switch:hover:not(:disabled){background-color:rgb(var(--text-rgb) / .26);box-shadow:inset 0 0 0 1px var(--border-strong,rgb(var(--text-rgb) / .2)),inset 0 1px 2px #0003}
  .switch.on,.switch.on:hover:not(:disabled){background-color:var(--selection);box-shadow:inset 0 0 0 1px #ffffff26,inset 0 1px 2px #0003}
  .switch.on:hover:not(:disabled){filter:brightness(1.08)}
  .switch:active:not(:disabled),.switch.on:active:not(:disabled){transform:none;filter:brightness(.9)}
  .thumb{position:absolute;inset:2px auto 2px 2px;width:18px;border-radius:var(--c-knob,4.5px);background:linear-gradient(#fff,#ececf0);
    box-shadow:inset 0 .5px 0 #fff,inset 0 -.5px 0 #0000001f,0 0 0 .5px #00000052,0 1px 2px #0006;transform-origin:left;
    transition:translate .24s cubic-bezier(.2,1.18,.35,1),scale .14s var(--ease-out)}
  .switch:active .thumb {scale:1.16 .97}
  .on .thumb {translate:14px;transform-origin:right}
  .switch:focus-visible {outline-offset:3px}
  .switch:disabled {opacity:.42}
  @media (forced-colors: active) {
    .switch {
      border-color: CanvasText;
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
