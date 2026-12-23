<script lang="ts">
  import { VIEWS } from '../SidePreview.svelte'
  import Segmented from '../Segmented.svelte'
  import Row from '../Row.svelte'
  import Toggle from '../Toggle.svelte'
  import Range from '../Range.svelte'
  import Choice from '../Choice.svelte'
  import { px, settings, type Item } from '../settings'
  const s = settings()
  const prefs = $derived(s.prefs)
  const scales: Item[] = [['Small', '82%', 'Small'], ['Compact', '90%', 'Compact'], ['Balanced', '100%', 'Balanced'], ['Expansive', '112%', 'Expansive'], ['Large', '124%', 'Large'], ['Wide', '136%', 'Wide'], ['ExtraLarge', '160%', 'Extra large'], ['Max', '190%', 'Maximum']]
  const quiet = $derived(prefs.side_notch_show === 'Active' && !(prefs.monitor_agents && prefs.side_notch_agents || prefs.side_notch_timers))
</script>

<h2>Side Notch</h2>
<section>
  <Toggle field="side_notch" label="Show the Side Notch" hint="Click the tab on your main display to open it. Drag it along the edge to reposition it, or pin the panel to keep it open."/>
  <Row id="side_notch_view" label="Opening view" hint={VIEWS.find(([v]) => v === prefs.side_notch_view)?.[2]} off={!prefs.side_notch}>
    <Segmented icons label="Side Notch opening view" value={prefs.side_notch_view} options={VIEWS.map(([value, icon]) => ({ value, label: value, icon }))} onchange={side_notch_view => s.change({ side_notch_view })}/>
  </Row>
</section>
<h2>Place and size</h2>
<section>
  <Choice field="side_notch_show" label="Show it" items={[['Always', 'Always'], ['Active', 'While something runs']]} hint={quiet ? 'Both activity sources are off. The tab stays visible for Ask, Notes and Tools.' : 'Choose Always to reach saved answers and tools while nothing is running.'}/>
  <Choice field="side_notch_edge" label="Screen edge" items={[['Left', 'Left'], ['Right', 'Right']]}/>
  <Row label="Position" hint={prefs.side_notch_place === .5 ? 'Centered on the edge.' : 'Moved along the edge.'} off={!prefs.side_notch}>
    <button class="add" disabled={prefs.side_notch_place === .5} onclick={() => s.change({ side_notch_place: .5 })}>Center</button>
  </Row>
  <Choice field="side_notch_scale" label="Side Notch scale" items={scales} hint="Scales the tab, text and panel together. Sable fits the panel to your display."/>
</section>
<h2>Panel</h2>
<section>
  <Toggle field="side_notch_hover" label="Open on hover" hint="Turn off to require a click before showing saved questions or notes."/>
  <Range field="side_notch_width" label="Panel width" min={236} max={396} step={4} format={px} hint="Width before scaling. A wider panel shows more of each reply."/>
  <Range field="side_notch_rows" label="Rows per page" min={2} max={6} format={String} hint="Fewer rows leave more room for replies. Use the arrows at the bottom to see more."/>
</section>
<h2>What it carries</h2>
<section>
  <Toggle field="side_notch_agents" label="Agent sessions" hint={prefs.monitor_agents ? 'Show active sessions and their status lights in Live.' : 'Enable monitoring in Agents to see sessions here.'}/>
  <Toggle field="side_notch_timers" label="Timers" hint="Click a countdown in Live to stop it."/>
  <Toggle field="side_notch_excerpts" label="Answer previews" hint="Show up to four lines of the saved reply under each question in Ask."/>
</section>
