<script lang="ts" module>
  // Match the independent tool families in Canvas::widget_icon.
  const inks:Record<string,string>={
    search:'#419eff',app:'#419eff',monitor:'#419eff',wifi:'#419eff',bluetooth:'#419eff',folder:'#419eff',ethernet:'#419eff',
    memory:'#b88aff',reply:'#b88aff',timer:'#f8ab4c',alarm:'#f8ab4c',sun:'#f8ab4c',moon:'#f8ab4c',memo:'#f8ab4c',
    mic:'#f87791',wave:'#f87791',sound:'#f87791',headphones:'#f87791',
    agents:'#38cbb3',textScan:'#38cbb3',camera:'#38cbb3',copy:'#38cbb3',
    shelf:'#7b94ff',tray:'#7b94ff',control:'#7b94ff',note:'#7b94ff'
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte'
  let {name,size=28}:{name:string;size?:number}=$props()
</script>

{#if name.startsWith('suite') || name==='film' || name==='ask'}
  <Icon {name} {size}/>
{:else}
  <span class="inlay" aria-hidden="true" style:--size="{size}px" style:--dye={inks[name]??'var(--live)'}>
    <Icon {name} {size}/>
  </span>
{/if}

<style>
  .inlay {
    --hue:color-mix(in srgb,var(--dye) 88%,var(--live));
    --edge:max(.8px,calc(var(--size) / 32));
    --core:color-mix(in srgb,var(--hue) 31%,#12121c);
    flex:none;display:grid;place-items:center;position:relative;width:var(--size);height:var(--size);
    border-radius:min(30%,11px);color:color-mix(in srgb,var(--hue) 14%,white);
    background:linear-gradient(170deg,color-mix(in srgb,var(--hue) 68%,#171629),var(--core) 55%,#10101b);
    box-shadow:inset 0 0 0 var(--edge) color-mix(in srgb,var(--hue) 43%,#ffffff38),
      inset 0 var(--edge) #ffffff66,0 var(--edge) var(--edge) #05060c66
  }
  .inlay :global(svg) {position:relative;width:69%;height:69%;stroke-width:1.95;filter:drop-shadow(0 var(--edge) #0007)}
  :global([data-corners=Subtle]) .inlay {border-radius:min(17%,6px)}
  :global([data-corners=Capsule]) .inlay {border-radius:34%}
  :global([data-widget-icons=Accent]) .inlay {--hue:var(--live)}
  :global(.dither) .inlay::before {content:"";position:absolute;inset:60% 13% 10%;background:radial-gradient(var(--hue) .8px,transparent 1px) 0 0/3px 3px;
    mask:linear-gradient(transparent,black);opacity:var(--dither-strength)}
  :global(.desktop-focus) .inlay {
    background:color-mix(in srgb,var(--hue) 14%,transparent);
    color:color-mix(in srgb,var(--hue) 54%,var(--ink,var(--text)));
    box-shadow:inset 0 0 0 var(--edge) color-mix(in srgb,var(--hue) 32%,transparent)
  }
  :global(.contrast) .inlay {background:none;color:var(--ink,var(--text));box-shadow:inset 0 0 0 calc(1.6 * var(--edge)) currentColor}
  :global([data-widget-icons=Outline]) .inlay {color:var(--ink,var(--text));box-shadow:none;background:none}
  :global([data-widget-icons=Outline]) .inlay::before {display:none}
  :global([data-widget-icons=Outline]) .inlay :global(svg) {width:81%;height:81%}
  :global(:is([data-widget-icons=Outline],.desktop-focus,.contrast)) .inlay :global(svg) {filter:none}
  :global(.animated-icons) .inlay {transition:transform var(--dur-panel) var(--ease-out)}
  :global(.animated-icons) .inlay:hover {transform:translateY(-1px) scale(1.065)}
  :global(.animated-icons.balanced) .inlay:hover {transform:scale(1.035)}
  @media(forced-colors:active) {.inlay {color:CanvasText;outline:1px solid}}
</style>
