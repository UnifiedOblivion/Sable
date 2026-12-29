<script lang="ts">
  /** A range slider on a native <input type=range>, so arrow keys, Page Up/Down and Home/End all
   *  work. The track is lit up to the value: a glass channel in Sable, a row of bars in Dither and
   *  a plain line in Focus. */
  let {
    value = $bindable(0),
    min,
    max,
    step,
    label,
    ticks = [],
    format,
    width = 240,
    disabled = false,
    onchange,
    oninput,
  }: {
    value?: number;
    min: number;
    max: number;
    step: number;
    label: string;
    ticks?: { at: number; text: string }[];
    format?: (v: number) => string;
    width?: number;
    disabled?: boolean;
    onchange?: (v: number) => void;
    /** Hears every step on the way. `onchange` then waits until the slider is let go. */
    oninput?: (v: number) => void;
  } = $props();
  const share = $derived(max > min ? (value - min) / (max - min) : 0);
</script>

<div class="slider" style:--w="{width}px">
  <input
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    bind:value
    style:--v={share}
    aria-label={label}
    aria-valuetext={format?.(value)}
    oninput={(e) => (oninput ?? onchange)?.(e.currentTarget.valueAsNumber)}
    onchange={(e) => { if (oninput) onchange?.(e.currentTarget.valueAsNumber) }}
  />
  {#if ticks.length}
    <div class="ticks" aria-hidden="true">
      {#each ticks as t}
        <button
          type="button"
          tabindex="-1"
          class:on={Math.abs(value - t.at) < step / 2}
          style:left="calc(10px + ({(t.at - min) / (max - min)}) * (100% - 20px))"
          onclick={() => {
            value = t.at;
            onchange?.(value);
          }}>{t.text}</button
        >
      {/each}
    </div>
  {/if}
</div>

<style>
  .slider {width:var(--w);max-width:100%}
  input {
    /* The thumb's own width, and where its middle stands along the track. */
    --tw:20px;--at:calc(var(--tw) / 2 + var(--v) * (100% - var(--tw)));
    -webkit-appearance:none;appearance:none;display:block;width:100%;height:26px;margin:0;background:none;cursor:pointer;
  }
  input::-webkit-slider-runnable-track {
    height:5px;border-radius:var(--r-soft-sm);
    background:var(--switch-light),linear-gradient(to right,var(--selection,var(--primary-bg)) var(--at),rgb(var(--text-rgb) / .15) var(--at));
    box-shadow:inset 0 0 0 .5px rgb(var(--text-rgb) / .1),inset 0 .5px 1px rgb(0 0 0 / .24);
  }
  input::-webkit-slider-thumb {
    -webkit-appearance:none;width:var(--tw);height:16px;margin-top:-5.5px;border-radius:var(--c-knob,4.5px);
    background:var(--knob);box-shadow:var(--knob-edge);
    transition:transform var(--dur-std) var(--ease-snap),box-shadow var(--dur-fast),background-color var(--dur-std);
  }
  input:hover::-webkit-slider-thumb {transform:scale(1.1)}
  input:active::-webkit-slider-thumb {transform:scale(1.13,.97);box-shadow:var(--knob-edge),0 0 0 5px var(--live-wash)}
  input:focus-visible {outline:2px solid var(--focus-ring);outline-offset:3px;border-radius:var(--c-xs)}
  input:disabled {opacity:.4;cursor:default}

  /* Dither: bars, full height up to the value and short after it. A thin needle stands between. */
  :global(.dither) input {--tw:5px}
  :global(.dither) input::-webkit-slider-runnable-track {
    height:14px;border-radius:1px;box-shadow:none;
    background:
      repeating-linear-gradient(90deg,rgb(var(--live-2-rgb,var(--live-rgb)) / 1) 0 2px,transparent 2px 5px) 0 50% / var(--at) 100% no-repeat,
      repeating-linear-gradient(90deg,rgb(var(--text-rgb) / .27) 0 2px,transparent 2px 5px) 0 50% / 100% 5px no-repeat;
    -webkit-mask:linear-gradient(90deg,rgb(0 0 0 / .42),#000 var(--at));mask:linear-gradient(90deg,rgb(0 0 0 / .42),#000 var(--at));
  }
  :global(.dither) input::-webkit-slider-thumb {height:22px;margin-top:-4px;border-radius:1.5px;background:var(--text);
    box-shadow:0 0 0 3px var(--row-ground,var(--panel)),0 0 14px 1px rgb(var(--live-rgb) / .8)}
  :global(.dither) input:hover::-webkit-slider-thumb {transform:scaleY(1.12)}
  :global(.dither) input:active::-webkit-slider-thumb {transform:scale(1.3,1.18);background:var(--live-2)}
  /* Sable: light gathers at the head of the fill, and the thumb turns to a lens while it is held. */
  :global(.sable) input {--tw:28px}
  :global(.sable) input::-webkit-slider-runnable-track {height:7px;border-radius:var(--c-md);
    background:linear-gradient(180deg,rgb(255 255 255 / .22),transparent 60%),
      linear-gradient(to right,color-mix(in oklab,var(--live-deep) 80%,var(--live)),var(--live) calc(var(--at) * .7),var(--live-2) var(--at),rgb(var(--text-rgb) / .16) var(--at));
    box-shadow:inset 0 1px 2px rgb(0 0 0 / .36),0 .5px 0 rgb(255 255 255 / .12)}
  :global(.sable) input::-webkit-slider-thumb {height:19px;margin-top:-6px;border-radius:var(--c-lens,7px);background:linear-gradient(180deg,#fff,#ececf2);
    box-shadow:0 3px 8px -1px rgb(0 0 0 / .42),0 0 0 .5px rgb(0 0 0 / .1)}
  :global(.sable:not(.contrast)) input:active::-webkit-slider-thumb {transform:scale(1.18,1.36);
    background:linear-gradient(180deg,rgb(255 255 255 / .34),rgb(255 255 255 / .04) 50%,rgb(255 255 255 / .26));
    box-shadow:inset 0 1px 1px #fffffff0,inset 0 -1px 1px #ffffff80,inset 3px 0 5px -4px var(--fringe-a,#9ae8ff),inset -3px 0 5px -4px var(--fringe-b,#ffb3e6),0 6px 14px -4px rgb(0 0 0 / .5)}

  /* Focus: a line and a dot. */
  :global(.focus) input {--tw:14px}
  :global(.focus) input::-webkit-slider-runnable-track {height:3px;box-shadow:none;
    background:linear-gradient(to right,var(--selection) var(--at),rgb(var(--text-rgb) / .17) var(--at))}
  :global(.focus) input::-webkit-slider-thumb {height:14px;margin-top:-5.5px;background:#fff;box-shadow:0 0 0 .5px #0003,0 1px 2px #0004}

  .ticks {position:relative;height:16px;margin-top:2px}
  .ticks button {
    position:absolute;transform:translateX(-50%);appearance:none;border:0;padding:0 3px;background:none;color:var(--text-4);
    font:500 10.5px / 16px var(--face-ui);font-variant-numeric:tabular-nums;cursor:pointer;transition:color var(--dur-fast);
  }
  .ticks button:hover,.ticks button.on {color:var(--text-2)}
  @media (forced-colors: active) {
    /* Every style draws its own track in theme colours, so all of them give way here. */
    input {forced-color-adjust:none}
    input:focus-visible {outline:2px solid Highlight;outline-offset:3px}
    input::-webkit-slider-runnable-track {background:linear-gradient(CanvasText,CanvasText) 0 50% / 100% 3px no-repeat!important;box-shadow:none!important;-webkit-mask:none!important;mask:none!important}
    input::-webkit-slider-thumb {background:Highlight!important;box-shadow:none!important}
  }
</style>
