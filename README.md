<div align="center">

<img src="docs/media/sable-icon-256.png" width="96" height="96" alt="Sable icon" />

# Sable

A 4.25 MiB native Rust desktop shell for Windows 11 — uniting a Windows Taskbar-synced Dock with live Weather, Dynamic Top Notch, sub-millisecond Search, dual-monitor Capture/OCR/Recording, Cloud & Local Voice with Screen Context, AI Coding Agent Monitoring, and Curated MCP Connectors in ~24 MiB idle RAM.

<p>
  <img src="https://img.shields.io/badge/Rust-2021-0c0c0f?style=flat&logo=rust&logoColor=b7acff&labelColor=17171e" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/Win32_%2B_Direct2D-windows_0.62-0c0c0f?style=flat&labelColor=17171e&color=242038" alt="Win32 and Direct2D" />
  <img src="https://img.shields.io/badge/Windows_11-x64-0c0c0f?style=flat&labelColor=17171e&color=242038" alt="Windows 11 x64" />
  <img src="https://img.shields.io/badge/License-MIT-0c0c0f?style=flat&labelColor=17171e&color=242038" alt="MIT License" />
  <img src="https://img.shields.io/badge/Electron-Zero-0c0c0f?style=flat&labelColor=17171e&color=312759" alt="Zero Electron" />
</p>

<br />

<img src="docs/media/hero.png" width="100%" alt="Sable desktop hero showing the active Dynamic Top Notch, Command Bar search with app preview and quick controls, and multi-monitor Dock with weather and 12-hour clock" />

</div>

---

## Why Sable

A typical Windows 11 power-user setup runs four or more separate background apps: a launcher, a dock, a screenshot/OCR tool, a voice assistant, and an AI coding-agent monitor. Together those tools hold over 1.3 GiB of idle RAM across 20+ background processes, fight over global hotkeys, and duplicate icon caches, audio sessions, and GPU contexts.

Sable consolidates all of those daily surfaces into a single native Win32/Direct2D process (`sable.exe`, 4.25 MiB) backed by just **70 Cargo packages** (`Cargo.lock`). At rest it retains no Direct3D device, opens no audio sessions, spawns no background WebView2 or MCP processes, and settles to **~24 MiB working set** with **0.0% CPU usage**.

<div align="center">
  <img src="docs/media/benchmarks.svg" width="100%" alt="Settled idle working set and process count comparison on Windows 11 build 26300" />
</div>

| Capability | **Sable** *(All-in-One)* | **Raycast for Windows 2.16** *(Launcher)* | **MyDockFinder** *(Dock)* | **Typical 4-App Stack** |
| :--- | :--- | :--- | :--- | :--- |
| **Settled Idle RAM (WS)** | **~24 MiB** | 963 MiB (40×) | 196 MiB (8×) | 1,300+ MiB (>50×) |
| **Background Processes** | **1** | 10 | 4 | 20+ |
| **Idle CPU** | **0.0%** | Active timers | Active timers | Multiple background loops |
| **Binary / Footprint** | **4.25 MiB single exe** | Hundreds of MiB | Multi-DLL bundle | 1+ GiB installed |
| **Tier 0 Search Latency** | **0.01 ms** (0 heap allocs) | Sub-frame (Electron/UI) | — | Varies per app |
| **Multi-Monitor** | Per-display Dock, Notch & fullscreen hiding | Active display | Multi-display | Fragmented per app |
| **Live Liquid Glass** | `Windows.UI.Composition` host backdrop (0 capture loops) | No | Custom blur | Varies |
| **Capture, OCR & Recording** | Dual-monitor WGC, Windows OCR, H.264 MP4, Editor | Extensions / third-party | No | Separate capture app |
| **Voice & Screen Context** | Cloud + Local Whisper/SAPI/Ollama + UIA/OCR Screen Context | Separate AI chat | No | Separate voice app |
| **Agents & MCP Connectors** | Native Notch/Dock monitor, dispatch, 8 curated MCP connectors | Extensions | No | Separate monitor + plugins |
| **Architecture** | Pure Rust + Win32 + Direct2D (`70` Cargo packages) | Heavy multi-process runtime | C++ / Steam runtime | 4+ disjoint runtimes |

*All idle memory and process measurements were recorded at rest on the same Windows 11 (build 26300) workstation.*

---

## Meet the Sable Marten

Sable's companion is a procedural Direct2D sculpture named for *Martes zibellina* — drawn in code with cached Bezier geometry plates, zero sprite sheets or video loops, rendered directly inside the Dynamic Top Notch (`1.60 ms` p95 frame time, zero warmed heap allocations), and harmonized across the full 360° OKLCH accent wheel.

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

### 1. Multi-Monitor Dock, Windows Taskbar Mirror, Weather & Live Previews

Each connected display owns its own independent Dock surface sharing one decoded icon cache in memory. Hovering one monitor leaves every other monitor untouched, and entering a borderless or exclusive fullscreen game hides only that display's Dock and Notch.

<div align="center">
  <img src="docs/media/dock-motion.webp" width="100%" alt="Animated 30 fps Direct2D Dock motion demo showing raised-cosine magnification wave, hover glow, elastic launch bounce, and gentle asymmetric return" />
</div>

<br />

<div align="center">
  <img src="docs/media/dock-taskbar-weather.png" width="100%" alt="Default Sable Dock mirroring Windows Taskbar apps in order with 12-hour/24-hour clock on the right or left and live US/Metric weather on Pitch Obsidian and Light Liquid Glass" />
</div>

- **Windows Taskbar parity:** On first launch (or on demand via **Sync Windows Taskbar**), Sable mirrors your Windows 11 taskbar pinned apps in exact `Taskband` order and dynamically appends open unpinned desktop apps after a subtle hairline divider. Built-in Sable Dock tools (`Dictate`, `Capture`, `Search`, `Settings`) stay off by default and can be toggled together or individually in **Settings → Dock**.
- **Clock, live Weather & US/Metric units:** Defaults to **12-hour** time (`8:39 PM`) and **US** units (`°F`, `mph`, `mi`, `Mon, Dec 14`), switchable to **24-hour** and **Metric** (`°C`, `km/h`, `km`), movable between the **Right** and **Left** sides of the Dock with a `1 px` vertical hairline, and backed by a zero-crate Open-Meteo client (30-minute cache) with 8 sculpted obsidian-jewel sky plates and detailed hover cards.
- **Physics, previews & zero-polling widgets:** Nook, Pill, and Rectangular shapes; raised-cosine magnification wave (`1.15 ms` p95) with steady row width; obsidian-jewel suite icons with hover spring micro-animations; live `DwmRegisterThumbnail` hover previews; OLE drag-to-pin/reorder and Recycle Bin drop; plus Volume, Mini Media, and Storage & Network widgets that never poll on timers.

<div align="center">
  <img src="docs/media/dock-weather-suite.png" width="100%" alt="Sable Dock with toggleable Sable tools, open unpinned apps after divider, eight sculpted weather sky icons, and US vs Metric hover cards" />
</div>

<details>
<summary>Dock menus, widgets & Atelier Dock Settings (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/dock-widgets.png" width="100%" alt="Sable Dock menus, Volume and Mini Media widgets, Storage and Network hover cards, Recycle Bin drop glow, and Light Liquid Glass variant" />
</div>
<br />
<div align="center">
  <img src="docs/media/settings-dock.png" width="100%" alt="Sable Atelier Dock Settings showing Sable Dock tools toggles, Clock/Weather/Units card, open unpinned apps, and Sync Windows Taskbar" />
</div>
</details>

---

### 2. Dynamic Top Notch, Side Ears & Unified File Shelf

The Top Notch anchors to the display's top bezel and transitions cleanly across Rest, Glance, Active, and Expanded states (`1.60 ms` p95, zero blank morph frames).

<div align="center">
  <img src="docs/media/notch-shelf.png" width="100%" alt="Expanded Top Notch File Shelf showing screenshots, OCR text, voice transcripts, MP4 clips, magnetic drag bloom, context menu, and resting Glance confirmations" />
</div>

- **NotchNook-inspired ergonomics:** Idle **Now-Playing Side Ears** (left album-art tile + right live equalizer with horizontal track-skip swipe) that coexist cleanly with **Agent Side Ears**; configurable **Notch Trigger** (`Hover & Click` or `Click only`), **Hover Open Delay** (`Instant`, `Natural`, `Deliberate`), **Notch Scale** (`Compact`, `Balanced`, `Expansive`), **Default Expanded Tab**, and magnetic shoulder bloom when dragging files over the top edge.
- **Unified 4×2 File Shelf:** Press `` Alt+` `` or drag any file onto the Notch to open the Shelf. Holds screenshots, OCR extractions, voice transcripts, recorded MP4 clips (with sculpted film-frame icon and kinetic `▶ 0:02` duration pill), and dropped files with right-click actions and native OLE drag-out.
- **Resting styles & 6 live materials:** Choose Hardware Notch, Floating Pill, or Minimal Hairline across **Pitch Obsidian**, **Pure Obsidian**, **Graphite**, **Liquid Glass**, **Light Liquid Glass**, and **Dark Liquid Glass**, powered by real `Windows.UI.Composition` host-backdrop plates with zero screen-capture loops.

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

- **Raycast-inspired Command Bar:** Searches Start Menu apps, App Paths, MSIX packages, Steam/Epic libraries, 220+ Windows Settings pages, Control Panel applets, scoped local folders (with optional Everything integration), built-in commands, math evaluation, saved Shelf/Voice artifacts, and Agent Dispatch actions. Includes `Comfortable` and `Compact` densities, spring selection-rail glide, and an anchored `Ctrl+K` Action Panel with shortcut keycaps.
- **9-page Atelier Settings (on-demand WebView2):** Built in Svelte 5 with a live interactive stage preview, 5 one-click **Theme Presets** (*Obsidian Violet*, *Midnight Frost*, *Graphite Amber*, *Daylight Glass*, *Aurora Rose*), 360° OKLCH accent picker, `Animation Speed` (`Snappy`, `Balanced`, `Fluid`), `Icon Micro-Animations`, per-monitor placement maps, and click-to-rebind keyboard shortcuts. Closing Settings tears down all `5 → 0` WebView2 child processes immediately.
- **Hardware Cockpit:** Live audio output/input switching, per-app WASAPI volume sliders, DDC/CI external monitor brightness control, dark mode toggle, and network telemetry.

<div align="center">
  <img src="docs/media/settings-atelier.png" width="100%" alt="Sable Atelier Settings showing live surface preview, five one-click Theme Presets, and six material cards" />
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
- **Out-of-process H.264 MP4 recording (`--record-host`):** Records any region or display directly to standards-compliant H.264 MP4 via Windows Media Foundation with zero FFmpeg dependency. While recording, the Notch displays a 6-blade **Cinema Optical Aperture & radial time-sweep ring** with Stop/Cancel controls; stopping terminates the worker process and indexes the clip immediately in the Shelf and Search.
- **On-demand Annotation Studio (`--editor-host`):** Annotate any capture or Shelf shot with arrows, shapes, freehand ink, highlighter, pixelate/blur redaction, text callouts, numbered step badges, crop, and undo/redo (`5 → 0` WebView2 teardown on close).

<div align="center">
  <img src="docs/media/recording-search.png" width="100%" alt="Active Cinema Optical Aperture recording bar, saved MP4 clip tile in the File Shelf, and Tier 0 Search clip preview" />
</div>

<details>
<summary>Annotation Studio screenshot (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/annotation-editor.png" width="100%" alt="Sable Annotation Editor showing numbered step callouts, highlight, arrow, label, and pixelate redaction" />
</div>
</details>

---

### 5. Cloud & Local Voice Dictation, Live Cleanup & Privacy-First Screen Context

Voice capture runs on event-driven WASAPI 16 kHz audio (`0` audio sessions and `0` voice threads when idle) feeding a pure-Rust 1024-point FFT across 28 frequency bands into **Aurora Silk**, **Halftone Matrix**, and **Studio Bars**.

<div align="center">
  <img src="docs/media/voice-local-context.png" width="100%" alt="Pure-Direct2D Live Dictation and Web Ask strips on Pitch Obsidian and Light Liquid Glass showing one-click Whisper/Cloud switching, Screen Context badge, Protected badge, edit shimmer, and tentative live text" />
</div>

- **Seamless Cloud ↔ Local swap:** Switch between **Cloud (OpenRouter / Deepgram)** and **Local (On-Device)** with one click from **Settings → Voice & Assistant** or directly on the beveled Live Strip capsule. Local mode supports:
  - **Managed Whisper GGML models** (`Tiny.en`, `Base.en`, `Small.en`, `Large-v3-Turbo`) downloaded to `%LOCALAPPDATA%\Sable\models\` and run out-of-process via `whisper-cli.exe` so idle RAM stays `~24 MiB`.
  - **Built-in offline Windows SAPI 5** (`SpInprocRecognizer`) fed directly from Sable's 16 kHz PCM stream for `$0`, zero-download live dictation and automatic fallback.
  - **Local OpenAI-compatible Server** (`whisper.cpp`, **Ollama**, **LM Studio**, `llama.cpp`, `vLLM`) with **Test & Detect Models** for both local STT and local AI Cleanup / Voice Ask.
- **Live streaming cleanup choreography:** LocalAgreement-2 stabilization runs real-time sentence capitalization, punctuation, filler removal, and offline fuzzy vocabulary fixes as you speak — crystallizing tentative lavender words into crisp ink with a soft shimmer sweep across in-place edits, a voice-reactive optical caret, and damped spring height growth across `Raw`, `Clean`, `Concise`, `Email`, and `Code`.
- **Privacy-first Screen Context:** Reads the foreground app, last sentence before the cursor (`IUIAutomation`), and distinctive visible names/identifiers (with on-device `Windows.Media.Ocr` fallback for canvases/PDFs) while you speak to seed Whisper prompts, local spelling fixes, and Ask context. Hard-blocks password fields, password managers, incognito/private windows, Sable itself, and user-defined excluded apps (surfaced via a `Protected` badge), with `Off`, `App & Terms` (default), and `Full Snippet` modes.
- **Focus-verified gated paste & Credential Manager isolation:** Verifies foreground window identity and elevation before pasting, stores all keys exclusively in Windows Credential Manager, and supports opt-in read-only history import from Vellum and ScreenCut.

<details>
<summary>Cleanup presets & Atelier Local Voice Settings (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/voice-dictation.png" width="100%" alt="Direct2D live dictation preview strip showing Clean, Concise, Email, Code style presets, and Web Ask state" />
</div>
<br />
<div align="center">
  <img src="docs/media/settings-voice-local.png" width="100%" alt="Atelier Voice and Assistant Settings in Local mode showing Whisper model library, Local Server configuration, live preview strip, and Screen Context privacy controls" />
</div>
</details>

---

### 6. AI Coding Agent Dispatch & Live Notch / Dock Monitor

Sable turns the Top Notch and Dock into a quiet-luxury command center for multi-agent coding sessions on Windows 11 — inspired by Vibe Island, CodeIsland, and T3 Code while running at **0.0% idle CPU**.

<div align="center">
  <img src="docs/media/agents-notch-dock.png" width="100%" alt="Native Direct2D Agents Notch tab, resting Agent Side Ears, and Dock corner status badges on Pitch Obsidian and Light Liquid Glass" />
</div>

<br />

<div align="center">
  <img src="docs/media/agents-plates.png" width="100%" alt="Eleven authentic native Direct2D brand logo plates and sculpted status emblems for Claude Code, Codex, OpenCode, Kiro, Cursor, T3 Code, Orca, Working, Waiting, Completed, and Error" />
</div>

- **5 harnesses + 2 launch hosts:** Detects installed **Claude Code**, **Codex**, **OpenCode**, **Kiro**, and **Cursor** harnesses plus **T3 Code**, **Orca**, **Windows Terminal**, and desktop launch hosts. Dispatch tasks from the Notch (`+ Dispatch`) or Search Launcher straight into a target project folder.
- **Event-driven live tracking & opt-in hooks:** Watches `%LOCALAPPDATA%\Sable\agents\sessions\` via pure Windows `ReadDirectoryChangesW` (zero polling). External harness configs are **never modified automatically** — opt-in 1-click **Enable Live Hooks** / **Remove Hooks** in **Settings → Agents** previews the exact config file path (`~/.claude/settings.json`, `~/.codex/hooks.json`, etc.) and routes hook events through `sable.exe --agent-hook`.
- **Inline Approve/Deny, Focus Jump & sculpted status emblems:** Displays whole-second elapsed timers (`1m 22s`), inline **Approve / Deny** actions for pending permissions, 1-click **Focus `<Host>`** window jump, resting **Agent Side Ears** (`Attention first`, `Always show`, `Off`), miniature sculpted corner badges on matching Dock icons, and `Soft Tint` / `Quiet` attention styles.

<details>
<summary>Atelier Settings — Agents page (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/settings-agents.png" width="100%" alt="Sable Atelier Agents Settings showing live stage preview, monitoring toggles, dispatch defaults, and detected harnesses with opt-in hook controls" />
</div>
</details>

---

### 7. Curated Connectors & Zero-Crate MCP Hub

Connect Voice Ask to your daily engineering and workspace tools through a pure-Rust, zero-crate Model Context Protocol client (Streamable HTTP + on-demand local stdio).

<div align="center">
  <img src="docs/media/connectors-notch.png" width="100%" alt="Voice Ask live connector read lookup for GitHub and Context7 alongside the inline Confirm Write Notch card for Slack on Pitch Obsidian and Light Liquid Glass" />
</div>

<br />

<div align="center">
  <img src="docs/media/connectors-plates.png" width="100%" alt="Nine native Direct2D connector brand plates for GitHub, Gmail, Context7, Slack, Discord, Linear, Notion, Google Calendar, and Custom MCP" />
</div>

- **8 curated presets + Custom MCP:** Authentic Direct2D & Svelte brand plates for **GitHub**, **Gmail**, **Context7**, **Slack**, **Discord**, **Linear**, **Notion**, and **Google Calendar**, plus **Custom MCP Servers** (`Streamable HTTP` or `Local stdio`).
- **On-demand & leak-proof:** Every discovery or tool call runs a short-lived MCP session with local stdio servers bound to a Windows Job Object (`KILL_ON_JOB_CLOSE`) so zero background processes remain at idle. Tokens live write-only in Windows Credential Manager (`connector.<id>.Sable`).
- **Auto-read, confirm writes in the Notch:** Read-only lookups execute automatically in Voice Ask (both Cloud OpenRouter and Local Ollama/LM Studio) with live `Reading <Connector>` pills. Any mutating tool pauses and opens an inline **Confirm Write** Notch card with outgoing preview and explicit **Approve / Cancel** buttons — or switches globally/per-connector to strict **Read-only only** mode.

<details>
<summary>Atelier Settings — Connectors page (click to expand)</summary>
<br />
<div align="center">
  <img src="docs/media/settings-connectors.png" width="100%" alt="Sable Atelier Connectors Settings showing Write safety policy, curated connectors with expanded GitHub MCP configuration, and Custom MCP servers" />
</div>
</details>

---

## Keyboard Shortcuts

Every global shortcut can be rebound with a single click in **Settings → Search & Scope** (including modifier-only chords routed through a lightweight `WH_KEYBOARD_LL` engine). If another application already holds a default chord, Sable registers its fallback automatically and surfaces a subtle status pill in Settings.

| Action | Default Shortcut | Automatic Fallback | Notes |
| :--- | :--- | :--- | :--- |
| **Search / Command Bar** | `Alt+Space` | `Ctrl+Alt+Space`, `Ctrl+Shift+Space` | Opens on active or chosen display |
| **Notch Hub / File Shelf** | `` Alt+` `` | `` Ctrl+Alt+` ``, `` Ctrl+Shift+` `` | One-hand toggle to Expanded Shelf |
| **Voice Dictate** | `Ctrl+Win` | `Ctrl+Alt+D` | Hold ≥ 280 ms PTT, or tap hands-free |
| **Voice Ask / Assistant** | `Ctrl+Win+Shift` | `Ctrl+Alt+A` | Spoken Q&A + web/MCP lookup + TTS |
| **Capture Text (OCR)** | `Ctrl+Shift+2` | `Ctrl+Alt+2` | Select region and copy OCR text |
| **Capture Screen** | `Ctrl+Shift+3` | `Ctrl+Alt+3` | Full active monitor to clipboard & Shelf |
| **Capture Region** | `Ctrl+Shift+4` | `Ctrl+Alt+4` | Freeze-frame region/window picker |
| **Record Region** | `Ctrl+Shift+5` | `Ctrl+Alt+5` | Start/stop out-of-process MP4 recording |
| **Record Screen** | `Ctrl+Shift+6` | `Ctrl+Alt+6` | Record active display to H.264 MP4 |
| **Open Settings** | `Ctrl+,` | — | Available while Search is open |

---

## Architecture & Engineering Discipline

Sable is organized as a lean 9-crate Rust workspace plus one embedded Svelte 5 UI bundle. The entire dependency graph holds **70 Cargo packages** (`Cargo.lock`), anchored on `windows 0.62` with **zero Tokio, zero Reqwest, and zero Electron**, verified by **251 workspace tests** and **101/101 automated proof gates**.

| Crate / Directory | Responsibility |
| :--- | :--- |
| `crates/host` | Binary entry (`sable.exe`), Win32 event loop, multi-monitor surfaces, Notch/Dock/Search coordination, `Windows.UI.Composition` glass, DWM previews, Weather client, Agent session watcher, `--agent-hook` / `--settings-host` / `--editor-host` / `--record-host` lifecycles, and proof suites |
| `crates/render` | Direct2D & DirectWrite drawing canvas, WIC bitmap encoding, on-demand D3D11/DirectComposition GPU frames, procedural **Sable Marten** & Celestial Meridian avatar renderer, and cached obsidian-jewel icon/brand/weather plates (zero warmed-frame heap allocations) |
| `crates/dock` | Dock layout engine, raised-cosine magnification wave, spring physics, asymmetric exit curves, three-arc launch hop, toggleable Sable tools, Left/Right clock & weather wing, open unpinned apps, corner agent badges, and widgets |
| `crates/island` | Dynamic Top Notch state machine (`Rest`, `Glance`, `Active`, `Expanded`), Now-Playing & Agent Side Ears, File Shelf, Agents tab, Connectors lookup & Confirm Write card, 28-band voice visualizers, Cinema Aperture recording bar, and live dictation strip |
| `crates/search` | Zero-allocation Tier 0 fuzzy/prefix ranker, recency decay, math evaluator, Agent Dispatch commands, and lock-free catalog snapshots |
| `crates/capture` | Dual-monitor `Windows.Graphics.Capture` freeze-frame grabber, selection overlay, `Windows.Media.Ocr`, DIB-only floating pins, and Media Foundation H.264 MP4 recorder |
| `crates/voice` | Event-driven WASAPI 16 kHz mic capture, pure-Rust 1024-pt FFT analyzer, Cloud (OpenRouter/Deepgram) + Local (out-of-process Whisper GGML, offline SAPI 5, OpenAI-compatible Server) STT/Ask, LocalAgreement-2 live streaming cleanup, UIA/OCR Screen Context, zero-crate HTTP/stdio MCP client, Credential Manager secrets, and WinRT TTS |
| `crates/artifacts` | Unified on-disk artifact store (screenshots, clips, OCR notes, transcripts, dropped files) and opt-in read-only Vellum / ScreenCut importers |
| `crates/platform-win` | Windows Taskbar `Taskband` order reader, app/MSIX/Steam/Epic discovery, agent harness detection & opt-in hook manager, disk-cached shell icons, `RegisterHotKey` + `WH_KEYBOARD_LL` modifier chords, OLE drag-out, focus-verified insertion, DDC/CI brightness, WASAPI mixer, and OKLCH accents |
| `ui/` | On-demand Svelte 5 + TypeScript bundles for 9-page Atelier Settings and the Screenshot Annotation Editor (compiled into single-file assets embedded at build time) |

### Built-in Automated Proof Suites

Every phase ships with deterministic verification commands (`101/101` total gates) validating idle RAM/CPU, zero handle leaks across 1,000+ cycles, zero Tier 0 and warmed Direct2D allocations, capture/OCR accuracy, WASAPI teardown across 200 mic cycles, and WebView2 `5 → 0` process teardown without altering your Windows settings:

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
