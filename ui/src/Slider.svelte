<script lang="ts">
  /** A range slider: a 4px track filled in pearl up to the value, a pearl thumb with a collar of
   *  the surface around it that grows a little under the pointer, and optional tick labels.
   *  Native <input type=range>, so arrow keys, Page Up/Down and Home/End all work. */
  let {
    value = $bindable(0),
    min,
    max,
    step,
    label,
    ticks = [],
    format,
    width = 240,
    onchange,
  }: {
    value?: number;
    min: number;
    max: number;
    step: number;
    label: string;
    ticks?: { at: number; text: string }[];
    format?: (v: number) => string;
    width?: number;
    onchange?: (v: number) => void;
  } = $props();
  const pct = $derived(((value - min) / (max - min)) * 100);
</script>

<div class="slider" style:--w="{width}px">
  <input
    type="range"
    {min}
    {max}
    {step}
    bind:value
    style:--p="{pct}%"
    aria-label={label}
    aria-valuetext={format?.(value)}
    oninput={(e) => onchange?.(e.currentTarget.valueAsNumber)}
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
  .slider {
    width: var(--w);
    max-width: 100%;
  }
  input {
    -webkit-appearance: none;
    appearance: none;
    display: block;
    width: 100%;
    height: 20px;
    margin: 0;
    background: none;
    cursor: pointer;
  }
  input::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: var(--r-soft-sm);
    background: linear-gradient(to right, var(--selection,var(--primary-bg)) var(--p), rgb(var(--text-rgb) / 0.15) var(--p));
    /* A fine channel: the same hairline and shade as the switch's track. */
    box-shadow: inset 0 0 0 0.5px rgb(var(--text-rgb) / 0.1), inset 0 0.5px 1px rgb(0 0 0 / 0.24);
  }
  /* The thumb is the switch's thumb: the same corner, the same light. */
  input::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 20px;
    height: 16px;
    margin-top: -6px;
    border-radius: var(--c-knob, 4.5px);
    background: linear-gradient(#fff, #ececf0);
    box-shadow: inset 0 0.5px 0 #fff, inset 0 -0.5px 0 #0000001f, 0 0 0 0.5px #00000052, 0 1px 3px #0005;
    transition: transform var(--dur-std) var(--ease-snap);
  }
  input:hover::-webkit-slider-thumb {
    transform: scale(1.12);
  }
  input:active::-webkit-slider-thumb {
    transform: scale(1.2);
  }
  input:focus-visible {
    outline: none;
  }
  input:focus-visible::-webkit-slider-thumb {
    box-shadow:
      0 0 0 2px var(--bg-folio),
      0 0 0 4px var(--focus-ring);
  }
  .ticks {
    position: relative;
    height: 16px;
    margin-top: 2px;
  }
  .ticks button {
    position: absolute;
    transform: translateX(-50%);
    appearance: none;
    border: 0;
    padding: 0 3px;
    background: none;
    color: var(--text-4);
    font: 500 10.5px / 16px var(--face-ui);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition: color var(--dur-fast);
  }
  .ticks button:hover,
  .ticks button.on {
    color: var(--text-2);
  }
  @media (forced-colors: active) {
    input::-webkit-slider-runnable-track {
      background: CanvasText;
    }
    input::-webkit-slider-thumb {
      background: Highlight;
    }
  }
</style>
