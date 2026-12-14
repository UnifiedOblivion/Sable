<div align="center">

<img src="docs/media/sable-icon-256.png" width="96" height="96" alt="Sable icon" />

# Sable

A 3.4 MiB native Rust desktop shell for Windows 11 — uniting a macOS-grade Dock, Dynamic Top Notch, sub-millisecond Search, dual-monitor Capture/OCR/Recording, and live Voice Assistant in ~23 MiB idle RAM.

<p>
  <img src="https://img.shields.io/badge/Rust-2021-0c0c0f?style=flat&logo=rust&logoColor=b7acff&labelColor=17171e" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/Win32_%2B_Direct2D-windows_0.62-0c0c0f?style=flat&labelColor=17171e&color=242038" alt="Win32 and Direct2D" />
  <img src="https://img.shields.io/badge/Windows_11-x64-0c0c0f?style=flat&labelColor=17171e&color=242038" alt="Windows 11 x64" />
  <img src="https://img.shields.io/badge/License-MIT-0c0c0f?style=flat&labelColor=17171e&color=242038" alt="MIT License" />
  <img src="https://img.shields.io/badge/Electron-Zero-0c0c0f?style=flat&labelColor=17171e&color=312759" alt="Zero Electron" />
</p>

<br />

<img src="docs/media/hero.png" width="100%" alt="Sable desktop hero showing the active Dynamic Top Notch, Command Bar search with app preview and quick controls, and multi-monitor Dock" />

</div>

---

## Why Sable

A typical Windows 11 power-user setup runs four separate background apps: a launcher, a dock, a screenshot/OCR tool, and a voice or AI assistant. Together those tools hold over 1.3 GiB of idle RAM across 20+ background processes, fight over global hotkeys, and duplicate icon caches, audio sessions, and GPU contexts.

Sable consolidates all five daily surfaces into a single native Win32/Direct2D process (`sable.exe`, 3.4 MiB). At rest it retains no Direct3D device, opens no audio sessions, spawns no background WebView2 processes, and settles to ~23 MiB working set with 0.0% CPU usage.

<div align="center">
  <img src="docs/media/benchmarks.svg" width="100%" alt="Settled idle working set and process count comparison on Windows 11 build 26300" />
</div>

| Capability | **Sable** *(All-in-One)* | **Raycast for Windows 2.16** *(Launcher)* | **MyDockFinder** *(Dock)* | **Typical 4-App Stack** |
| :--- | :--- | :--- | :--- | :--- |
| **Settled Idle RAM (WS)** | **23 MiB** | 963 MiB (41×) | 196 MiB (8.5×) | 1,300+ MiB (>55×) |
| **Background Processes** | **1** | 10 | 4 | 20+ |
| **Idle CPU** | **0.0%** | Active timers | Active timers | Multiple background loops |
| **Binary / Footprint** | **3.4 MiB single exe** | Hundreds of MiB | Multi-DLL bundle | 1+ GiB installed |
| **Tier 0 Search Latency** | **0.01 ms** (0 heap allocs) | Sub-frame (Electron/UI) | — | Varies per app |
| **Multi-Monitor** | Per-display Dock, Notch & fullscreen hiding | Active display | Multi-display | Fragmented per app |
| **Live Liquid Glass** | `Windows.UI.Composition` host backdrop (0 capture loops) | No | Custom blur | Varies |
| **Capture, OCR & Recording** | Built-in dual-monitor WGC, Windows OCR, MP4, Editor | Extensions / third-party | No | Separate capture app |
| **Voice Dictation & FFT** | WASAPI 16 kHz + 28-band FFT + web-grounded Ask | Separate AI chat | No | Separate voice app |
| **Architecture** | Pure Rust + Win32 + Direct2D (`70` Cargo packages) | Heavy multi-process runtime | C++ / Steam runtime | 4 disjoint runtimes |

*All idle memory and process measurements were recorded at rest on the same Windows 11 (build 26300) workstation.*

---

## Meet the Sable Marten

Sable's companion is a procedural Direct2D sculpture named for *Martes zibellina* — drawn in code with zero sprite sheets or video loops, rendered directly inside the Dynamic Top Notch (`1.47 ms` p95 frame time), and harmonized across the full 360° OKLCH accent wheel.

<div align="center">
  <img src="docs/media/avatar-motion.webp" width="100%" alt="Animated 30 fps Direct2D loop of the Sable Marten moving through Idle, Listening, Thinking, Searching Web as the Celestial Meridian Globe, Speaking, and back to Idle" />
</div>

<br />

<div align="center">
  <img src="docs/media/avatar-moods.png" width="100%" alt="Five mood states of the Sable Marten: Idle, Listening, Thinking, Searching Web, and Speaking" />
</div>

- **Idle:** Soft ambient breathing and curled sable-brush tail at rest.
- **Listening:** One-ear attentive tilt paired with the live Aurora Silk ribbon driven by real microphone energy.
- **Thinking:** Diagonal specular glass sheen sweeping across the dark obsidian head while an answer is prepared.
- **Searching Web:** Smooth 3D turn morph into the **Celestial Meridian Globe**, strictly bounded to the active web-search request window.
- **Speaking:** Synchronized to Studio Bars during spoken reply playback.

---

## Feature Tour

### 1. Multi-Monitor Dock, Widgets & Live Window Previews

Each connected display owns its own independent Dock surface sharing one decoded icon cache in memory. Hovering one monitor leaves every other monitor untouched, and entering a borderless or exclusive fullscreen game hides only that display's Dock and Notch.

<div align="center">
  <img src="docs/media/dock-motion.webp" width="100%" alt="Animated 30 fps Direct2D Dock motion demo showing raised-cosine magnification wave, hover glow, elastic launch bounce, and gentle asymmetric return" />
</div>

- **Physics & geometry:** Nook (concave bezel shoulders), Pill, and Rectangular shapes; raised-cosine magnification wave (`1.26 ms` p95) that keeps total row width steady as the pointer glides; three-arc elastic launch bounce; and configurable asymmetric return smoothness (`Crisp`, `Balanced`, `Gentle`, `UltraGentle`, or custom millisecond curve).
- **Drag, drop & live previews:** OLE drag-to-pin for apps and folders, smooth drag-to-reorder, live `DwmRegisterThumbnail` hover cards over running windows, and undoable drag-to-Recycle-Bin deletion with confirmation before emptying.
- **Zero-polling widgets:** Built-in Volume, Mini Media, and Storage & Network widgets plus Windows folder shortcuts (Recycle Bin, This PC, Downloads, Control Panel, Windows Settings, Show Desktop) that read state on Windows notifications or on hover rather than polling on timers.

<div align="center">
  <img src="docs/media/dock-widgets.png" width="100%" alt="Sable Dock menus, Volume and Mini Media widgets, Storage and Network hover cards, Recycle Bin drop glow, and Light Liquid Glass variant" />
</div>

---

### 2. Dynamic Top Notch & Unified File Shelf

The Top Notch anchors to the display's top bezel and transitions cleanly across Rest, Glance, Active, and Expanded states (`1.47 ms` p95, zero blank morph frames).

<div align="center">
  <img src="docs/media/notch-shelf.png" width="100%" alt="Expanded Top Notch File Shelf showing screenshots, OCR text, voice transcripts, MP4 clips, context menu, and resting Glance confirmations" />
</div>

- **Unified 4×2 File Shelf:** Press `` Alt+` `` or drag any file onto the Notch to open the Shelf. Holds screenshots, OCR extractions, voice transcripts, recorded MP4 clips, and dropped files with lazy thumbnails, right-click actions (`Open`, `Copy`, `Annotate`, `Copy Text (OCR)`, `Pin to Screen`, `Reveal in Explorer`, `Delete`), and native OLE drag-out into any Windows app.
- **Resting styles & 6 materials:** Choose Hardware Notch, Floating Pill, or Minimal Hairline, and set materials globally or per surface across **Pitch Obsidian**, **Pure Obsidian**, **Graphite**, **Liquid Glass**, **Light Liquid Glass**, and **Dark Liquid Glass**.
- **Real compositor Liquid Glass:** Uses `Windows.UI.Composition` host-backdrop plates with zero screen-capture loops; switching back to an opaque material tears every glass plate down cleanly.

<div align="center">
  <img src="docs/media/materials.png" width="100%" alt="Comparison of all six Sable materials across the Top Notch and Dock" />
</div>

<details>
<summary>Live Windows.UI.Composition host-backdrop readback proof (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/liquid-glass-live.png" width="100%" alt="Live compositor readback of Sable Dock in Liquid Glass over high-contrast vertical stripes demonstrating true host-backdrop blur" />
</div>
</details>

---

### 3. Instant Search, Hardware Cockpit & Atelier Settings

Press `Alt+Space` for zero-allocation Tier 0 search (`0.006 ms` p50, `0.010 ms` p95 across the live catalog, and `0.18 ms` p95 at 10,000+ rows).

- **Unified index:** Searches Start Menu apps, App Paths, MSIX packages, Steam and Epic libraries, 220+ Windows Settings pages, Control Panel applets, scoped local folders (with optional Everything integration), built-in commands, math evaluation, and saved Shelf/Voice artifacts.
- **Atelier Settings (on-demand WebView2):** Built in Svelte 5 with a live interactive stage preview for materials, 360° OKLCH accents, dock physics, per-monitor placement maps, and click-to-rebind keyboard shortcuts with automatic conflict fallback pills. Closing Settings tears down all `5 → 0` WebView2 child processes immediately.
- **Hardware Cockpit:** Live audio output/input switching, per-app WASAPI volume sliders, DDC/CI external monitor brightness control, dark mode toggle, and network telemetry — also accessible directly from Search Quick Controls and the Notch Controls tab.

<div align="center">
  <img src="docs/media/settings-atelier.png" width="100%" alt="Sable Atelier Settings showing live surface preview, six material cards, and glass intensity sliders" />
</div>

<br />

<div align="center">
  <img src="docs/media/settings-shortcuts.png" width="100%" alt="Sable Search and Scope settings showing dual-monitor display map and click-to-rebind keyboard shortcuts with conflict fallback indicators" />
</div>

<details>
<summary>Hardware & Controls cockpit view (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/settings-hardware.png" width="100%" alt="Sable Hardware and Controls page showing Windows audio output switcher, master volume, and per-app audio mixer" />
</div>
</details>

---

### 4. Dual-Monitor Capture, Windows OCR, H.264 Recording & Annotation Editor

Sable captures across multi-monitor desktops (verified on `5120×1440` dual-1440p setups) using `Windows.Graphics.Capture` and releases its Direct3D device immediately after each grab (`0` retained devices, `83 ms` p50 to freeze-frame overlay).

<div align="center">
  <img src="docs/media/capture-overlay.png" width="100%" alt="Dual-monitor freeze-frame capture overlay with selection dimensions, quick action bar, and floating pinned capture cards" />
</div>

- **Region, Screen & Native OCR:** Drag any region across monitor seams to Copy, Save to Shelf, Annotate, Record, extract text via `Windows.Media.Ocr`, or Pin to screen. Floating pins hold only a lightweight DIB (`~1.5 MiB` private memory each, zero retained GDI leaks on close).
- **Out-of-process H.264 MP4 recording (`--record-host`):** Records any region or display directly to standards-compliant H.264 MP4 via Windows Media Foundation — no FFmpeg required at runtime. While recording, the Notch displays a live crimson indicator, elapsed timer, and Stop/Cancel controls; stopping terminates the worker process and indexes the clip immediately in the Shelf and Tier 0 Search.
- **On-demand Annotation Studio (`--editor-host`):** Annotate any capture or Shelf shot with arrows, rectangles, ellipses, freehand ink, highlighter, pixelate/blur redaction, text callouts, numbered step badges, crop, and undo/redo. Closing the editor releases all `5 → 0` WebView2 processes.

<div align="center">
  <img src="docs/media/annotation-editor.png" width="100%" alt="Sable Annotation Editor showing numbered step callouts, highlight, arrow, label, and pixelate redaction" />
</div>

<br />

<div align="center">
  <img src="docs/media/recording-search.png" width="100%" alt="Active Notch recording bar, saved MP4 clip tile in the File Shelf, and Tier 0 Search clip preview with Open, Copy, and Reveal actions" />
</div>

---

### 5. Real 28-Band FFT Voice Dictation & Web-Grounded Assistant

Voice capture runs on event-driven WASAPI 16 kHz audio (`0` audio sessions and `0` voice threads when idle) feeding a pure-Rust 1024-point FFT that drives 28 frequency bands directly into the Notch's **Aurora Silk**, **Halftone Matrix**, and **Studio Bars** visualizers.

<div align="center">
  <img src="docs/media/voice-dictation.png" width="100%" alt="Direct2D live dictation preview strip beneath the Active Notch showing word count, Clean/Concise/Email/Code style presets, and Voice Ask Web state" />
</div>

- **Push-to-talk or hands-free:** Hold `Ctrl+Win` (`≥ 280 ms`) for push-to-talk dictation, or tap once for hands-free capture. Use `Ctrl+Win+Shift` for spoken **Voice Ask** with optional web grounding and spoken reply synthesis (`Windows.Media.SpeechSynthesis`).
- **Live Direct2D dictation strip & 5 cleanup styles:** Renders below the Active Notch with live word count, caret, and style badge across `Raw`, `Clean`, `Concise`, `Email`, and `Code`.
- **Focus-verified gated paste:** Verifies the target window and elevation level before pasting. If focus moved or the foreground window is elevated, Sable copies the transcript safely and leaves the prior clipboard intact where appropriate, showing a clear Glance confirmation.
- **Credential Manager isolation & opt-in import:** OpenRouter and Deepgram API keys live solely in Windows Credential Manager and are never sent over WebView2 IPC. Optional read-only importers let existing standalone Vellum and ScreenCut users migrate history and credentials without modifying source files.

---

## Keyboard Shortcuts

Every global shortcut can be rebound with a single click in **Settings → Search & Scope** (including modifier-only chords routed through a lightweight `WH_KEYBOARD_LL` engine). If another application already holds a default chord, Sable registers its fallback automatically and surfaces a subtle status pill in Settings.

| Action | Default Shortcut | Automatic Fallback | Notes |
| :--- | :--- | :--- | :--- |
| **Search / Command Bar** | `Alt+Space` | `Ctrl+Alt+Space`, `Ctrl+Shift+Space` | Opens on active or chosen display |
| **Notch Hub / File Shelf** | `` Alt+` `` | `` Ctrl+Alt+` ``, `` Ctrl+Shift+` `` | One-hand toggle to Expanded Shelf |
| **Voice Dictate** | `Ctrl+Win` | `Ctrl+Alt+D` | Hold ≥ 280 ms PTT, or tap hands-free |
| **Voice Ask / Assistant** | `Ctrl+Win+Shift` | `Ctrl+Alt+A` | Spoken Q&A + web search + TTS |
| **Capture Text (OCR)** | `Ctrl+Shift+2` | `Ctrl+Alt+2` | Select region and copy OCR text |
| **Capture Screen** | `Ctrl+Shift+3` | `Ctrl+Alt+3` | Full active monitor to clipboard & Shelf |
| **Capture Region** | `Ctrl+Shift+4` | `Ctrl+Alt+4` | Freeze-frame region/window picker |
| **Record Region** | `Ctrl+Shift+5` | `Ctrl+Alt+5` | Start/stop out-of-process MP4 recording |
| **Record Screen** | `Ctrl+Shift+6` | `Ctrl+Alt+6` | Record active display to H.264 MP4 |
| **Open Settings** | `Ctrl+,` | — | Available while Search is open |

---

## Architecture & Engineering Discipline

Sable is organized as a lean 9-crate Rust workspace plus one embedded Svelte 5 UI bundle. The entire dependency graph holds **70 Cargo packages** (`Cargo.lock`), anchored on `windows 0.62` with **zero Tokio, zero Reqwest, and zero Electron**.

| Crate / Directory | Responsibility |
| :--- | :--- |
| `crates/host` | Binary entry (`sable.exe`), Win32 event loop, multi-monitor surfaces, Notch/Dock/Search coordination, `Windows.UI.Composition` glass, DWM previews, on-demand `--settings-host` / `--editor-host` / `--record-host` lifecycles, and proof suites |
| `crates/render` | Direct2D & DirectWrite drawing canvas, WIC bitmap encoding, on-demand D3D11/DirectComposition GPU frames, procedural **Sable Marten** & Celestial Meridian avatar renderer, and vector iconography |
| `crates/dock` | Dock layout engine, raised-cosine magnification wave, spring physics, asymmetric exit curves, three-arc launch hop, drag/reorder/drop geometry, and widgets |
| `crates/island` | Dynamic Top Notch state machine (`Rest`, `Glance`, `Active`, `Expanded`), File Shelf grid, 28-band voice visualizers (`Aurora Silk`, `Halftone Matrix`, `Studio Bars`), recording bar, and live dictation strip |
| `crates/search` | Zero-allocation Tier 0 fuzzy/prefix ranker, recency decay, math evaluator, and lock-free catalog snapshots |
| `crates/capture` | Dual-monitor `Windows.Graphics.Capture` freeze-frame grabber, selection overlay, `Windows.Media.Ocr`, DIB-only floating pins, and Media Foundation H.264 MP4 recorder |
| `crates/voice` | Event-driven WASAPI 16 kHz mic capture, pure-Rust 1024-pt FFT band analyzer, WinHTTP OpenRouter/Deepgram client, 5 dictation cleanup styles, Credential Manager secrets, and WinRT TTS |
| `crates/artifacts` | Unified on-disk artifact store (screenshots, clips, OCR notes, transcripts, dropped files) and opt-in read-only Vellum / ScreenCut importers |
| `crates/platform-win` | App/MSIX/Steam/Epic discovery, disk-cached shell icon extraction, `RegisterHotKey` + `WH_KEYBOARD_LL` modifier chords, OLE drag-out, focus-verified insertion, DDC/CI brightness, WASAPI audio mixer, and OKLCH accents |
| `ui/` | On-demand Svelte 5 + TypeScript bundles for Atelier Settings and the Screenshot Annotation Editor (compiled into single-file assets embedded at build time) |

### Built-in Automated Proof Suites

Every phase ships with deterministic verification commands that validate idle RAM/CPU, zero handle leaks across 1,000+ cycles, zero Tier 0 allocations, capture/OCR accuracy, WASAPI teardown across 200 mic cycles, and WebView2 `5 → 0` process teardown without altering your Windows settings:

```powershell
.\target\release\sable.exe --phase0-proof proof
.\target\release\sable.exe --phase1-proof proof-phase1
.\target\release\sable.exe --phase2-proof proof-phase2
```

---

## Build & Run from Source

### Requirements

- **Windows 11 (x64)** with MSVC C++ Build Tools and Windows 11 SDK
- **Rust** stable toolchain (`rustup`, `cargo`, `rustfmt`, `clippy`)
- **Node.js 20+** and `npm` (for building the embedded `ui/dist/` bundle)
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11; used only on demand when Settings or the Annotation Editor is open)

### Steps

```powershell
git clone https://github.com/UnifiedOblivion/Sable.git
Set-Location Sable

# 1. Build the embedded Svelte 5 Settings & Annotation Editor bundles
Set-Location ui
npm ci
npm run build
Set-Location ..

# 2. Compile the optimized native release executable
cargo build --release

# 3. Launch Sable
.\target\release\sable.exe
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for lint, test, formatting, and media export commands.

---

## License

Sable is released under the [MIT License](LICENSE).
