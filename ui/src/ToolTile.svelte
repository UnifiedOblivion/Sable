<script lang="ts" module>
  /** The tools in their fixed places, as `suite_pose` counts them. */
  const TOOLS=['wave','camera','search','gear','drive','sound','music','film','ask','web','record']
  /** One hue for each kind of thing, the same as `tiles::dye`. What is Sable's own wears the accent. */
  const hues:Record<string,string>=Object.fromEntries(([
    ['#3d9bff','wifi bluetooth web globe ethernet external connectors'],
    ['#4aacff','search folder image copy shelf tray cloud weather history note'],
    ['#2fc9b5','sound mute headphones agents textScan shield'],
    ['#ff6b7c','wave mic micoff reply calendar dictation'],
    ['#ff9a3d','camera timer'],
    ['#ffb23e','sun clock alarm memo notes eye'],
    ['#7d86ff','moon monitor displayoff keyboard controls control notch side layers app'],
    ['#62d27c','film vitals battery'],
    ['#e079f2','music play'],
    ['#ff4557','record'],
    ['#9fb0d8','gear updates drive chip lock']
  ] as const).flatMap(([hue,names])=>names.split(' ').map(name=>[name,hue])))

  /** The order the cells of an 8 by 8 square come on in: `halftone::bayer`. */
  const threshold=(x:number,y:number)=>{
    const q=x^y
    let v=0
    for(let bit=0;bit<3;bit++)v=v<<2|(q>>bit&1)<<1|y>>bit&1
    return (v+.5)/64
  }
  const prints=new Map<string,string[]>()
  /** The light at the foot of a printed tile, as `cell_tile` prints it: faint cells, fair ones and full ones. */
  function print(px:number,radius:number){
    const key=px+' '+radius,known=prints.get(key)
    if(known)return known
    const pitch=px<44?2:px<90?3:4,count=Math.floor(px/pitch),corner=radius/pitch,room=corner-1/pitch
    const cell=pitch===2?2:pitch-1,edge=(px-count*pitch)/2
    const bands=['','','']
    const side=(v:number)=>Math.abs(v-count/2)+.5-(count/2-corner)
    for(let j=0;j<count;j++)for(let i=0;i<count;i++){
      const u=i+.5,v=j+.5,dx=side(u),dy=side(v)
      if(Math.max(dx,dy)>room||Math.hypot(Math.max(dx,0),Math.max(dy,0))>room)continue
      const light=1.5*(1-Math.hypot((u/count-.5)/.72,(1.08-v/count)/.62))
      if(light<.1||light<threshold(i&7,j&7)*.92)continue
      bands[light<.4?0:light<.75?1:2]+=`M${edge+i*pitch} ${edge+j*pitch}h${cell}v${cell}h-${cell}z`
    }
    prints.set(key,bands)
    return bands
  }
</script>

<script lang="ts">
  /** The tile a tool stands on, as the shell draws it in `render/src/icons/tiles.rs`: dark glass over a lamp in
   *  Sable, a print in Dither, a line in Focus. `page` follows the choices for icons in this window, and `held` says
   *  the pointer is on it where no button does. */
  import { devicePixelRatio } from 'svelte/reactivity/window'
  import Icon from './Icon.svelte'
  import { settings } from './settings'
  import { cornerRadius } from './shell'
  let {name,size,page=false,held=false}:{name:string;size:number;page?:boolean;held?:boolean}=$props()
  const s=settings()
  const suite=$derived(name.startsWith('suite')||name==='ask')
  const mark=$derived(name.startsWith('suite')?TOOLS[+name.slice(5)]:name==='updates'?'gear':name)
  const focus=$derived(s.prefs.interface_style==='Focus'&&(page||s.prefs.focus_desktop))
  const world=$derived(focus?'line':s.prefs.interface_style==='Dither'?'cells':'gel')
  const finish=$derived.by(()=>{
    const p=s.prefs
    if(page)return focus?p.focus_icons:!p.settings_icons?'Outline':p.tint_settings_icons?'Accent':'Color'
    return p.widget_icons&&p.widget_icons!=='Theme'?p.widget_icons:focus?p.focus_icons:'Color'
  })
  // Among text an outline stands alone. A tool keeps the line of its tile.
  const bare=$derived(size<16||(finish==='Outline'&&!suite))
  const plain=$derived(s.prefs.increase_contrast||finish==='Outline')
  const radius=$derived(suite?size*.27:Math.min(cornerRadius(s.prefs.corner_style,size),size*.34))
  // A tile at rest keeps its mark on whole pixels. One that grows lets go of them.
  const whole=$derived((v:number)=>Number.isInteger(size)?Math.round(v):v)
  const glyph=$derived(size-2*(size<16?0:bare?whole(size*.095):Math.max(1,whole(size*.235-1.8))))
  const px=$derived(Math.round(size*(devicePixelRatio.current??1)))
  const light=$derived(world==='cells'&&!plain&&!bare?print(px,radius*px/size):null)
</script>

<span class="tile {bare?'outline':plain?'plain':world}" class:firm={s.prefs.increase_contrast} class:held aria-hidden="true"
  style:--size="{size}px" style:--round="{radius}px" style:--dye={finish==='Accent'?'var(--live)':hues[mark]??'var(--live)'}>
  {#if light}<svg class="print" viewBox="0 0 {px} {px}">{#each light as d,i}<path {d} opacity={[.34,.6,.86][i]}/>{/each}</svg>{/if}
  <Icon name={mark} size={glyph} plain/>
</span>

<style>
  .tile {
    --hue:color-mix(in srgb,var(--dye) 92%,var(--live));
    flex:none;position:relative;isolation:isolate;display:grid;place-items:center;width:var(--size);height:var(--size);border-radius:var(--round)
  }
  .outline,.plain {color:var(--ink,var(--text))}
  .plain {box-shadow:inset 0 0 0 1px color-mix(in srgb,currentColor 24%,transparent)}
  .plain.firm {box-shadow:inset 0 0 0 1.5px currentColor}
  .line {
    color:color-mix(in srgb,var(--hue) 60%,var(--ink,var(--text)));
    background:color-mix(in srgb,var(--ink,var(--text)) 4.5%,transparent);
    box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--ink,var(--text)) 15%,transparent)
  }
  /* Dark glass over a lamp. The light pools at the foot and is gone by the sides. */
  .gel {
    color:color-mix(in srgb,var(--hue) 10%,#fff);
    background:linear-gradient(color-mix(in srgb,var(--hue) 10%,#363640),color-mix(in srgb,var(--hue) 5%,#1b1b22) 50%,color-mix(in srgb,var(--hue) 10%,#101015));
    box-shadow:0 1px 0 #05060c6b
  }
  .gel::before,.gel::after {content:"";position:absolute;inset:0;border-radius:inherit;z-index:-1}
  .gel::before {
    background:radial-gradient(63% 73% at 50% 112%,color-mix(in srgb,var(--hue) 60%,#fff),color-mix(in srgb,var(--hue) 92%,transparent) 30%,
      color-mix(in srgb,var(--hue) 40%,transparent) 60%,color-mix(in srgb,var(--hue) 10%,transparent) 82%,transparent);
    opacity:.84;transition:opacity var(--dur-std) var(--ease-out)
  }
  /* The thickness of the glass: light along its upper lip, the lamp's colour along the lower one. */
  .gel::after {
    padding:1px;
    background:linear-gradient(#ffffff70,#ffffff21 18%,#ffffff08 40%,#ffffff05 76%,color-mix(in srgb,color-mix(in srgb,var(--hue) 80%,#fff) 20%,transparent) 88%,
      color-mix(in srgb,color-mix(in srgb,var(--hue) 38%,#fff) 85%,transparent));
    mask:linear-gradient(#000 0 0) exclude,linear-gradient(#000 0 0) content-box
  }
  .gel :global(.glyph) {filter:drop-shadow(0 1px 0 #0006)}
  .cells {color:#fff;background:#0b0b0e;box-shadow:inset 0 0 0 1px color-mix(in srgb,color-mix(in srgb,var(--hue) 30%,#fff) 17%,transparent)}
  .print {position:absolute;inset:0;width:100%;height:100%;z-index:-1;fill:var(--hue);shape-rendering:crispEdges;transition:opacity var(--dur-std) steps(3)}
  /* The lamp rises under the pointer. */
  .gel.held::before,:global(:is(button,a):is(:hover,:focus-visible)) .gel::before {opacity:1}
  :global(.window.still) .tile::before,:global(.window.still) .print {transition:none}
  @media(forced-colors:active) {
    .tile {color:CanvasText;background:none;box-shadow:none;outline:1px solid CanvasText;outline-offset:-1px}
    .tile::before,.tile::after,.print {display:none}
    .tile :global(.glyph) {filter:none}
    .outline {outline:none}
  }
</style>
