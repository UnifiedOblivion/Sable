# Sable for Windows 11

The Dock, Notch and Side Notch stay on the desktop. Search opens on demand. Voice sessions, screen captures, recording and editing share shortcuts, preferences and a local Shelf. [Performance measurements](docs/performance.md) cover desktop memory use, ambient agent CPU, search and rendering.

## Where the work runs

| Component | Responsibility |
| --- | --- |
| [Host](crates/host) | Runs the Win32 event loop, coordinates displays, draws glass with Windows Composition, hosts the Side Notch, hides/restores the Windows taskbar and manages previews, weather, activity counts, timers, notes and updates. |
| [Render](crates/render) | Draws text, icons and avatars with Direct2D and DirectWrite. Uses Windows Imaging Component for image encoding. |
| [Dock](crates/dock) | Positions apps, animates hover and launch, and draws running indicators, agent badges, clocks and weather. |
| [Island](crates/island) | Controls the Notch and its transitions between the resting view, live voice and recording controls, media, tray and Shelf. |
| [Search](crates/search) | Ranks apps, commands and settings using prefix and fuzzy matches, evaluates math and keeps the active catalog available during updates. |
| [Capture](crates/capture) | Captures across displays, selects regions, extracts text using Windows OCR, pins images and records H.264 video with Media Foundation. |
| [Voice](crates/voice) | Captures microphone input with WASAPI, measures audio levels, and handles transcription, cleanup, references, speech and connected tools. |
| [Artifacts](crates/artifacts) | Stores screenshots, clips, text, transcripts and dropped files. Supports opt-in imports from Vellum and ScreenCut. |
| [Windows integration](crates/platform-win) | Discovers installed apps, searches files, loads icons, registers shortcuts, monitors agent hooks, inserts text and controls hardware. |
| [Settings and editor](ui) | Svelte 5 and TypeScript compile to an embedded bundle. The host starts WebView2 for these windows and releases it on close. |

## Data boundaries

- Search streams local file matches from a worker. The filename index lives in memory. The optional Everything integration runs only when enabled.
- The Shelf and Ask history can contain content. Dictation activity records a local date and word total for each active day. The [voice guide](docs/voice-controls.md) covers provider access and memory choices.
- Sable excludes drive D from file operations, including test paths. Keep the source tree, temporary files, search folders and executable on another local drive.
- People can add other drives to that rule under **Settings → Files → Protection**. Sable does not list, read, search or change anything on them, and never asks for their space or their bin. The list is `left-alone.json` in Sable's folder, with a copy beside it. `crates/platform-win/src/apart.rs` is the only place that knows a drive by its letter: every rule about a path asks there.

## Release contract

A stable GitHub tag must match the Rust workspace version with a leading `v`. Publish `sable.exe`, `Sable-portable-x64.zip` and `Sable-Setup-x64.exe` for Windows x64. The ZIP contains the same executable, a `sable.portable` marker, instructions and the license. With that marker present, Sable opens a separate `Data` folder next to the executable. If that folder is unavailable, it stops before registering shortcuts. The updater selects only the exact `sable.exe` asset and leaves the marker in place. The updater ignores drafts and prereleases, verifies the asset against GitHub’s SHA-256 digest and asks before installation. The release account controls both the file and the published digest. The updater keeps the previous executable beside the replacement.
