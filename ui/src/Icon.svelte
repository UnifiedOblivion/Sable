<script lang="ts" module>
  /** One stroke weight and one 24 unit box for every glyph in Settings. */
  export const paths:Record<string,string> = {
    agents:'M5 4h14q3 0 3 3v10q0 3-3 3H5q-3 0-3-3V7q0-3 3-3ZM6 9l3 3-3 3m6 0h5',
    connectors:'M14 6l4-4m0 8 4-4M11 5l8 8m-1-1-5 5a5 5 0 0 1-7-7l5-5M6 17l-4 4',
    search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6',
    appearance:'M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18Zm0 0v18m3-15v12m3-10v8',
    dock:'M3 5h18v14H3zM7 15h2m2 0h2m2 0h2',
    notch:'M2 5h4v3q0 3 3 3h6q3 0 3-3V5h4M4 18h16',
    control:'M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0Zm7 10a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0Z',
    close:'M5 5l14 14M5 19 19 5', minimize:'M4 12h16',check:'M4 12l5 5L20 6',
    up:'M5 15l7-7 7 7', down:'M5 9l7 7 7-7', right:'M9 5l7 7-7 7',
    folder:'M3 19V5h7l3 3h8v11z',drive:'M3 14l3-9h12l3 9v5H3zm0 0h18m-4 2.5h1',
    plus:'M4 12h16M12 4v16', spacer:'M5 6v12m14-12v12M9 12h6', divider:'M12 4v16M6 9v6m12-6v6', app:'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
    sound:'M3 9h4l5-5v16l-5-5H3zM16 8q4 4 0 8m3-11q7 7 0 14',
    wave:'M3 10v4m4.5-7v10M12 4v16m4.5-13v10M21 10v4',
    camera:'M3 8h4l2-3h6l2 3h4v11H3zM12 10.5a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 1 0 0-6.4Z',
    gear:'M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 1 0 0-7ZM12 2v3m0 14v3M4.9 4.9l2.2 2.2m9.8 9.8 2.2 2.2M2 12h3m14 0h3M4.9 19.1l2.2-2.2m9.8-9.8 2.2-2.2',
    globe:'M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18ZM3 12h18M12 3c3.2 3 3.2 15 0 18M12 3c-3.2 3-3.2 15 0 18',
    wifi:'M3 9.5q9-8 18 0M6.5 13.5q5.5-5 11 0M10 17.5q2-2 4 0',
    bluetooth:'M7 7l10 10-5 4V3l5 4L7 17',
    sun:'M12 8a4 4 0 1 0 0 8 4 4 0 1 0 0-8ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
    moon:'M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10Z',
    ethernet:'M4 4h16v10h-4v3H8v-3H4zM9 17v3m6-3v3M8 8v3m4-3v3m4-3v3',
    keyboard:'M3 6h18v12H3zM7 10h1m3 0h1m3 0h1M8 14h8',
    prev:'M7 5v14M19 5l-9 7 9 7z', next:'M17 5v14M5 5l9 7-9 7z', pause:'M8 5v14m8-14v14', play:'M7 4l13 8-13 8z',
    mic:'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21m-3.5 0h7',
    micoff:'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21m-3.5 0h7M4 3l16 18',
    mute:'M3 9h4l5-5v16l-5-5H3zM16 9l5 6m0-6-5 6',
    headphones:'M4 14v-2a8 8 0 0 1 16 0v2M4 14h3v6H4zm13 0h3v6h-3z',
    monitor:'M3 4h18v12H3zM8 20h8m-4-4v4', displayoff:'M3 4h18v12H3zM8 20h8m-4-4v4M8 7l8 6',
    lock:'M6 10h12v10H6zM8.5 10V7.5a3.5 3.5 0 0 1 7 0V10',
    key:'M13 8a5 5 0 1 0-10 0 5 5 0 1 0 10 0Zm-1.5 3.5L21 21m-6-6 3-3m0 6 3-3',
    secured:'M7 10V7a5 5 0 0 1 10 0v3M6 10h12q2 0 2 2v8q0 2-2 2H6q-2 0-2-2v-8q0-2 2-2Zm3 6 2 2 4-4',
    reroute:'M3 18h2q3 0 4-3l2-6q1-3 4-3h6m-4-4 4 4-4 4M3 6h3m8 12h5',
    capture:'M7 4H5Q3 4 3 6v12q0 2 2 2h2M17 4h2q2 0 2 2v12q0 2-2 2h-2M12 8v8',
    restart:'M20 12a8 8 0 1 1-2.6-5.9M20 4v5h-5', power:'M12 3v8M6.3 6.3a8 8 0 1 0 11.4 0',
    bin:'M4 7h16M9 7V4h6v3m-9 0 1 13h10l1-13M10 11v5m4-5v5',
    eye:'M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12Zm10-3a3 3 0 1 0 0 6 3 3 0 1 0 0-6Z',
    external:'M14 4h6v6m0-6-9 9M18 13.5V20H4V6h6.5',
    layers:'M12 3 3 8l9 5 9-5zM3 12l9 5 9-5M3 16l9 5 9-5',
    reset:'M4 12a8 8 0 1 0 2.6-5.9M4 4v5h5',
    cursor:'M5 3l6.2 17 2.4-6.2L20 11.4 5 3z',
    arrow:'M5 19L19 5M11 5h8v8',
    rect:'M4 6h16v12H4z',
    ellipse:'M12 5a9 7 0 1 0 0 14 9 7 0 1 0 0-14Z',
    highlighter:'M4 16.5l8.5-8.5 4.5 4.5-8.5 8.5H4v-4.5zM14 6.5l2.5-2.5 4.5 4.5-2.5 2.5',
    pen:'M16.5 3.5l4 4L8 20H4v-4L16.5 3.5z',
    redact:'M4 4h6v6H4zM14 4h6v6h-6zM9 9h6v6H9zM4 14h6v6H4zM14 14h6v6h-6z',
    type:'M5 6V4h14v2M12 4v16M9 20h6',
    step:'M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18ZM10.5 9.5L12 8v8',
    crop:'M6 2v14a2 2 0 0 0 2 2h14M18 22V8a2 2 0 0 0-2-2H2',
    undo:'M9 14L4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11',
    redo:'M15 14l5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13',
    copy:'M9 9h11v11H9zM5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1',
    save:'M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6',
    trash:'M4 7h16M9 7V4h6v3m-9 0 1 13h10l1-13M10 11v5m4-5v5',
    download:'M12 4v11m0 0l-4-4m4 4l4-4M4 19h16'
  }
  const glyphs:Record<string,string>={
    Volume:'sound',OutputDevice:'headphones','Output device':'headphones',MicMute:'mic','Mic mute':'mic',Brightness:'sun',
    DarkMode:'moon','Dark mode':'moon',Ethernet:'ethernet',Media:'play',WiFi:'wifi','Wi-Fi':'wifi',Bluetooth:'bluetooth',
    Lock:'lock',DisplayOff:'displayoff','Display off':'displayoff'}
  /** The glyph for a quick control, by its id or its name. */
  export const glyphFor=(name:string)=>glyphs[name]??'control'
</script>
<script lang="ts">
  import VoiceOrb from './VoiceOrb.svelte'
  import Optic from './Optic.svelte'
  let {name, size=17}:{name:string;size?:number}=$props()
</script>
{#if name === 'brand'}
  <VoiceOrb {size}/>
{:else if name.startsWith('suite') || ['film','waveMark','ask','jewel','record','web','badge'].includes(name)}
  <Optic name={name === 'waveMark' ? 'wave' : name} {size}/>
{:else}
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]}/></svg>
{/if}
