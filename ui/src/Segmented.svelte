<script lang="ts" generics="T extends string">
  import Icon from './Icon.svelte'
  let {
    value = $bindable(),
    options,
    label,
    onchange,
    icons = false,
  }: {
    value: T;
    /** `hint` is a plain tooltip, such as why an option is off. `desc` says what the option does. */
    options: { value: T; label: string; hint?: string; desc?: string; icon?: string; disabled?: boolean }[];
    label: string;
    onchange?: (v: T) => void;
    /** Draw each option's glyph before its name. */
    icons?: boolean;
  } = $props();

  let el = $state<HTMLDivElement>();
  let x = $state(0);
  let w = $state(0);
  let ready = $state(false);
  // Counts the thumb's journeys, so each one plays its stretch once.
  let trips = $state(0);

  const index = $derived(options.findIndex((o) => o.value === value));
  const tabStop = $derived(index>=0 && !options[index].disabled ? index : options.findIndex(o=>!o.disabled));

  // One thumb slides to the chosen option, measured from the buttons themselves so labels of any
  // length line up. The first placement is instant; only changes animate.
  function measure(i: number) {
    const end = el?.querySelectorAll<HTMLButtonElement>("button")[i];
    if (!end) return;
    if (ready && end.offsetLeft !== x) trips++;
    x = end.offsetLeft;
    w = end.offsetWidth;
    if (!ready && w > 0) requestAnimationFrame(() => (ready = true));
    // A row of tabs too narrow for all of them keeps the chosen one in view.
    if (el && el.scrollWidth > el.clientWidth + 1 && (x < el.scrollLeft || x + w > el.scrollLeft + el.clientWidth))
      el.scrollTo({ left: x - (el.clientWidth - w) / 2, behavior: el.closest('.still') || !ready ? 'instant' : 'smooth' });
  }
  $effect(() => measure(index));
  // A control that mounts hidden (inside a closed dialog or a collapsed section) measures zero;
  // measure again once it has a size.
  $effect(() => {
    if (!el) return;
    const ro = new ResizeObserver(() => measure(options.findIndex((o) => o.value === value)));
    ro.observe(el);
    return () => ro.disconnect();
  });

  function pick(v: T) {
    value = v;
    onchange?.(v);
  }
  function key(e: KeyboardEvent) {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 :
      e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if ((!step && e.key !== 'Home' && e.key !== 'End') || e.altKey || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    const usable = options.map((_,i)=>i).filter(i=>!options[i].disabled);
    if (!usable.length) return;
    const next = e.key === 'Home' ? usable[0] : e.key === 'End' ? usable[usable.length-1]
      : usable[(usable.indexOf(tabStop)+step+usable.length)%usable.length];
    el?.querySelectorAll<HTMLButtonElement>('button')[next]?.focus();
    pick(options[next].value);
  }
</script>

<!-- "short" (two options) lets a narrow settings row keep the control beside its label. -->
<div class="seg" class:short={options.length <= 2} role="radiogroup" aria-label={label} tabindex="-1" onkeydown={key} bind:this={el}>
  <span class="thumb" class:ready class:shown={w > 0 && index >= 0} style:transform="translateX({x - 2}px)" style:width="{w}px" aria-hidden="true">
    {#key trips}<i class:trip={trips > 0}></i>{/key}
  </span>
  {#each options as o, i (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={o.value === value}
      disabled={o.disabled}
      tabindex={i === tabStop ? 0 : -1}
      class:on={i === index}
      class:muted={o.disabled}
      title={o.hint ?? o.desc}
      onclick={() => pick(o.value)}
      >{#if icons && o.icon}<Icon name={o.icon} size={15}/>{/if}{o.label}</button
    >
  {/each}
</div>

<style>
  /* A recessed track; one raised thumb slides to the choice. */
  .seg {
    position: relative;
    /* Beside a long description the control keeps every option in view: the text gives way, and
       only a row narrower than the control itself scrolls it. */
    flex: none;
    max-width:100%;overflow-x:auto;scrollbar-width:none;
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: var(--r-md);
    background: var(--track, rgb(var(--text-rgb) / .067));
    border: 1px solid var(--border);
    box-shadow: var(--recess);
  }
  .thumb {position:absolute;top:2px;left:2px;height:var(--key-height,24px);opacity:0;pointer-events:none}
  .thumb.shown {opacity:1}
  .thumb.ready {transition:transform var(--dur-panel) var(--ease-snap),width var(--dur-panel) var(--ease-out)}
  /* The chosen segment is a raised key: lit along its top edge, a hairline
     all round, and a short shadow that seats it in the track. */
  i {
    position:absolute;inset:0;border-radius:var(--r-sm);
    background: var(--sheen), var(--segment,var(--bg-raised));
    box-shadow:
      inset 0 0 0 1px var(--border-lit),
      inset 0 1px 0 rgb(255 255 255 / 0.1),
      0 1px 2px rgb(0 0 0 / 0.36),
      0 0 0 0.5px rgb(0 0 0 / 0.3);
  }
  /* The key stretches along its way and settles, as something with weight does. */
  .trip {animation:stretch var(--dur-panel) var(--ease-out)}
  @keyframes stretch {30% {transform:scale(1.1,.82)} 68% {transform:scale(.985,1.03)}}
  :global(.balanced) .trip {animation:none}
  button {
    position: relative;
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font: 500 12.5px / 1 var(--face-ui);
    letter-spacing: -0.005em;
    height: var(--key-height,24px);
    padding: 0 10px;
    gap: 7px;
    border-radius: var(--r-sm);
    cursor: pointer;
    transition:
      background var(--dur-fast) var(--ease-std),
      color var(--dur-std) var(--ease-std);
    white-space: nowrap;
  }
  button:hover:not(.on) {color:var(--text);background:rgb(var(--text-rgb) / 0.055)}
  button:active:not(.on):not(:disabled) {background:rgb(var(--text-rgb) / 0.1)}
  button.on {color:var(--text);font-weight:550}
  button.on :global(svg) {color:var(--live-2)}
  button.muted:not(.on) {opacity:0.45}
  button:focus-visible {outline-offset:0}

  /* Sable: a lens slides over the names. Its rim splits a little light, and it swells as it goes. */
  :global(.sable) .seg {border-color:transparent;background:rgb(var(--text-rgb) / .085);box-shadow:inset 0 1px 2px rgb(0 0 0 / .26),inset 0 0 0 .5px rgb(255 255 255 / .09),0 .5px 0 rgb(255 255 255 / .07)}
  :global(.sable) i {
    background:linear-gradient(180deg,rgb(255 255 255 / calc(.2 + .1 * var(--glass-lens))),rgb(255 255 255 / .09) 48%,rgb(255 255 255 / calc(.13 + .08 * var(--glass-lens))));
    box-shadow:inset 0 1px .5px rgb(255 255 255 / calc(.26 + .4 * var(--glass-lens))),inset 0 -.5px .5px rgb(255 255 255 / calc(.1 + .26 * var(--glass-lens))),inset 0 0 0 .5px rgb(255 255 255 / .16),
      inset 4px 0 5px -4.5px rgb(from var(--fringe-a,#9ae8ff) r g b / var(--split,.4)),inset -4px 0 5px -4.5px rgb(from var(--fringe-b,#ffb3e6) r g b / var(--split,.4)),0 3px 8px -2px rgb(0 0 0 / .42)}
  :global(.sable:not(.balanced)) .trip {animation-name:swell}
  @keyframes swell {32% {transform:scale(1.13,1.12)} 70% {transform:scale(.98,.985)}}
  :global(.sable.light) i {background:linear-gradient(180deg,#fff,#ffffffd9);box-shadow:inset 0 0 0 .5px #ffffff,0 0 0 .5px #1b1c3a1a,0 3px 8px -2px #1b1c3a33}

  /* Dither: a flat key with a printed edge on the side it is lit from. */
  :global(.dither) .seg {background:var(--bg-well);box-shadow:none}
  :global(.dither) i {overflow:hidden;background:var(--segment);box-shadow:inset 0 0 0 1px var(--border-control)}
  :global(.dither) i::after {content:"";position:absolute;inset:1px;border-radius:inherit;opacity:var(--dither-strength);
    background:radial-gradient(circle,var(--live-2) .95px,transparent 1.25px) 0 0 / 3px 3px;-webkit-mask:linear-gradient(0deg,#000,transparent 44%);mask:linear-gradient(0deg,#000,transparent 44%)}

  :global(.focus) .seg {box-shadow:none}
  :global(.focus) i {background:var(--segment);box-shadow:inset 0 0 0 1px var(--border),0 1px 2px #0002}
  /* Windows high contrast: the system's selection colours draw the choice, since the thumb's
     own fill is forced to the page's background there. */
  @media (forced-colors: active) {
    .seg {border-color:CanvasText}
    i {forced-color-adjust:none;background:Highlight!important;box-shadow:none!important}
    i::after {display:none}
    button.on {forced-color-adjust:none;color:HighlightText}
  }
</style>
