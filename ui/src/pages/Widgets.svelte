<script lang="ts">
  /** Widgets: one face for each kind, worn wherever a widget of that kind stands. */
  import Face from '../Face.svelte'
  import Icon from '../Icon.svelte'
  import Row from '../Row.svelte'
  import Select from '../Select.svelte'
  import { settings } from '../settings'
  import { WIDGET_FACES, WIDGET_NAMES, type WidgetKind } from '../shell'
  const s = settings()
  const kinds = Object.keys(WIDGET_FACES) as WidgetKind[]
  const glyphs: Record<WidgetKind, string> = {
    Clock: 'clock', Weather: 'sun', Calendar: 'calendar', Timer: 'timer', Media: 'play', System: 'chip', Battery: 'control', Storage: 'layers', Agents: 'agents', Notes: 'notes',
  }
  const face = (kind: WidgetKind) => WIDGET_FACES[kind][s.prefs.widget_faces?.[kind] ?? 0]
  const wear = (kind: WidgetKind, name: string) => s.change({ widget_faces: { ...s.prefs.widget_faces, [kind]: (WIDGET_FACES[kind] as readonly string[]).indexOf(name) } })
</script>

<h2>Faces<span>On the Dock, in the Notch and on the desktop</span></h2>
<section id="s-widget_faces" class:found={s.found === 'widget_faces'}>
  {#each kinds as kind (kind)}
    <Row label={WIDGET_NAMES[kind]}>
      {#snippet name()}<span class="kind"><Icon name={glyphs[kind]} size={18}/>{WIDGET_NAMES[kind]}</span>{/snippet}
      <Select label="{WIDGET_NAMES[kind]} face" value={face(kind) as string} options={WIDGET_FACES[kind].map(value => ({ value, label: value }))} onchange={v => wear(kind, v)}>
        {#snippet art(value)}<Face {kind} face={value}/>{/snippet}
      </Select>
    </Row>
  {/each}
</section>

<style>
  .kind {display:flex;align-items:center;gap:12px}
  .kind :global(svg) {flex:none;color:var(--text-2)}
</style>
