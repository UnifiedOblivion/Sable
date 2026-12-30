# Performance (v0.9.1)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="media/benchmarks-light.svg" />
  <img src="media/benchmarks.svg" width="100%" alt="Chart showing v0.9.1 live process readings and separate 12-app Dock draw times, including Dither with Pure Obsidian at a 0.990 ms median draw time." />
</picture>

## Live desktop session

Sable v0.9.1 ran on Windows 11 Pro x64 build 26300 with an AMD Ryzen 7 5800X (16 logical processors) and two 2560×1440 displays.

During one normal desktop session with T3 Code open, sampling began after a 2-minute warmup and recorded [five consecutive 30-second samples](perf/benchmarks.json) for the same main `sable.exe` process and all of its threads.

| Metric | Median | Range |
| --- | ---: | ---: |
| CPU time (ms/s) | **5.72** | 3.12–7.80 |
| Working set (MiB) | **36.4** | 36.0–36.6 |
| Private memory (MiB) | **36.5** | 36.1–37.7 |
| Process reads (MB/s) | **0.67** | 0.42–0.84 |

<details>
<summary>Same main <code>sable.exe</code> process after 8 min 23 s · 5 × 30 s</summary>

| Metric | Median | Range |
| --- | ---: | ---: |
| CPU time (ms/s) | **5.72** | 3.12–7.80 |
| Working set (MiB) | **42.0** | 41.1–42.1 |
| Private memory (MiB) | **41.3** | 37.8–42.1 |
| Process reads (MB/s) | **0.67** | 0.42–0.92 |

</details>

CPU time counts kernel and user time per second (10 ms/s equals 1% of one logical processor). Working set and private memory are averaged from 30 once-a-second samples per interval.

Process read bytes per second include cache, device, and network reads and do not measure disk throughput. These figures reflect one PC, and results vary with workload and settings.

## Headless Rust release benchmarks

The [Dock](../crates/dock/tests/perf_bench.rs) and [render](../crates/render/tests/perf_bench.rs) benchmarks timed drawing only, excluding display presentation and input delay. Each 12-app Dock combination ran 10 warmup draws and 200 measured frames.

| Benchmark | Median (ms) | 95th percentile (ms) |
| --- | ---: | ---: |
| 12-app Dock, Dither, Pure Obsidian | 0.990 | 1.154 |
| 12-app Dock, Dither, Liquid Glass | 1.806 | 2.006 |
| 12-app Dock, Sable, Pure Obsidian | 1.129 | 1.200 |
| 12-app Dock, Sable, Liquid Glass | 1.880 | 2.122 |
| 15 icons, cached | 0.118 | 0.135 |
| 15 icons, uncached | 0.403 | 0.459 |
| Search, 10 labels and caret | 0.262 | 0.317 |

[Voice bands analysis](../crates/voice/tests/perf_bench.rs) · **8.59 µs** per frame (mean)

## Reproduction

1. Install [Sable v0.9.1](https://github.com/UnifiedOblivion/Sable/releases/tag/v0.9.1) on Windows 11 x64, run it normally for 2 minutes, then [sample the main `sable.exe` process](perf/sample.ps1) across five consecutive 30-second intervals.

   ```powershell
   $shell = Get-CimInstance Win32_Process -Filter "Name='sable.exe'" |
       Where-Object { $_.CommandLine -notmatch '\s--' }
   .\docs\perf\sample.ps1 -ProcessId $shell.ProcessId
   ```

2. Run the v0.9.1 headless Rust release benchmarks from [a clean local checkout](../CONTRIBUTING.md).

   ```powershell
   $env:CARGO_BUILD_JOBS = '4'
   $env:CARGO_PROFILE_DEV_DEBUG = '0'
   $env:CARGO_PROFILE_TEST_DEBUG = '0'
   cargo test --release --locked -p dock -p render -p voice --test perf_bench -- --ignored --nocapture --test-threads=1
   ```

---

The historical v0.8.0 measurements used different workloads and CPU measurement methods.

<details>
<summary>Historical v0.8.0 performance report</summary>

Everything here was measured with release builds (`opt-level = "s"`, LTO, stripped) on one PC with Windows 11 Pro (build 26300) and an AMD Ryzen 7 5800X with 8 cores and 16 logical processors. Results depend on your PC, your displays, the material you choose and what your apps and agents do.

Processor time is given in milliseconds a second: 10 ms a second is one hundredth of one logical processor. All threads of Sable are counted, on the real desktop by processor cycles. The Windows compositor, coding agents and speech models are not.

## On a real desktop

The same desktop with v0.8.0 and v0.7.0 by turns, four times each: two 2560×1440 displays at 144 Hz, Dark Liquid Glass, Dither, Balanced motion, a Dock and a Notch on both displays, the Side Notch, and coding agents at work in T3 Code. Each figure is the middle of four samples of 20 to 22 seconds, taken 12 seconds after the start. Other work kept the processor busy all the time.

| | v0.7.0 | v0.8.0 | Change |
| --- | ---: | ---: | ---: |
| Processor time a second, agents at work | 53 ms | **11 ms** | **-79%** |
| … lowest and highest sample | 29 to 99 ms | 11 to 16 ms | |
| … of which the main thread | 23 ms | 6 ms | -72% |
| … reading T3 Code | 27 ms | 4 ms | -84% |
| Read from disk or cache a second | 12.2 MB | **0.7 MB** | **-94%** |
| Memory in use (working set) | 91 MiB | **28 MiB** | **-69%** |
| Memory of its own (private) | 47 MiB | **33 MiB** | **-30%** |
| From start to a Dock with its apps | 1.2 s | 1.2 s | none |

Memory grows with use. After nine hours, v0.7.0 used 83 to 90 MiB of private memory on this desktop. v0.8.0 has not been measured for that long yet.

## In a test of the whole shell

The test runs the shell's own loop with real windows, glass and presents on two simulated 144 Hz displays, with the look above. For agents it reads an invented T3 Code profile of 2,700 threads that changes twice a second. It can be repeated on any PC, and other work on the PC moves it less than a real desktop.

| Processor time a second | v0.8.0 |
| --- | ---: |
| At rest, nothing moving | **0.03 ms** |
| Five agents at work | **13.3 ms** |
| Music in both Notches, Balanced motion | **7.8 ms** |
| Music in both Notches, Full motion | **13.6 ms** |
| Six widgets in both Docks while a track plays | **7.8 ms** |
| Six widgets on the desktop | **1.2 ms** |
| Search open, nobody typing | **54 ms** |

**Compared with v0.7.0**, with debug builds of both, run in turn, the mean of two runs of 24 seconds. A debug build is slower than what you download, so read the change and not the figures:

| Processor time a second, five agents at work | v0.7.0 | v0.8.0 | Change |
| --- | ---: | ---: | ---: |
| All of Sable | 119.1 ms | 16.5 ms | **-86%** |
| … the main thread | 72.2 ms | 10.2 ms | -86% |
| … reading T3 Code | 29.6 ms | 5.8 ms | -80% |
| … drawing | 17.2 ms | 0.4 ms | -97% |
| The loop wakes | 141 times | 15 times | -89% |

What changed:

1. **Agent records are read when they change.** Every report from an agent made the main thread open all of its record files. With 109 files that took 44 to 57 ms each time, and now takes about 1 ms.
2. **T3 Code’s database is read through its own indexes** instead of table by table. Sable still opens it read-only for each check, keeps no open transaction, and closes the file right away.
3. **An agent's next step draws only what shows it.** A resting Notch or a Dock is drawn again when its marks change.
4. **All lights step together**, 15 times a second with Balanced motion and about 30 with Full.
5. **Lights pause when nobody can see them:** the display is off, the PC is locked, a full-screen app covers them or another account has the screen. They also pause with energy saver on or over Remote Desktop. New alerts still appear.
6. **A fast mouse wakes the shell at most 165 times a second** and no longer up to 1,000 times.

While agents work, T3 Code writes to its database all the time, so Sable looks every 1.2 seconds (every 3 seconds when nothing runs). One read takes 7 to 8 ms.

## Opening, moving and typing

What each movement costs in processor time, from its first frame to its last. This is not time anybody waits: the software renderer of Windows spreads it over the cores. Both columns are builds made on the way to v0.8.0, before and after its last round of work, each figure the middle of three runs or more.

| Processor time | Before | v0.8.0 | Change |
| --- | ---: | ---: | ---: |
| Search opens | 738 ms | **492 ms** | -33% |
| Search takes seven letters | 1,661 ms | **325 ms** | -80% |
| Search shuts | 545 ms | **383 ms** | -30% |
| A wave along a Dock of 12 apps | 1,324 ms | **1,090 ms** | -18% |
| An app is dragged over seven places | 1,119 ms | **989 ms** | -12% |
| The Notch opens | 417 ms | **388 ms** | -7% |
| The Notch shuts | 208 ms | 208 ms | none |
| The Side Notch opens, shuts | 204, 85 ms | 213, 84 ms | none |
| Six widgets on the desktop, a minute | 313 ms | **70 ms** | -78% |

What changed:

1. **Each panel and bar is drawn straight into the image Windows displays.** It was previously drawn into one bitmap and copied to a second.
2. **The glass backdrop under Search, cards, menus and widgets is reused** while items on top of it move. It blends about twenty light layers across the glass, making it the costliest part of a frame.
3. **Each light is calculated only as far as it reaches.**
4. **Search, menus and the Side Notch draw once per frame.**
5. **The caret blinks alone.** Nothing else in Search redraws for it.
6. **The Settings UI is compressed inside the executable** and unpacked when Settings opens.

## Memory

| What the shell holds in the test | v0.8.0 |
| --- | ---: |
| Private memory after the first layout | **20.7 MiB** |
| … with apps, icons and Search loaded and Search open | **41.0 MiB** |
| … after Search has closed and the shell has tidied up | **37.5 MiB** |
| Working set after the same | **9.7 MiB** |

The test has no agents, no Settings and no open files. The table of the real desktop above shows what to expect in use. Settings and the Annotation Editor start WebView2 when they open. All of its processes end when they close.

## Size

| Download | Bytes | Size |
| --- | ---: | ---: |
| `sable.exe` | 10,557,952 | 10.07 MiB |
| `Sable-Setup-x64.exe` | 6,990,339 | 6.67 MiB |
| `Sable-portable-x64.zip` | 6,306,400 | 6.01 MiB |

v0.7.0 was 10,374,656 bytes. 55 recorded sounds in five palettes take 2.76 MiB of it.

## Parts, one at a time

| | Middle | 95th percentile |
| --- | ---: | ---: |
| A frame of a Dock of 12 apps under the pointer, Sable, opaque | 1.16 ms | 1.24 ms |
| … on glass | 1.88 ms | 2.44 ms |
| … Dither, opaque | 1.01 ms | 1.25 ms |
| … Dither, on glass | 1.83 ms | 1.96 ms |
| 15 app icons, kept from an earlier frame | 0.12 ms | 0.14 ms |
| 15 app icons, drawn for the first time | 0.39 ms | 0.48 ms |
| Ten results in Search with their marked letters | 0.26 ms | 0.30 ms |
| The bands of the voice wave, a frame | 0.011 ms | |
| Cleaning up a dictation on this PC | 0.020 ms | |

The Dock, the Notch and the Side Notch make no Rust heap allocations while drawing a frame they have drawn before. Automated tests verify this.

**File search** was last measured on a quiet PC with v0.5.0: a first scan of 32,768 files in 2,592 folders took 23 ms, and a cached name took 0.3 ms to the first result. v0.7.0 and v0.8.0, run in turn, take the same time for that tree. In four folders of 8,192 files each, v0.8.0 takes 28% less time. Large drives that Windows has not read yet take longer, and results appear as they are found.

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

# 8. The window of Sable Files, promise beside result, in about a minute. It
#    stands on a desktop nobody sees, over folders it makes and removes.
cargo test --release --locked -p sable --bin sable -- --ignored --nocapture lab_of_the_window
```

[File search benchmark](../crates/platform-win/examples/search_latency.rs) · [Desktop checks](../crates/host/src/proof/phase1.rs) · [Ambient CPU benchmark](../crates/host/src/side/bench.rs) · [Working desktop and memory](../crates/host/src/working_desktop.rs) · [Idle measurement](../crates/host/src/proof.rs) · [Settings teardown](../crates/host/src/proof/phase1/motion.rs)

</details>
