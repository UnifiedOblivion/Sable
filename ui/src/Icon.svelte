<script lang="ts" module>
  /** One stroke weight and one 24 unit box for every glyph in Settings. */
  export const paths:Record<string,string> = {
    sidebar:'M5.5 4h13A2.5 2.5 0 0 1 21 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11A2.5 2.5 0 0 1 5.5 4ZM9 4v16M6 8h.1M6 12h.1',
    // The chapters of a long page.
    sparkle:'M10.5 4c.7 4.6 2.4 6.3 7 7-4.6.7-6.3 2.4-7 7-.7-4.6-2.4-6.3-7-7 4.6-.7 6.3-2.4 7-7ZM18.5 15.5c.3 1.9 1 2.6 3 3-2 .4-2.7 1.1-3 3-.4-1.9-1.1-2.6-3-3 1.9-.4 2.6-1.1 3-3Z',
    drop:'M12 3c3.8 4.4 6.5 7.7 6.5 11.2a6.5 6.5 0 0 1-13 0C5.5 10.7 8.2 7.4 12 3ZM8.8 14.5a3.3 3.3 0 0 0 2.7 3.2',
    motion:'M3 19C9.5 19 7.5 5 14 5M17.2 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M3 5h4M3 12h3M15 19h6',
    grid:'M5.5 4h3Q10 4 10 5.5v3Q10 10 8.5 10h-3Q4 10 4 8.5v-3Q4 4 5.5 4ZM15.5 4h3Q20 4 20 5.5v3q0 1.5-1.5 1.5h-3Q14 10 14 8.5v-3Q14 4 15.5 4ZM5.5 14h3q1.5 0 1.5 1.5v3Q10 20 8.5 20h-3Q4 20 4 18.5v-3Q4 14 5.5 14ZM17 14v6M14 17h6',
    chip:'M8.5 6h7Q18 6 18 8.5v7q0 2.5-2.5 2.5h-7Q6 18 6 15.5v-7Q6 6 8.5 6ZM10 10h4v4h-4ZM9.5 6V3m5 3V3m-5 18v-3m5 3v-3M6 9.5H3M6 14.5H3m18-5h-3m3 5h-3',
    side:'M5.5 4h13A2.5 2.5 0 0 1 21 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11A2.5 2.5 0 0 1 5.5 4ZM21 7.5h-2.5q-2.5 0-2.5 2.5v4q0 2.5 2.5 2.5H21M7 8.5h4M7 12h3',
    more:'M5.5 12h.01M12 12h.01M18.5 12h.01',
    sections:'M8 6h13M8 12h10M8 18h8M3 6h.5M3 12h.5M3 18h.5',
    command:'M8.5 8.5H5.7a2.8 2.8 0 1 1 2.8-2.8v12.6a2.8 2.8 0 1 1-2.8-2.8h12.6a2.8 2.8 0 1 1-2.8 2.8V5.7a2.8 2.8 0 1 1 2.8 2.8Z',
    lasso:'M5 17.5C-1 11.5 4 4 12.5 4 18 4 22 7.4 22 11.5c0 4.6-4.7 7.5-10.2 7.5M8.8 16.1c1.9.2 2.8 2.1 1.1 3.1-1.3.8-3.8.2-3.5-1.4.3-2 3.3-1.7 3.3.6 0 1.5-1.6 3-3.8 3.1',
    updates:'M5 7a8.5 8.5 0 1 1-1.2 7M4 3v5h5m3 0v8m-3-3 3 3 3-3',
    previous:'M15 5l-7 7 7 7',
    controls:'M3 7h5m4 0h9M3 17h9m4 0h5M8 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m4 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0',
    concise:'M4 7h16M7 12h10m-7 5h4',
    nib:'m16 3 5 5-9 10-9 3 3-9ZM4 20l5-5m4-9 5 5m-8 1.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3Z',
    tray:'M3 13l3-8h12l3 8v7H3ZM3 13h5l2 3h4l2-3h5M9 9h6',
    reply:'M3 10C3 1.5 21 1.5 21 10C21 15 17 18 11 18L5 21l1-5q-3-2-3-6ZM8 9.5v3M12 7v8m4-6.5v5',
    memo:'M7 3h10q3 0 3 3v12q0 3-3 3H7q-3 0-3-3V6q0-3 3-3ZM8 8h8M8 12h8M8 16h4',
    textScan:'M3 8V3h5m8 0h5v5m0 8v5h-5m-8 0H3v-5M7 8h10m-5 0v9',
    shelf:'M4 6l13-3 3 5M3 11l17-3 1 10-17 3ZM9 14l6-1',
    code:'M7 7 2 12l5 5m10-10 5 5-5 5M14 4l-4 16',
    mail:'M5 4.5h14q2.5 0 2.5 2.5v10q0 2.5-2.5 2.5H5Q2.5 19.5 2.5 17V7q0-2.5 2.5-2.5ZM3 6l7.7 6.6a2 2 0 0 0 2.6 0L21 6M3.5 18l5.2-5.3M20.5 18l-5.2-5.3',
    chat:'M8 4h8a6 6 0 0 1 6 6v2a6 6 0 0 1-6 6h-6l-6 3 1-5a6 6 0 0 1-3-5v-1a6 6 0 0 1 6-6Zm0 7h.2m3.8 0h.2m3.8 0h.2',
    memory:'M5 5.5A2.5 2.5 0 0 1 7.5 3h9A2.5 2.5 0 0 1 19 5.5V20a.8.8 0 0 1-1.2.7L12 17l-5.8 3.7A.8.8 0 0 1 5 20ZM9 8h6m-6 4h4',
    history:'M4 12a8 8 0 1 1 4 6.93L3 20l1.45-4.9A8 8 0 0 1 4 12ZM12 7.5V12l3 2',
    notes:'M10 21H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h9l4 4v2M14 3v5h5M8 8h2m-2 4h3m10.5 4.5a5 5 0 1 1-10 0 5 5 0 1 1 10 0ZM16.5 14v2.5l1.5 1',
    agents:'M5 4h14q3 0 3 3v10q0 3-3 3H5q-3 0-3-3V7q0-3 3-3ZM6 9l3 3-3 3m6-1v1m3-3v3m3-6v6',
    connectors:'m10 7 2.2-2.2a5 5 0 0 1 7 7L17 14m-3 3-2.2 2.2a5 5 0 1 1-7-7L7 10m1 6 8-8',
    search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6',
    appearance:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM13 3c-4 4 3 10-7 15M16 8.5v5M13.5 11h5',
    dock:'M3 14v3.5Q3 20 5.5 20h13Q21 20 21 17.5V14M6 11v4m6-10v10m6-6v6',
    notch:'M5.5 4h13A2.5 2.5 0 0 1 21 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-11A2.5 2.5 0 0 1 5.5 4ZM8 4v1q0 3 3 3h2q3 0 3-3V4M8 16.5h8',
    control:'M7 3.5h10a3.5 3.5 0 1 1 0 7H7a3.5 3.5 0 0 1 0-7Zm0 10h10a3.5 3.5 0 1 1 0 7H7a3.5 3.5 0 0 1 0-7ZM7 6.5V7.5m10 9v1',
    close:'M5 5l14 14M5 19 19 5', minimize:'M4 12h16',
    maximize:'M5.5 5.5h13v13h-13z', restore:'M5 8.5h10.5V19H5zM8.5 8.5V5H19v10.5h-3.5',check:'M4 12l5 5L20 6',
    up:'M5 15l7-7 7 7', down:'M5 9l7 7 7-7', right:'M9 5l7 7-7 7',
    folder:'M5.5 4.5h4L12 7h6.5Q21 7 21 9.5V17q0 2.5-2.5 2.5h-13Q3 19.5 3 17V7Q3 4.5 5.5 4.5ZM3 10h18',drive:'M3 14l3-9h12l3 9v5H3zm0 0h18m-4 2.5h1',
    plus:'M4 12h16M12 4v16', spacer:'M5 6v12m14-12v12M9 12h6', divider:'M12 4v16M6 9v6m12-6v6', app:'M5.5 4.5h13a2.5 2.5 0 0 1 2.5 2.5v10a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17V7a2.5 2.5 0 0 1 2.5-2.5ZM3 9h18M9 9v10',
    sound:'M3 9h4l5.5-5v16L7 15H3ZM16 8.5q3.4 3.5 0 7M18.8 5.4q6.3 6.6 0 13.2',
    wave:'M2.5 10.5v3m3-6v9M9 5v14m3-17v20m3-16v12m3.5-10v8m3-5.5v3',
    camera:'M3 8h4l2-3h6l2 3h4v11H3zM12 10.5a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 1 0 0-6.4Z',
    gear:'M10.3 2h3.4l.5 2.5 1.6.7 2.1-1.4 2.3 2.3-1.4 2.1.7 1.6 2.5.5v3.4l-2.5.5-.7 1.6 1.4 2.1-2.3 2.3-2.1-1.4-1.6.7-.5 2.5h-3.4l-.5-2.5-1.6-.7-2.1 1.4-2.3-2.3 1.4-2.1-.7-1.6-2.5-.5v-3.4l2.5-.5.7-1.6-1.4-2.1 2.3-2.3 2.1 1.4 1.6-.7ZM15.6 12a3.6 3.6 0 1 1-7.2 0 3.6 3.6 0 1 1 7.2 0Z',
    globe:'M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18ZM3 12h18M12 3c3.2 3 3.2 15 0 18M12 3c-3.2 3-3.2 15 0 18',
    wifi:'M2 8.8c6-5 14-5 20 0M5.4 12.3q6.6-5.5 13.2 0M8.5 15.6q3.5-2.9 7 0M12 19h.01',
    bluetooth:'M7 7l10 10-5 4V3l5 4L7 17',
    sun:'M12 8a4 4 0 1 0 0 8 4 4 0 1 0 0-8ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
    moon:'M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10Z',
    ethernet:'M3.5 4.5h17v12h-5v3h-7v-3h-5zM7.5 5v5m3-5v5m3-5v5m3-5v5',
    keyboard:'M3 6h18v12H3zM7 10h1m3 0h1m3 0h1M8 14h8',
    prev:'M7 5v14M19 5l-9 7 9 7z', next:'M17 5v14M5 5l9 7-9 7z', pause:'M8 5v14m8-14v14', play:'M7 4l13 8-13 8z',
    mic:'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21m-3.5 0h7',
    micoff:'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21m-3.5 0h7M4 3l16 18',
    mute:'M3 9h4l5-5v16l-5-5H3zM16 9l5 6m0-6-5 6',
    headphones:'M3 15v-3a9 9 0 0 1 18 0v3M3 13q0-1 1-1h2q1.5 0 1.5 1.5v5Q7.5 20 6 20H5q-2 0-2-2Zm18 0q0-1-1-1h-2q-1.5 0-1.5 1.5v5Q16.5 20 18 20h1q2 0 2-2Z',
    monitor:'M5 4h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM8 20.5h8M12 17v3.5', displayoff:'M5 4h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM8 20.5h8M12 17v3.5M8 7.5l8 6',
    lock:'M6 10h12v10H6zM8.5 10V7.5a3.5 3.5 0 0 1 7 0V10',
    key:'M13 8a5 5 0 1 0-10 0 5 5 0 1 0 10 0Zm-1.5 3.5L21 21m-6-6 3-3m0 6 3-3',
    secured:'M7 10V7a5 5 0 0 1 10 0v3M6 10h12q2 0 2 2v8q0 2-2 2H6q-2 0-2-2v-8q0-2 2-2Zm3 6 2 2 4-4',
    reroute:'M3 18h2q3 0 4-3l2-6q1-3 4-3h6m-4-4 4 4-4 4M3 6h3m8 12h5',
    capture:'M7 4H5Q3 4 3 6v12q0 2 2 2h2M17 4h2q2 0 2 2v12q0 2-2 2h-2M12 8v8',
    restart:'M20 12a8 8 0 1 1-2.6-5.9M20 4v5h-5', power:'M12 3v8M6.3 6.3a8 8 0 1 0 11.4 0',
    bin:'M4 7h16M9 7V4h6v3m-9 0 1 13h10l1-13M10 11v5m4-5v5',
    eye:'M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12Zm10-3a3 3 0 1 0 0 6 3 3 0 1 0 0-6Z',
    external:'M14 4h6v6m0-6-9 9M18 13.5V20H4V6h6.5', pin:'M14.2 3.6l6.2 6.2-1.9 1-3.3 3.3-.5 4.3L5.6 9.3l4.3-.5 3.3-3.3zM10.1 13.9 4 20',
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
    // Dictation history: a microphone beside lines of text, a take that failed, one tried
    // again, and the square that stops a recording playing.
    dictation:'M8 3.5A2.5 2.5 0 0 0 5.5 6v4a2.5 2.5 0 0 0 5 0V6A2.5 2.5 0 0 0 8 3.5ZM3 10.5a5 5 0 0 0 10 0M8 15.5V19m-2.5 0h5M16 7h5m-5 5h5m-3.5 5H21',
    alert:'M12 4 2.8 19.5h18.4ZM12 10v4.5m0 3v.01',
    retry:'M20 11.5a8 8 0 1 0-2.6 6.4M20 5v6.5h-6.5',
    stop:'M7.5 7.5h9v9h-9z',
    save:'M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6',
    trash:'M4 7h16M9 7V4h6v3m-9 0 1 13h10l1-13M10 11v5m4-5v5',
    download:'M12 4v11m0 0l-4-4m4 4l4-4M4 19h16',
    star:'M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9l-5.2 2.8 1-5.9L3.5 9.7l5.9-.8Z',
    note:'M6 3.5h8.5L18 7v13.5H6ZM14.5 3.5V7H18M9 11.5h6M9 15.5h4',
    bell:'M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 2h-15ZM10 21.5h4',
    timer:'M9 2.4h6M12 2.4v3.1M17.5 7.9l1.9-2M12 5.5a7.8 7.8 0 1 0 0 15.6 7.8 7.8 0 1 0 0-15.6ZM12 13.3l2.9-3.2M12 18.5a5 5 0 0 1-5-5',
    alarm:'M12 6.5a7 7 0 1 0 0 14 7 7 0 1 0 0-14ZM12 10v3.5l2.3 1.4M4.2 7l3-2.6M19.8 7l-3-2.6',
    // The resting Notch line: a day, the hour, and degrees.
    calendar:'M6 5h12q2.5 0 2.5 2.5v10q0 2.5-2.5 2.5H6q-2.5 0-2.5-2.5v-10Q3.5 5 6 5ZM3.5 10h17M8 3v4m8-4v4M8 14h.01m4 0h.01m4 0h.01',
    clock:'M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 1 0 0-17ZM12 7.5V12l3 2',
    thermometer:'M10 5.5a2 2 0 0 1 4 0v8.2a4 4 0 1 1-4 0ZM12 9v7.5m0 0h.01M17 6h3m-3 3.5h2'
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
