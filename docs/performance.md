# Performance of Sable v0.3.0

We measured the Windows x64 executable extracted from the portable ZIP on one Windows 11 Pro PC (build 26300, AMD Ryzen 7 5800X, 8 cores and 16 logical processors). Rust 1.100.0 compiled the locked workspace with its release profile. The reported file and desktop tests ran separately. The measurements below describe this PC and these workloads. Other hardware, apps, display scales and search folders can change the results.

The tables were not measured again for v0.4.0, v0.4.1 or v0.4.2. The v0.4.2 executable is 9,347,072 bytes (8.91 MiB); its five recorded sound palettes account for 2,897,728 of them. The two paragraphs on agent monitoring and the Notch at the end of the next section describe v0.4.0 and were measured on it.

## At rest

| Measured during the desktop test | Result |
| --- | ---: |
| Windows executable | 6,055,936 bytes (5.78 MiB) |
| Working set after Settings closed, before idle cleanup | 16.3 MiB |
| Working set after settling | 32.5 MiB |
| Private committed memory after settling | 67.6 MiB |
| CPU time during the 20-second sample | No CPU ticks recorded |
| Sable process tree after settling | 1 process |
| WebView2 processes with Settings open → closed | 5 → 0 |

The desktop suite passed all 24 checks. It counts Sable and its descendants separately from other running copies. After the first initialization visit, the test opened Settings nine more times and checked that browser processes exited. The final sample showed no increase in GDI or USER objects relative to the warmed baseline.

Windows counts shared and private pages resident in RAM in the working set. Private committed memory measures the process's private allocation, including pages that Windows can keep outside physical RAM. You can compare these with **Working set** and **Commit size** in the Details tab of Task Manager.

After closing Settings, Sable releases previews, temporary artwork and device data. When the desktop is quiet and the working set exceeds 45 MiB, it also asks Windows to release cold pages. The test finishes pending animations, applies this idle policy, redraws the Dock and allows workers to settle before sampling. It measures process CPU time over 20 seconds. Windows accounts for that time in ticks, so a reading of zero means no measurable CPU time in the interval. The desktop can wake for input, clock changes and background activity.

The idle run used the default opaque Dock with Settings closed. It excludes live agent monitoring. When enabled, the T3 Code observer checks the local v2 database on a separate thread every 1.2 seconds with sessions present, or every three seconds with none. Each check first reads the head of the database's write-ahead index and the size and time of its files, which takes about 1 ms. It opens the database, 10 to 43 ms on the test PC, only when one of them has changed, or after five seconds with sessions on show and fifteen with none. It asks the desktop to redraw only when the observed data changes.

The Notch paints on its display's own frames, and never faster than 165 a second. While an agent works and nothing else in the Notch moves, its status lights step once in every few display frames, the whole number nearest 30 steps a second: 28.8 on a 144 Hz display. One such frame took a median of 2.6 ms on the test PC, so a working agent costs about 75 ms of drawing a second where it cost about 430. A drawn mark in the classic style turns smoothly and keeps every frame. Active file indexing, speech models, recording, Settings, previews and glass can all increase resource use.

## Search

### Native file search

We generated **32,768 files in 2,592 subfolders**, with 32 files named `Cargo.toml`. We used Deep with unlimited depth, the default folder exclusions and Everything turned off. Each of nine processes started with an empty Sable index. The Windows filesystem cache stayed in place. This measures the native search worker on a small local tree with short filenames and empty files. It skips file contents, rendering and hotkey handling.

| Query in each process | Median of nine runs |
| --- | ---: |
| First full scan, no matches | 21.920 ms |
| Different missing name, cached index | 0.030 ms |
| Cached search for Cargo.toml, first result | 0.298 ms |
| Same query, first ten results | 2.467 ms |
| Same query, all 32 results | 8.633 ms |

The first full scan took 20.775–23.624 ms. Every run returned all 32 expected hits. Cached matches still require file checks to return current metadata. Deep searches on a large drive can take much longer. Sable streams results while the search indicator is active.

### Apps, commands and motion

| Timed work | Samples | Median | 95th percentile |
| --- | ---: | ---: | ---: |
| Rank the local catalog (460 items) | 500 | 0.0055 ms | 0.0109 ms |
| Rank a synthetic catalog (10,000 items) | 500 | 0.10 ms | 0.25 ms |
| Warm Search open, posted hotkey to open handler return | 50 | 0.51 ms | 0.65 ms |
| Dock update and draw | 60 | 1.41 ms | 1.91 ms |
| Notch update and draw | 60 | 1.47 ms | 2.02 ms |

The ranking test mixes short terms, exact names and prefixes. Its timer stops after choosing the top result. It excludes disk search and drawing. The hotkey test uses a Windows thread message. The animation test advances each frame by 1/60 second and measures the work done by the app. These measurements exclude physical keyboard latency and the time it takes a monitor to display the result.

## Reproduce the measurements

Start in a fresh checkout on Windows 11 x64. See [build requirements](../CONTRIBUTING.md). Use an ordinary local folder outside any excluded directory, including `target`. The generated files stay in the new `proof/sable-benchmark` directory.

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo build --locked --release -p sable
cargo build --locked --release -p platform-win --example search_latency

$ErrorActionPreference = 'Stop'
$root = (New-Item -ItemType Directory -Path 'proof/sable-benchmark').FullName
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

$root=(Resolve-Path 'proof/sable-benchmark').Path
foreach ($iteration in 1..9) {
    & '.\target\release\examples\search_latency.exe' $root
    if($LASTEXITCODE -ne 0){throw 'benchmark failed'}
}
```

For the desktop run we used the same binary available as the direct EXE download. To reproduce portable mode, run [the packaging script](../scripts/package-portable.ps1) on a clean build, extract the ZIP and substitute the extracted executable path below. Leave the PC idle while the test opens temporary Sable windows, exercises Settings, checks displays and captures screenshots. The report and images can include local app names, paths, wallpaper and hardware details. Keep those files private.

```powershell
$run = Start-Process -FilePath .\target\release\sable.exe -ArgumentList '--phase1-proof','proof-phase1/release' -PassThru -Wait
if ($run.ExitCode) { throw 'A desktop check failed. Inspect the local report.' }
$report = Get-Content -Raw proof-phase1/release/phase1-report.json | ConvertFrom-Json
$report.ImmediateGpuRelease
$report.tier0_real
$report.warm_posted_hotkey
```

[File search benchmark](../crates/platform-win/examples/search_latency.rs) · [Desktop checks](../crates/host/src/proof/phase1.rs) · [Idle measurement](../crates/host/src/proof.rs) · [Settings teardown](../crates/host/src/proof/phase1/motion.rs)
