<script lang="ts" module>
  import {getContext, setContext} from 'svelte'
  import {motionRate, type Incoming, type Prefs} from './shell'
  import {hex, ramp} from './accent'

  export type State='Listening'|'Searching'|'Thinking'|'Writing'|'Coding'|'Uploading'|'Syncing'|'Done'|'Attention'|'Speaking'|'Error'
  type Settings={readonly prefs:Prefs; readonly calm:boolean; readonly frames:Incoming['signal_frames']}
  const channel=Symbol('status lights')
  export function provideSignals(settings:Settings){setContext(channel,settings)}
</script>

<script lang="ts">
  let {state:kind,size=22,active=true,preview=false}: {state:State;size?:number;active?:boolean;preview?:boolean}=$props()
  const settings=getContext<Settings>(channel)
  const prefs=$derived(settings.prefs)
  const sheet=$derived(settings.frames?.find(([name])=>name===kind))
  const semantic=$derived(kind==='Attention'||kind==='Error')
  const color=$derived(semantic && sheet ? sheet[1] : prefs.signal_color==='Pearl'?0xdce6f4:prefs.signal_color==='Accent'?ramp(prefs.accent).live:sheet?.[1]??0xffffff)
  const glow=$derived(prefs.increase_contrast?0:prefs.signal_glow)
  const animate=$derived(active && !settings.calm && prefs.icon_micro_animations && prefs.signal_mode==='Matrix')
  const rate=$derived(motionRate[prefs.animation_speed])
  let canvas=$state<HTMLCanvasElement>()
  let visible=$state(false)
  $effect(()=>{
    if(!canvas || !animate)return
    const watch=new IntersectionObserver(([entry])=>visible=entry.isIntersecting)
    watch.observe(canvas)
    return ()=>{watch.disconnect();visible=false}
  })

  // The native renderer sends the same 9 × 9 frames once when Settings opens.
  // No canvas work for hidden pages or when a preview has finished playing.
  $effect(()=>{
    const ctx=canvas?.getContext('2d')
    const strip=sheet?.[2]
    if(!ctx || !strip)return
    const playing=animate && visible
    const speed=rate
    // Balanced motion shows every second frame: the same pace in half the steps.
    const skip=prefs.balanced_motion?2:1
    const bloom=glow
    const rgb=[color>>16,(color>>8)&255,color&255]
    const palette=Array.from({length:16},(_,i)=>{
      const mix=Math.max(0,i/15-.68)*(semantic?.75:2.63)
      return 'rgb('+rgb.map(c=>Math.round(c+(255-c)*mix)).join(' ')+')'
    })
    const dot=(x:number,y:number,r:number,alpha:number,paint:string)=>{
      ctx.fillStyle=paint
      ctx.globalAlpha=alpha
      ctx.beginPath()
      ctx.arc(x,y,r,0,Math.PI*2)
      ctx.fill()
    }
    let timer:number|undefined
    let tick=0
    function draw(){
      if(!ctx || !strip)return
      const frame=playing && (!preview || tick<64) ? tick%32+1 : 0
      ctx.clearRect(0,0,88,88)
      for(let i=0;i<81;i++){
        const light=parseInt(strip[frame*81+i],16)
        const level=light/15, x=12+i%9*8, y=12+Math.floor(i/9)*8
        if(light>=8 && bloom)dot(x,y,6,level*bloom*.3,palette[0])
        dot(x,y,2.32+level*(size<=22?1.36:.9),.13+level*.87,palette[light])
      }
      if(frame){tick+=skip;timer=window.setTimeout(draw,50*skip/speed)}
    }
    function sync(){clearTimeout(timer);if(!document.hidden)draw()}
    sync()
    if(playing)document.addEventListener('visibilitychange',sync)
    return ()=>{clearTimeout(timer);document.removeEventListener('visibilitychange',sync)}
  })
</script>

{#if sheet && prefs.signal_mode!=='Classic'}
  <canvas aria-hidden="true" bind:this={canvas} width="88" height="88"
    style:--size={size+'px'} style:--led={hex(color)} style:--glow={glow}></canvas>
{/if}

<style>
  canvas{display:block;flex:none;width:var(--size);height:var(--size);border-radius:26%;
    background:radial-gradient(ellipse at 50% 48%,color-mix(in srgb,var(--led) calc(var(--glow)*23%),transparent),transparent 88%),linear-gradient(#14151a,#07080b);
    box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--led) 24%,#ffffff12),inset 0 1px #ffffff24,0 1px 2px #0003,
      0 2px calc(var(--size)*.52) color-mix(in srgb,var(--led) calc(var(--glow)*26%),transparent)}
</style>
