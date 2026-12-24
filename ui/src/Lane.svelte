<script lang="ts">
  /** One way to show a voice, as it runs through the Notch in the style that is set. The shell's own
   *  code draws it. It holds still until it is `live`. */
  import Content from './Content.svelte'
  import { drawn, type Drawn } from './drawn.svelte'
  import { settings } from './settings'
  let { kind, live = false }: { kind: string; live?: boolean } = $props()
  const s = settings()
  const source = () => ({ text: s.look, snapshot: s.snapshot, opaque: s.opaque })
  const still = drawn(() => ({ notch: { scene: 'Listening', lane: kind } }), source)
  const film = drawn(() => live ? { notch: { scene: 'Listening', lane: kind, film: true } } : undefined, source)
  let shown = $state.raw<Drawn>()
  $effect(() => { const next = film.now ?? still.now; if (next) shown = next })
</script>

<div class="lane">{#if shown}<Content picture={shown} view={kind} at="left:0;top:0" playing={live}/>{/if}</div>

<style>
  .lane {position:relative;width:244px;max-width:100%;height:26px;margin:auto;overflow:hidden}
</style>
