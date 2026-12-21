<script lang="ts" module>
  // Sample a globe through a fixed dot screen. The coastlines are in longitude
  // and latitude, so dots near the limb narrow as the earth turns.
  const TAU = Math.PI * 2
  const COAST_RINGS = [
    [-168,67,-145,71,-125,69,-106,73,-83,70,-79,57,-61,55,-53,46,-75,39,-81,25,-91,30,-98,22,-80,8,-102,16,-119,33,-126,49,-146,60],
    [-74,13,-49,3,-34,-6,-49,-25,-64,-46,-70,-55,-75,-23,-82,-6],
    [-73,79,-29,84,-17,74,-46,59,-56,69],
    [-17,15,-6,35,12,37,33,30,45,12,51,11,41,-6,35,-24,22,-35,14,-27,11,-3,3,5,-12,6],
    [-10,36,-9,44,6,51,11,60,25,71,48,65,69,73,114,75,145,70,175,66,154,56,131,44,120,25,108,20,105,8,90,23,79,7,69,22,57,26,48,16,36,31,26,39,17,44,11,42],
    [112,-22,133,-12,146,-15,154,-29,144,-39,128,-31,114,-35],
    [-8,50,-6,59,1,53],
    [45,-24,49,-13,50,-21],
  ].map(pts => {
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity
    for (let i = 0; i < pts.length; i += 2) {
      const x = pts[i], y = pts[i + 1]
      if (x < minX) minX = x; if (x > maxX) maxX = x
      if (y < minY) minY = y; if (y > maxY) maxY = y
    }
    return { pts, minX, maxX, minY, maxY }
  })
  function onLand(px: number, py: number) {
    let winding = 0
    for (let r = 0; r < COAST_RINGS.length; r++) {
      const ring = COAST_RINGS[r]
      if (px < ring.minX || px > ring.maxX || py < ring.minY || py > ring.maxY) continue
      const pts = ring.pts, len = pts.length
      let x1 = pts[len - 2], y1 = pts[len - 1]
      for (let i = 0; i < len; i += 2) {
        const x2 = pts[i], y2 = pts[i + 1]
        if (y1 <= py) {
          if (y2 > py && (x2 - x1) * (py - y1) - (px - x1) * (y2 - y1) > 0) winding++
        } else if (y2 <= py && (x2 - x1) * (py - y1) - (px - x1) * (y2 - y1) < 0) {
          winding--
        }
        x1 = x2; y1 = y2
      }
    }
    return winding !== 0
  }
  const GLOBE_POINTS = Array.from({length:33*33},(_,i)=>{
    const x=(i%33-16)/16.5, y=(Math.floor(i/33)-16)/16.5
    const z=Math.sqrt(Math.max(0,1-x*x-y*y))
    const light=Math.max(.08,.4+.45*z-.22*x-.34*y), limb=.52+.48*z
    return {x:72+x*69, y:72+y*69, z, lat:Math.asin(-y*.96+z*.28)*180/Math.PI,
      lon:Math.atan2(x,z*.96+y*.28)*180/Math.PI, aLand:light, aSea:.55*light, rLand:1.97*limb, rSea:1.04*limb}
  }).filter(p=>p.z>0)
</script>
<script lang="ts">
  import Icon from './Icon.svelte'
  import type { Prefs } from './shell'

  type Style = Prefs['interface_style']
  let {value, animate, balanced, duration, onchange}: {
    value: Style; animate: boolean; balanced: boolean; duration: number; onchange: (style:Style)=>void
  } = $props()
  const styles = [
    ['Sable','Polished glass'],
    ['Dither','Halftone light'],
    ['Focus','Quiet edges']
  ] as const
  let group: HTMLDivElement
  let globe = $state<HTMLCanvasElement>()
  let pointing = $state(false)
  let focused = $state(false)
  function key(e:KeyboardEvent) {
    const i = styles.findIndex(([s])=>s===value), n=styles.length
    const step = ['ArrowRight','ArrowDown'].includes(e.key) ? 1 : ['ArrowLeft','ArrowUp'].includes(e.key) ? -1 : 0
    const next = e.key==='Home'?0:e.key==='End'?n-1:step?(i+step+n)%n:-1
    if(next<0 || e.altKey || e.ctrlKey || e.metaKey)return
    e.preventDefault()
    group.querySelectorAll('button')[next].focus()
    onchange(styles[next][0])
  }

  let angle = -16
  $effect(()=>{
    const ctx=globe?.getContext('2d')
    if(!ctx)return
    const turn=animate && !balanced
    const goal=turn && (pointing || focused) ? 66 : -16
    const start=angle, span=duration*2.1, begun=performance.now()
    let frame=0
    function paint(now:number){
      if(!ctx)return
      const u=turn?Math.min(1,Math.max(0,(now-begun)/span)):1
      angle=start+(goal-start)*(1-(1-u)**3)
      ctx.clearRect(0,0,144,144)
      ctx.fillStyle='#fff'
      for(let i=0;i<GLOBE_POINTS.length;i++){
        const p=GLOBE_POINTS[i]
        const land=onLand(p.lon+angle,p.lat)
        ctx.globalAlpha=land?p.aLand:p.aSea
        ctx.beginPath()
        ctx.arc(p.x,p.y,land?p.rLand:p.rSea,0,TAU)
        ctx.fill()
      }
      if(u<1 && goal!==start)frame=requestAnimationFrame(paint)
    }
    paint(begun)
    return ()=>cancelAnimationFrame(frame)
  })
</script>

<div class="styles" role="radiogroup" aria-label="Interface style" tabindex="-1" bind:this={group} onkeydown={key}>
  {#each styles as [style,desc]}
    <button class={style} role="radio" aria-label={style} aria-checked={value===style} tabindex={value===style?0:-1}
      onclick={()=>onchange(style)} onpointerenter={()=>pointing=style==='Dither'} onpointerleave={()=>pointing=false}
      onfocus={()=>focused=style==='Dither'} onblur={()=>focused=false}>
      <span class="study" aria-hidden="true">
        {#if style==='Dither'}
          <canvas width="144" height="144" bind:this={globe}></canvas>
        {:else if style==='Sable'}
          <i class="lens"></i>
        {:else}
          <svg viewBox="0 0 80 80" fill="none" stroke="currentColor" stroke-width=".95">
            <g transform="rotate(30 40 40)">
            {#each Array(12) as _,i}
              <ellipse cx="40" cy="40" rx={36-i*2.93} ry="36" opacity={1-i*.058}/>
            {/each}
            </g>
          </svg>
        {/if}
      </span>
      <b>{style}</b><small>{desc}</small>
      <span class="state">{#if value===style}<Icon name="check" size={12}/>{/if}</span>
    </button>
  {/each}
</div>

<style>
  .styles {display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;container-type:inline-size}
  button {position:relative;display:flex;align-items:stretch;flex-direction:column;isolation:isolate;
    min-height:100px;gap:0;padding:13px 15px;text-align:left;overflow:hidden;
    border:1px solid var(--border-control);border-radius:var(--r-card);background:var(--panel);
    box-shadow:var(--well-shadow);transition:background-color var(--dur-panel),border-color var(--dur-std),box-shadow var(--dur-std)}
  button:hover:not(:disabled) {background-color:var(--bg-raised);color:var(--text);border-color:var(--border-strong)}
  button[aria-checked=true],button[aria-checked=true]:hover:not(:disabled) {
    background-color:color-mix(in oklab,var(--selection) 12%,var(--panel));
    border-color:var(--selection);box-shadow:inset 0 0 0 .5px var(--selection)}
  b {font-size:15px;letter-spacing:-.02em;font-weight:615}
  button small {color:var(--text-2);margin:1px 0 9px}
  .state {margin-top:auto;width:16px;height:16px;border-radius:50%;display:grid;place-items:center;
    box-shadow:inset 0 0 0 1px var(--border-strong);background:var(--track)}
  [aria-checked=true] .state {color:var(--action-ink);background:var(--action);box-shadow:none}
  .state :global(svg) {stroke-width:2.6;animation:tick var(--dur-panel) var(--ease-snap)}
  .study {position:absolute;display:grid;place-items:center;z-index:-1;right:5%;top:50%;translate:0 -50%;width:min(40%,92px);aspect-ratio:1;pointer-events:none}
  .study>* {width:100%;height:100%;transition:transform var(--tempo) var(--ease-out)}
  :global(.light) canvas {filter:invert(1)}
  .Dither .study::after {content:"";position:absolute;inset:-6%;background:radial-gradient(closest-side at 64% 64%,var(--live-wash),transparent)}
  .lens {border-radius:50%;background:
    radial-gradient(ellipse 44% 21% at 31% 11%,#fff9,transparent),
    radial-gradient(ellipse 70% 67% at 70% 28%,#0c092d 12%,#110c2b88 74%,transparent),
    linear-gradient(130deg,var(--live-pale),var(--live-deep) 33%,var(--live) 64%,#fff 77%,var(--live-deep));
    box-shadow:inset 0 1px 1px #fffc,inset 1px -2px 5px #100628,0 6px 14px -6px #07041280}
  .lens::after {content:"";position:absolute;inset:41% -7% 35%;border-radius:50%;rotate:-29deg;
    border-bottom:2px solid #fffc;box-shadow:0 4px 6px -3px var(--live),0 1px 0 #fff7}
  .Focus .study {color:var(--text-2);overflow:clip;border-radius:50%}
  :global(.animated-icons:not(.balanced)) button:is(:hover,:focus-visible) .lens {transform:rotate(-20deg) scale(1.03)}
  :global(.animated-icons:not(.balanced)) button:is(:hover,:focus-visible) .study svg {transform:rotate(45deg)}
  @container(max-width:670px) {
    button {padding:10px 11px;min-height:92px}
    .study {width:36%;right:4%;top:57%}
  }
  @media(forced-colors:active) {
    button[aria-checked=true] {outline:2px solid Highlight;outline-offset:-4px}
    .study {display:none}
  }
</style>
