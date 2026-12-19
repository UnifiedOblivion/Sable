# Sable Performance & Resource Pass (`perf/gemini-pass`)

Base commit: `3b46229` ("Side Notch: a tab at the screen edge for agents and timers at work").
Hard constraint: **zero visual, animation, timing, audio, layout, or behavioural changes** — every change is provably output-identical.

## How Measurements Were Collected

All benchmarks were compiled with `--release --locked` on Windows 11 without launching the interactive shell, recording audio, capturing the screen, or calling any network API.

Commands to re-check on `HEAD`:

```powershell
cargo test --release --locked -p render --test perf_bench -- --ignored --nocapture
cargo test --release --locked -p dock --test perf_bench -- --ignored --nocapture
cargo test --release --locked -p island -- --ignored --nocapture bench
cargo test --release --locked -p voice --test perf_bench -- --ignored --nocapture
cargo test --release --locked -p platform-win --test perf_bench -- --ignored --nocapture
```

## Measured Before vs. After

### Rendering & Surface Hot Paths (`render`, `dock`, `island`)

| Benchmark | Before (`3b46229`) | After (`HEAD`) | Change | Scenario Helped |
|---|---|---|---|---|
| `render_15_icons` (paired A/B in same process, 960×484 WIC frame) | p50 `0.424 ms` / p95 `0.535 ms` (`0.381 ms` cold baseline) | p50 `0.151 ms` / p95 `0.203 ms` | **-64.4% (2.81× faster)** | Dock, Search, Notch Hub, Tray, Window Previews |
| `render_rounded_art_200x200` (paired A/B in same process, 960×484 WIC frame) | p50 `0.271 ms` / p95 `0.341 ms` (`0.245 ms` cold baseline) | p50 `0.195 ms` / p95 `0.239 ms` | **-28.0% p50 / -29.9% p95** | Notch Player, Shelf thumbs, Search preview pane |
| `render_search_10_labels_and_caret` (10 highlighted rows + 2× `caret_x`) | p50 `0.502 ms` / p95 `0.580 ms` | p50 `0.292 ms` / p95 `0.381 ms` | **-41.8% (1.72× faster)** | Search (typing, cursor blink, selection glide) |
| `render_image_accent_6x` (6 icon accent lookups per frame) | p50 `0.022 ms` / p95 `0.025 ms` | p50 `0.000 ms` / p95 `0.000 ms` (`< 1 µs`) | **>40× faster** | Notch Tray tab, Search preview pane |
| `dock_12_apps_hover_wave` (full 1180×202 Dock frame with 12 apps + weather + clock) | p50 `1.655 ms` / p95 `1.963 ms` | p50 `1.457 ms` / p95 `1.680 ms` | **-12.0% p50 / -14.4% p95** | Dock (60–240 Hz hover wave & animations) |
| `island::bench` — `Active Searching Aurora` (500×266 Notch frame with globe) | p50 `0.763 ms` / p95 `0.901 ms` | p50 `0.644 ms` / p95 `0.762 ms` | **-15.6% p50 / -15.4% p95** | Web Search & Research (Notch searching state) |

*Note on CPU clock drift:* `island::bench` states that draw neither bitmaps nor the globe (`Rest`, `Glance`, `Active Listening/Speaking/Thinking`, `Expanded` with no artwork) showed ~5–7% higher absolute times between the initial cold run and the warm post-compile run (consistent with the paired uncached `render_15_icons` check moving from `0.381 ms` to `0.424 ms`). In paired same-process runs and across `dock` / `Active Searching` / `Search labels`, the caching gains strongly exceed thermal drift. Warmed allocation tests (`crates/dock/tests/allocations.rs`, `crates/island/tests/allocations.rs`) continue to assert **0 Rust heap allocations** per warmed frame.

### Voice, Dictation, Cleanup & Audio (`voice`)

| Benchmark | Before (`3b46229`) | After (`HEAD`) | Change | Scenario Helped |
|---|---|---|---|---|
| `voice_bands_analyze_frame` (1024-pt FFT + Hann + 28 log bands, 5,000 iters) | `47.28 µs/frame` | `8.30 µs/frame` | **-82.4% (5.70× faster)** | Dictating, Edit, Ask, TTS speaking (~60 Hz FFT) |
| `voice_cleanup_dictation` (default 237 built-in rules, 1,000 iters) | `78.37 µs/call` | `17.07 µs/call` | **-78.2% (4.59× faster)** | Live dictation (runs twice per interim hypothesis) |

### Windows System Queries (`platform-win`)

| Benchmark | Before (`3b46229`) | After (`HEAD`) | Change | Scenario Helped |
|---|---|---|---|---|
| `platform_screens_fills_its_display` (1,000 iters on desktop HWND) | `1.35 µs/call` | `0.73 µs/call` | **-45.9% (1.85× faster)** | Fullscreen detection on foreground move/resize |
| `platform_screens_window_coverage` (100 iters) | `0.048 ms/call` | `0.045 ms/call` | **-6.3%** (larger savings on crowded desktops: skips DWM IPC & `GetClassNameW` String allocs on hidden/minimized/overlay/shell windows) | Idle / Alt-Tab fullscreen & maximized coverage |
| `platform_discovery_running_250_apps` (50 iters) | `0.154 ms/call` | `0.154 ms/call` (win32 `SHGetPropertyStoreForWindow` bound in test session) | **-333 catalog `String` clones/call** and **1× `OpenProcess` per unique PID** instead of per window | Alt-Tab / window switch / minute tick |

## Reasoned / Counted Resource Savings

These paths are governed by live Windows events or hardware queries and are quantified directly from code:

1. **Global raw mouse-move wakeups (`WM_INPUT` via `RIDEV_INPUTSINK`, up to 1,000 Hz while idle):**
   - `cockpit::preview_tick()`: previously called `GetCursorPos` + `WindowFromPoint` on **every mouse move** even while previews were closed/idle and no Dock was hovered. Now **0 Win32 syscalls**.
   - `edges::edge_tick()`: previously called `GetCursorPos` + iterated screens + computed Notch `surface_size()` + stepped springs on **every mouse move** even when `dock_visibility == Always && notch_visibility == Always`, Settings is closed, and all edge springs are settled. Now **0 Win32 syscalls**.
   - `notebook::tick()`: previously called `SystemTime::now()` on **every wakeup** even with no reminder/timer scheduled. Now **0 clock syscalls** when `next_deadline.is_none()`.
   - `side::side_tick()`: previously scanned up to 500 `notebook.entries` on **every mouse move** to compute `timer_mark`. Now an **O(1) cached `u64` read** updated only on `Notebook` open/commit/tick.
   - `windows_taskbar::is_bar()`: previously allocated a `String` on every Explorer `EVENT_OBJECT_SHOW`. Now **0 heap allocations** via direct UTF-16 slice comparison.
2. **Background event repaints (idle / minute tick / Alt-Tab / agent refresh):**
   - `live::finish_settings()` (runs every 60 s): previously cloned Notch controls/drawer, marked every Notch dirty, rebuilt Hub tiles & invalidated `hub_frame`, rebuilt/re-sorted Search's home list, and queued icons even when `(states, network)` was unchanged. Now **0 repaints / 0 rebuilds** on unchanged polls.
   - `live::sync_icons()` (runs on every Alt-Tab / window switch and every 60 s): previously cloned `tiles` into every Dock, called `Dock::set_apps()`, dirtied every Dock surface (full redraw + `UpdateLayeredWindow`), dirtied Search, and armed `trim_at` even when no tile or icon changed. Now **0 Dock repaints** when `Dock::same_apps(&tiles)` holds.
   - `agents::sync_agents()`: previously dirtied every Dock and Notch on every refresh even when the `Arc<[AgentSession]>` was identical and no badge expiry or expanded-tab elapsed second changed. Now **0 repaints** on unchanged agent state.
   - `events()` minute tick: skips `mark_docks()` when `prefs.show_clock` is disabled (Dock renders neither clock nor short date when `show_clock == false`).
   - `events()` Search caret blink: skips setting `search.dirty` while clamped `caret_alpha()` stays at `1.0` (~26% of each 1-second blink cycle).
3. **Hardware / COM / WinRT / filesystem syscalls:**
   - `settings::read()` (startup, Search open, every 60 s): **1 `Radio::GetRadiosAsync()`** call instead of 2; **1 `IMMDeviceEnumerator`** and 1 default render/capture `IMMDevice` instead of 4.
   - `hardware::read()` (Hardware cockpit): **1 `IMMDeviceEnumerator`** and **1 `eRender` pass** instead of 5 `CoCreateInstance` calls and 2 separate `eRender` enumerations.
   - `agents::t3::mark()` / `sample()` (every 1.2–3 s when monitoring T3 Code): **1 ancestor reparse walk** on `dir` instead of 3, plus **0 redundant `fs::metadata`** calls (reuses `symlink_metadata`).
   - `voice::local::runtime()`: checks non-following `fs::symlink_metadata(&p).is_file()` (1 stat syscall) before `files::local(&p)`'s full ancestor walk on every `PATH` directory; `App::apply_preferences()` hoists `local::label()` and `short_date()` out of the per-screen loop.
4. **Audio / Memory / Streaming:**
   - `voice::tts::cue()` and `play_recording()`: **0 `LiveSpectrum` allocations** and **0 1024-pt FFTs** on UI sound cues and recording playback.
   - `voice::mic::capture_inner()`: peak-normalizes 16 kHz PCM in place (saves up to **57.6 MB** peak RAM on a 30-minute take) and uses a single slice copy in `encode_wav()` on little-endian targets.
   - `voice::research::Fold::take` and `cite()`: **O(N)** `HashSet`/`HashMap` normalized-URL deduplication and citation lookup instead of **O(N²)** repeated `normalize()` allocations.
   - `voice::http::stream_chat()`: **O(N)** in-place `String::push_str` for streamed tool-call argument deltas instead of **O(N²)** `format!()`, and clears/shrinks the non-SSE fallback buffer on the first SSE event.
   - `live::trim_idle()`: prunes expired `Weak<Image>` D2D bitmaps and clears transient Search highlight-label layouts from idle surface caches.
