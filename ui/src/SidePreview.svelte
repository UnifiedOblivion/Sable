<script lang="ts" module>
  /** What each view of the Side Notch is for, and the glyph on its tab. */
  export const VIEWS = [
    ['Live', 'agents', 'Agents and timers', 'Jump to an agent or stop a timer. The lights stay on the edge when the panel closes.'],
    ['Ask', 'reply', 'Recent questions', 'Read recent questions and open the full reply in Ask history. Only saved exchanges appear.'],
    ['Notes', 'memo', 'Notes and reminders', 'See upcoming reminders first, then your latest notes. Select a row to find it in Notes & Alerts.'],
    ['Tools', 'grid', 'Tools', 'Open Search or the Shelf, set a timer, or go to dictation history, memory or voice settings.'],
  ] as const
  export type View = typeof VIEWS[number][0]
</script>
<script lang="ts">
  /** The Side Notch at the edge of a screen: its tab, and beside it the panel the tab opens. The
   *  sizes are `side.rs`'s own. The rows are samples. */
  import Icon from './Icon.svelte'
  import Sheet from './Sheet.svelte'
  import SignalLight from './SignalLight.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
  import { cornerRadius, sideScale, type Prefs, type sheet } from './shell'
  let { prefs, look, scene, width, height, calm }: {
    prefs: Prefs; look: ReturnType<typeof sheet>; scene: string; width: number; height: number; calm: boolean
  } = $props()
  const TAB = 26, GAP = 10, HEAD = 74, ROW = 48, FOOT = 42

  const right = $derived(prefs.side_notch_edge === 'Right')
  const agents = $derived(prefs.monitor_agents && prefs.side_notch_agents)
  const marks = $derived([...(agents ? ['Attention', 'Coding'] as const : []), ...(prefs.side_notch_timers ? ['Timer'] as const : [])])
  const tall = $derived(marks.length ? 18 + marks.length * 21 : 48)
  const view = $derived(VIEWS.find(([v]) => v === scene) ?? VIEWS[0]), open = $derived(VIEWS.some(([v]) => v === scene))
  type Line = { light?: 'Attention' | 'Coding' | 'Timer'; icon?: string; title: string; note: string; end?: string }
  const all = $derived<Record<View, Line[]>>({
    Live: [
      ...(agents ? [{ light: 'Attention', title: 'Review the release notes', note: 'Codex · Sable', end: 'Needs you' }, { light: 'Coding', title: 'Tidy the search index', note: 'Claude · Editing index.rs', end: '1:22' }] as Line[] : []),
      ...(prefs.side_notch_timers ? [{ light: 'Timer', title: 'Focus timer', note: '25 minutes', end: '18:24' }] as Line[] : []),
    ],
    Ask: [
      { icon: 'reply', title: 'When is the design review?', note: 'Friday at 10 AM, in the studio.' },
      { icon: 'reply', title: 'How far is the moon?', note: 'About 384,000 km on average.' },
      { icon: 'reply', title: 'What rhymes with silver?', note: 'Almost nothing. “Chilver” is one.' },
      { icon: 'reply', title: 'Convert 12 stone to kilos', note: '12 stone is 76.2 kg.' },
    ].map(l => prefs.side_notch_excerpts ? l : { ...l, note: 'Open answer' }),
    Notes: [
      { icon: 'alarm', title: 'Bring the new samples', note: 'Tomorrow, 9:00' }, { icon: 'timer', title: 'Call the studio back', note: 'In 40 minutes' },
      { icon: 'memo', title: 'Colour names to try', note: 'Halide, tidewater, ember' }, { icon: 'memo', title: 'Books to return', note: 'Two, by Friday' },
    ],
    Tools: [
      { icon: 'search', title: 'Search', note: 'Apps, files and actions' }, { icon: 'shelf', title: 'Shelf', note: 'What you kept' },
      { icon: 'timer', title: 'Set a timer', note: '15 minutes' }, { icon: 'wave', title: 'Dictation history', note: 'Everything you said' }, { icon: 'memory', title: 'Memory', note: 'What Ask remembers' },
    ],
  })
  const lines = $derived(all[view[0]].slice(0, Math.min(4, prefs.side_notch_rows)))
  const w = $derived(prefs.side_notch_width), h = $derived(HEAD + ROW * Math.max(1, lines.length) + FOOT)
  // As large as the screen allows, and still larger or smaller by the scale that is set.
  const k = $derived(Math.min((height - 18) / h, (width - 24) / (w + TAB + GAP), .62 * Math.sqrt(sideScale[prefs.side_notch_scale])))
  const top = $derived(9 + (height - 18 - tall * k) * prefs.side_notch_place)
  const panelTop = $derived(Math.min(height - 9 - h * k, Math.max(9, top + tall * k / 2 - h * k / 2)))
  const plate = (w: number, h: number, r: number) => `M${r} 0H${w - r}Q${w} 0 ${w} ${r}V${h - r}Q${w} ${h} ${w - r} ${h}H${r}Q0 ${h} 0 ${h - r}V${r}Q0 0 ${r} 0Z`
</script>

<div class="edge" class:right class:light={look.light} class:off={!prefs.side_notch} style="{look.style};--k:{k}" aria-hidden="true">
  <!-- Twelve units of the tab sit past the edge, as in side.rs. -->
  <div class="tab" style:top="{top}px" style:height="{tall}px">
    <Sheet d={plate(TAB + 12, tall, 12)} w={TAB + 12} h={tall} {look}/>
    <div class="marks" data-attention={prefs.agent_attention_style}>
      {#each marks as state (state)}<SignalLight {state} size={16} share={.73} active={!calm && prefs.icon_micro_animations} preview/>{:else}<i class="grip"></i>{/each}
    </div>
  </div>
  <div class="panel" class:open={open && prefs.side_notch} style:top="{panelTop}px" style:width="{w}px" style:height="{h}px">
    <Sheet d={plate(w, h, 18)} {w} {h} {look}/>
    <div class="head">
      <div class="tabs">{#each VIEWS as [id, icon]}<span class:on={id === view[0]} style:border-radius="{cornerRadius(prefs.corner_style, 28)}px"><Icon name={icon} size={17}/></span>{/each}</div>
      <b>{view[2]}</b>
    </div>
    {#key view[0]}
      <div class="lines">
        {#each lines as line, i}
          <div class="line" style:--i={i}>
            {#if line.light}<SignalLight state={line.light} size={24} share={.73} active={!calm && line.light !== 'Attention'} preview/>{:else}<WidgetIcon name={line.icon!} size={26}/>{/if}
            <span><b>{line.title}</b><small>{line.note}</small></span>{#if line.end}<em class:warm={line.light === 'Attention'}>{line.end}</em>{/if}
          </div>
        {:else}<div class="line none"><span><b>Nothing running</b><small>Agents and timers appear here</small></span></div>{/each}
      </div>
    {/key}
    <div class="foot"><Icon name="up" size={13}/><Icon name="down" size={13}/><i></i><Icon name="lock" size={13}/></div>
  </div>
</div>

<style>
  .edge {position:absolute;inset:0;color:var(--ink);transition:opacity var(--dur-panel)}
  .off {opacity:.32}
  .tab,.panel {position:absolute;transform:scale(var(--k));transform-origin:0 0}
  .tab {left:calc(-12px * var(--k));width:38px;transition:top var(--tempo) var(--ease-out),transform var(--tempo) var(--ease-out)}
  .right .tab {left:auto;right:calc(-12px * var(--k));transform-origin:100% 0}
  .marks {position:absolute;left:17px;top:9px;display:grid;gap:5px}
  .right .marks {left:5px}
  .grip {width:3px;height:18px;margin:6px;border-radius:1.5px;background:var(--ink);opacity:.3}
  .panel {left:calc(36px * var(--k));opacity:0;visibility:hidden;translate:-14px 0;
    transition:opacity var(--dur-panel),translate var(--tempo) var(--ease-snap),top var(--tempo) var(--ease-out),visibility 0s var(--dur-panel)}
  .right .panel {left:auto;right:calc(36px * var(--k));transform-origin:100% 0;translate:14px 0}
  .panel.open,.right .panel.open {opacity:1;visibility:visible;translate:none;transition-delay:0s}
  .head {position:relative;height:74px;padding:9px 12px 0}
  .tabs {display:flex;gap:3px}
  .tabs span {display:grid;place-items:center;flex:1;height:28px;color:var(--ink-2)}
  .tabs .on {color:var(--ink);background:rgb(var(--ink-rgb) / .13)}
  .head>b {display:block;margin:9px 5px 0;font:600 12.5px/18px var(--face-ui)}
  .lines {position:relative;display:grid}
  .line {display:flex;align-items:center;gap:11px;height:48px;padding:0 15px;animation:arrive var(--dur-panel) var(--ease-out) both;animation-delay:calc(var(--i) * var(--dur-fast) * .3)}
  @keyframes arrive {from {opacity:0;translate:0 5px}}
  .line span {flex:1;min-width:0}
  .line :is(b,small) {display:block;margin:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .line b {font:560 13px/17px var(--face-ui)}
  .line small {font-size:11.5px;line-height:16px;color:var(--ink-2)}
  em {font:560 11.5px var(--face-ui);font-style:normal;color:var(--ink-2)}
  .warm {color:#f0b44c}
  .light .warm {color:#8a4a00}
  .foot {position:relative;display:flex;gap:12px;align-items:center;height:42px;padding:0 16px;color:var(--ink-2)}
  .foot i {flex:1}
</style>
