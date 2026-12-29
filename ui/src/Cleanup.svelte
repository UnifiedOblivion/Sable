<script lang="ts">
  /** How far on-device cleanup goes, with one take worked through at the strength in use: what was
   *  heard, with the words that go struck out, and what is written. */
  import Choice from './Choice.svelte'
  import Toggle from './Toggle.svelte'
  import Icon from './Icon.svelte'
  import { settings } from './settings'
  import type { Prefs } from './shell'
  let { raw = false }: { raw?: boolean } = $props()
  const s = settings()
  type Strength = Prefs['cleanup_strength']
  const LEVELS: Strength[] = ['Light', 'Balanced', 'Thorough']
  const level = $derived(LEVELS.indexOf(s.prefs.cleanup_strength))
  /** Runs of the take, each with the first strength that drops it. */
  const HEARD: [text: string, from?: number][] = [
    ['Um,', 0], ['send it'], ['Tuesday, no wait,', 0], ['Wednesday.'], ['We,', 0], ['we need the samples.', 2], ['We need the print samples first.'],
  ]
  // The words as `voice::cleanup` writes them, which `cleanup_corpus.rs` checks.
  const WRITTEN: Record<Strength, string> = {
    Light: 'Send it Wednesday. We need the samples. We need the print samples first.',
    Balanced: 'Send it Wednesday. We need the samples. We need the print samples first.',
    Thorough: 'Send it Wednesday. We need the print samples first.',
  }
  const count = (text: string) => text.split(' ').length
  const SAID = count(HEARD.map(h => h[0]).join(' '))
  const written = $derived(raw ? HEARD.map(h => h[0]).join(' ') : WRITTEN[s.prefs.cleanup_strength])
</script>

<h2>Cleanup<span>Runs on this PC in every style except Raw</span></h2>
<section>
  <Choice field="cleanup_strength" label="Cleanup strength" off={raw} items={[['Light', 'Light'], ['Balanced', 'Balanced'], ['Thorough', 'Thorough']]}
    hint={['Remove filler, false starts and repeats. Keep your corrections and phrasing.', 'Also join thoughts split by a pause.', 'Also combine repeated points that add detail.'][level]}/>
  <div class="take" class:raw>
    <div class="line">
      <b><Icon name="mic" size={14}/>Heard</b>
      <p>{#each HEARD as [text, from]}<span class:gone={!raw && from !== undefined && level >= from}>{text}</span>{' '}{/each}</p>
    </div>
    <div class="line written">
      <b><Icon name="nib" size={14}/>Written</b>
      {#key written}<p class="fresh">{written}</p>{/key}
      <output>{count(written)} of {SAID} words</output>
    </div>
  </div>
  <Toggle field="spoken_lists" label="Format lists automatically" off={raw} hint="Give three or more steps, questions or requests their own lines. Short phrases stay together."/>
</section>

<style>
  .take {display:grid;border-top:1px solid var(--border);background:var(--bg-well)}
  .line {display:grid;grid-template-columns:86px minmax(0,1fr) auto;gap:4px 12px;padding:13px 18px;align-items:baseline}
  .line + .line {border-top:1px dashed var(--border)}
  .line b {display:flex;align-items:center;gap:7px;font-size:12px;font-weight:530;color:var(--text-2)}
  .line b :global(svg) {translate:0 1px}
  p {margin:0;font-size:14.5px;line-height:1.55;user-select:text}
  .line:first-child p {color:var(--text-2);grid-column:2/-1}
  .written p {font-weight:520}
  output {font:500 11.5px var(--face-mono);color:var(--text-3);white-space:nowrap}
  /* The line through a dropped run is drawn from its start, as a pen would. */
  span {background:linear-gradient(var(--live-2),var(--live-2)) 0 58% / 0 1.5px no-repeat;transition:background-size var(--dur-panel) var(--ease-out),color var(--dur-std)}
  .gone {background-size:100% 1.5px;color:var(--text-3)}
  .fresh {animation:write var(--dur-panel) var(--ease-out)}
  @keyframes write {from {opacity:.2;transform:translateY(3px)}}
  .raw {opacity:.6}
  :global(.still) :is(span,.fresh) {transition:none;animation:none}
  @media(max-width:760px) {.line {grid-template-columns:1fr} .line:first-child p {grid-column:1}}
</style>
