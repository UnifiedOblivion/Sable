<script lang="ts">
  /** Atelier Stage Keyboard Shortcuts card: displays configured & live shortcuts with
   *  click-to-rebind recording (supporting both standard RegisterHotKey chords and
   *  modifier-only WH_KEYBOARD_LL chords like Ctrl+Win / Ctrl+Win+Shift), duplicate
   *  conflict feedback, subtle amber fallback badges, and Reset defaults. */
  import Icon from './Icon.svelte'
  import { DEFAULT_HOTKEYS, type HotkeyCapture, type HotkeyKey, type HotkeyPrefs, type HotkeyStatus } from './shell'

  type RowDef = {
    key: HotkeyKey
    label: string
    hint: string
  }

  const ALL_ROWS: RowDef[] = [
    { key: 'search', label: 'Search / Command Bar', hint: 'Open the unified command bar from anywhere.' },
    { key: 'shelf', label: 'Notch Hub / Shelf', hint: 'Open the Shelf in the Notch.' },
    { key: 'reach', label: 'Dock and Notch', hint: 'Go to the Dock with the keyboard. Press it again for the Notch, then the Side Notch. Esc goes back.' },
    { key: 'dictate', label: 'Voice Dictate', hint: 'Hold while speaking. Choose a hands-free gesture under Voice, Transcript.' },
    { key: 'edit', label: 'Edit selection', hint: 'Select text, then speak a change. Edit uses the cleanup model and skips web search.' },
    { key: 'ask', label: 'Voice Ask / Assistant', hint: 'Spoken question with optional web grounding & speech reply.' },
    { key: 'circle', label: 'Circle a reference', hint: 'Move the pointer in a loop, then choose Ask about image or Dictate.' },
    { key: 'capture_ocr', label: 'Capture Text (OCR)', hint: 'Extract text from any screen region to clipboard & Shelf.' },
    { key: 'capture_screen', label: 'Capture Screen', hint: 'Capture the active display straight to clipboard & Shelf.' },
    { key: 'capture_region', label: 'Capture Region', hint: 'Freeze screen to select a window or custom region.' },
    { key: 'record_region', label: 'Record Region', hint: 'Start or stop recording a region as MP4.' },
    { key: 'record_screen', label: 'Record Screen', hint: 'Start or stop full-screen H.264 MP4 recording.' },
  ]

  const CAPTURE_ROWS: RowDef[] = ALL_ROWS.filter(r => r.key.startsWith('capture_') || r.key.startsWith('record_'))
  const VOICE_ROWS: RowDef[] = ALL_ROWS.filter(r => r.key === 'dictate' || r.key === 'ask' || r.key === 'edit' || r.key === 'circle')

  let {
    hotkeys,
    statuses = {},
    writable = false,
    capture = null,
    mode = 'all',
    found = '',
    onstart,
    oncancel,
    onreset,
    onrestore,
  }: {
    hotkeys: HotkeyPrefs
    statuses?: Record<string, HotkeyStatus>
    writable?: boolean
    capture?: HotkeyCapture | null
    mode?: 'all' | 'voice' | 'capture'
    found?: string
    onstart: (action: HotkeyKey) => void
    oncancel: () => void
    onreset?: () => void
    /** Put one shortcut back to its default. */
    onrestore?: (action: HotkeyKey) => void
  } = $props()

  const rows = $derived(mode === 'voice' ? VOICE_ROWS : mode === 'capture' ? CAPTURE_ROWS : ALL_ROWS)
  const activeRecording = $derived(
    capture && !capture.done && !capture.cancelled ? capture.action : null,
  )
  const isCustom = $derived(
    (Object.keys(DEFAULT_HOTKEYS) as HotkeyKey[]).some(k => hotkeys[k] !== DEFAULT_HOTKEYS[k]),
  )
  const sectionId = $derived(mode === 'voice' ? 's-voice_shortcuts' : mode === 'capture' ? 's-capture_shortcuts' : 's-hotkey')
  const isFound = $derived(found === sectionId.slice(2))
  const errorForSection = $derived(
    capture?.error && rows.some(r => r.key === capture.action) ? capture.error : null,
  )

  function toggleRecord(key: HotkeyKey) {
    if (!writable) return
    if (activeRecording === key) {
      oncancel()
    } else {
      onstart(key)
    }
  }

  function pillText(key: HotkeyKey): string {
    if (activeRecording === key) {
      return capture?.keys ? `${capture.keys}…` : 'Press shortcut… (Esc to cancel)'
    }
    return hotkeys[key] || DEFAULT_HOTKEYS[key]
  }

  /** The action that already uses another one's default keys, so restoring would collide. */
  function holder(key: HotkeyKey): string {
    const other = (Object.keys(DEFAULT_HOTKEYS) as HotkeyKey[]).find(k => k !== key && hotkeys[k] === DEFAULT_HOTKEYS[key])
    return other ? ALL_ROWS.find(r => r.key === other)?.label ?? other : ''
  }
</script>

{#if mode === 'all'}
  <h2>
    Keyboard Shortcuts
    <span class="sub">Click to rebind a shortcut. You can combine modifier keys.</span>
    {#if onreset}
      <button class="add" disabled={!writable || !!activeRecording || !isCustom} onclick={onreset}>
        Reset defaults
      </button>
    {/if}
  </h2>
{:else}
  <h2>Shortcuts<span>Select a shortcut to change its keys.</span></h2>
{/if}

<section id={sectionId} class:found={isFound}>
  {#each rows as row (row.key)}
    {@const st = statuses[row.key]}
    {@const rec = activeRecording === row.key}
    <div class="row hk-row">
      <div class="hk-label">
        {row.label}
        <small>{row.hint}</small>
      </div>
      <div class="hk-controls">
        {#if st?.fallback && !rec}
          <span
            class="hk-fallback"
            title={st.active
              ? `Another app currently holds ${st.configured}. Sable fell back to ${st.active}.`
              : `Another app currently holds ${st.configured}.`}
          >
            <Icon name="reroute" size={12}/>
            <span class="hk-fallback-label">{st.active ? 'Fallback' : 'In use'}</span>
            {#if st.active}<span class="hk-fallback-key">{st.active}</span>{/if}
          </span>
        {/if}
        <button
          type="button"
          class="hk-pill"
          class:recording={rec}
          aria-pressed={rec}
          aria-label={`Rebind ${row.label} shortcut (currently ${hotkeys[row.key] || DEFAULT_HOTKEYS[row.key]})`}
          disabled={!writable}
          onclick={() => toggleRecord(row.key)}
        >
          {#if rec}<Icon name="capture" size={12}/>{/if}
          <span>{pillText(row.key)}</span>
        </button>
        {#if onrestore && !rec && hotkeys[row.key] && hotkeys[row.key] !== DEFAULT_HOTKEYS[row.key]}
          {@const taken = holder(row.key)}
          <button
            type="button"
            class="hk-restore"
            disabled={!writable || !!activeRecording || !!taken}
            title={taken ? `${DEFAULT_HOTKEYS[row.key]} is in use by ${taken}.` : `Reset to ${DEFAULT_HOTKEYS[row.key]}`}
            aria-label={`Reset ${row.label} to ${DEFAULT_HOTKEYS[row.key]}`}
            onclick={() => onrestore(row.key)}
          >
            <Icon name="reset" size={13}/>
          </button>
        {/if}
      </div>
    </div>
  {/each}

  {#if mode === 'all'}
    <div class="row hk-row">
      <div class="hk-label">
        Sable Settings
        <small>Open Settings while the Search bar is focused (in-app).</small>
      </div>
      <kbd>Ctrl+,</kbd>
    </div>
  {/if}

  {#if errorForSection}
    <div class="row status hk-err" role="status">
      <Icon name="close" size={14}/>{errorForSection}
    </div>
  {/if}
</section>

<style>
  /* The heading holds a title, a hint and a button. On a narrow window the hint takes its own line. */
  h2 {flex-wrap:wrap;row-gap:4px}
  h2 .sub {margin:0 auto 0 12px;padding-left:0;text-align:left;font-size:12px;color:var(--text-3)}
  .hk-row {gap:14px}
  .hk-label {flex:1 1 220px;min-width:0}
  .hk-controls {display:flex;align-items:center;justify-content:flex-end;flex-wrap:wrap;gap:8px;flex:none;max-width:100%}
  .hk-restore {width:28px;height:30px;color:var(--text-3);border-radius:var(--c-sm)}

  .hk-pill {
    display:inline-flex;align-items:center;justify-content:center;gap:7px;
    min-width:108px;min-height:30px;padding:5px 11px;
    font:520 12px/16px var(--face-mono);color:var(--text);
    background:var(--sheen) var(--bg-raised);
    border:1px solid var(--border-control);border-radius:var(--c-sm);
    box-shadow:var(--bevel-top),0 1px 1px rgb(0 0 0 / .13);
    transition:border-color 150ms,background-color 150ms,box-shadow 150ms,color 150ms,transform 160ms var(--ease-out);
  }
  .hk-pill:hover:not(:disabled) {
    border-color:var(--border-strong);
    background:var(--bg-pressed);
    color:var(--text);
  }
  .hk-pill:disabled {opacity:1;cursor:default;color:var(--text-2)}
  .hk-pill.recording {
    min-width:210px;
    color:var(--live-2);
    border-color:var(--live-border);
    background:linear-gradient(var(--live-wash),transparent),var(--bg-well);
    box-shadow:var(--recess),0 0 0 3px color-mix(in srgb,var(--live) 16%,transparent);
  }
  .hk-controls :global(svg) {flex:none;stroke-width:2.4}
  .hk-pill.recording :global(svg) {
    color:var(--live-2);
    animation:capture-pulse 1.4s ease-in-out infinite;
  }
  @keyframes capture-pulse {50% {opacity:.65}}

  .hk-fallback {
    display:inline-flex;align-items:center;gap:6px;
    min-height:30px;padding:0 10px;border-radius:var(--c-sm);
    white-space:nowrap;
    background:linear-gradient(180deg,rgb(255 255 255 / .025),transparent),var(--bg-well);
    border:1px solid var(--border);
    box-shadow:var(--recess);
  }
  .hk-fallback :global(svg) {color:var(--warn)}
  .hk-fallback-label {
    font:500 11px/1 var(--face-sans);color:var(--text-3);
  }
  .hk-fallback-key {
    font:500 11.5px/1 var(--face-mono);color:var(--text-2);
    letter-spacing:-.01em;
  }

  .hk-err {color:var(--danger)}
</style>
