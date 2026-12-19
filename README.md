<div align="center">

<img src="docs/media/sable-icon-256.png" width="84" height="84" alt="" />

# Sable

**A native Windows 11 Dock, launcher and voice assistant.**

[**Download Sable Setup**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-Setup-x64.exe) · [**Download EXE**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/sable.exe) · [**Download portable ZIP**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-portable-x64.zip)

Windows 11 x64 · [Release notes](https://github.com/UnifiedOblivion/Sable/releases/latest) · [Performance](docs/performance.md) · [Voice guide](docs/voice-controls.md)

</div>

<p align="center">
  <img src="docs/media/search-shelf.png" width="880" alt="Sable finds a saved screenshot by the words on its poster. Its preview offers Open, Annotate, Copy and Pin above the Dock." />
</p>

Press **Alt+Space** to find an app, a document, or even a phrase inside a saved screenshot. Hold **Ctrl+Win** to dictate into the app you're using. The Top Notch shows the transcript, then folds back into a clock, timer or media player.

## Small at rest

All three downloads carry the same **8.91 MiB** executable, 2.76 MiB of it the recorded sounds. Rust and Direct2D draw the everyday desktop. Settings and the annotation editor start WebView2 when you open them and release it when you close them.

| Measured on one PC | Sable v0.3.0 |
| --- | ---: |
| Idle desktop after Settings closed | **32.5 MiB** working set · 67.6 MiB private commit |
| Idle CPU over 20 seconds | No CPU ticks recorded |
| Settled processes | **1** Sable · **0** WebView2 helpers |
| Ranking 460 local entries | **0.0109 ms** at the 95th percentile |
| Native file scan, 32,768 files | **21.9 ms** median · empty Sable index, Windows cache intact |

[How we measured it](docs/performance.md) · Windows 11 Pro, Ryzen 7 5800X. Results vary with hardware, apps, displays and workload. Live agent monitoring, capture, local speech models, file searches and Settings use additional resources.

## Choose a download

| Windows 11 x64 | Where your profile lives |
| --- | --- |
| [**Sable Setup**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-Setup-x64.exe) · 5.92 MiB | Installs for your Windows account with no administrator prompt. Adds Sable to the Start menu and to **Installed apps**, and can start it when you sign in. Settings, captures and history stay in `%LOCALAPPDATA%\Sable`. |
| [**Standard EXE**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/sable.exe) · 8.91 MiB | Run `sable.exe` directly. It uses the same profile as an installed copy. |
| [**Portable ZIP**](https://github.com/UnifiedOblivion/Sable/releases/latest/download/Sable-portable-x64.zip) · 5.02 MiB | Extract the whole folder. Keep `sable.portable` beside `sable.exe`. The first launch creates a separate `Data` folder there. |

1. Run Sable Setup, or quit any other copy of Sable and run your chosen EXE in a writable local folder outside drive D. Settings and the editor require Microsoft Edge WebView2.
2. Press **Alt+Space**, then **Ctrl+,** to open Settings. Choose a display and tune the Dock. **Appearance** previews your changes. Drag an edge of the Settings window to resize it, or double-click its top bar to fill the display. It reopens at the size you left it. In a window 1,500 pixels wide or more, the desktop preview sits beside the settings and stays whole while you scroll.
3. Open **Voice & Assistant** to choose local speech recognition or connect a cloud provider. The Dock, Search and capture tools work without an AI account.

**Start with Windows.** Turn on **General & Updates → Start Sable when I sign in**. It works for an installed copy, the standard EXE and a portable folder, and it is the same entry as Startup apps in Windows Settings. The switch follows the copy you turned it on in: after moving Sable, turn it on again.

**Installed with Sable Setup?** Setup closes a running Sable before it copies the new one, and installs to `%LOCALAPPDATA%\Programs\Sable`. In-app updates replace the installed executable in place. Removing Sable from **Installed apps** closes it, takes its entries out of the agent hook files that call the installed copy, removes its startup entry and deletes the program. Your settings, history and saved provider keys stay, so a later install picks them up. The downloads are unsigned, so Windows SmartScreen may ask before the first run.

**Moving a portable folder?** Quit Sable first. Keep the entire folder together and protect it like your documents. Provider keys stay in Windows Credential Manager. Portable copies on the same Windows account share their own credential entries, separate from the standard version. Encrypted memory is account-bound. Remove enabled agent hooks before moving and check app paths on the other PC.

**Upgrading from v0.1.0?** Quit Sable and replace the old executable with this download. Keep your local settings folder. Starting with v0.2.0, go to **General & Updates → Check now** for future versions. You choose when to download and restart. Portable updates replace the executable and keep the marker and data folder.

## Speak, edit and follow up

Hold the dictation shortcut while you speak, or double-tap it to go hands-free. Press it again to finish. Scroll up to check earlier words while the microphone stays active. Assign writing styles to apps, add recurring phrases and teach Sable how to spell product names and code identifiers.

Open **Voice & Assistant → Dictionary** to browse 237 built-in terms across seven categories. Search for a spelling or spoken form, remove individual forms or delete a term, then try a phrase with different writing styles. [See the dictionary](docs/media/built-in-dictionary.png).

**Sound palette** in Voice & Assistant sets the sounds Sable plays. Every palette is a recorded set made with ElevenLabs Sound Effects: Soft is felt piano, Glass is struck crystal, Wood is marimba and wood block, Pulse is an analog synthesizer and Studio is a soft mallet on glass, with an electric piano note for an answer and a synthesizer for timers. An event has one shape in every palette, so you know it by ear whichever material you choose: a rising glide when Sable listens, a falling pair when text is sent, a rising pair when text is ready, a double knock when an agent needs you, a chord played upward when an agent finishes, a low falling pair when one fails, a single note for an answer, a climb that settles for a report and two double rings for a timer. In Soft, Glass, Wood and Pulse, the figures of several notes are the palette's own recorded note played at other pitches. The palette also covers the listening, sending and cancelling sounds. Eight events have their own switch and a **Play** button: text ready, screen capture, an answer ready, a research report ready, a timer ending, an agent that needs you, an agent finishing and an agent failing. The research report and timer sounds start on. The answer and the two agent result sounds start off. Every sound in every palette plays at one level, within a decibel, so changing the palette never changes how loud Sable is.

**Dictation activity** sits directly below the preview in Appearance. Expand the row to see each day's word count, then move between weeks. The numbers update after each completed dictation. The screenshot uses sample data.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/media/dictation-activity-light.png" />
  <img src="docs/media/dictation-activity-dark.png" width="100%" alt="Appearance showing today's word count, weekly and lifetime totals, active days and an expanded seven-day chart." />
</picture>

- **Edit** works on selected text. Review underlined changes and compare the original and revision before you apply it. **Edit clipboard** copies the result back.
- **Circle** lets you draw around an on-screen reference. Dictate reads that region locally. Choose **Ask about image** to include the crop in a question.
- **Ask** can adjust a setting, create a note, start a timer or answer a question. With a cloud provider it searches the web when a question needs it and writes cited research reports in the background. In [Ask history](docs/media/ask-history.png), search earlier replies, star one, save it as a note or ask a follow-up.

![A circled build row with actions for asking about the image, dictating, copying, extracting text and pinning](docs/media/circle-reference.png)

[Voice commands, writing styles, memory and privacy](docs/voice-controls.md) · [See the animated marten](docs/media/avatar-motion.webp)

## Search while files arrive

The launcher ranks local apps and commands immediately. A separate worker scans your selected folders. Watch the search indicator, compare sizes and file types in the list, then open the original or reveal it in Explorer. File previews have adjustable lighting, size and detail.

![Search showing live file results, types and sizes, folder location and the search progress indicator](docs/media/files-in-progress.png)

Try `18% of 249`, a Windows setting such as `display`, or `12pm New York in London`. Press **Ctrl+K** for [actions on the current result](docs/media/search-glass.png). Adjust folders, depth and exclusions in **Search & Scope**. Quick starts at six levels, Standard and Deep at eight. You can change these limits.

## A Dock for each display

Sync pinned apps from the Windows taskbar, add your own shortcuts or drag files onto the Dock. Tune magnification, hover lift, running indicators and window previews. Auto-hide and edge reveal work per display. Reset motion settings independently from the rest of your layout.

Choose Integrated, Separate, Compact or Dial for time and weather. Choose Detail on hover to see the month or the forecast. The resting Notch can show a countdown and a stop button without opening the Hub.

![Calendar and weather details above four Dock layouts and the corresponding Notch clock and timer options](docs/media/dock-instruments.png)

New profiles start in **Dither**. Existing profiles keep their interface style. Switch between Sable, Focus and Dither under **Appearance → Interface style**. Focus gives Settings and desktop surfaces a quieter palette. Dither adds adjustable halftone textures to navigation, activity charts, Search, the Notch and the Dock. On the Dock, **Dither marks** chooses a dithered fade, dots or none, and **Hover light** chooses the light under an icon or turns it off. Use **Finish → Lens depth** to tune the reflections at the edges of glass surfaces.

The three glass materials show the desktop through a thin tint. **Transparency** thins the tint further, down to a few percent. Light and Dark Liquid Glass keep text readable by narrowing how bright or dark the desktop behind them can get, so the wallpaper stays visible at any setting. Liquid Glass is the clearest of the three and leaves the desktop as it is.

**Status lights** show what voice, file search and agents are doing. Choose animated Matrix lights, still patterns or classic icons. The lights can use distinct colors, your accent or pearl. Motion and transparency can follow Windows. The listening and speaking lights follow your voice: ordinary speech fills the tile, and an open microphone in a quiet room keeps a low ripple. With animated lights, **Light response** under **Customize status lights** sets how far they move for the same speech: Calm, Balanced or Lively. [See the Dock in motion](docs/media/dock-motion.webp).

![The status light controls in Appearance with eight example patterns, color options and a glow slider](docs/media/status-lights.png)

<details>
<summary><strong>Inside the Notch</strong> · media, tray icons, quick controls and the File Shelf</summary>

<br />

![Dark and light Hub layouts showing media, shortcuts, brightness, volume and the Shelf](docs/media/notch-hub.png)

The Hub shows playback controls for active media and shortcuts when idle. Open Tray to reach background apps: right-click one for its own menu, which opens beside the Notch while the Notch stays open. **Power** in the Tray offers Lock, Sleep, Sign out, Restart, Shut down and Display off; the ones that end work ask for a second click. Drop a file on the Shelf to bring it into another window. Hardware controls depend on the devices and drivers Windows exposes.

</details>

<details>
<summary><strong>Capture and record</strong> · screenshots, text recognition and video</summary>

<br />

Select a region across displays, extract text with Windows OCR or pin the image over your work. The editor supports arrows, shapes, freehand marks and blur. Region and display recording use Windows Media Foundation to produce H.264 MP4 files.

[Capture overlay](docs/media/capture-overlay.png) · [Annotation editor](docs/media/annotation-editor.png)

</details>

<details>
<summary><strong>Coding agents and connectors</strong> · session status, approvals and tools</summary>

<br />

Open **Agents → T3 Code → Enable activity** to follow local threads across providers. Sable reads thread and sub-agent titles, project folders, models and activity from T3 Code’s local v2 database. It leaves conversations, prompts, configuration and approvals in T3 Code. Select a thread to open it there. If the database format changes, Settings shows that the connection is unavailable.

The closed Notch shows the highest-priority state and a count when several sessions are active. Expand it to page through individual threads, three to a page. **Agents → Sessions per page → Five** puts each session on one line so five fit. There a long step takes the timer’s room, and the timer returns under the pointer. A session that arrives eases in, and the rest glide to their places. Each thread shows its project folder, with the worktree beside it when it has one. A thread at work names the step it is on, such as “Editing lib.rs” or “Searching the web”: the tool and a file’s own name, never a command, a search or a message. Turn this off with **Agents → Show what agents are doing**. Sub-agents hang under the thread that started them, with their own model, status and time, and never add to the counts. Amber means a request needs attention, red marks a failure and green briefly confirms completion. The optional chime plays only for requests.

For standalone Claude Code, Codex, OpenCode, Cursor and Kiro CLI v3 sessions, choose **Enable hooks** under **Apps on this PC**. Check trust in `/hooks` for Codex. Some hosts load new hooks at session start. **Refresh** checks the registrations saved by this profile. **Remove hooks** removes Sable’s entries. Hooks call the copy of Sable that set them up. After you move Sable or switch to another copy, Settings says so: choose **Refresh**, then **Enable hooks** again. Claude Code hooks also report each tool as it starts and finishes, and sub-agents, so a session names its current step and a request you answer in Claude Code clears in Sable.

By default, approve requests in the original app. **Review requests in the Notch** lets supported Claude Code and Codex permission hooks wait up to five minutes while you review a request in Sable. Each approval needs confirmation. T3 Code handles its own requests.

Use **Connectors** to let Ask consult tools through the Model Context Protocol. Start with read-only access. Sable asks before a connected tool writes. Local servers run on demand.

[Agent monitor](docs/media/agents-notch-dock.png) · [Connector approval](docs/media/connectors-notch.png)

</details>

## Shortcuts

| Action | Default |
| --- | --- |
| Search · Settings while Search is open | `Alt+Space` · `Ctrl+,` |
| Notch and File Shelf | <kbd>Alt</kbd> + <kbd>&#96;</kbd> |
| Dictate · Ask · Edit selection | `Ctrl+Win` · `Ctrl+Win+Shift` · `Ctrl+Alt+E` |
| Circle · Copy text with OCR | `Ctrl+Shift+1` · `Ctrl+Shift+2` |
| Capture screen · Capture region | `Ctrl+Shift+3` · `Ctrl+Shift+4` |
| Record region · Record screen | `Ctrl+Shift+5` · `Ctrl+Shift+6` |

**Dictation history** in Settings keeps every dictation with its date, time, length and the app it went to. Each entry shows what was written beside what the speech model heard, with the words cleanup added or removed marked, and a Copy button for each. An entry says whether the text was inserted, left on the clipboard and why, or failed. Search the list, or show only failed dictations or those with a recording.

A failed dictation can be retried when its recording was kept. **Keep recordings** offers None, Failed only or Every take, and starts at None: your voice is not written to disk until you choose otherwise. With Failed only, a recording is deleted once its retry succeeds. With Every take, any dictation can be played back or transcribed again with the current model and writing style; the new text replaces the one shown, and a note says the app received the earlier one. **Delete recordings after** starts at Never; choose one week, two weeks or one month and Sable deletes older recordings on its own, checking each hour. **Delete…** removes recordings alone or whole dictations, all of them or only those older than a week, two weeks or a month. Deleting a dictation also deletes its transcript on the Shelf.

If a shortcut conflicts with another app, check **Settings → Search & Scope → Keyboard shortcuts** for the active binding.

## Local data and cloud features

- **Activity** keeps a date and daily word total on this PC. Counting starts with v0.2.0. It skips edits, Ask replies and canceled takes. Transcripts and Ask history have separate storage.
- **Dictation history** keeps the raw and cleaned text of each dictation in the `dictations` folder of Sable's data folder, and can be turned off. Recordings are kept only if you turn **Keep recordings** on, as 16 kHz mono WAV files in the same folder, about 1.9 MB a minute. A retry sends the recording to the speech provider you have configured, as a live dictation does. On its first start with history on, it takes in the transcripts among the Shelf's newest 256 items.
- **Speech** can use Windows recognition, a downloaded Whisper model or a configured server. Cloud transcription, writing assistance, image questions and speech providers can receive the relevant audio, text or crop and may incur charges. Windows Credential Manager holds provider keys.
- **Memory** lets you review saved preferences. Sharing memories with cloud Ask is opt-in. **Ask history** can be turned off separately.
- **Updates** check the latest stable GitHub release at startup and every 12 hours when enabled. Sable checks the asset size, Windows architecture and SHA-256 digest. The download is unsigned. GitHub supplies the digest alongside the file, so it verifies the download against the release but does not authenticate the publisher.

## Build and verify

Use 64-bit Windows 11, MSVC build tools, the Windows SDK, stable Rust and Node.js 22 with npm. Build the embedded Settings bundle first.

```powershell
git clone https://github.com/UnifiedOblivion/Sable.git
Set-Location Sable
npm --prefix ui ci
npm --prefix ui run build
cargo build --locked --release
.\target\release\sable.exe
```

[Contributing and testing](CONTRIBUTING.md) · [Architecture](PRODUCT.md) · [Design](DESIGN.md) · [MIT license](LICENSE)
