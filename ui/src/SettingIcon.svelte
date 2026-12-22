<script lang="ts" module>
  // The accent option reuses the user's accent. The category palette keeps
  // related controls together when several settings are visible at once.
  const pigments: Record<string, string> = {
    memory:'#6273da', history:'#387eeb', notes:'#d49521',appearance:'#9565fa', dock:'#428dff', notch:'#5869f4', search:'#19a6f3',
    wave:'#ac69ff', control:'#0fbe9f', eye:'#eb9130', agents:'#18b7c3',
    connectors:'#727afa', updates:'#8891ad', layers:'#7376ee',
    sound:'#4992fa', headphones:'#5778f3', mic:'#dd5987', sun:'#ee9524',
    moon:'#8054dd', ethernet:'#29aca4', play:'#dc4d76', wifi:'#219cfa',
    bluetooth:'#3d7bfd', lock:'#838ba8', displayoff:'#6572a9', monitor:'#5384f0',
    app:'#8885bc', folder:'#25a6de', drive:'#8592ac', dictation:'#d9578f', side:'#3f8df0'
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte'
  let {name, size=24}: {name:string; size?:number} = $props()
  const id = $props.id()
  const face = `url(#${id}-face)`
  const gem = `url(#${id}-gem)`
</script>

<!-- The parent text names the destination. The monochrome version and
     Windows contrast themes use the same silhouettes without a backplate. -->
<span class="setting-symbol" style:--pigment={pigments[name] ?? '#877de6'} style:--edge="{size}px" aria-hidden="true">
  <span class="outline"><Icon name={name==='updates'?'gear':name} size={Math.round(size*.77)}/></span>
  <svg class="art" viewBox="0 0 32 32" fill={face} stroke-linejoin="round" stroke-linecap="round">
    <defs>
      <!-- A horizontal or vertical stroke has no bounding-box area. Anchor the
           highlight to the icon, so fine rules remain visible in WebView2. -->
      <linearGradient id="{id}-face" gradientUnits="userSpaceOnUse" x1="8" y1="1" x2="15" y2="31">
        <stop stop-color="#fff"/>
        <stop offset=".45" stop-color="#fafbff"/>
        <stop offset="1" stop-color="var(--pearl)"/>
      </linearGradient>
      <radialGradient id="{id}-gem" cx=".29" cy=".12" r=".97">
        <stop stop-color="var(--ice)"/>
        <stop offset=".44" stop-color="var(--dye)"/>
        <stop offset=".84" stop-color="var(--shadow)"/>
        <stop offset="1" stop-color="var(--night)"/>
      </radialGradient>
    </defs>
    {#if name==='appearance'}
      <circle cx="16" cy="16" r="11.3" fill={gem} stroke={face} stroke-width="2"/>
      <path d="M18 5.4C12.4 8.5 20.2 17 12.6 21.2Q10 23 8 22.4C1.9 14.2 8.8 3.4 18 5.4Z"/>
      <path class="spark" d="M21 10.4C21.2 13.6 22.5 14.6 25 15C22.5 15.4 21.2 16.5 21 19.6C20.6 16.5 19.4 15.4 17 15C19.4 14.6 20.6 13.6 21 10.4Z"/>
    {:else if name==='dock'}
      <path d="M5.3 16.5h21.4l2 6.3q.8 3-2.4 3H5.7q-3.2 0-2.4-3Z" fill={gem} stroke="var(--pearl)" stroke-width="1.4"/>
      <path d="M4.6 22.8h22.8" fill="none" stroke="white" stroke-width="1.6"/>
      <rect x="4" y="11.5" width="6" height="8" rx="1.9" fill="var(--ice)"/>
      <rect class="lift" x="11.6" y="6" width="8.8" height="13.5" rx="2.4"/>
      <rect x="22" y="11.5" width="6" height="8" rx="1.9" fill="var(--ice)"/>
    {:else if name==='notch'}
      <rect x="3.7" y="6" width="24.6" height="20" rx="4.4" fill={gem}/>
      <path d="M4 23C8 17 13 14 18 17S25 15 28 13V22Q28 26 24 26H8Q4 26 4 23Z" fill="var(--ice)" opacity=".76"/>
      <path d="M10 6H22V9Q22 12 19 12H13Q10 12 10 9Z" fill="#101022"/>
      <circle class="spark" cx="18.6" cy="8.8" r="1.1" fill="var(--ice)"/>
      <rect x="3.7" y="6" width="24.6" height="20" rx="4.4" fill="none" stroke={face} stroke-width="1.9"/>
    {:else if name==='side'}
      <!-- The same screen as the Notch, with the tab on its side edge. -->
      <rect x="3.7" y="6" width="24.6" height="20" rx="4.4" fill={gem}/>
      <path d="M4 22C9 15 14 20 18 15.5S24 9 28 9.5V22Q28 26 24 26H8Q4 26 4 22Z" fill="var(--ice)" opacity=".6"/>
      <path d="M28 9.5H24Q20.5 9.5 20.5 13v6Q20.5 22.5 24 22.5h4Z" fill="#101022"/>
      <rect class="spark" x="23" y="12.6" width="2.7" height="2.7" rx="1.35" fill="var(--ice)"/>
      <rect x="23" y="16.8" width="2.7" height="2.7" rx="1.35" fill="var(--dye)"/>
      <rect x="3.7" y="6" width="24.6" height="20" rx="4.4" fill="none" stroke={face} stroke-width="1.9"/>
    {:else if name==='search'}
      <path d="M19.5 19.5L26.4 26.4" stroke={face} stroke-width="4.4"/>
      <circle cx="13.6" cy="13.6" r="8.8" fill={gem} stroke={face} stroke-width="3"/>
      <path d="M8.2 13a5.5 5.5 0 0 1 5-4.8" fill="none" stroke="white" stroke-width="1.6" opacity=".88"/>
    {:else if name==='memory'}
      <path d="M9 7a2.4 2.4 0 0 1 2.4-2.4h10.2A2.4 2.4 0 0 1 24 7v17l-7-3-8 4Z" fill={gem} stroke={face} stroke-width="1.5" opacity=".72" transform="rotate(11 16 16)"/>
      <path d="M7 9a2.5 2.5 0 0 1 2.5-2.5h10A2.5 2.5 0 0 1 22 9v17.5l-7.5-4.4L7 26.5Z" fill={face}/>
      <path d="M11 12h7m-7 4h4.5" fill="none" stroke="#4f5baf" stroke-width="1.9"/>
    {:else if name==='history'}
      <path d="M5 16a11 11 0 1 1 5.5 9.5L4 27l1.7-6A11 11 0 0 1 5 16Z" fill={gem} stroke={face} stroke-width="2.35"/>
      <path d="M16 9.8V16l4.3 2.7" fill="none" stroke={face} stroke-width="2.8"/>
    {:else if name==='dictation'}
      <!-- A written sheet, and the microphone it came from. -->
      <rect x="12.2" y="4.6" width="16" height="21" rx="3.2" fill={gem} stroke={face} stroke-width="1.6"/>
      <path d="M17 10.4h7M17 15h7M20 19.6h4" fill="none" stroke={face} stroke-width="1.9"/>
      <rect x="5" y="9.4" width="7.6" height="12.4" rx="3.8" stroke="var(--shadow)" stroke-width="1.2"/>
      <path d="M2.8 18.4a6 6 0 0 0 12 0M8.8 24.6v3" fill="none" stroke={face} stroke-width="2.3"/>
    {:else if name==='wave'}
      {#each [5,12,19,25,15,10,5] as height,i}
        <rect class="wave" style:--i={i} x={2.55+4*i} y={(32-height)/2} width="2.9" {height} rx="1.45" fill={i===0||i===6?'var(--ice)':face}/>
      {/each}
    {:else if name==='control'}
      {#each [10,22] as x,i}
        <rect x="4" y={6+12*i} width="24" height="8" rx="2.4" fill={i?gem:face} stroke="var(--pearl)" stroke-width=".9"/>
        <rect x={x-3.4} y={7.3+12*i} width="6.8" height="5.4" rx="1.5" fill={i?face:gem}/>
      {/each}
    {:else if name==='eye'}
      <path d="M2.5 16C10 3.2 22 3.2 29.5 16C22 28.8 10 28.8 2.5 16Z"/>
      <circle cx="16" cy="16" r="7" fill={gem}/>
      <circle cx="16" cy="16" r="3.7" fill="#171422"/>
      <circle cx="14.1" cy="13.9" r="1.8" fill="white"/>
    {:else if name==='agents'}
      <rect x="3.8" y="6.1" width="24.4" height="19.8" rx="4.8" fill="var(--night)" stroke={face} stroke-width="1.9"/>
      <path d="m8.4 12.2 4.4 4-4.4 4.1" fill="none" stroke={face} stroke-width="2.6"/>
      <path d="M16 18v2m4-5v5m4-8v8" fill="none" stroke="var(--ice)" stroke-width="2.2"/>
      <circle class="spark" cx="25.6" cy="7.3" r="3.5" fill="var(--ice)" stroke="var(--shadow)" stroke-width="1.5"/>
    {:else if name==='connectors'}
      <g transform="rotate(-45 16 16)" fill="none" stroke-width="3.3">
        <path d="M13.8 10.2H8.6a5.8 5.8 0 1 0 0 11.6h5.2" stroke={face}/>
        <path d="M18.2 10.2h5.2a5.8 5.8 0 0 1 0 11.6h-5.2" stroke="var(--ice)"/>
        <path d="M10 16h12" stroke="white"/>
      </g>
    {:else if name==='updates'}
      <g class="gear">
        {#each [0,45,90,135] as a}
          <rect x="13.4" y="2.1" width="5.2" height="27.8" rx="1" transform="rotate({a} 16 16)"/>
        {/each}
        <circle cx="16" cy="16" r="10.2"/>
        <circle cx="16" cy="16" r="6.8" fill="var(--night)"/>
        <circle cx="16" cy="16" r="4.9" fill={gem} stroke="var(--ice)" stroke-width="1.2"/>
      </g>
    {:else if name==='notes'}
      <!-- A written sheet, and the alert that rides with it. -->
      <path d="M8 4.5h12.5L25 9v16.3q0 2.2-2.2 2.2H8q-2.2 0-2.2-2.2V6.7Q5.8 4.5 8 4.5Z"/>
      <path d="M20.5 4.5V9H25" fill="none" stroke="var(--shadow)" stroke-width="1.4"/>
      <path d="M10 13.5h9M10 18h10M10 22.5h5" fill="none" stroke="var(--shadow)" stroke-width="2"/>
      <circle cx="23.3" cy="22.8" r="6.1" fill={gem} stroke="var(--ice)" stroke-width="1.5"/>
      <path d="M23.3 19.5v3.3l2.5 1.5" fill="none" stroke={face} stroke-width="1.7"/>
    {:else if name==='layers'}
      <path d="m4 21 12 6 12-6M4 16l12 6 12-6" fill="none" stroke="var(--pearl)" stroke-width="2"/>
      <path d="m3 11 13-6 13 6-13 6z"/>
    {:else if name==='sound'}
      <path d="M4 12.5H9L16.5 6V26L9 19.5H4Z"/>
      <path d="M20.5 12Q24 16 20.5 20M24 8.5Q31 16 24 23.5" stroke={face} stroke-width="2.5" fill="none"/>
    {:else if name==='headphones'}
      <path d="M5.5 21V16a10.5 10.5 0 0 1 21 0v5" stroke={face} stroke-width="3" fill="none"/>
      <rect x="4" y="15" width="7.5" height="11.5" rx="3"/>
      <rect x="20.5" y="15" width="7.5" height="11.5" rx="3"/>
    {:else if name==='mic'}
      <rect x="11.2" y="3.5" width="9.6" height="15.8" rx="4.8"/>
      <path d="M7.6 15a8.4 8.4 0 0 0 16.8 0M16 23.4v4.2" fill="none" stroke={face} stroke-width="2.6"/>
    {:else if name==='sun'}
      <circle cx="16" cy="16" r="6.8"/>
      {#each [0,45,90,135] as a}
        <path d="M16 3.3v2.8M16 25.9v2.8" transform="rotate({a} 16 16)" stroke="var(--ice)" stroke-width="2.6"/>
      {/each}
    {:else if name==='moon'}
      <path d="M13.9 4.6C-.9 7.5 2.8 29 17.4 27.2Q24.6 26.4 27 19.3C17 22 9.5 13.4 13.9 4.6Z"/>
      <path d="M22 4l1.1 4.7L27 10l-3.9 1.3L22 16l-1.3-4.7L17 10l3.7-1.3Z" fill="var(--ice)"/>
    {:else if name==='ethernet'}
      <path d="M5 6H27V21H21V25H11V21H5Z" fill="var(--night)" stroke={face} stroke-width="2.4"/>
      <path d="M10 8v6m4-6v6m4-6v6m4-6v6" fill="none" stroke="var(--pearl)" stroke-width="2.1"/>
    {:else if name==='play'}
      <path d="M9.5 6Q9.5 3.9 11.8 5.3L27 14.7Q29.2 16 27 17.4L11.8 26.7Q9.5 28 9.5 25.8Z"/>
    {:else if name==='wifi'}
      <path d="M3 11Q16 .4 29 11L26 14.4Q16 6.1 6 14.4ZM7.5 16.6Q16 9.4 24.5 16.6L21.6 20.1Q16 15.2 10.4 20.1ZM12 22.3Q16 19 20 22.3L16 27Z"/>
    {:else if name==='bluetooth'}
      <path d="M8.8 9 23 22 15.2 28V4L23 10 8.8 23" fill="none" stroke={face} stroke-width="2.7"/>
    {:else if name==='lock'}
      <path d="M10 15v-4a6 6 0 0 1 12 0v4" fill="none" stroke={face} stroke-width="2.8"/>
      <rect x="6.7" y="13" width="18.6" height="14" rx="3.4"/>
      <path d="M16 19v3" stroke="var(--shadow)" stroke-width="3.5"/>
    {:else if name==='displayoff' || name==='monitor'}
      <rect x="4" y="5.6" width="24" height="16.7" rx="3.2" stroke={face} stroke-width="2.2" fill={gem}/>
      <path d="M16 23V26M11 26H21" stroke={face} stroke-width="2.5"/>
      {#if name==='displayoff'}<path d="M10 9.8 22 18.1" stroke={face} stroke-width="2.1"/>{/if}
    {:else if name==='folder'}
      <path d="M3 10Q3 7 6 7H13L16 10H26Q29 10 29 13V22Q29 25 26 25H6Q3 25 3 22Z"/>
      <path d="M4 14H28V22Q28 24 26 24H6Q4 24 4 22Z" fill="var(--ice)"/>
    {:else if name==='drive'}
      <path d="M4 20 7 6H25L28 20Z"/>
      <rect x="3.9" y="17" width="24.2" height="9" rx="3" stroke={face} stroke-width="1.7" fill="var(--shadow)"/>
      <circle cx="22.5" cy="21.5" r="1.7"/>
    {:else}
      <rect x="8.5" y="5" width="19" height="18" rx="4" fill={gem} stroke="var(--ice)" stroke-width="1.8"/>
      <rect x="4.5" y="10" width="19" height="17" rx="3.6" fill={gem} stroke={face} stroke-width="2"/>
      <path d="M5 15h18M9 19h6m-6 4h9" stroke={face} stroke-width="1.8"/>
    {/if}
  </svg>
</span>

<style>
  .setting-symbol {
    --dye:var(--pigment);
    --pearl:color-mix(in srgb,var(--dye) 23%,#fff);
    --ice:color-mix(in srgb,var(--dye) 31%,#d9fdff);
    --night:color-mix(in srgb,var(--dye) 15%,#09091a);
    --shadow:color-mix(in srgb,var(--dye) 46%,#070718);
    flex:none;
    width:var(--edge);
    height:var(--edge);
    display:grid;
    place-items:center;
  }
  .art,.outline {grid-area:1/1;display:block}
  .outline {display:none}
  .art {
    box-sizing:border-box;
    width:100%;
    height:100%;
    border:1px solid transparent;
    border-radius:27%;
    background:
      radial-gradient(120% 86% at 32% 0%,color-mix(in srgb,var(--pearl) 27%,transparent),transparent 67%) padding-box,
      linear-gradient(160deg,color-mix(in srgb,var(--dye) 83%,#100d26),var(--shadow) 61%,var(--night)) padding-box,
      linear-gradient(162deg,var(--ice),var(--dye) 28%,var(--shadow) 65%,color-mix(in srgb,var(--dye) 76%,white)) border-box;
    box-shadow:0 1px 2px #03001244,inset 0 -1px 2px #0401144a;
    transition:filter var(--dur-fast),transform var(--dur-std) var(--ease-out);
  }
  :global(.window.light) .art {
    box-shadow:0 1px 2px #15183328,inset 0 -1px 2px #04011432;
  }
  :global(.window.tint-icons) .setting-symbol {--dye:var(--live)}
  :global(nav button:is(:hover,:focus-visible)) .art {filter:brightness(1.13)}
  :global(.animated-icons nav button:active) .art {transform:scale(.94)}
  :global(.animated-icons:not(.balanced,.focus) nav button:is(:hover,:focus-visible)) .setting-symbol {
    animation:seat var(--tempo) var(--ease-out)
  }
  :global(.animated-icons.focus nav button:is(:hover,:focus-visible)) .setting-symbol,
  :global(.animated-icons.balanced nav button:is(:hover,:focus-visible)) .setting-symbol {
    animation:brighten var(--tempo) var(--ease-out)
  }
  :global(.animated-icons:not(.balanced) nav button:is(:hover,:focus-visible)) :is(.spark,.lift,.wave) {
    transform-box:fill-box;transform-origin:center;animation:glint calc(1.5 * var(--tempo)) var(--ease-out)
  }
  :global(.animated-icons:not(.balanced) nav button:is(:hover,:focus-visible)) .wave {
    animation-name:voice;animation-delay:calc(var(--i) * var(--tempo) * .08)
  }
  :global(.animated-icons:not(.balanced) nav button:is(:hover,:focus-visible)) .lift {animation-name:hop}
  :global(.animated-icons:not(.balanced) nav button:is(:hover,:focus-visible)) .gear {transform-origin:center;animation:turn var(--tempo) var(--ease-out)}
  @keyframes turn {from {transform:rotate(-45deg)}}
  @keyframes seat {35%{translate:0 -1px;scale:1.07}}
  @keyframes brighten {45%{filter:brightness(1.24)}}
  @keyframes glint {38%{scale:1.42}}
  @keyframes hop {40%{translate:0 -3px}}
  @keyframes voice {28%{scale:1 .48} 54%{scale:1 1.12}}
  :global(.window.mono) .art {display:none}
  :global(.window.mono) .outline {display:grid;color:var(--text-2)}
  :global(.window.mono nav .current) .outline {color:var(--live-2)}
  :global(.window.still) .art {transition:none}
  @media(forced-colors:active) {
    .art {display:none}
    .outline {display:grid;color:CanvasText}
  }
</style>
