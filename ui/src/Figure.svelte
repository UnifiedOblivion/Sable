<script lang="ts">
  /** A reading beside its control. Each figure that changes turns to the next one, up when the
   *  value grows and down when it falls, and the rest stand still. The control itself speaks the
   *  value, so this is not read out a second time. */
  let { text, value }: { text: string; value: number } = $props()
  let last = 0, before = '', first = true
  const set = $derived.by(() => {
    const up = value >= last, old = before
    const letters = [...text].map((c, i, all) => {
      // Compare from the right, so 9% and 10% line up by their units.
      const was = old[old.length - (all.length - i)]
      return { c, turned: !first && was !== c && /\d/.test(c) }
    })
    last = value; before = text; first = false
    return { up, letters }
  })
</script>

<output aria-hidden="true">{#each set.letters as { c, turned }, i (set.letters.length - i)}{#key c}<span class:turned class:down={!set.up}>{c}</span>{/key}{/each}</output>

<style>
  output {display:inline-flex;justify-content:flex-end;overflow:clip;overflow-clip-margin:2px;white-space:pre}
  span {display:inline-block}
  .turned {animation:turn-up var(--dur-fast) var(--ease-out)}
  .turned.down {animation-name:turn-down}
  @keyframes turn-up {from {opacity:0;transform:translateY(60%)}}
  @keyframes turn-down {from {opacity:0;transform:translateY(-60%)}}
</style>
