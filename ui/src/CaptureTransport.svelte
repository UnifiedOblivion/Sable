<script lang="ts">
  /** What plays a recording: play and pause, where it is, a line to go along, and how loud it is.
   *  It stands under the picture and never over it. */
  import Icon from './Icon.svelte'
  import Slider from './Slider.svelte'
  import { lengthOf } from './captures.svelte'
  import type { Playback } from './playback.svelte'
  let { film, known, off, toggle }: {
    film: Playback
    /** How long it is as far as the list knows, in ms, until the recording says so itself. */
    known: number
    off: boolean
    toggle: () => void
  } = $props()
  const ready = $derived(film.state === 'ready'), full = $derived(film.length || known / 1000)
  // Only a second that has passed is counted, and the end is the end.
  const here = $derived(lengthOf(1000 * (film.ended ? full : Math.floor(film.time)))), all = $derived(lengthOf(full * 1000))
  const verb = $derived(film.playing ? 'Pause' : film.ended ? 'Replay' : 'Play')

  /** On the line an arrow is one second. J and L, which work everywhere, are five. */
  function nudge(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const by = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -1 : 0
    if (by) film.step(by); else if (e.key === 'Home') film.seek(0); else if (e.key === 'End') film.seek(full); else return
    e.preventDefault()
  }
</script>

<svelte:window onpointerup={() => film.release()} onpointercancel={() => film.release()} onblur={() => film.release()}/>

<div class="transport">
  <button class="key" data-tip={verb} data-keys="Space" aria-label="{verb} recording" disabled={off || film.state === 'loading'} onclick={toggle}><Icon name={film.playing ? 'pause' : film.ended ? 'restart' : 'play'} size={16} plain/></button>
  <span class="time" style:--most="{all.length * 2 + 3}ch"><b>{here}</b> / {all}</span>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="line" onpointerdown={() => film.grab()} onkeydowncapture={nudge}>
    <Slider label="Seek playback" value={Math.min(film.time, full)} min={0} max={full || 1} step={.01} width={4000} disabled={!ready} format={() => `${here} of ${all}`} oninput={to => film.seek(to)} onchange={() => film.release()}/>
  </div>
  <button class="key" data-tip={film.muted ? 'Unmute' : 'Mute'} data-keys="M" aria-label={film.muted ? 'Unmute audio' : 'Mute audio'} disabled={off} onclick={() => film.mute()}><Icon name={film.muted ? 'mute' : 'sound'} size={16} plain/></button>
  <div class="loud"><Slider label="Volume" value={Math.round(film.volume * 100)} min={0} max={100} step={1} width={84} disabled={off} format={v => film.muted ? 'Muted' : v + '%'} onchange={v => film.loud(v / 100)}/></div>
</div>

<style>
  .transport {--row-ground:var(--bg-canvas);display:flex;align-items:center;gap:8px;width:100%;max-width:960px}
  .key {flex:none;width:32px;height:32px;border-radius:var(--c-md);color:var(--text-2)}
  .key:first-child {color:var(--text)}
  .time {flex:none;min-width:var(--most);font:450 12px/16px var(--face-mono);color:var(--text-3);white-space:nowrap}
  .time b {font-weight:500;color:var(--text)}
  .line {flex:1;min-width:0;padding:0 4px}
  .loud {flex:none}
  @media (max-width:760px) {.loud {display:none}}
</style>
