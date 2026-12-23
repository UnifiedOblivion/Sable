<div align="center">

<h1>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/sable-lockup-dark.png" />
  <img src="docs/media/sable-lockup-light.png" height="88" alt="Sable" />
</picture>
</h1>

**A native Windows 11 desktop shell, launcher, and voice assistant in Rust and Direct2D.**

[**Download Sable Setup (6.17 MiB)**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-Setup-x64.exe) · [**Download EXE (9.89 MiB)**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/sable.exe) · [**Download Portable ZIP (5.42 MiB)**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-portable-x64.zip)

Windows 11 x64 · [Release notes (v0.7.0)](https://github.com/UnifiedOblivion/Sable/releases/latest) · [Watch 1080p tour](docs/media/sable-v05-tour.mp4) · [Performance](docs/performance.md) · [Voice guide](docs/voice-controls.md)

</div>

<p align="center">
  <img src="docs/media/hero.png" width="100%" alt="Sable v0.5.0 desktop showing the Top Notch Hub with compact media player and five favourites, the expanded Side Notch tracking live coding agents and a countdown timer, the divider-free weather hover card, and the multi-app Dock." />
</p>

Sable brings together a multi-monitor Dock, a customizable Top Notch, an edge-mounted Side Notch for live activity and saved answers, an instant Command Bar (**Alt+Space**), system-wide dictation (**Ctrl+Win**), Ask with web search and cited research, and screen capture — all drawn natively in Rust, Win32, Direct2D, and Windows Composition. Settings and the Annotation Editor start WebView2 only while open and release every browser process on close.

<p align="center">
  <img src="docs/media/sable-live-motion.gif" width="100%" alt="Sable v0.5.0 live desktop motion loop: the Top Notch moves from resting clock and weather through listening, Celestial Meridian Globe web search, and speaking; the Side Notch expands live coding agents and a ticking timer; the Dock sweeps a spring hover wave and reveals the divider-free weather hover card." />
</p>

<p align="center">
  <a href="docs/media/sable-v05-tour.mp4">
    <img src="docs/media/tour-poster.png" width="760" alt="Watch the 18-second Sable v0.5.0 1080p H.264 product tour with recorded Studio sound-palette chimes" />
  </a>
  <br />
  <sub><a href="docs/media/sable-v05-tour.mp4"><strong>Play the 18-second 1080p product tour (MP4 with Studio audio cues)</strong></a> · <a href="docs/media/avatar-motion.webp">Notch companion loop (WebP)</a> · <a href="docs/media/dock-motion.webp">Dock hover loop (WebP)</a> · <a href="docs/showcase.html">Interactive local showcase</a> <em>(open locally after cloning; GitHub Markdown does not run scripts)</em></sub>
</p>

---

## Side Notch for live activity, saved answers, notes and tools

Open **Settings → Side Notch** to choose what appears when you open the panel. **Live** puts agent requests and errors first and shows running timers. **Ask** lets you revisit saved questions and open the full replies. **Notes** shows upcoming reminders and recent notes. **Tools** opens Search, the Shelf, timers and other shortcuts.

<p align="center">
  <img src="docs/media/side-notch.png" width="100%" alt="Side Notch in Dark Liquid Glass with Dither and Light Liquid Glass showing the collapsed rail, expanded priority-ordered panel, Compact/Balanced/Large independent scale options, and Matrix vs Classic status marks." />
</p>

- **Size and layout.** Scale the Side Notch from **82% to 190%** independently of the Top Notch. Choose a panel width of 236–396 px before scaling and two to six rows per page.
- **Controls.** Click an agent to jump to its window or a countdown to stop it. Pin the panel to keep it open. Drag the tab along either screen edge or choose **Centre** in Settings to reset its position.
- **Visibility and privacy.** Choose **Always** to reach saved answers and tools while nothing is running. Turn off **Open on hover** to require a click or disable **Answer previews** to show just the questions in Ask.

<details>
<summary><strong>Preview Side Notch settings</strong> · edge, visibility, scale and live preview</summary>

<br />

<img src="docs/media/settings-side-notch.png" width="100%" alt="Sable Settings on the Top Notch page showing Side Notch visibility, screen edge, independent Side Notch scale options, and the live desktop preview." />

</details>

---

## Top Notch Hub, favourites and resting layout

The Top Notch stays unobtrusive at rest, expands on hover, click, or <kbd>Alt</kbd>+<kbd>&#96;</kbd> into five focused tabs (**Hub**, **Shelf**, **Controls**, **Agents**, **Tray**), and widens smoothly for live dictation, Edit reviews, Ask answers, and screen recordings.

<p align="center">
  <img src="docs/media/notch-hub.png" width="100%" alt="Top Notch Hub showing the compact media player sitting above five favourites in Pitch Obsidian and Light Liquid Glass, a two-row grid of eight favourites, and four custom Resting Top Notch layouts." />
</p>

- **Up to eight Hub favourites:** Under **Settings → Top Notch → Hub**, choose one to eight favourites from four kinds — **Sable tools**, **pinned Dock apps**, **quick controls**, and **one-click countdown timers**. Up to five sit in one row; six to eight form two rows. Right-click any tile in the Notch to swap or remove it.
- **Player with favourites:** On by default. While media plays, a compact player (artwork, title, artist, progress, transport controls) sits directly above one row of favourites so playback and shortcuts remain on screen together. Turn it off if you prefer them to alternate.
- **Custom resting line:** Open **Settings → Top Notch → Resting line** to switch **Day and date**, **Clock**, **Weather icon**, and **Temperature** on or off independently — including showing temperature without an icon — and arrange them in any left-to-right order. Adjacent weather icon and temperature render as one piece; separated parts get a hairline divider. Active timers show a live countdown ring and Stop button directly on the resting line.
- **Tray & Power:** Open the **Tray** tab to reach background tray icons (right-clicking opens an app's own menu beside the Notch without closing it) and **Power** actions (Lock, Sleep, Sign out, Restart, Shut down, Display off — destructive actions require a second click).

---

## Multi-monitor Dock, taskbar mode and weather optics

Configure the Dock per display under **Settings → Dock**: sync pinned apps from the Windows taskbar, drag files or apps directly onto the bar, and tune shape (**Nook**, **Rectangular**, **Pill**), icon framing (**Native**, **Glass**, **Porcelain**, **Carbon**, **Mono**), magnification curve, hover lift, running indicators, and window hover previews (including **Private previews**).

<p align="center">
  <img src="docs/media/dock-instruments.png" width="100%" alt="Calendar card alongside the new divider-free US and Metric weather hover cards with observation time and vector metric glyphs, all nine refined optical weather marks, and Integrated, Separate, Compact, and Dial Dock layouts." />
</p>

- **Native Windows taskbar mode:** **Settings → Dock → Hide the Windows taskbar** is on by default, putting Explorer's taskbars away on every display while Sable runs while keeping Start and the Win key working. Turning the switch off or quitting Sable restores the Windows taskbar and Windows auto-hide state automatically. So do most crashes. If Windows ends Sable on the spot, the taskbar stays away until you start Sable again and quit it.
- **Every open app on the Dock:** **Show open unpinned apps** keeps running windows after the divider — including standalone executables not listed in Start Menu shortcuts, AppX packages, or the registry.
- **Steady through Alt+Tab:** Sable looks past Explorer's full-screen Alt+Tab switcher for full-screen and Smart visibility checks and preserves the active display until you pick a window, so your Dock, Top Notch, and Side Notch do not flicker away while switching apps.
- **Refined weather optics & divider-free hover pane:** Nine crisp optical sky marks (adding a dedicated **Partly cloudy night** moon-and-cloud optic) pair with a redesigned divider-free weather hover card featuring a sky-tinted radial glow, optional Dither fade, vector metric glyphs (Feels like, Wind, Humidity, Visibility), and the city's own local observation date and time from Open-Meteo. Choose **Integrated**, **Separate**, **Compact**, or **Dial** layouts.
- **Quick Dock weather toggle:** Right-click the Dock weather for **Hide Weather**; right-click blank Dock space at either end (or the clock if visible) for **Show Weather**. This works even with the clock turned off and leaves the Top Notch unchanged.

---

## Measured performance and resource footprint (v0.5.0)

Rust and Direct2D render every desktop surface. Settings and the Annotation Editor launch WebView2 only when opened and release all browser helpers on close.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/media/benchmarks-light.svg" />
  <img src="docs/media/benchmarks.svg" width="100%" alt="Sable v0.5.0 used 34.0 MiB at idle and recorded no CPU ticks in 20 seconds. In the dual-display rendering test, Matrix lights used 0.009 CPU cores with frame reuse and 3.022 with full redraws." />
</picture>

| Workload (Windows 11 Pro build 26300, Ryzen 7 5800X, Rust 1.100.0) | Sable v0.5.0 |
| --- | ---: |
| Idle desktop working set · private commit (opaque Dock, Settings closed) | **34.0 MiB** · 68.6 MiB |
| Idle CPU over 20 seconds · process tree | **0 ticks** · **1** Sable / **0** WebView2 |
| Agent indicator rendering (two displays at 144 Hz, Dark Liquid Glass, Matrix) | **0.009 cores** with frame reuse |
| Tier-0 local catalog ranking (462 items, p50 / p95) | **0.0051 ms** / **0.0080 ms** |
| Warm Search open (posted hotkey, p50 / p95) | **0.45 ms** / **0.62 ms** |
| Native file search (32,768 files, 9-run median first scan / cached first hit) | **23.0 ms** / **0.31 ms** |
| Voice 1024-pt FFT · 237-rule local dictation cleanup | **8.63 µs** · **16.90 µs** |

We measured idle use with an opaque Dock and Settings closed. Speech models, agent monitoring, file scans and recording add work.

In a separate five-second test, Sable drew status lights for a working agent on two simulated 144 Hz displays. Redrawing the Dock and Top Notch in full used **3.022 CPU cores**. Updating only the changed lights and reusing frames used **0.009 cores**, including the Side Notch. Both tests used the v0.5.0 renderer. These figures cover drawing the indicators alone.

[Full methodology, tables and reproduction commands](docs/performance.md)

---

## Speak, edit, search the web and research

Hold **Ctrl+Win** to dictate into any focused app, or double-tap for hands-free recording (press again to finish). Scroll earlier words while the microphone stays live, assign writing styles per executable, and manage personal spellings and recurring phrases.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/media/dictation-activity-light.png" />
  <img src="docs/media/dictation-activity-dark.png" width="100%" alt="Appearance in Dither style showing today's dictation word count, weekly and lifetime totals, active days, and the dotted seven-day chart." />
</picture>

- **Dictation cleanup on your PC:** Rules on your PC clean every take first, in every style except **Raw**. Choose a strength in **Voice & Assistant → Writing**: **Light** drops fillers and stutters, **Balanced** also applies your corrections (*"send it Tuesday, no wait, Wednesday"* becomes *"Send it Wednesday"*) and drops abandoned starts, and **Thorough** also merges a point you made twice in a row. Count out three or more items and they become a list. When a phrase could be read two ways, Sable leaves it as you said it.
- **Polish with the cleanup model:** In Cloud mode, Default takes of eight words or more can also go to the cleanup model after the local rules. Sable rejects an answer that drops a condition or a point, changes a number, reverses a negation, or answers you instead of writing. It then keeps your own wording for the sentences that failed. If the model is offline or slow, the local text is used. Cloud transcription can still send audio to your provider. Personal dictionary terms and snippets apply locally afterward. In **Edit**, saying *"polish this"* gives selected text the same care. [How cleanup works](docs/voice-controls.md#how-dictation-is-cleaned-up)
- **Edit & Circle:** Select editable text and press **Ctrl+Alt+E** to revise it with underlined diff review before applying (**Edit clipboard** works in apps without accessible text fields). Press **Ctrl+Shift+1** (or click **Circle** while dictating) to loop any screen area for local OCR or **Ask about image**.
- **Ask, Web Search & Cited Research:** Press **Ctrl+Win+Shift** to adjust Sable settings by voice, create notes or timers, control app volume, or answer questions. With a cloud provider, Ask searches the web automatically via Exa on OpenRouter when a question needs current facts, and writes background cited research reports (say *"Research…"* or *"Do a deep dive on…"* and *"Stop the research"* to cancel). Browse, star, copy, save as notes, or follow up in [Ask history](docs/media/ask-history.png).
- **237-term Built-in Dictionary & Dictation history:** Search, edit, or customize 237 built-in technical terms across seven categories in [Voice & Assistant → Dictionary](docs/media/built-in-dictionary.png). **Dictation history** logs raw vs. cleaned text with inline diffs, delivery status, and optional local recordings (**None**, **Failed only**, or **Every take**) so failed dictations can be retried with auto-expiry rules.
- **Five recorded sound palettes:** Choose **Soft** (felt piano), **Glass** (struck crystal), **Wood** (marimba and wood block), **Pulse** (analog synthesizer), or **Studio** (soft mallet on glass) in **Voice & Assistant**, each leveled within a decibel with individual per-event toggles and Play previews.

<p align="center">
  <img src="docs/media/circle-reference.png" width="760" alt="A circled screen region offering Ask about image, Dictate, Copy, Copy text with OCR, and Pin actions." />
</p>

[Complete voice commands, writing styles, web research and memory guide](docs/voice-controls.md)

---

## Instant search while files stream in

Press **Alt+Space** to rank apps, Windows settings, calculator math (`18% of 249`), time-zone conversions (`12pm New York in London`), Shelf items, and screenshot OCR text immediately while a background worker streams matching local files.

<p align="center">
  <img src="docs/media/files-in-progress.png" width="100%" alt="Sable Search streaming local file results with file types, sizes, folder locations, and live search progress indicator." />
</p>

- Filter categories without losing your query using **Ctrl+1**–**5** (Apps, Files, Actions, Settings, Shelf) and **Ctrl+0** to clear.
- Press **Ctrl+K** for [contextual actions](docs/media/search-glass.png), **Ctrl+P** to toggle the resizable preview pane (with adjustable icon lighting, glow intensity, and local image thumbnails up to 32 MB), or search [saved screenshots by recognized text](docs/media/search-shelf.png).
- Tune folders, depth limits, exclusions, and optional Everything integration under **Settings → Search & Scope**.

---

## Materials, styles, status lights and motion levels

Customize every surface globally or independently under **Settings → Appearance**: six finishes (**Pitch Obsidian**, **Pure Obsidian**, **Graphite**, **Liquid Glass**, **Light Liquid Glass**, **Dark Liquid Glass**), live **Lens depth**, **Split light**, **Transparency**, **Frost**, and **Vibrancy** controls, a 360° OKLCH accent wheel enforcing 4.5:1 AA contrast, and three interface styles:

- **Dither** (default) prints light as halftone in one of four patterns: dots, pixels, lines, or weave.
- **Sable** is polished glass with split-light rims and a highlight that follows the pointer.
- **Focus** is quiet lists and single edges.

Start from six finished looks (**Halide**, **Cumulus**, **Ember**, **Tidewater**, **Boreal**, **Porcelain**) or six color themes. Save up to 24 looks of your own and share one as a line of text. Pick one of five voice visualizers under **Top Notch → Voice**, and one of seven animation speeds under **Appearance → Motion**.

Three motion levels decide how much moves:

- **Full:** Complete spring choreography and 30 Hz animated Matrix status lights.
- **Balanced:** Keeps motion alive while calming excess movement — Matrix lights step at 15 Hz, the Notch opens and closes without bounce, hover peek stays still, and Dock launches use a single short hop. Spoken command: *"Set motion to balanced"*.
- **Reduced:** Holds every light still and seats surfaces immediately (Windows Reduced Motion always takes priority when enabled).

<p align="center">
  <img src="docs/media/status-lights.png" width="100%" alt="Appearance settings in Dither style showing Matrix, Still, and Classic status lights, eight activity patterns, Spectrum/Accent/Pearl colors, glow slider, and Calm/Balanced/Lively Light response." />
</p>

With animated **Matrix** lights, tune **Light color** (**Spectrum**, **Accent**, **Pearl**), **Light glow**, and **Light response** (**Calm**, **Balanced**, **Lively**) so listening and speaking lights fill smoothly at your speaking volume.

---

## Explore more

<details>
<summary><strong>Coding agents and MCP connectors</strong> · T3 Code v2, standalone CLI hooks, Notch approvals and tools</summary>

<br />

Open **Settings → Agents → T3 Code → Enable activity** to monitor local T3 Code v2 threads and sub-agents read-only across providers (titles, project folders, worktrees, models, current tool step, and status). Conversations and approvals remain in T3 Code; clicking a thread opens it there.

For standalone **Claude Code**, **Codex**, **OpenCode**, **Cursor**, and **Kiro CLI v3** sessions, choose **Enable hooks** under **Apps on this PC**. Expand the Notch **Agents** tab (three or five sessions per page) or use the **Side Notch** to track every session at a glance. Opt into **Review requests in the Notch** to approve or deny supported Claude Code and Codex permission hooks right from Sable (with up to a five-minute wait and confirmation). Use **Settings → Connectors** to connect local or remote Model Context Protocol (MCP) tools to Ask with read-only defaults and explicit write approvals.

OpenCode 1.x and 2.x share one plugin. When Sable starts, it upgrades an unchanged OpenCode plugin previously enabled by this installation. It leaves custom edits and removed files alone. Restart an open OpenCode session to load the updated plugin.

[Agent monitor in Notch & Dock](docs/media/agents-notch-dock.png) · [Connector approval card](docs/media/connectors-notch.png)

</details>

<details>
<summary><strong>Capture, OCR and H.264 screen recording</strong> · cross-display selection, pinning and Annotation Editor</summary>

<br />

Select regions across multi-monitor seams, extract text instantly with Windows OCR (**Ctrl+Shift+2**), pin screenshots cleanly over active windows, or open the on-demand Svelte 5 Annotation Editor (arrows, shapes, freehand ink, text, and privacy blur). Region (**Ctrl+Shift+5**) and display (**Ctrl+Shift+6**) recording run out-of-process using Windows Graphics Capture and Media Foundation to produce H.264 MP4 files cleanly stored on your Shelf.

[Capture overlay](docs/media/capture-overlay.png) · [Annotation editor](docs/media/annotation-editor.png)

</details>

<details>
<summary><strong>Settings window layout and input reliability</strong> · wide preview, clean teardown and IME focus safety</summary>

<br />

New profiles use monochrome sidebar icons. Sable keeps your saved icon choices when you upgrade. Choose a different finish in **Appearance** independently of the desktop widgets.

Drag any edge of Settings to resize it or double-click its title bar to maximize it. Sable remembers your size. At **1,500 px** wide or more, the desktop preview docks beside the settings column and stays whole while you scroll. Closing Settings releases WebView2 completely.

In v0.5.0, minimizing Settings hides WebView2 cleanly while preserving valid input bounds for restore, window moves notify WebView2 of position changes, keyboard shortcuts respect active IME text composition (`isComposing`), and changing Settings pages blurs active text inputs cleanly before unmounting the previous view.

</details>

<details>
<summary><strong>Keyboard shortcuts</strong> · defaults and customization</summary>

<br />

| Action | Default shortcut |
| --- | --- |
| Search · Open Settings from Search | `Alt+Space` · `Ctrl+,` |
| Toggle Top Notch & File Shelf | <kbd>Alt</kbd> + <kbd>&#96;</kbd> |
| Go to the Dock, then the Notches ([keyboard and screen readers](docs/accessibility.md)) | <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>&#96;</kbd> |
| Dictate · Ask · Edit selection | `Ctrl+Win` · `Ctrl+Win+Shift` · `Ctrl+Alt+E` |
| Circle reference · Copy text (OCR) | `Ctrl+Shift+1` · `Ctrl+Shift+2` |
| Capture screen · Capture region | `Ctrl+Shift+3` · `Ctrl+Shift+4` |
| Record region · Record screen | `Ctrl+Shift+5` · `Ctrl+Shift+6` |
| Search category filters · Clear filter | `Ctrl+1`–`5` · `Ctrl+0` |
| Result actions · Toggle preview pane | `Ctrl+K` · `Ctrl+P` |

Check or rebind shortcuts in **Settings → Search & Scope → Shortcuts**.

</details>

<details>
<summary><strong>Local data, privacy and system requirements</strong> · storage boundaries, credentials and updates</summary>

<br />

- **Requirements:** 64-bit Windows 11 (x64) on a writable local drive other than drive `D:` (Sable excludes drive `D:` in tests and file operations). Settings and the Annotation Editor require the Microsoft Edge WebView2 Runtime (preinstalled on Windows 11).
- **Local storage:** Installed and Standard copies store preferences, Shelf captures, Notes & Alerts, Ask history, daily dictation word counts, and Dictation history under `%LOCALAPPDATA%\Sable`. Portable copies keep a separate `Data` folder beside `sable.exe` whenever `sable.portable` is present.
- **Recordings & speech:** Voice audio is never saved to disk unless you turn on **Keep recordings** (**Failed only** or **Every take**, stored as 16 kHz mono WAVs with optional automatic expiry). Dictation works offline with Windows recognition or downloaded Whisper models; cloud transcription, Default cloud polish, writing instructions, Ask web search, and cloud speech send only the relevant audio, text, or image crop to your configured provider and may incur provider charges.
- **Credentials & memory:** Provider API keys live in Windows Credential Manager (portable copies share separate credential entries from the standard installation). Assistant Memory is encrypted for your Windows account, and sharing memories with cloud Ask is opt-in.
- **Updates:** Automatic checks query the latest stable GitHub release at startup and every 12 hours when enabled, verifying asset name (`sable.exe`), architecture, size, and GitHub's SHA-256 digest before prompting to restart. Downloads are unsigned, so Windows SmartScreen may ask before the first run.

</details>

---

## Choose a download

All three Windows 11 x64 downloads ship the same **9.89 MiB** native executable (2.76 MiB of which are the five recorded sound palettes).

| Windows 11 x64 download | Size | Profile & install behavior |
| --- | ---: | --- |
| [**Sable Setup**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-Setup-x64.exe) | 6.17 MiB | Per-user installer with no admin prompt. Installs to `%LOCALAPPDATA%\Programs\Sable`, adds Start menu & **Installed apps** entries, and optionally starts at sign-in. Profile stays in `%LOCALAPPDATA%\Sable` across upgrades and uninstalls. |
| [**Standard EXE**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/sable.exe) | 9.89 MiB | Run `sable.exe` directly from any writable local folder outside drive `D:`. Shares the standard `%LOCALAPPDATA%\Sable` profile. |
| [**Portable ZIP**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-portable-x64.zip) | 5.42 MiB | Extract the whole folder and keep `sable.portable` beside `sable.exe`. First launch creates an isolated `Data` folder right beside the executable. |

**Getting started:**
1. Run **Sable Setup**, or quit any running copy of Sable and launch your downloaded `sable.exe` outside drive `D:`. (Downloads are unsigned, so Windows SmartScreen may prompt on first run.)
2. Press **Alt+Space**, then **Ctrl+,** to open Settings. Pick displays and tune the Dock, Top Notch, Side Notch, and Appearance.
3. Open **Voice & Assistant** to configure local speech recognition or connect a cloud provider. The Dock, Top Notch, Side Notch, Search, and capture tools all work without an AI account.
4. **Updating:** On v0.2.0 or later, open **General & Updates → Check now** to update in place (portable updates preserve `sable.portable` and `Data`). Enable **Start Sable when I sign in** on the same page for any edition.

---

## Build from source

Requires 64-bit Windows 11, MSVC build tools, the Windows 11 SDK, stable Rust, and Node.js 22 with npm. Build the embedded Svelte 5 UI bundle first:

```powershell
git clone https://github.com/UnifiedOblivion/Sable.git
Set-Location Sable
npm --prefix ui ci
npm --prefix ui run build
cargo build --locked --release
.\target\release\sable.exe
```

[Contributing and verification](CONTRIBUTING.md) · [Architecture](PRODUCT.md) · [Design system](DESIGN.md) · [MIT License](LICENSE)
