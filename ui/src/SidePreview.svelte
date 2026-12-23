<script lang="ts" module>
  /** What each view of the Side Notch is for, and the glyph on its tab. */
  export const VIEWS = [
    ['Live', 'agents', 'Live activity', 'Jump to an agent or stop a timer. The lights stay on the edge when the panel closes.', 'Open Agents'],
    ['Ask', 'reply', 'Recent questions', 'Read recent questions and open the full reply in Ask history. Only saved exchanges appear.', 'Open Ask history'],
    ['Notes', 'memo', 'Notes & reminders', 'See upcoming reminders first, then your latest notes. Select a row to find it in Notes & Alerts.', 'Open Notes & Alerts'],
    ['Tools', 'grid', 'Quick tools', 'Open Search or the Shelf, set a timer, or go to dictation history, memory or voice settings.', 'Side Notch settings'],
  ] as const
  export type View = typeof VIEWS[number][0]

  /** `side/figure.rs`: a body that grows out of the screen edge. Two concave shoulders of `s` lead
   *  into it, and `belly` bows its far side while it is on its way. */
  export function edgeFigure(y: number, w: number, h: number, corner: number, shoulder: number, belly = 0, mirror?: number) {
    const r = Math.max(1, Math.min(corner, w - 2, h / 2)), s = Math.max(0, Math.min(shoulder, w - r))
    const far = w, foot = y + h, reach = Math.max(r, Math.min(1.528 * r, w - s, h / 2)), near = reach * (2.343 * r / reach - 1) / 3
    const mid = y + h / 2, out = far + belly, run = (h / 2 - reach) * .45
    const at = (x: number, y: number) => `${(mirror === undefined ? x : mirror - x).toFixed(2)} ${y.toFixed(2)}`
    return `M${at(0, y - s)}C${at(0, y - s * .36)} ${at(s * .27, y)} ${at(s, y)}L${at(far - reach, y)}C${at(far - near, y)} ${at(far, y + near)} ${at(far, y + reach)}`
      + `C${at(far, y + reach + run)} ${at(out, mid - run)} ${at(out, mid)}C${at(out, mid + run)} ${at(far, foot - reach - run)} ${at(far, foot - reach)}`
      + `C${at(far, foot - near)} ${at(far - near, foot)} ${at(far - reach, foot)}L${at(s, foot)}C${at(s * .27, foot)} ${at(0, foot + s * .36)} ${at(0, foot + s)}Z`
  }
</script>
<script lang="ts">
  /** The Side Notch at the edge of a screen. The tab grows into the panel as `side.rs` grows it,
   *  width first, and the sizes are its own. The rows are samples. */
  import { untrack } from 'svelte'
  import Icon from './Icon.svelte'
  import Optic from './Optic.svelte'
  import Sheet from './Sheet.svelte'
  import SignalLight from './SignalLight.svelte'
  import WidgetIcon from './WidgetIcon.svelte'
  import { cornerRadius, sideScale, type Prefs, type sheet } from './shell'
  let { prefs, look, scene, width, height, calm, real = false }: {
    prefs: Prefs; look: ReturnType<typeof sheet>; scene: string; width: number; height: number; calm: boolean
    /** As large as it is on the desktop, where the stage has the room. */
    real?: boolean
  } = $props()
  const HEAD = 74, ROW = 48, FOOT = 42, SPARE = 34

  const right = $derived(prefs.side_notch_edge === 'Right')
  const agents = $derived(prefs.monitor_agents && prefs.side_notch_agents)
  const marks = $derived([...(agents ? ['Attention', 'Coding'] as const : []), ...(prefs.side_notch_timers ? ['Timer'] as const : [])])
  const rail = $derived(marks.length ? 26 : 14), tall = $derived(marks.length ? 18 + marks.length * 21 : 48)
  const view = $derived(VIEWS.find(([v]) => v === scene) ?? VIEWS[0]), open = $derived(prefs.side_notch && VIEWS.some(([v]) => v === scene))
  type Line = { light?: 'Attention' | 'Coding' | 'Timer'; icon?: string; mark?: string; title: string; note: string; end?: string }
  const all = $derived<Record<View, Line[]>>({
    Live: [
      ...(agents ? [{ light: 'Attention', mark: 'Codex', title: 'Review the release notes', note: 'Codex · sable', end: 'Needs you' }, { light: 'Coding', mark: 'Claude', title: 'Tidy the search index', note: 'Claude · sable', end: 'Working' }] as Line[] : []),
      ...(prefs.side_notch_timers ? [{ light: 'Timer', title: 'Focus', note: '25:00 countdown', end: '18:24' }] as Line[] : []),
    ],
    Ask: [
      { icon: 'reply', title: 'When is the design review?', note: 'Friday at 10 AM, in the studio.' },
      { icon: 'reply', title: 'How far is the moon?', note: 'About 384,000 km on average.' },
      { icon: 'reply', title: 'What rhymes with silver?', note: 'Almost nothing. “Chilver” is one.' },
      { icon: 'reply', title: 'Convert 12 stone to kilos', note: '12 stone is 76.2 kg.' },
    ].map(l => prefs.side_notch_excerpts ? l : { ...l, note: 'Open answer' }),
    Notes: [
      { icon: 'alarm', title: 'Bring the new samples', note: 'Alarm · Tomorrow · 9:00 AM' }, { icon: 'clock', title: 'Call the studio back', note: 'Reminder · in 40 minutes' },
      { icon: 'memo', title: 'Color names to try', note: 'Note' }, { icon: 'memo', title: 'Books to return', note: 'Note' },
    ],
    Tools: [
      { icon: 'search', title: 'Search', note: 'Find apps, files and actions' }, { icon: 'shelf', title: 'File Shelf', note: 'Open recent captures and files' },
      { icon: 'timer', title: 'Start a timer', note: 'Choose a duration' }, { icon: 'wave', title: 'Dictation history', note: 'Review or retry a recording' }, { icon: 'memory', title: 'Memory', note: 'What Ask remembers' },
    ],
  })
  const lines = $derived(all[view[0]].slice(0, Math.min(4, prefs.side_notch_rows)))
  const waiting = $derived(agents && view[0] !== 'Live')
  const panel = $derived(prefs.side_notch_width), h = $derived(HEAD + ROW * Math.max(1, lines.length) + FOOT)
  // As large as the screen allows, and still larger or smaller by the scale that is set.
  const k = $derived(Math.min((height - 20) / (h + 16), (width - 24) / (panel + SPARE), real ? sideScale[prefs.side_notch_scale] : .62 * Math.sqrt(sideScale[prefs.side_notch_scale])))
  const room = $derived(height / k), W = $derived(panel + SPARE)
  const tabTop = $derived(16 + (room - 32 - tall) * prefs.side_notch_place)
  const panelTop = $derived(Math.min(room - 16 - h, Math.max(16, tabTop + tall / 2 - h / 2)))

  // Width leads and height follows, each on a spring of its own.
  let g = $state(0), u = $state(0), gv = $state(0)
  let uv = 0, raf = 0, last = 0
  const spring = (x: number, v: number, to: number, rate: number, zeta: number, dt: number) => {
    const d = x - to, wd = rate * Math.sqrt(1 - zeta * zeta), b = (v + zeta * rate * d) / wd
    const e = Math.exp(-zeta * rate * dt), s = Math.sin(wd * dt), c = Math.cos(wd * dt)
    return [to + e * (d * c + b * s), e * ((b * wd - zeta * rate * d) * c - (d * wd + zeta * rate * b) * s)]
  }
  $effect(() => {
    const to = open ? 1 : 0, bouncy = !prefs.balanced_motion
    if (calm) { cancelAnimationFrame(raf); g = u = to; gv = uv = 0; return }
    last = performance.now()
    const tick = (now: number) => {
      const dt = Math.min((now - last) / 1000, .04); last = now
      ;[g, gv] = spring(g, gv, to, to ? 17 : 21, bouncy ? .82 : .99, dt)
      ;[u, uv] = spring(u, uv, to, to ? 13.5 : 19, bouncy ? .88 : .99, dt)
      if (Math.abs(g - to) + Math.abs(u - to) < .002 && Math.abs(gv) + Math.abs(uv) < .02) { g = u = to; gv = uv = 0 } else raf = requestAnimationFrame(tick)
    }
    untrack(() => { raf = requestAnimationFrame(tick) })
    return () => cancelAnimationFrame(raf)
  })
  const mix = (a: number, b: number, t: number) => a + (b - a) * t
  const ease = (a: number, b: number, x: number) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t) }
  const box = $derived([mix(tabTop, panelTop, u), mix(rail, panel, g), mix(tall, h, u), mix(11, 20, Math.min(1, g))])
  /** What of the panel the body has not reached yet. */
  const hidden = $derived(Math.max(0, panel - box[1])), below = $derived(Math.max(0, h - box[2]))
  const figure = $derived(edgeFigure(box[0], box[1], box[2], box[3], mix(8, 14, Math.min(1, g)), Math.max(-3.5, Math.min(5, gv * panel * .0035)), right ? W : undefined))
</script>

<div class="edge" class:right class:light={look.light} class:off={!prefs.side_notch} style="{look.style};width:{W}px;height:{room}px;transform:scale({k})" aria-hidden="true">
  <Sheet d={figure} w={W} h={room} {look} box={[right ? W - box[1] : 0, box[0], box[1], box[2]]}/>
  <div class="marks" style:top="{box[0] + 9}px" style:opacity={1 - ease(.02, .3, g)} data-attention={prefs.agent_attention_style}>
    {#each marks as state (state)}<SignalLight {state} size={16} share={.73} active={!calm && !open && prefs.icon_micro_animations} preview/>{:else}<i class="grip"></i>{/each}
  </div>
  <!-- The panel is laid out at its full size and the body uncovers it. -->
  <div class="panel" class:shown={g > .3} style:top="{box[0]}px" style:width="{panel}px" style:height="{h}px" style:opacity={ease(.5, .96, g)} style:clip-path="inset(0 {right ? 0 : hidden}px {below}px {right ? hidden : 0}px round {box[3]}px)">
    <div class="title"><b class:warm={view[0] === 'Live' && agents}>{view[0] === 'Live' && agents ? '1 needs you' : view[2]}</b><Icon name="pin" size={14}/></div>
    <div class="tabs" style:border-radius="{cornerRadius(prefs.corner_style, 31)}px">
      {#each VIEWS as [id]}<span class:on={id === view[0]} style:border-radius="{cornerRadius(prefs.corner_style, 27)}px">{id}{#if id === 'Live' && waiting}<SignalLight state="Attention" size={13} preview/>{/if}</span>{/each}
    </div>
    {#key view[0]}
      <div class="lines">
        {#each lines as line, i}
          <div class="line" style:--i={i}>
            {#if line.light}<SignalLight state={line.light} size={24} share={.73} active={!calm && open && line.light !== 'Attention'} preview/>{:else}<WidgetIcon name={line.icon!} size={28}/>{/if}
            <span><b>{line.title}{#if line.light === 'Timer'}<em>{line.end}</em>{/if}</b>
              <small>{#if line.mark}<Optic name={line.mark} size={13}/>{/if}{line.note}{#if line.end && line.light !== 'Timer'}<em class:warm={line.light === 'Attention'}>{line.end}</em>{/if}</small></span>
          </div>
        {:else}<div class="line none"><span><b>Nothing at work</b><small>Agents and timers show here</small></span></div>{/each}
      </div>
    {/key}
    <div class="foot">{view[4]}<Icon name="external" size={15}/></div>
  </div>
</div>

<style>
  .edge {position:absolute;left:0;top:0;transform-origin:0 0;color:var(--ink);transition:opacity var(--dur-panel)}
  .edge.right {left:auto;right:0;transform-origin:100% 0}
  .off {opacity:.32}
  .marks {position:absolute;left:5px;display:grid;gap:5px}
  .right .marks {left:auto;right:5px}
  .grip {width:3px;height:18px;margin:6px 0;border-radius:1.5px;background:var(--ink);opacity:.3}
  .panel {position:absolute;left:0;overflow:hidden;visibility:hidden}
  .right .panel {left:auto;right:0}
  .shown {visibility:visible}
  .title {display:flex;align-items:center;justify-content:space-between;height:38px;padding:6px 16px 0}
  .title b {font:600 13px/18px var(--face-ui)}
  .title :global(svg),.foot :global(svg) {color:var(--ink-2)}
  .tabs {display:flex;margin:0 8px;height:31px;padding:2px;background:rgb(var(--ink-rgb) / .045);box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .08)}
  .tabs span {display:flex;align-items:center;justify-content:center;gap:3px;flex:1;font:560 11.5px var(--face-ui);color:var(--ink-2)}
  .tabs .on {color:var(--ink);background:linear-gradient(rgb(var(--ink-rgb) / .18),rgb(var(--ink-rgb) / .11));box-shadow:inset 0 0 0 1px rgb(var(--ink-rgb) / .1)}
  .light .tabs .on {background:color-mix(in srgb,var(--live) 30%,transparent)}
  .lines {display:grid;padding-top:5px}
  .line {display:flex;align-items:center;gap:10px;height:48px;padding:0 16px 0 14px;animation:arrive var(--dur-panel) var(--ease-out) both;animation-delay:calc(var(--i) * var(--dur-fast) * .3)}
  @keyframes arrive {from {opacity:0;translate:0 5px}}
  .line>:global(:first-child:not(span)) {flex:none}
  .line span {flex:1;min-width:0}
  .line :is(b,small) {display:flex;align-items:center;gap:5px;margin:0;white-space:nowrap;overflow:hidden}
  .line b {font:580 13px/17px var(--face-ui)}
  .line small {font-size:11.5px;line-height:16px;color:var(--ink-2)}
  em {margin-left:auto;font:580 11.5px var(--face-ui);font-style:normal;color:var(--ink-2)}
  b em {color:var(--ink)}
  .warm {color:#f0b44c}
  .light .warm {color:#8a4a00}
  .foot {position:absolute;left:16px;right:16px;bottom:0;height:42px;display:flex;align-items:center;justify-content:space-between;font:580 12px var(--face-ui);border-top:1px solid rgb(var(--ink-rgb) / .09)}
</style>
