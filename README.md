<div align="center">

<h1>
  <a href="https://cdn.jsdelivr.net/gh/UnifiedOblivion/Sable@09c7e68745795eed1fff744f06a51c1a7f97e91d/docs/media/sable-v09-launch.mp4">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/film-poster-v09.webp" />
      <img src="docs/media/hero-v09.webp" width="100%" alt="Looping Dither avatar beside the Sable 0.9 for Windows 11 title, linking to the launch film." />
    </picture>
  </a>
</h1>

**A native Windows 11 desktop shell built in Rust and Direct2D with a Dock, Notch, Side Notch, Files, widgets, Search, voice and capture.**

[**Download Sable v0.8.3 Setup (stable)**](https://github.com/UnifiedOblivion/Sable/releases/download/v0.8.3/Sable-Setup-x64.exe) · [All v0.8.3 stable downloads](https://github.com/UnifiedOblivion/Sable/releases/tag/v0.8.3) · [Try v0.9.0 prerelease](https://github.com/UnifiedOblivion/Sable/releases/tag/v0.9.0)

The features, stills and film below show the v0.9.0 prerelease. [13 hosted Windows runner tests failed on the v0.9.0 tag despite passing locally on Windows 11.](https://github.com/UnifiedOblivion/Sable/actions/runs/52616793008)

Windows 11 x64 · [Release notes (v0.9.0)](https://github.com/UnifiedOblivion/Sable/releases/tag/v0.9.0) · [Performance](docs/performance.md) · [Voice guide](docs/voice-controls.md) · [Accessibility](docs/accessibility.md)

[**Watch the 40-second film (1080p 60fps with music)**](https://cdn.jsdelivr.net/gh/UnifiedOblivion/Sable@09c7e68745795eed1fff744f06a51c1a7f97e91d/docs/media/sable-v09-launch.mp4) · [Download the 1080p 60fps MP4](https://github.com/UnifiedOblivion/Sable/releases/download/v0.9.0/Sable-0.9.0-Launch-1080p60.mp4) · [Interactive local showcase](docs/showcase.html) <em>(open locally after cloning)</em>

</div>

## New in Sable 0.9.0 prerelease

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/media/sable-files.webp"><img src="docs/media/sable-files.webp" width="100%" alt="Sable Files with split panes" /></a>
      <p><a href="#sable-files-and-file-explorer"><strong>Sable Files</strong></a></p>
      <p>Browse folders with tabs, split panes, fast filters and instant ZIP previews, or let Sable handle Windows folders for you.</p>
    </td>
    <td width="50%" valign="top">
      <a href="docs/media/window-switcher.webp"><img src="docs/media/window-switcher.webp" width="100%" alt="Themed Left Alt+Tab window switcher" /></a>
      <p><a href="#window-switcher"><strong>Opt-in Alt+Tab window switcher</strong></a></p>
      <p>Switch windows with Left Alt+Tab in a grid, strip or list, group by app and type to filter in your Sable style.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/media/notch-tray.webp"><img src="docs/media/notch-tray.webp" width="100%" alt="Notch Tray" /></a>
      <p><a href="#notch"><strong>Notch Tray</strong></a></p>
      <p>Reach pinned and live Windows tray icons right from the Notch, and star, reorder or hide apps without touching Windows.</p>
    </td>
    <td width="50%" valign="top">
      <a href="docs/media/captures-gallery.webp"><img src="docs/media/captures-gallery.webp" width="100%" alt="Captures gallery" /></a>
      <p><a href="#capture-and-screen-recording"><strong>Captures</strong></a></p>
      <p>Browse, filter and search saved screenshots and recordings in Settings, play clips in place and zoom or pan every shot.</p>
    </td>
  </tr>
</table>

<sub>The launch film and stills show sample data.</sub>

---

## Three styles and seven looks

<p align="center">
  <img src="docs/media/sable-motion.webp" width="100%" alt="An animated loop of one desktop moving through Sable, Dither and Focus: the Notch opens, the pointer sweeps across the Dock to reveal a window preview, an agent request is approved in the Side Notch, and a focus timer finishes." />
  <br />
  <sub>The Notch, Dock, Side Notch and widgets in motion across all three styles.</sub>
</p>

Switch between **Sable** (Liquid Glass), **Dither** (halftone light in six print patterns, including Cells and Characters) and **Focus** (quiet borders and solid grounds). Liquid Glass stays clear and dims only behind bright spots so text keeps 4.5:1 contrast.

| [Sable](docs/media/styles-sable.webp) | [Dither](docs/media/styles-dither.webp) | [Focus](docs/media/styles-focus.webp) |
| :---: | :---: | :---: |
| <a href="docs/media/styles-sable.webp"><img src="docs/media/styles-sable.webp" width="100%" alt="The full desktop in the Sable style: Liquid Glass Notch with media controls, Side Notch with four agents, widgets on the right and Dock along the bottom." /></a> | <a href="docs/media/styles-dither.webp"><img src="docs/media/styles-dither.webp" width="100%" alt="The same desktop in the Dither style: black grounds with halftone points for numbers, artwork and lights." /></a> | <a href="docs/media/styles-focus.webp"><img src="docs/media/styles-focus.webp" width="100%" alt="The same desktop in the Focus style: white grounds, thin borders and high-contrast type." /></a> |

<p align="center">
  <img src="docs/media/looks.webp" width="100%" alt="Weather and clock widgets shown seven times side by side across the five materials of Sable from clear glass to black, followed by Dither and Focus." />
  <br />
  <sub>Sable’s materials from clear glass to solid black, beside Dither and Focus.</sub>
</p>

<p align="center">
  <img src="docs/media/named-looks.webp" width="100%" alt="Seven cards showing Sable’s new looks, each with its name below: Solarium, Nocturne, Lattice and Cipher on the top row, and Newsprint, Vesper and Beacon below. Each card shows the resting Notch with music playing, the Side Notch rail, a focus timer at 9:32 and Sable’s four tools on the Dock over a mountain lake in matching colors." />
  <br />
  <sub>Each look sets style, glass, print, corners and color together without changing your wallpaper.</sub>
</p>

- **Seven new looks:** Solarium, Nocturne, Lattice, Cipher, Newsprint, Vesper and Beacon join six existing looks and six color themes. Rest on a look to compare it beside your desktop, or save and share up to 24 looks of your own.
- **Materials and accent:** Pick from six materials globally or per area, with a 360° OKLCH accent wheel that keeps every color readable.
- **Companions and transitions:** Choose **Marten**, **Sphere** or **Sign** in the Notch, and pick how views change (**Morph**, **Points** or **Fade**).
- **Three motion levels:** Choose Full, Balanced or Reduced motion. Windows Reduced Motion always takes priority.

---

## Dock

Keep your pinned and running apps on one display or every display. Window previews grow out of each icon and move along without closing, and one traveling label names each app or tells you what dropping a file will do.

<p align="center">
  <img src="docs/media/dock.webp" width="100%" alt="Icons on the Dock rise under the pointer as it moves across and back, and a live window preview grows out of an app icon." />
</p>

<p align="center">
  <img src="docs/media/dock-marks.webp" width="100%" alt="The Dock in Sable, Dither and Focus showing icon marks: a wide bar for the active app, a violet mark for a launching app, amber marks for apps needing attention, small gray dots for open windows and a badge for a working agent." />
  <br />
  <sub>Marks under each icon tell active, launching, needs attention, open windows and agent activity apart by shape.</sub>
</p>

- **Dock widgets:** Place up to six widgets beside your apps (clock, weather, focus timer, now playing, system and battery).
- **Hide the Windows taskbar:** On by default while Sable runs, keeping Start and the Win key working. Quitting Sable, signing out or a crash restores it automatically. If Windows ends Sable on the spot through Task Manager, the taskbar stays hidden until Sable starts again.
- **Taskbar sync and unpinned apps:** Sync pins from the Windows taskbar and show open unpinned apps after the divider.
- **Icon framing and privacy:** Choose Native, Glass, Porcelain, Carbon or Mono framing, and turn on Private previews to hide window thumbnails.

---

## Notch

One continuous body from rest to panel at the top of your screen. At rest it shows your chosen mix of date, clock, sky and temperature, widens for live activity in one priority order, and opens on hover, click or <kbd>Alt</kbd>+<kbd>&#96;</kbd>.

<p align="center">
  <img src="docs/media/notch.webp" width="100%" alt="The Notch in Dither opens from rest, listens with an animated wave, transcribes a spoken sentence word by word and closes." />
  <br />
  <sub>Hold Ctrl+Win to dictate into any focused app straight from the Notch.</sub>
</p>

- **Five focused tabs:** Hub, Shelf, Controls, Agents and Tray, with right-click tray menus and two-click Power confirmation.
- The Notch **Tray** tab shows verified pinned icons and available live hidden icons from Windows. Use **Hidden icons** for any other overflow icons. Windows handles icon actions and menus.
- In **Settings → Notch → Hub → Tray apps**, choose **Refresh** to see the apps Windows reports. Star favorites, move them into order or hide an app from the Notch. Hiding an app here leaves the Windows tray unchanged.
- **Hub favorites and widgets:** Pin up to eight favorites and up to three widgets, with a compact media player above one row of favorites while music plays.
- **Resting shape:** Choose Hardware notch with Tight, Natural or Broad shoulders, Floating pill or Minimal hairline.
- **Actionable notices:** Notices act out what happened, and failures tell you what to do next.

---

## Side Notch and coding agents

A panel tucked into the left or right edge of your main display for **Live** activity, **Ask**, **Notes** and **Tools**. See what each coding agent is doing right now, approve or deny requests in place, and write a note or ask a question without leaving the panel.

<p align="center">
  <img src="docs/media/side-notch.webp" width="100%" alt="The Side Notch in Focus opens from the left edge, shows an agent asking to run tests, approves the request, tracks the run until done and closes back to its rail." />
  <br />
  <sub>Approve or deny supported agent requests without leaving the Side Notch.</sub>
</p>

- **T3 Code and CLI agents:** Monitor local T3 Code v2 threads and sub-agents read-only, or enable hooks for Claude Code, Codex, OpenCode, Cursor and Kiro CLI v3.
- **In-place approvals:** Opt into reviewing supported Claude Code and Codex permission requests in the Notch or Side Notch.
- **Independent layout:** Scale from 82% to 190%, drag along either edge, pin the panel open or hide answer previews for privacy.

---

## Widgets and Focus timer

Place up to 16 widgets on any display under your windows: clock, weather, calendar, focus timer, now playing, system, battery, storage, agents and notes. Ten kinds offer 30 faces in Small, Medium and Large sizes, and widgets stop reading and drawing while a window covers them or the display is off.

<p align="center">
  <img src="docs/media/widgets.webp" width="100%" alt="Six desktop widgets in Dither (clock, weather, battery, focus timer, system load and calendar) cycle through their faces while the timer finishes." />
  <br />
  <sub>Pick a face for each widget kind in Settings, or right-click any widget on the desktop.</sub>
</p>

<p align="center">
  <img src="docs/media/widget-faces.webp" width="100%" alt="Eighteen widgets in three rows, one row per style, showing clock, weather, timer, music, system load, calendar and notes in different faces." />
  <br />
  <sub>Ten widget kinds with 30 faces across Sable, Dither and Focus.</sub>
</p>

- **Start fast or place by hand:** Pick from three ready sets (Everyday, Focus, This PC), drag on the desktop map, snap to nine set spots or move with the arrow keys.
- **Focus timer:** Run focus sessions linked to a note (right-click the timer to pick what to focus on), view Today and This week totals, and track a weekly goal.
- **Lock all and Hide all:** Lock every widget in place or hide them all for screen sharing without removing them.

---

## Search and instant answers

Press <kbd>Alt</kbd>+<kbd>Space</kbd> to open Search. With nothing typed, it shows suggested, recent and running apps beside quick controls. Type for instant drawn answers for math, units, time zones, dates and colors (a swatch you can copy as Hex, RGB or HSL) while local files stream in.

<p align="center">
  <img src="docs/media/search.webp" width="100%" alt="Search in Sable grows from its input field as a filename is typed, streaming matching files while selection moves down the list." />
</p>

<p align="center">
  <img src="docs/media/files.webp" width="100%" alt="Search in Dither listing five local files matching one word: a PDF with its folder, size and age at the top, followed by an image, table, video and vector drawing." />
  <br />
  <sub>Local file results with type, size and folder location.</sub>
</p>

- **Category filters:** Narrow results without losing your query with <kbd>Ctrl</kbd>+<kbd>1</kbd> through <kbd>Ctrl</kbd>+<kbd>5</kbd>, and <kbd>Ctrl</kbd>+<kbd>0</kbd> to clear.
- **Preview and actions:** Press <kbd>Ctrl</kbd>+<kbd>P</kbd> for the preview pane (with local image thumbnails up to 32 MB) and <kbd>Ctrl</kbd>+<kbd>K</kbd> for item actions.
- **Saved captures and Everything:** Search screenshots on your Shelf by their recognized text, or connect Everything under **Settings → Search & Scope**.

---

## Settings

Settings is rebuilt around live previews drawn by the desktop’s own code, so you can try a style, look or widget layout before touching your screen. Press <kbd>Ctrl</kbd>+<kbd>F</kbd> to find any setting and change it straight from the search result with <kbd>Tab</kbd>. At 1,500 px wide or more, the desktop preview sits beside the settings column at real size.

<p align="center">
  <img src="docs/media/settings.webp" width="100%" alt="The Settings window on the Appearance page switching between Dither, Focus and Sable while the whole window and its live desktop preview update together." />
  <br />
  <sub>Press Ctrl+, from Search to open Settings.</sub>
</p>

---

## Dictation and Ask

Hold <kbd>Ctrl</kbd>+<kbd>Win</kbd> to dictate into any focused app, or double-tap for hands-free recording. Press <kbd>Ctrl</kbd>+<kbd>Win</kbd>+<kbd>Shift</kbd> to ask a question, control apps, Windows, music and your browser, or run cited web research.

- **Local cleanup first:** Rules on your PC remove fillers, apply spoken corrections and format counted lists in every style except Raw, backed by a 237-term editable dictionary and per-app writing styles.
- **Control apps, Windows and the browser:** Open, close and place windows, change Windows and Sable settings, adjust PC or per-app volume, play or add music, and search sites or manage tabs in Chrome, Edge, Firefox, Vivaldi and Brave. Opt into **Work inside apps** under **Settings → Ask** to work controls inside windows; actions that can’t be undone ask first, and reversible changes offer **Undo**.
- **Optional cloud polish and research:** With your own OpenRouter key (provider charges may apply), Default takes can be polished with checks that reject dropped facts or flipped negations, and Ask can search the web or write cited reports.
- **Edit and Circle:** Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> to revise selected text with diff review, or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>1</kbd> to circle any screen region for local OCR or Ask about image.
- **History and sound palettes:** Review raw vs. cleaned takes in Dictation history (with optional local recordings) and pick from five recorded sound palettes. [Complete voice guide](docs/voice-controls.md)

---

## Capture and screen recording

Freeze every display at once, drag a region on any display or across monitors, and move or resize it afterward with the mouse or arrow keys. Each shot flies straight to where it is kept.

<p align="center">
  <img src="docs/media/capture.webp" width="100%" alt="In Focus, a screen region is framed with a pixel magnifier beside the pointer, copied from the toolbar below, and the captured image flies into the Notch with a Copied notice." />
  <br />
  <sub>Press Ctrl+Shift+4 to capture a region, then refine it with the mouse or arrow keys.</sub>
</p>

- **OCR and pinning:** Extract text with Windows OCR (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>2</kbd>) or pin captures above open windows.
- **Annotation Editor:** Mark up shots with arrows, shapes, freehand ink, text and privacy blur.
- **Record a region** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>5</kbd>) or display (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>6</kbd>) as an H.264 MP4 in your capture folder. Turn on **Hide recording controls until hover** under **Settings → Captures → Saving & recording** to keep the Notch bar out of the way until the pointer reaches the top edge of the screen.
- Open **Settings → Captures** to browse, filter and search screenshots and recordings. Play recordings in place or zoom and pan screenshots. New captures save to `Pictures\Sable\Captures` (`Data\Captures` for portable copies). Choose another folder under **Saving & recording**. Existing captures stay where they were saved.

---

## Sable Files and File Explorer

Open **Settings → Files → Folders** to try Sable’s built-in file manager or change how Windows handles folders. Both Windows integration switches are off by default.

- **Open Sable Files.** Launch Sable’s built-in file manager anytime without changing your Windows default. This is unavailable while Sable runs as administrator.
- **Open folders in Sable.** Turn this on to open folders, drives, This PC, the Recycle Bin and <kbd>Win</kbd>+<kbd>E</kbd> in Sable Files, including folders opened by other apps. Sable saves a backup of your previous per-user folder associations before updating them and restores your previous file manager when you turn the switch off or close Sable. Starting Sable again reclaims folders while the switch remains on. If a portable copy loses power while running, start it once more before deleting it so it can restore folder opening.
- **Replace File Explorer.** When **Open folders in Sable** is off and Windows already uses another default file manager that Sable can follow, turn this on to redirect folders that other apps still open in File Explorer, including “Show in folder” with the file selected where supported. This writes nothing to the Windows registry and stops the moment you turn it off or close Sable.
- **Restore tabs and splits.** Turn this on under **Settings → Files → Folders** to reopen up to 32 local tabs and their split panes when no Files window is open. Opening a specific folder still opens that folder. The setting is off by default.
- **Find files.** Press <kbd>Ctrl</kbd>+<kbd>F</kbd> to filter a folder. Combine words with filters such as `ext:jpg,png`, `kind:folder`, `size:>10MB` or `modified:>=2026-01-01`. Press <kbd>Ctrl</kbd>+<kbd>F</kbd> again to include subfolders.
- **Saved filters.** Save up to nine filters in **Settings → Files → List**. In the filter bar, press <kbd>Alt</kbd>+<kbd>1</kbd> through <kbd>Alt</kbd>+<kbd>9</kbd> to load one. Only filters you explicitly save are kept.
- **Preview a ZIP.** Select a ZIP file and press <kbd>Space</kbd> to browse its contents without extracting anything. Use the arrow keys to move through folders. The read-only preview shows up to 2,000 entries in supported single-volume ZIPs. Open the archive in your usual app to extract or edit files.
- **Journaled file operations and drive protection.** Copy, move, rename, and Recycle Bin actions run through a dedicated worker with recovery after interrupted jobs. Add any drive under **Settings → Files → Protection** to keep Sable from listing, reading, searching, or modifying it by drive identity.
- **What stays in Windows.** If an app opens a folder directly in File Explorer, hold <kbd>Shift</kbd> to skip redirection for that folder. Windows still handles the desktop, Open and Save dialogs, Control Panel, phones and opening ZIP folders. The Recycle Bin stays in File Explorer when redirecting to another file manager.

## Window switcher

Turn on **Replace Alt+Tab** under **Settings → Dock → Previews** to switch open windows with <kbd>Left Alt</kbd>+<kbd>Tab</kbd> in Sable’s own overlay. Native <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Tab</kbd> and <kbd>Right Alt</kbd>+<kbd>Tab</kbd> stay with Windows so AltGr layouts keep working.

With the default delay, a quick tap jumps straight to your last window without opening the panel, while holding <kbd>Left Alt</kbd> shows open windows in a grid, strip or list across all displays or only the active display. Release <kbd>Left Alt</kbd> to switch, use <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> or arrow keys to move, press <kbd>Enter</kbd> or click a window to choose it, or press <kbd>Esc</kbd> to cancel.

Turn on **Group windows by app** to place windows from the same app side by side. The first tap switches to another app when possible. Use <kbd>Page Up</kbd> or <kbd>Page Down</kbd> to skip a page, or <kbd>Home</kbd> and <kbd>End</kbd> to jump to either end.

To find a window, keep holding <kbd>Left Alt</kbd> in the switcher, press <kbd>Space</kbd> and type letters A–Z or digits. Edit with <kbd>Backspace</kbd> and move between matches with <kbd>Tab</kbd> or <kbd>Shift</kbd>+<kbd>Tab</kbd>. Release <kbd>Left Alt</kbd> to switch to the selected window. If nothing matches, releasing it cancels the switch.

The overlay follows your Sable desktop style, material, accent and reduced motion setting. Either **Private previews** or **Private switcher** replaces window titles and thumbnails with app icons and window numbers. In private mode, search only matches app names.

---

## Keyboard and screen readers

The Dock, both Notches, menus, Search, cards and capture can be used from the keyboard and read by Narrator and NVDA. Press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>&#96;</kbd> to move focus to the Dock, again for the Notch and again for the Side Notch (<kbd>Esc</kbd> returns to your window).

- **Windows contrast themes:** Every desktop area follows active Windows contrast themes with solid grounds, clear borders and text states.
- **Readable Settings:** Scale Settings text from 90% to 140% and control spoken announcements for changes (problems are always announced).
- **Prepared on demand:** Nothing is prepared for accessibility until a screen reader asks. [Keyboard, screen-reader guide and known limits](docs/accessibility.md)

---

## Performance

Measured with release builds on Windows 11 Pro (build 26300) with an AMD Ryzen 7 5800X, counting every thread of Sable. The first five rows compare v0.7.0 and v0.8.0 by turns on one real desktop with two 2560×1440 displays and coding agents active in T3 Code. The last two rows come from the v0.8.0 whole-shell test. Status lights in the Dock and Notches stop animating when a full-screen app covers them, when the display is off or when the PC is locked, and desktop widgets stop reading and drawing whenever any window covers them.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/media/benchmarks-light.svg" />
  <img src="docs/media/benchmarks.svg" width="100%" alt="Sable v0.8.0 compared with v0.7.0 on the same dual-display desktop with coding agents active: processor time drops from 53 to 11 ms per second, memory in use from 91 to 28 MiB, and disk and cache reads from 12.2 to 0.7 MB per second. At rest in the whole-shell test, Sable uses 0.03 ms per second." />
</picture>

| Real desktop by turns (two 2560×1440 displays, agents active) | v0.7.0 | v0.8.0 |
| --- | ---: | ---: |
| Processor time per second | 53 ms | **11 ms** |
| Read from disk or cache per second | 12.2 MB | **0.7 MB** |
| Memory in use (working set) | 91 MiB | **28 MiB** |
| Private memory | 47 MiB | **33 MiB** |
| Start to a Dock with its apps (busy processor) | 1.2 s | 1.2 s |
| At rest, nothing moving (whole-shell test) | | **0.03 ms/s** |
| Music in both Notches, Balanced motion (whole-shell test) | | **7.8 ms/s** |

10 ms per second is one hundredth of one logical processor. Speech models, file scans and screen recording add work on top of idle. [Methodology and reproduction steps](docs/performance.md)

---

## Details and reference

<details>
<summary><strong>Coding agents, hooks and MCP connectors</strong> · T3 Code v2, CLI hooks and tool approvals</summary>

<br />

- **T3 Code v2:** Enable under **Settings → Agents → T3 Code** to monitor local threads and sub-agents read-only across providers. Clicking a thread opens it in T3 Code.
- **Standalone CLI hooks:** Enable hooks under **Apps on this PC** for Claude Code, Codex, OpenCode, Cursor and Kiro CLI v3. Opt into **Review requests in the Notch** to approve or deny supported Claude Code and Codex permission hooks (up to a five-minute wait with confirmation).
- **OpenCode plugin updates:** OpenCode 1.x and 2.x share one plugin. On startup, Sable upgrades an unchanged plugin it installed earlier while leaving custom edits and removed files alone. Restart an open OpenCode session to load an updated plugin.
- **MCP connectors:** Connect local or remote Model Context Protocol tools to Ask under **Settings → Connectors**, with read-only defaults and explicit write approval in the Notch.

</details>

<details>
<summary><strong>Keyboard shortcuts</strong> · defaults (rebind in Settings → Search & Scope → Shortcuts)</summary>

<br />

| Action | Default shortcut |
| --- | --- |
| Search · Open Settings from Search | <kbd>Alt</kbd>+<kbd>Space</kbd> · <kbd>Ctrl</kbd>+<kbd>,</kbd> |
| Toggle Notch and Shelf | <kbd>Alt</kbd>+<kbd>&#96;</kbd> |
| Focus Dock, then Notch, then Side Notch | <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>&#96;</kbd> |
| Dictate · Ask · Edit selection | <kbd>Ctrl</kbd>+<kbd>Win</kbd> · <kbd>Ctrl</kbd>+<kbd>Win</kbd>+<kbd>Shift</kbd> · <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> |
| Circle reference · Copy text (OCR) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>1</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>2</kbd> |
| Capture screen · Capture region | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>3</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>4</kbd> |
| Record region · Record screen | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>5</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>6</kbd> |
| Search category filters · Clear filter | <kbd>Ctrl</kbd>+<kbd>1</kbd>–<kbd>5</kbd> · <kbd>Ctrl</kbd>+<kbd>0</kbd> |
| Search actions · Toggle preview pane | <kbd>Ctrl</kbd>+<kbd>K</kbd> · <kbd>Ctrl</kbd>+<kbd>P</kbd> |

</details>

<details>
<summary><strong>Requirements, local data and privacy</strong> · storage, credentials, cloud costs and updates</summary>

<br />

- **Requirements.** 64-bit Windows 11 (x64) on a writable local drive. New profiles exclude no drives, while upgrades from 0.8 carry over drive `D:` until you change the list in Settings. Settings and the Annotation Editor start Microsoft Edge WebView2 (preinstalled on Windows 11) only while open and release every browser process on close.
- **Installed and standard copies** keep settings, Shelf thumbnails and index entries, Notes & Alerts, Ask history, dictation counts and Dictation history in `%LOCALAPPDATA%\Sable`. New screenshots and recordings save to `Pictures\Sable\Captures` by default. If the save folder is unavailable, Sable tries to keep the capture on the Shelf. **Portable copies** keep a `Data` folder beside `sable.exe` when `sable.portable` is present, saving new captures to `Data\Captures` by default.
- **Voice and cloud privacy:** Audio is never saved to disk unless you enable **Keep recordings** (16 kHz mono WAVs with optional expiry). Dictation works offline with Windows recognition or downloaded Whisper and Parakeet models. Cloud transcription, cloud polish, Ask web search and cloud speech need your own API key, send only the relevant audio, text or image crop to your provider, and may incur provider charges.
- **Credentials and memory:** API keys stay in Windows Credential Manager (separate entries for portable copies). Assistant Memory is encrypted for your Windows account, and sharing memories with cloud Ask is opt-in.
- **Updates:** Optional checks query the latest stable GitHub release at startup and every 12 hours, verifying the asset name (`sable.exe`), architecture, size and SHA-256 digest before restarting. Downloads are unsigned, so Windows SmartScreen may ask before the first run.

</details>

---

## Downloads and first steps

[**Download Sable v0.8.3 Setup (stable)**](https://github.com/UnifiedOblivion/Sable/releases/download/v0.8.3/Sable-Setup-x64.exe) · [All v0.8.3 stable downloads](https://github.com/UnifiedOblivion/Sable/releases/tag/v0.8.3)

**v0.9.0 prerelease** · [13 hosted Windows runner tests failed on the v0.9.0 tag despite passing locally on Windows 11.](https://github.com/UnifiedOblivion/Sable/actions/runs/52616793008)

A separate later `main` workflow run on the same application code ([run 52620257524](https://github.com/UnifiedOblivion/Sable/actions/runs/52620257524)) repeated those 13 failures and identified one additional failing test, which also reproduced locally with the same simulation inputs. In that test, a simulated interruption during a cross-drive Undo followed by another interruption during recovery left a temporary folder behind, while the content check passed.

All three Windows 11 x64 downloads ship the same **16.05 MiB** native executable. Downloads are unsigned, so Windows SmartScreen may prompt on first run.

| v0.9.0 prerelease download (Windows 11 x64) | Size | Install and profile |
| --- | ---: | --- |
| [**Sable Setup**](https://github.com/UnifiedOblivion/Sable/releases/download/v0.9.0/Sable-Setup-x64.exe) | 8.73 MiB | Per-user installer with no admin prompt. Installs to `%LOCALAPPDATA%\Programs\Sable` and keeps your profile in `%LOCALAPPDATA%\Sable`. |
| [**Standard EXE**](https://github.com/UnifiedOblivion/Sable/releases/download/v0.9.0/sable.exe) | 16.05 MiB | Run `sable.exe` from a writable local folder. Uses `%LOCALAPPDATA%\Sable`. |
| [**Portable ZIP**](https://github.com/UnifiedOblivion/Sable/releases/download/v0.9.0/Sable-portable-x64.zip) | 9.05 MiB | Extract the full folder outside drive `D:` and keep `sable.portable` beside `sable.exe`. Creates an isolated `Data` folder beside it. |

1. Run **Sable Setup**, or quit any running copy and launch `sable.exe` from a writable local folder.
2. Press <kbd>Alt</kbd>+<kbd>Space</kbd>, then <kbd>Ctrl</kbd>+<kbd>,</kbd> to open Settings and pick your style, displays and widgets.
3. Open **Voice & Assistant** to set up local dictation or add a cloud key. The Dock, Notch, Side Notch, widgets, Search and capture all work without an AI account.
4. The in-app updater checks stable releases only. To update from v0.2.0 or later, open **Settings → General & Updates → Check now** (portable updates keep `sable.portable` and `Data`).

---

## Build from source

Built in Rust with Win32, Direct2D, DirectComposition, Windows Graphics Capture, Media Foundation and WASAPI. Requires 64-bit Windows 11, MSVC build tools, the Windows 11 SDK, stable Rust and Node.js 22 with npm on a writable local drive.

```powershell
git clone https://github.com/UnifiedOblivion/Sable.git
Set-Location Sable
npm --prefix ui ci
npm --prefix ui run build
cargo build --locked --release
.\target\release\sable.exe
```

[Contributing](CONTRIBUTING.md) · [Architecture](PRODUCT.md) · [Design system](DESIGN.md) · [MIT License](LICENSE)
