# Performance of Sable v0.5.0

All measurements below were collected on **Sable v0.5.0** compiled from the locked workspace with its release profile (`opt-level = "s"`, LTO, stripped) using **Rust 1.100.0** on one Windows 11 Pro PC (build 26300, AMD Ryzen 7 5800X, 8 cores / 16 logical processors). Desktop idle, native file search, ambient agent CPU, and crate micro-benchmarks ran separately. Results vary with hardware, installed apps, display refresh rates, scaling, active glass backdrops, and search scope.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="media/benchmarks-light.svg" />
  <img src="media/benchmarks.svg" width="100%" alt="Sable v0.5.0 used 34.0 MiB at idle and recorded no CPU ticks in 20 seconds. In the dual-display rendering test, Matrix lights used 0.009 CPU cores with frame reuse and 3.022 with full redraws." />
</picture>

## Package sizes (Windows 11 x64)

| Artifact | Exact bytes | Size | Notes |
| --- | ---: | ---: | --- |
| `sable.exe` | 9,558,016 | **9.12 MiB** | Single native executable; 55 recorded cues across 5 sound palettes account for 2,897,728 bytes (2.76 MiB) |
| `Sable-Setup-x64.exe` | 6,272,929 | **5.98 MiB** | Per-user Inno Setup 6 installer (LZMA2), no admin prompt |
| `Sable-portable-x64.zip` | 5,360,061 | **5.11 MiB** | Portable folder containing `sable.exe`, `sable.portable`, `Read me.txt`, and `LICENSE` |

## At rest (idle desktop)

Measured with `sable.exe --phase1-proof` against the clean v0.5.0 release executable. All **24 of 24** desktop gates passed.

| Measured during the desktop proof | Sable v0.5.0 |
| --- | ---: |
| Working set after Settings closed, before idle cleanup | **18.0 MiB** (17.95 MiB) |
| Working set after settling (20 s, single-display opaque Dock) | **34.0 MiB** (34.02 MiB) |
| Private committed memory after settling | **68.6 MiB** (68.62 MiB) |
| Two-display idle working set (Dock widgets on both displays) | **17.8 MiB** working set · 68.1 MiB commit · 0 CPU ticks |
| CPU time during the 20-second idle sample | **No CPU ticks recorded** (0.0%) |
| Sable process tree after settling | **1** process |
| WebView2 processes with Settings open → closed | **5 → 0** (225 ms teardown) |
| GDI / USER / handle leaks across 9 repeat Settings visits | **0** GDI · **0** USER · **0** handle growth |

Windows counts shared and private resident pages in **Working set** and process-private allocations (including pages Windows can page out) in **Private commit** — corresponding to **Working set** and **Commit size** in Task Manager's Details tab.

After closing Settings or the Annotation Editor, Sable releases WebView2 child processes, previews, temporary artwork, and device data. When idle and above 45 MiB working set, Sable asks Windows to release cold pages. Idle CPU is sampled over 20.0 seconds (`cpu_100ns = 0`); Windows accounts process CPU in 15.625 ms ticks, so zero means no measurable CPU time elapsed during the quiet window.

In v0.5.0, idle wakeups avoid unnecessary kernel and repaint work: a raw mouse move (`WM_INPUT`) asks Windows only where the pointer is when Dock previews are closed and edge springs are settled, idle timer checks avoid clock syscalls when no timer is scheduled, and unchanged 60-second settings polls, window switches, and agent polls trigger **0 repaints**.

## A desktop with agents at work

This is the figure to expect while coding agents run and Sable shows them. It counts all of Sable: the shell's loop, the T3 Code observer, reading the agents' records, drawing and handing pictures to Windows. It does not count the Windows compositor or the agents.

**On a real desktop, v0.7.0** used **88 to 137 ms of processor time a second**, about 0.09 to 0.14 of one logical processor, with 54 MB in use and 89 MB private. That was the release build on two 2560×1440 displays at 144 Hz, with Dark Liquid Glass, Dither, Balanced motion and T3 Code agents at work. The main thread took about 55 ms, nine tenths of it in the kernel, and the T3 observer about 37 ms. The next version has not been measured on a real desktop yet.

**In one test of the whole shell**, the same work costs 86% less after v0.7.0. The test runs the shell's own loop with real windows, glass and presents on two simulated 144 Hz displays, and the observer on an invented T3 Code profile of 2,700 threads that changes twice a second. Both columns are debug builds run in turn on the same PC, the mean of two runs of 24 seconds:

| Processor time a second | v0.7.0 | After | Change |
| --- | ---: | ---: | ---: |
| Five agents at work, two displays | 119.1 ms | **16.5 ms** | **-86%** |
| … of which the main thread | 72.2 ms | 10.2 ms | -86% |
| … the T3 observer | 29.6 ms | 5.8 ms | -80% |
| … the drawing threads | 17.2 ms | 0.4 ms | -97% |
| The loop wakes | 141 times | 15 times | -89% |
| The same, with energy saver on | not measured | **5.7 ms** | |
| The same, with the PC locked | not measured | **6.0 ms** | |
| No agents, nothing moving | 0.05 ms | 0.07 ms | none |

Other work on the PC moves these figures by up to a factor of two, so compare only runs made in turn. What changed:

1. **Agent records are read when they change.** Every report from an agent made the main thread open all of its record files. With 109 files that took 44 to 57 ms each time, and now takes about 1 ms.
2. **The T3 observer finds its rows through T3 Code's own indexes** instead of reading whole tables. It still opens the database read-only for each look, holds no transaction, and lets go of the file straight after.
3. **An agent's next step draws only what shows it.** A resting Notch or a Dock is drawn again when its marks change.
4. **All lights step together**, 15 times a second with Balanced motion and about 30 with Full. The Dock now keeps to that as the Notches do.
5. **Lights hold still when nobody can see them:** the display is off, the PC is locked or another account has the screen. They also hold still with energy saver on or in a remote session. News is still drawn.
6. **A fast mouse wakes the shell at most 165 times a second** instead of up to 1,000. A wake with nothing to do costs about 0.01 ms. Moves over Sable's own windows still arrive at once.

## Opening, moving and typing

What each movement costs in processor time, over all threads and from its first frame to its last. It is not time anybody waits: Windows' software renderer spreads it over the processor's cores. Both columns are release builds of the version after v0.7.0, before and after the changes listed below, run in turn on the PC named at the top. Each figure is the median of three runs, of six for music, five for agents and two for widgets. The test runs the shell with real windows, Dark Liquid Glass, Dither and Balanced motion on two simulated 144 Hz displays, and does not count the Windows compositor.

| Processor time | Before | After | Change |
| --- | ---: | ---: | ---: |
| Search opens | 738 ms | **492 ms** | **-33%** |
| Search takes seven letters | 1,661 ms | **325 ms** | **-80%** |
| Search shuts | 545 ms | **383 ms** | **-30%** |
| Search stays open and nobody types, a second | 3,879 ms | **54 ms** | **-99%** |
| A wave along a Dock of 12 apps | 1,324 ms | **1,090 ms** | **-18%** |
| An app is dragged over seven places | 1,119 ms | **989 ms** | **-12%** |
| The Notch opens | 417 ms | **388 ms** | **-7%** |
| The Notch shuts | 208 ms | 208 ms | none |
| The Side Notch opens, shuts | 204, 85 ms | 213, 84 ms | none |
| Six widgets on the desktop, a minute | 313 ms | **70 ms** | **-78%** |
| Six instruments on two Docks and a track that plays, a second | 9.9 ms | **7.8 ms** | **-21%** |
| Music in both Notches, a second | 7.9 ms | 7.8 ms | none |
| Five agents at work, a second | 13.2 ms | 13.3 ms | none |

| What the shell holds | Before | After | Change |
| --- | ---: | ---: | ---: |
| Private memory after the first layout | 24.2 MiB | **20.7 MiB** | -3.5 MiB |
| … with apps, icons and Search loaded and Search open | 48.6 MiB | **41.0 MiB** | -7.6 MiB |
| … after Search has closed and the shell has tidied up | 41.3 MiB | **37.5 MiB** | -3.8 MiB |
| Working set after the same | 9.5 MiB | 9.7 MiB | none |
| `sable.exe` | 11,741,184 bytes | **10,455,552 bytes** | **-11%** |

The memory test has no agents, no Settings and no open files, so expect more on a desktop in use. What changed:

1. **Each surface is drawn straight into the picture Windows shows.** It was drawn into one picture and then copied to a second.
2. **The sheet of glass under Search, cards, menus and widgets is kept** while what stands on it moves. It is some twenty lights over the whole surface, and the dearest part of a frame.
3. **A light is worked out only as far as it reaches**, and no longer over the whole surface.
4. **Search, menus and the Side Notch draw once for each frame.** Giving glass its new place wakes the shell, and a surface that drew on every wake woke it again: an open Search never rested.
5. **The caret breathes alone.** Nothing else in Search is drawn for it, and it takes no steps while its light holds.
6. **The page of Settings is packed inside the program** and unpacked when Settings opens.

## Drawing agent indicators on two 144 Hz displays

**These figures cover one part alone: drawing the lights.** They leave out handing each picture to Windows, the T3 observer and the agents' records, which together were most of the cost on a real desktop. For the whole, see the section above.

Idle measurements above exclude active agent monitoring, local speech models, file indexing, recording, glass compositing, and open Settings. When live agents work on the desktop, status marks animate across the Dock, Top Notch, and Side Notch.

In v0.5.0, settled surfaces no longer re-rasterize full layered WIC frames through Direct2D WARP when only status lights or badges move:

1. **Quantized no-op frame skips:** Matrix LED cells quantize to 4 bits (`0..=15`); frames whose visible light grid matches the last painted frame are skipped entirely (~68% of ticks on the benchmark below).
2. **Dirty-rect base-bitmap overlay patching:** Only the small badge, ear, or collapsed Side Notch rail rectangle (`~44×44` px or `~14×92` px) is restored from a cached snapshot, composited, and submitted via `UpdateLayeredWindowIndirect` (`prcDirty`).
3. **Settled animation frame reuse & move-without-repaint:** Repeating status-light phases reuse cached frames directly (`patch_cycle`), and Dock slide motion moves stationary content without repainting icons.

The [rendering benchmark](../crates/host/src/side/bench.rs) runs each case for five seconds in the same v0.5.0 test binary. It simulates two 144 Hz displays. Each has a Dock with 12 apps, weather, a clock and a working agent, plus a Top Notch. The test measures CPU time spent drawing these surfaces offscreen. One core means one logical processor busy for the whole sample.

The cases named `v042_*` model the older full-redraw approach with the Side Notch off. The optimized cases also draw the Side Notch. Each percentage compares against full redraws with the same material. These figures describe rendering work in this test. They exclude the Windows compositor, live agent monitoring and the coding agents themselves.

| Configuration (5.00 s @ dual 144 Hz) | Total CPU | Main thread | WARP pool | Full draws | Patch draws | Skipped | Working set | vs. full redraw |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Opaque (full redraws, no Side Notch) | 1.593 cores | 0.468 c | 1.124 c | 1,728 | 0 | 0 | 45.6 MiB | baseline |
| Dark Liquid Glass (full redraws, no Side Notch) | 3.022 cores | 0.548 c | 2.474 c | 1,728 | 0 | 0 | 55.2 MiB | baseline |
| Opaque · Matrix (+ Side Notch, dirty-rect patch) | **0.009 cores** | 0.009 c | 0.000 c | 0 | 597 | 1,275 | 50.5 MiB | **-99.4%** |
| Dark Liquid Glass · Matrix + frame reuse (+ Side Notch, default) | **0.009 cores** | 0.006 c | 0.003 c | 0 | 597 | 1,275 | 54.1 MiB | **-99.7%** |
| Dark Liquid Glass · Classic emblems (+ Side Notch) | **0.091 cores** | 0.037 c | 0.053 c | 0 | 2,993 | 31 | 50.5 MiB | **-97.0%** |

Warmed allocation tests (`crates/dock/tests/allocations.rs`, `crates/island/tests/allocations.rs`) assert **0 Rust heap allocations** per warmed frame on both full and overlay-patched paths.

When live T3 Code monitoring is enabled, its background observer checks the local v2 database WAL header and file metadata every 1.2 s while sessions are active (or every 3 s with none). It opens SQLite only when files change or at the fallback interval, and tells the desktop only when observed session data changes. While agents work, T3 Code writes to that database at almost every check, so expect nearly every check to read it. One read takes 7 to 8 ms, in the test above and on a real database.

## Search, rendering and voice latency

### Native file search

Measured on a generated local tree of **32,768 files in 2,592 subfolders** containing 32 files named `Cargo.toml`, using Deep scope with unlimited depth, default folder exclusions, and Everything disabled. Nine separate processes each started with an empty Sable filename index while the Windows filesystem cache stayed intact.

| Query across 9 fresh processes | Median |
| --- | ---: |
| First full scan, no matches | **22.979 ms** |
| Different missing name, cached index | **0.031 ms** |
| Cached search for `Cargo.toml`, first result | **0.307 ms** |
| Same query, first ten results | **2.713 ms** |
| Same query, all 32 results | **8.228 ms** |

First full scans ranged from 22.018 to 32.674 ms (22.018–24.108 ms across the 8 warm runs). Every run returned all 32 expected hits. Cached matches still check filesystem metadata before display. Scanning large drives with cold OS caches takes longer; Sable streams results progressively as the search worker runs.

### Apps, commands, surfaces and voice

| Timed workload | Samples | Median | 95th percentile |
| --- | ---: | ---: | ---: |
| Tier-0 local catalog ranking (462 items) | 500 | **0.0051 ms** | **0.0080 ms** |
| Tier-0 synthetic catalog ranking (10,000 items) | 500 | **0.0992 ms** | **0.2326 ms** |
| Warm Search open (posted hotkey to handler return) | 50 | **0.448 ms** | **0.624 ms** |
| Dock update and draw (1.0× scale) | 60 | **1.21 ms** | **1.40 ms** |
| Notch update and draw (1.0× scale, 0 blank morph frames) | 60 | **1.38 ms** | **1.81 ms** |
| Direct2D 15-icon draw (cached vs. uncached) | 200 | **0.143 ms** (vs. 0.396 ms) | **0.160 ms** (vs. 0.447 ms) |
| Direct2D Search 10 highlighted labels + caret | 200 | **0.275 ms** | **0.310 ms** |
| Dock 12-app full hover wave (1180×202) | 200 | **1.589 ms** | **1.859 ms** |
| Voice 1024-pt FFT + Hann + 28 log bands | 5,000 | **8.63 µs/frame** | — |
| Voice local dictation cleanup (237 built-in rules) | 1,000 | **16.90 µs/call** | — |

Active workloads — local Whisper models, cloud or local LLM requests, screen recording, live preview thumbnails, open Settings, large file scans, and glass backdrop compositing — add CPU, RAM, and GPU activity while in use.

## Reproduce these measurements

Run on Windows 11 x64 in a clean local checkout outside drive D (see [CONTRIBUTING.md](../CONTRIBUTING.md)):

```powershell
# 1. Build embedded UI and release binaries
npm --prefix ui ci
npm --prefix ui run build
cargo build --locked --release -p sable
cargo build --locked --release -p platform-win --example search_latency

# 2. Native file search (32,768 files, 9 fresh processes)
$ErrorActionPreference = 'Stop'
$root = (New-Item -ItemType Directory -Path 'proof/sable-benchmark' -Force).FullName
foreach ($a in 1..32) {
    foreach ($b in 1..16) {
        foreach ($c in 1..4) {
            $leaf = [IO.Directory]::CreateDirectory("$root/group-$a/project-$b/src-$c").FullName
            foreach ($n in 1..16) {
                $name = if ($n -eq 1 -and $b -eq 1 -and $c -eq 1) { 'Cargo.toml' } else { "module-$n.rs" }
                [IO.File]::WriteAllText("$leaf/$name", '')
            }
        }
    }
}
foreach ($iteration in 1..9) {
    & '.\target\release\examples\search_latency.exe' $root
    if ($LASTEXITCODE -ne 0) { throw 'benchmark failed' }
}

# 3. Desktop idle, WebView2 teardown, Tier-0 search and surface animation proof
#    (keep generated reports and proof screenshots private)
$run = Start-Process -FilePath .\target\release\sable.exe -ArgumentList '--phase1-proof','proof-phase1/release' -PassThru -Wait
if ($run.ExitCode) { throw 'A desktop check failed. Inspect proof-phase1/release/phase1-report.json.' }
$report = Get-Content -Raw proof-phase1/release/phase1-report.json | ConvertFrom-Json
$report.ImmediateGpuRelease
$report.tier0_real
$report.warm_posted_hotkey
$report.animations

# 4. Dual-display 144 Hz ambient agent CPU & crate hot-path benchmarks
cargo test --release --locked -p sable --bin sable -- --ignored --nocapture bench_ambient_cpu
cargo test --release --locked -p render --test perf_bench -- --ignored --nocapture
cargo test --release --locked -p dock --test perf_bench -- --ignored --nocapture
cargo test --release --locked -p voice --test perf_bench -- --ignored --nocapture

# 5. A desktop with agents at work, and one that plays music. For figures to
#    compare, run the older and the newer version in turn. The table above
#    comes from debug builds: leave out --release to repeat it.
cargo test --locked -p sable --bin sable -- --ignored --nocapture bench_working_desktop
cargo test --locked -p sable --bin sable -- --ignored --nocapture bench_playing_music

# 6. What each part of Sable holds in memory. Copy the test program that
#    cargo names into an empty folder beside a file called sable.portable.
cargo test --locked -p sable --bin sable --no-run
.\sable-test.exe --ignored --nocapture bench_memory

# 7. Opening, moving and typing, Search in the shell's own loop, and the
#    instruments and widgets.
foreach ($bench in 'bench_moves', 'bench_open_search', 'bench_dock_instruments', 'a_minute_of_six_widgets') {
    cargo test --release --locked -p sable --bin sable -- --ignored --nocapture $bench
}
```

[File search benchmark](../crates/platform-win/examples/search_latency.rs) · [Desktop checks](../crates/host/src/proof/phase1.rs) · [Ambient CPU benchmark](../crates/host/src/side/bench.rs) · [Working desktop and memory](../crates/host/src/working_desktop.rs) · [Idle measurement](../crates/host/src/proof.rs) · [Settings teardown](../crates/host/src/proof/phase1/motion.rs)
