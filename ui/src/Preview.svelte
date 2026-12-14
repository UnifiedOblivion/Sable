<script lang="ts">
  // `box` lets a short host crop to the middle band and keep the full width.
  let { kind, live = false, calm = false, box = '0 0 192 52' }: {kind: string; live?: boolean; calm?:boolean; box?:string} = $props()
  let t = $state(1)
  $effect(() => {
    if (!live || calm) return
    let id = 0, previous = 0
    function frame(now: number) {
      if (now - previous >= 32) { t = now/1000; previous = now }
      id = requestAnimationFrame(frame)
    }
    id = requestAnimationFrame(frame)
    return () => cancelAnimationFrame(id)
  })
  function level(x:number, time:number) {
    return Math.sin(Math.PI*x)**0.8 * (.22 + .53*Math.sin(8*x+time*2)**2 + .25*Math.cos(21*x-time*3)**2)
  }
  function curve(layer:number,time:number) {
    return Array.from({length:97}, (_,i) => {
      const x=i/96
      const y=26+Math.sin(Math.PI*x)**1.2*(Math.sin((8+layer*1.2)*x+time*2+layer*.7)*15+Math.sin(x*20-time*3)*4)
      return (i?'L':'M')+(x*192)+' '+y
    }).join('')
  }
</script>
<svg viewBox={box} class:live aria-hidden="true">
  {#if kind === 'Aurora'}
    {#each [0,1,2,3,4] as layer}
      <path d={curve(layer,t)} stroke={layer===4?'white':'var(--live)'} fill={layer<2?'var(--live)':'none'} fill-opacity=".2" opacity={.48+layer*.12} stroke-width={layer===3?2:1.25}/>
    {/each}
  {:else}
    {#each Array(49) as _,i}
      {@const height = level(i/48,t)*20}
      {#if kind === 'StudioBars'}
        <rect x={i*3.9+1} y={25-height} width="1.8" height={2+height*2} rx=".9" fill="currentColor" opacity={.4+height*.03}/>
        <circle cx={i*3.9+1.9} cy={22-height} r=".8" fill="var(--live)" />
      {:else}
        {@const rows = Math.round(height/4)}
        {#each Array(rows*2+1) as _,j}
          <circle cx={i*3.9+2} cy={26+4*(j-rows)} r="1.23" fill="currentColor" opacity={.45+.1*Math.abs(j-rows)}/>
        {/each}
      {/if}
    {/each}
  {/if}
</svg>
<style>
 svg {width:84%;height:54px;filter:drop-shadow(0 2px 6px color-mix(in srgb,var(--live) 30%,transparent))}
 .live {height:78px;width: min(45%,310px)}
</style>
