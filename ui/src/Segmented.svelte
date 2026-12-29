<script lang="ts" generics="T extends string">
  /** A few choices side by side with one thumb that travels between them. With `tabs` it is the
   *  chapter bar of a page: the same control, read out as tabs. */
  import Icon from './Icon.svelte'
  import { travel, type Span } from './motion'
  let {
    value = $bindable(),
    options,
    label,
    onchange,
    icons = false,
    tabs,
    fades = false,
  }: {
    value: T;
    /** `hint` is a plain tooltip, such as why an option is off. `desc` says what the option does. */
    options: { value: T; label: string; hint?: string; desc?: string; icon?: string; disabled?: boolean }[];
    label: string;
    onchange?: (v: T) => void;
    /** Draw each option's glyph before its name. */
    icons?: boolean;
    /** The id of the panel these choices open. */
    tabs?: string;
    /** For a row that may be longer than its place: every name keeps its room, and an end with more
     *  past it fades. */
    fades?: boolean;
  } = $props();

  let el = $state<HTMLDivElement>();
  let thumb = $state<HTMLElement>();
  let place = $state<Span>([0, 0]);
  // The option the thumb stands on. A resize moves it at once and only a new choice is a journey.
  let stands = -1;
  // Whether a row that fades has more before what it shows, and after it.
  let before = $state(false), after = $state(false);

  const index = $derived(options.findIndex((o) => o.value === value));
  const tabStop = $derived(index>=0 && !options[index].disabled ? index : options.findIndex(o=>!o.disabled));

  // One thumb slides to the chosen option, measured from the buttons themselves so labels of any
  // length line up.
  function measure(i: number) {
    const end = el?.querySelectorAll<HTMLButtonElement>("button")[i];
    if (!end || !el) return;
    const from = place, to: Span = [end.offsetLeft - 2, end.offsetWidth];
    if (from[0] === to[0] && from[1] === to[1]) return void (stands = i);
    place = to;
    if (thumb && stands >= 0 && stands !== i) travel(thumb, 'x', from, to, !!tabs && !!el.closest('.focus'));
    stands = to[1] > 0 ? i : -1;
    reveal(to, from[1] === 0);
  }
  // A row of tabs too narrow for all of them keeps the chosen one in view, and clear of an end that fades.
  function reveal([x, w]: Span, atOnce: boolean) {
    const clear = fades ? 24 : 0;
    if (el && el.scrollWidth > el.clientWidth + 1 && (x - clear < el.scrollLeft || x + w + clear > el.scrollLeft + el.clientWidth))
      el.scrollTo({ left: x - (el.clientWidth - w) / 2, behavior: atOnce || el.closest('.still') ? 'instant' : 'smooth' });
  }
  function edges() {
    if (!fades || !el) return;
    before = el.scrollLeft > 1;
    after = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
  }
  $effect(() => measure(index));
  // A control that mounts hidden (inside a closed dialog or a collapsed section) measures zero;
  // measure again once it has a size.
  $effect(() => {
    if (!el) return;
    const ro = new ResizeObserver(() => {
      measure(options.findIndex((o) => o.value === value));
      if (!fades) return;
      reveal(place, true);
      edges();
    });
    ro.observe(el);
    return () => ro.disconnect();
  });
  $effect(() => {
    void options;
    edges();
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
<div class="seg" class:short={options.length <= 2} class:fades class:before class:after role={tabs ? 'tablist' : 'radiogroup'} aria-label={label} tabindex="-1" onkeydown={key} onscroll={edges} bind:this={el}>
  <span class="thumb" class:shown={place[1] > 0 && index >= 0} bind:this={thumb} style:transform="translateX({place[0]}px)" style:width="{place[1]}px" aria-hidden="true"><i></i></span>
  {#each options as o, i (o.value)}
    <button
      type="button"
      role={tabs ? 'tab' : 'radio'}
      aria-checked={tabs ? undefined : o.value === value}
      aria-selected={tabs ? o.value === value : undefined}
      aria-controls={tabs && o.value === value ? tabs : undefined}
      disabled={o.disabled}
      tabindex={i === tabStop ? 0 : -1}
      class:on={i === index}
      class:muted={o.disabled}
      data-tip={o.hint ?? o.desc}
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
  button {
    position: relative;
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font: 500 12.5px / 1 var(--face-ui);
    letter-spacing: -0.005em;
    height: var(--key-height,24px);
    min-width: 24px;
    padding: 0 10px;
    gap: 7px;
    border-radius: var(--r-sm);
    cursor: pointer;
    transition:
      background var(--dur-fast) var(--ease-std),
      color var(--dur-std) var(--ease-std);
    white-space: nowrap;
  }
  button:hover:not(.on,:disabled) {color:var(--text);background:rgb(var(--text-rgb) / 0.055)}
  button:active:not(.on,:disabled) {background:rgb(var(--text-rgb) / 0.1)}
  button:active:not(:disabled) {transform:none}
  button.on {color:var(--text)}
  button.on:hover {background:none}
  button.on :global(svg) {color:var(--live-2)}
  button.muted:not(.on) {opacity:0.45}
  button:focus-visible {outline-offset:0}

  /* The names never shrink into each other. What does not fit is scrolled to, and the keyboard
     stops a little further in than the fade reaches. */
  .fades {scroll-padding-inline:28px}
  .fades button {flex:none}
  .fades:is(.before,.after) {mask:linear-gradient(90deg,transparent,#000 var(--from,0px) calc(100% - var(--to,0px)),transparent)}
  .fades.before {--from:18px}
  .fades.after {--to:18px}

  /* Sable: a lens slides over the names. Its rim splits a little light, and it gives under the finger. */
  :global(.sable) .seg {border-color:transparent;background:rgb(var(--text-rgb) / .085);box-shadow:inset 0 1px 2px rgb(0 0 0 / .26),inset 0 0 0 .5px rgb(255 255 255 / .09),0 .5px 0 rgb(255 255 255 / .07)}
  :global(.sable) i {
    background:linear-gradient(180deg,rgb(255 255 255 / calc(.2 + .1 * var(--glass-lens))),rgb(255 255 255 / .09) 48%,rgb(255 255 255 / calc(.13 + .08 * var(--glass-lens))));
    box-shadow:inset 0 1px .5px rgb(255 255 255 / calc(.26 + .4 * var(--glass-lens))),inset 0 -.5px .5px rgb(255 255 255 / calc(.1 + .26 * var(--glass-lens))),inset 0 0 0 .5px rgb(255 255 255 / .16),
      inset 4px 0 5px -4.5px rgb(from var(--fringe-a,#9ae8ff) r g b / var(--split,.4)),inset -4px 0 5px -4.5px rgb(from var(--fringe-b,#ffb3e6) r g b / var(--split,.4)),0 3px 8px -2px rgb(0 0 0 / .42);
    transition:scale var(--dur-std) var(--ease-out)}
  :global(.sable) .seg:has(button.on:active) i {scale:1.03 1.1}
  :global(.sable.light) .seg {box-shadow:inset 0 1px 2px rgb(30 32 60 / .08),inset 0 0 0 .5px rgb(30 32 60 / .06),0 .5px 0 #fff}
  :global(.sable.light) i {background:linear-gradient(180deg,#fff,#ffffffd9);box-shadow:inset 0 0 0 .5px #ffffff,0 0 0 .5px #1b1c3a1a,0 3px 8px -2px #1b1c3a33}

  /* Dither: a flat key with a printed edge on the side it is lit from. */
  :global(.dither) .seg {background:var(--bg-well);box-shadow:none}
  :global(.dither) i {overflow:hidden;background:var(--segment);box-shadow:inset 0 0 0 1px var(--border-control)}
  :global(.dither) i::after {content:"";position:absolute;inset:1px;border-radius:inherit;opacity:var(--dither-strength);
    background:var(--live-2);mask:linear-gradient(0deg,#000,transparent 44%),var(--tile);mask-composite:intersect}

  :global(.focus) .seg {box-shadow:none}
  :global(.focus) i {background:var(--segment);box-shadow:inset 0 0 0 1px var(--border),0 1px 2px #0002}
  /* Windows high contrast: the system's selection colours draw the choice, since the thumb's
     own fill is forced to the page's background there. */
  @media (forced-colors: active) {
    .seg {border-color:CanvasText}
    i {forced-color-adjust:none;background:Highlight!important;box-shadow:none!important}
    i::after {display:none}
    button.on,button.on :global(svg) {forced-color-adjust:none;color:HighlightText}
  }
</style>
