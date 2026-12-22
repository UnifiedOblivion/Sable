<script lang="ts" module>
  import {getContext, setContext} from 'svelte'
  import {motionRate, type Incoming, type Prefs} from './shell'
  import {hex, ramp} from './accent'

  export type State='Listening'|'Searching'|'Thinking'|'Writing'|'Coding'|'Uploading'|'Syncing'|'Done'|'Attention'|'Speaking'|'Error'|'Timer'
  // Same 9 × 9 rim and clockwise sweep as Canvas::countdown_tile.
  function countdown(share:number):[string,number,string]{
    const pattern=Array.from({length:81},(_,i)=>{
      const x=i%9-4,y=Math.floor(i/9)-4,r=Math.hypot(x,y)
      if(Math.abs(r-3.45)>.52)return r===0?'9':'0'
      return (Math.atan2(x,-y)/(2*Math.PI)+1)%1<share?'f':'3'
    }).join('')
    return ['Timer',0xffb448,pattern]
  }
  type Settings={readonly prefs:Prefs; readonly calm:boolean; readonly frames:Incoming['signal_frames']}
  const channel=Symbol('status lights')
  export function provideSignals(settings:Settings){setContext(channel,settings)}
</script>

<script lang="ts">
  import Optic from './Optic.svelte'
  import Icon from './Icon.svelte'
  import {restOf} from './rest'
  let {state:kind,size=22,active=true,preview=false,share=1}: {state:State;size?:number;active?:boolean;preview?:boolean;share?:number}=$props()
  const settings=getContext<Settings>(channel)
  const prefs=$derived(settings.prefs)
  const sheet=$derived(kind==='Timer'?countdown(share):settings.frames?.find(([name])=>name===kind))
  const classic:Partial<Record<State,string>>={Attention:'AgentWaiting',Coding:'AgentWorking',Done:'AgentCompleted',Error:'AgentError',Searching:'suite2'}
  const symbol=$derived(classic[kind])
  const semantic=$derived(kind==='Attention'||kind==='Error'||kind==='Timer')
  const color=$derived(semantic && sheet ? sheet[1] : prefs.signal_color==='Pearl'?0xdce6f4:prefs.signal_color==='Accent'?ramp(prefs.accent).live:sheet?.[1]??0xffffff)
  const glow=$derived(prefs.increase_contrast?0:prefs.signal_glow)
  const rest=restOf()
  const animate=$derived(kind!=='Timer' && active && !settings.calm && !rest.on && prefs.icon_micro_animations && prefs.signal_mode==='Matrix')
  const rate=$derived(motionRate[prefs.animation_speed])
  let canvas=$state<HTMLCanvasElement>()
  let visible=$state(false)
  let disclosed=$state(true)
  $effect(()=>{
    const el=canvas
    if(!el)return
    const details=el.closest('details')
    if(!details){disclosed=true;return}
    const sync=()=>disclosed=details.open
    sync()
    details.addEventListener('toggle',sync)
    return ()=>details.removeEventListener('toggle',sync)
  })
  $effect(()=>{
    if(!canvas || !animate || !disclosed)return
    const watch=new IntersectionObserver(([entry])=>visible=entry.isIntersecting)
    watch.observe(canvas)
    return ()=>{watch.disconnect();visible=false}
  })

  // The native renderer sends the same 9 × 9 frames once when Settings opens.
  // No canvas work for hidden pages, closed disclosures or finished previews.
  const TAU=Math.PI*2
  $effect(()=>{
    if(!disclosed)return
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
    const scaleR=size<=22?1.36:.9
    const dot=(x:number,y:number,r:number,alpha:number,paint:string)=>{
      ctx.fillStyle=paint
      ctx.globalAlpha=alpha
      ctx.beginPath()
      ctx.arc(x,y,r,0,TAU)
      ctx.fill()
    }
    let timer:number|undefined
    let tick=0
    function draw(){
      if(!ctx || !strip)return
      const frame=playing && (!preview || tick<64) ? tick%32+1 : 0
      const base=frame*81
      ctx.clearRect(0,0,88,88)
      for(let i=0;i<81;i++){
        const ch=strip.charCodeAt(base+i)
        const light=ch<=57?ch-48:(ch|32)-87
        const level=light/15, x=12+(i%9)*8, y=12+((i/9)|0)*8
        if(light>=8 && bloom)dot(x,y,6,level*bloom*.3,palette[0])
        dot(x,y,2.32+level*scaleR,.13+level*.87,palette[light])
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
{:else if kind==='Timer'}
  <svg class="timer" width={size} height={size} viewBox="0 0 20 20" stroke="currentColor" fill="none" stroke-linecap="round" stroke-width="2" aria-hidden="true">
    <circle cx="10" cy="10" r="8.1" opacity=".23"/>
    <circle cx="10" cy="10" r="8.1" transform="rotate(-90 10 10)" pathLength="1" stroke-dasharray="{share} 1"/>
    <path d="M10 6v4l3.4 2" stroke-width="1.6"/>
  </svg>
{:else if symbol}
  <Optic name={symbol} {size} active={prefs.signal_mode==='Classic' && !settings.calm && prefs.icon_micro_animations && active && kind!=='Done' && kind!=='Error'}/>
{:else}
  <Icon name={kind==='Speaking'?'sound':kind==='Listening'?'mic':kind==='Writing'?'nib':kind==='Thinking'?'reply':kind==='Syncing'?'updates':'external'} {size}/>
{/if}

<style>
  .timer{color:var(--timer,#ffb448);display:block;flex:none}
  canvas{display:block;flex:none;width:var(--size);height:var(--size);border-radius:26%;
    background:radial-gradient(ellipse at 50% 48%,color-mix(in srgb,var(--led) calc(var(--glow)*23%),transparent),transparent 88%),linear-gradient(#14151a,#07080b);
    box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--led) 24%,#ffffff12),inset 0 1px #ffffff24,0 1px 2px #0003,
      0 2px calc(var(--size)*.52) color-mix(in srgb,var(--led) calc(var(--glow)*26%),transparent)}
</style>
