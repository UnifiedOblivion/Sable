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
    { key: 'shelf', label: 'Notch Hub / File Shelf', hint: 'One-hand toggle straight to the Expanded Notch Shelf.' },
    { key: 'dictate', label: 'Voice Dictate', hint: 'Hold ≥ 280 ms for push-to-talk, or tap for hands-free.' },
    { key: 'ask', label: 'Voice Ask / Assistant', hint: 'Spoken question with optional web grounding & speech reply.' },
    { key: 'capture_ocr', label: 'Capture Text (OCR)', hint: 'Extract text from any screen region to clipboard & Shelf.' },
    { key: 'capture_screen', label: 'Capture Screen', hint: 'Capture the active display straight to clipboard & Shelf.' },
    { key: 'capture_region', label: 'Capture Region', hint: 'Freeze screen to select a window or custom region.' },
    { key: 'record_region', label: 'Record Region', hint: 'Start or stop an out-of-process MP4 region recording.' },
    { key: 'record_screen', label: 'Record Screen', hint: 'Start or stop full-screen H.264 MP4 recording.' },
  ]

  const VOICE_ROWS: RowDef[] = ALL_ROWS.filter(r => r.key === 'dictate' || r.key === 'ask')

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
  }: {
    hotkeys: HotkeyPrefs
    statuses?: Record<string, HotkeyStatus>
    writable?: boolean
    capture?: HotkeyCapture | null
    mode?: 'all' | 'voice'
    found?: string
    onstart: (action: HotkeyKey) => void
    oncancel: () => void
    onreset?: () => void
  } = $props()

  const rows = $derived(mode === 'voice' ? VOICE_ROWS : ALL_ROWS)
  const activeRecording = $derived(
    capture && !capture.done && !capture.cancelled ? capture.action : null,
  )
  const isCustom = $derived(
    (Object.keys(DEFAULT_HOTKEYS) as HotkeyKey[]).some(k => hotkeys[k] !== DEFAULT_HOTKEYS[k]),
  )
  const sectionId = $derived(mode === 'voice' ? 's-voice_shortcuts' : 's-hotkey')
  const isFound = $derived(mode === 'voice' ? found === 'voice_shortcuts' : found === 'hotkey')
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
</script>

{#if mode === 'all'}
  <h2>
    Keyboard Shortcuts
    <span class="sub">Click any shortcut to rebind · modifier chords supported.</span>
    {#if onreset}
      <button class="add" disabled={!writable || !!activeRecording || !isCustom} onclick={onreset}>
        Reset defaults
      </button>
    {/if}
  </h2>
{:else}
  <h2>Shortcuts<span>Hold ≥ 280 ms for push-to-talk, or tap for hands-free · click to rebind.</span></h2>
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
            <i aria-hidden="true"></i>
            <span class="hk-fallback-label">{st.active ? 'Fallback' : 'In use'}</span>
            {#if st.active}<span class="hk-fallback-key">{st.active}</span>{/if}
          </span>
        {/if}
        <button
          type="button"
          class="hk-pill"
          class:recording={rec}
          aria-pressed={rec}
          aria-label={`Rebind ${row.label} shortcut (currently ${hotkeys[row.key]})`}
          disabled={!writable}
          onclick={() => toggleRecord(row.key)}
        >
          {#if rec}<i class="rec-dot" aria-hidden="true"></i>{/if}
          <span>{pillText(row.key)}</span>
        </button>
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
  h2 .sub {margin:0 auto 0 12px;padding-left:0;text-align:left;font-size:12px;color:var(--text-3)}
  .hk-row {gap:14px}
  .hk-label {flex:1;min-width:0}
  .hk-controls {display:flex;align-items:center;gap:8px;flex:none}

  .hk-pill {
    display:inline-flex;align-items:center;justify-content:center;gap:7px;
    min-width:108px;min-height:30px;padding:5px 11px;
    font:520 12px/16px var(--face-mono);color:var(--text);
    background:var(--sheen) var(--bg-raised);
    border:1px solid var(--border-control);border-radius:var(--r-soft);
    box-shadow:var(--bevel-top),inset 0 -1px 0 rgb(0 0 0 / .4);
    transition:border-color 150ms,background-color 150ms,box-shadow 150ms,color 150ms,transform 160ms var(--ease-out);
  }
  .hk-pill:hover:not(:disabled) {
    border-color:var(--border-strong);
    background:linear-gradient(#26262c,#1c1c21);
    color:#fff;
  }
  .hk-pill:disabled {opacity:1;cursor:default;color:var(--text-2)}
  .hk-pill.recording {
    min-width:210px;
    color:var(--live-2);
    border-color:var(--live-border);
    background:linear-gradient(var(--live-wash),transparent),var(--bg-well);
    box-shadow:var(--recess),0 0 0 3px color-mix(in srgb,var(--live) 16%,transparent);
  }
  .rec-dot {
    width:6px;height:6px;border-radius:50%;flex:none;
    background:var(--live-2);box-shadow:0 0 8px var(--live);
  }

  .hk-fallback {
    display:inline-flex;align-items:center;gap:6px;
    min-height:30px;padding:0 10px;border-radius:var(--r-soft);
    white-space:nowrap;
    background:linear-gradient(180deg,rgb(255 255 255 / .025),transparent),var(--bg-well);
    border:1px solid var(--border);
    box-shadow:var(--recess);
  }
  .hk-fallback i {
    width:5px;height:5px;border-radius:50%;flex:none;
    background:#dfb064;box-shadow:0 0 6px rgb(223 176 100 / .45);
  }
  .hk-fallback-label {
    font:500 11px/1 var(--face-sans);color:var(--text-3);
  }
  .hk-fallback-key {
    font:500 11.5px/1 var(--face-mono);color:var(--text-2);
    letter-spacing:-.01em;
  }

  .hk-err {color:var(--danger)}
</style>
