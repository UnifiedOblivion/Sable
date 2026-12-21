<script lang="ts" module>
  // Static artwork only. Prebuilt once at module scope so 15 Coast tiles on Appearance
  // do not allocate ~1,000 reactive Svelte each-blocks on mount.
  const PALETTES = [
    ['#23245f','#8470c0','#ffc3a7','#423775','#27204d','#101630','#f0cee8'],
    ['#102952','#3976ad','#a9dbf0','#234e81','#0b315e','#071a39','#baf3ff'],
    ['#39253f','#b05651','#ffcb87','#9b4c39','#542735','#261626','#ffe1a1'],
    ['#598ccc','#c2d7fb','#fff2df','#7f98c1','#465490','#1e2c5a','#fffdee'],
    ['#562358','#c45e8d','#ffdbba','#833d73','#482563','#231840','#ffe6de'],
  ]
  const SUNS = [561,275,380,595,434]
  const STARS_5 = Array.from({length:94}, (_, i) =>
    `<circle cx="${(i*331)%800}" cy="${(i*i*31+i*77)%231}" r="${i%8===2?.85:.43}" fill="#ced9ff" opacity="${.2+(i*7%11)/18}"/>`).join('')
  const STARS_MID = Array.from({length:64}, (_, i) =>
    `<circle cx="${i*277%800}" cy="${i*i*23%152}" r="${i%7===0?.94:.48}" opacity="${.18+i%6*.09}"/>`).join('')
  const AURORA_4 = Array.from({length:32}, (_, i) =>
    `<path d="M-30 ${76+i*4}C204 ${64+i*6} 159 ${208-i*4} 420 ${86+i*2} S662 ${26+i*3} 858 ${98-i*4}" stroke-width="${i===31?2:5}" opacity="${.05+.42*(i/31)**6}"/>`).join('')
  const STARS_0 = Array.from({length:38}, (_, i) =>
    `<circle cx="${(i*597)%800}" cy="${7+(i*39)%77}" r="${i%4===1?.85:.52}" opacity="${.55-i%4*.1}"/>`).join('')
  const ripplesFor = (sun: number, stroke: string) => Array.from({length:32}, (_, i) =>
    `<path d="M${sun+(i%2?1:-1)*(i*17%37)-30} ${141+i*2.7}h${12+i*73%36}" stroke="${stroke}" stroke-width="${i%3===1?1.1:.5}" opacity="${.48-i*.012}"/>`).join('')
  const RIPPLES = [ripplesFor(SUNS[0], PALETTES[0][6]), '', '', ripplesFor(SUNS[3], PALETTES[3][6])]
</script>
<script lang="ts">
  // Each finish has its own silhouette as well as a colour. The horizon
  // stays in the same band as the preview changes width.
  const id=$props.id()
  let {tone=0}:{tone?:number}=$props()
  const p=$derived(PALETTES[tone]??[])
  const sun=$derived(SUNS[tone]??561)
  const sky=$derived('url(#'+id+'-sky)')
  const sea=$derived('url(#'+id+'-sea)')
  const haze=$derived('url(#'+id+'-haze)')
  const land=$derived('url(#'+id+'-land)')
</script>
<svg viewBox="0 0 800 260" preserveAspectRatio="none" aria-hidden="true">
{#if tone===5}
  <defs>
    <radialGradient id={id+'-night'} cx=".68" cy=".53" r=".65" gradientTransform="translate(.68 .53) scale(1 1.38) translate(-.68 -.53)">
      <stop stop-color="#979ed2"/><stop offset=".25" stop-color="#40476c"/>
      <stop offset=".56" stop-color="#181d30"/><stop offset="1" stop-color="#080a11"/>
    </radialGradient>
    <linearGradient id={id+'-rim'} x1="0" y1=".1" x2="1" y2=".3">
      <stop stop-color="#626b94" stop-opacity="0"/><stop offset=".46" stop-color="#9faadc"/>
      <stop offset=".65" stop-color="#ffffff"/><stop offset=".71" stop-color="#e0e6ff"/>
      <stop offset="1" stop-color="#6571a5" stop-opacity=".12"/>
    </linearGradient>
    <radialGradient id={id+'-disc'} cx=".5" cy=".5" r=".5">
      <stop offset=".67" stop-color="#070810"/><stop offset=".93" stop-color="#151932"/>
      <stop offset=".984" stop-color="#383f65"/><stop offset="1" stop-color="#b7c5ff"/>
    </radialGradient>
    <radialGradient id={id+'-flare'}>
      <stop stop-color="#fff"/><stop offset=".12" stop-color="#d7e1ff" stop-opacity=".95"/>
      <stop offset=".47" stop-color="#a7b7ff" stop-opacity=".26"/><stop offset="1" stop-color="#a7b7ff" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="800" height="260" fill={'url(#'+id+'-night)'}/>
  {@html STARS_5}
  <g transform="rotate(-11 490 100)">
    {#each [42,24,12,6] as gap}
      <ellipse cx="456" cy="529" rx={540+gap} ry={425+gap} fill="none" stroke={'url(#'+id+'-rim)'} stroke-width=".65" opacity=".24"/>
    {/each}
    <ellipse cx="456" cy="529" rx="540" ry="425" fill={'url(#'+id+'-disc)'} stroke={'url(#'+id+'-rim)'} stroke-width="1.6"/>
    <ellipse cx="548" cy="110" rx="154" ry="36" fill={'url(#'+id+'-flare)'}/>
    <ellipse cx="548" cy="110" rx="31" ry="8" fill={'url(#'+id+'-flare)'}/>
  </g>
{:else if tone===1 || tone===2 || tone===4}
  <defs>
    <linearGradient id={id+'-sky'} x2=".15" y2="1">
      <stop stop-color={p[5]}/><stop offset=".55" stop-color={p[0]}/><stop offset="1" stop-color={p[1]}/>
    </linearGradient>
    <radialGradient id={id+'-haze'}>
      <stop stop-color="#fff"/><stop offset=".1" stop-color={p[6]}/>
      <stop offset=".45" stop-color={p[2]} stop-opacity=".58"/><stop offset="1" stop-color={p[1]} stop-opacity="0"/>
    </radialGradient>
    <linearGradient id={id+'-land'} x1=".1" y1=".1" x2=".56" y2="1">
      <stop stop-color={p[2]}/><stop offset=".32" stop-color={p[1]}/><stop offset=".69" stop-color={p[4]}/><stop offset="1" stop-color={p[5]}/>
    </linearGradient>
    <linearGradient id={id+'-rim'}>
      <stop stop-color={p[6]} stop-opacity=".05"/><stop offset=".45" stop-color={p[6]}/>
      <stop offset=".62" stop-color={p[2]}/><stop offset="1" stop-color={p[1]} stop-opacity="0"/>
    </linearGradient>
  </defs>
  <rect width="800" height="260" fill={sky}/>
  <g fill={p[6]}>{@html STARS_MID}</g>
  {#if tone===1}
    <ellipse cx="280" cy="134" rx="362" ry="165" fill={haze}/>
    <path d="M0 46 196 151 354 101 584 190 800 63V260H0Z" fill={land} opacity=".63"/>
    <path d="M800 66 630 144 514 60 353 168 282 149 0 230V260H800Z" fill={land}/>
    <path d="M514 60 584 195 352 168Z" fill={p[6]} opacity=".33"/>
    <path d="M514 60 455 175 352 168Z" fill={p[6]} opacity=".63"/>
    <path d="M0 105 124 156 201 133 471 260H0ZM800 101 642 198 591 167 393 260H800Z" fill={p[4]}/>
    <path d="M0 188 165 181 397 260H0ZM800 144 653 227 540 218 414 260H800Z" fill={p[5]}/>
  {:else if tone===2}
    <ellipse cx="390" cy="130" rx="465" ry="165" fill={haze}/>
    <path d="M0 153Q300 40 553 145T800 106V260H0Z" fill={land}/>
    <path d="M0 201C200 225 514 51 800 154V260H0Z" fill={land}/>
    <path d="M0 201C200 225 514 51 800 154" fill="none" stroke={'url(#'+id+'-rim)'} stroke-width="2"/>
    <path d="M0 135C222 110 486 294 800 186V260H0Z" fill={land}/>
    <path d="M0 135C222 110 486 294 800 186" fill="none" stroke={p[6]} opacity=".53"/>
    <path d="M0 207Q223 157 487 260H0ZM800 190Q493 207 417 260H800Z" fill={p[5]}/>
  {:else}
    <ellipse cx="580" cy="136" rx="286" ry="156" fill={haze}/>
    <g fill="none" stroke={'url(#'+id+'-rim)'}>{@html AURORA_4}</g>
    <path d="M0 123Q318 260 800 111V260H0Z" fill={land} opacity=".7"/>
    <path d="M0 181Q100 139 354 206T800 168V260H0Z" fill={p[5]}/>
  {/if}
{:else}
  <defs>
    <linearGradient id={id+'-sky'} x2="0" y2="1">
      <stop stop-color={p[0]}/><stop offset=".62" stop-color={p[1]}/><stop offset="1" stop-color={p[2]}/>
    </linearGradient>
    <linearGradient id={id+'-sea'} x2=".05" y2="1">
      <stop stop-color={p[2]}/><stop offset=".14" stop-color={p[1]}/><stop offset=".7" stop-color={p[3]}/><stop offset="1" stop-color={p[0]}/>
    </linearGradient>
    <radialGradient id={id+'-haze'}><stop stop-color={p[6]} stop-opacity=".74"/><stop offset="1" stop-color={p[2]} stop-opacity="0"/></radialGradient>
    <linearGradient id={id+'-land'} x1=".3" y1="0" x2=".74" y2="1">
      <stop stop-color={p[3]}/><stop offset="1" stop-color={p[5]}/>
    </linearGradient>
  </defs>
  <rect width="800" height="142" fill={sky}/>
  <ellipse cx={sun} cy="130" rx="380" ry="117" fill={haze}/>
  <path d="M10 84Q205 43 433 81Q338 59 10 84M362 87Q616 43 782 42Q692 53 362 87" fill={p[6]} opacity=".17"/>
  <g fill={p[6]}>
    {#if tone!==3}{@html STARS_0}{/if}
    <path class="sun" d={'M'+sun+' '+(tone===3?69:101)+'h.01'} stroke={p[6]} stroke-linecap="round" vector-effect="non-scaling-stroke"/>
  </g>
  <rect y="140" width="800" height="121" fill={sea}/>
  <ellipse cx={sun} cy="141" rx="126" ry="130" fill={haze} opacity=".62"/>
  {@html RIPPLES[tone] ?? ''}
  <path d="M0 140V82L84 96 162 73 229 96 260 91 286 103 352 86 400 108 432 117 500 130 574 140Z" fill={p[3]} opacity=".42"/>
  <path d="M800 140V55L752 76 694 81 651 110 614 113 563 127 508 140Z" fill={p[3]} opacity=".7"/>
  <path d="M800 165V86Q740 88 692 119C660 139 622 129 581 146L531 150Q653 151 800 165" fill={p[4]}/>
  <path d="M0 150V56L87 62 134 49Q174 47 221 77L280 107 358 123 406 139 464 145 315 151Z" fill={land}/>
  <path d="M0 64Q54 69 134 49L89 74 23 127 0 134ZM133 50Q186 65 216 98L136 66 70 95Z" fill={p[2]} opacity=".13"/>
  <path d="M0 171V86Q81 59 164 115C217 151 290 126 344 157L386 166Z" fill={p[4]}/>
  <path d="M800 126C751 123 719 163 664 162L576 172Q509 189 453 198L800 221Z" fill={land}/>
  <path d="M800 142C738 181 711 171 634 187L548 213 459 242 411 260H800Z" fill={p[5]}/>
  <path d="M0 116C112 177 146 128 226 170S313 198 398 216L543 260H0Z" fill={land}/>
  <path d="M0 128Q88 202 185 196T408 260H0Z" fill={p[5]}/>
{/if}
</svg>
<style>
  svg{position:absolute;inset:0;display:block;width:100%;height:100%;pointer-events:none;container-type:size}
  .sun{stroke-width:clamp(2px,10cqh,22px)}
</style>
