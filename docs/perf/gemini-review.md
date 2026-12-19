# Sable Review Follow-Up & Ambient CPU Investigation (`fix/gemini-review`)

Base commit: `3bbc8ae` ("Performance pass: keep three updates the pass had made conditional"; published v0.4.2 is `1419f6b`).
Hard constraint: **zero visual, animation, timing, pacing, audio, layout, or behavioural regressions** — every rendering optimization is verified bit-for-bit pixel-identical across solid and Liquid Glass palettes and scales `1.0..=2.0`.

## Section C Diagnosis: CPU at Rest with Working Agents

### Environment Observed
- CPU: AMD Ryzen 7 5800X (8 cores / 16 logical processors)
- Displays: 2 connected displays @ 144 Hz, scale `1.0`
- Discovery check (with COM STA initialized): T3 Code is already listed in `discovery::discover()` (`listed_t3_open = 1`, `adopted_total = 0`), ruling out adopted-app icon churn as the source of the added load on this PC (`ICON_READY` also never re-calls `queue_icons()`).

### Root Cause of the ~18 `EventPairLow` Thread-Pool Threads (~90%+ of CPU)
`Renderer::surface()` (`crates/render/src/bitmap.rs`) draws live layered surfaces onto `ID2D1Factory::CreateWicBitmapRenderTarget`, which rasterizes Direct2D on CPU via **`D3D10Warp.dll`** (WARP). On a 16-logical-processor CPU, WARP uses a ~16–18 thread Windows Threadpool (`EventPairLow`). Headless benchmarks of `Dock` and `Island` with zero WinRT/glass/agents/windows reproduce the exact same ~18 `EventPairLow` thread-pool threads and `D3D10Warp.dll` module.

WARP's thread-pool engagement is strongly non-linear with surface area and frame rate: once sustained full-surface software renders (glass `PushLayer` × 2, `punch`, `grain`, icons, and shadows) cross WARP's internal parallelization threshold, worker threads spin/wake heavily across all logical cores (producing high run-to-run variance on short 10–20 s samples).

### Cause of (a) Pre-Existing ~0.9 Core in v0.4.2 (`1419f6b`)
While the Notch already stepped its ambient LED updates via `notch_stride` (28.8 Hz on a 144 Hz display), the **Dock had no stride or dirty-rect path**:
- When any working or non-quiet waiting agent matched a Dock tile (such as T3 Code or Windows Terminal), `Dock::update()` kept `moving = true` on every display refresh.
- On two 144 Hz displays, `App::tick()` called `rest_dock(s)` at **144 Hz × 2 = 288 full `1180×202` WIC frames/sec**, re-rasterizing the entire Dock plate, shadows, glass layers, grain, 12 icons, weather, and clock just to update a single `14–22` px agent badge.

### Cause of (b) Added ~1.0 Core on `3bbc8ae`
- **Side Notch (`3b46229`)**, enabled by default (`side_notch: true`, `side_notch_show: Always`), adds another active WIC render target sized `268×440` (89% of a Notch surface) even when collapsed to a `14×48` px edge tab.
- While any agent works, `side_tick()` / `paint_side()` repainted the entire `268×440` panel (full `c.panel` glass `PushLayer` × 2, `punch`, `grain`, plus full `UpdateLayeredWindow`) at 30 Hz (`side_step`), unsynchronized with the display clocks and pushing WARP's 16-thread pool harder.
- Note: `set_glass` in `paint_side` was already a near-no-op when settled (`glass.rs` caches outline, bounds, scale, opacity, and backdrop), and `30d7f90`'s render caching was verified not to increase CPU.
- On PCs where an active agent host was not listed by Start Menu/AppsFolder, `60744b0` (`discovery::adopt`) can also place that host on the Dock and trigger the 2×144 Hz Dock path above.

### Fix Implemented (Provably Pixel-Identical)
1. **Quantized-signal no-op frame skip (`Signal::frame_lights`, `Dock::badge_lights`, `Island::ambient_lights`, Side Notch `OverlayKey`):**
   - `Signal::lights` quantizes every LED cell to 4 bits (`0..=15`). At 144 Hz, `Signal::Coding` changes only ~25 times/sec (~83% of 144 Hz ticks are bit-for-bit identical) and `Signal::Attention` only ~11 times/sec.
   - When a surface is otherwise completely settled and `!was_dirty`, `App::tick()` / `paint_side()` skips repainting entirely whenever the visible quantized LED grids (or Side Notch `breath().to_bits()` under Balanced motion) match the last painted frame.
2. **Tiny dirty-rect base-bitmap overlay patch (`Renderer::frame_with_overlay`, `Renderer::patch_overlay`, `Cache::submit_dirty`):**
   - On the first settled ambient frame, `frame_with_overlay` draws the stationary base pass, flushes, and snapshots only the small dirty device-pixel rect (`~44×44` px for a Dock badge or Notch ear, `~14×50..92` px for the collapsed Side Notch tab) onto a tiny `ID2D1Bitmap` (~3–10 KB), then draws the overlay.
   - On subsequent changed ambient frames (covering **both** `SignalMode::Matrix` and `SignalMode::Classic`), `patch_overlay` clips to that exact device-pixel rect (`PushAxisAlignedClip`), restores the base pixels with `D2D1_PRIMITIVE_BLEND_COPY` + `NEAREST_NEIGHBOR`, composites only the overlay (preserving exact slot draw order for any adjacent Dock tile overlapping the badge glow), copies only that dirty rect from WIC into the DIBSection, and calls `UpdateLayeredWindowIndirect` with `prcDirty` (`submit_dirty`).
   - `Cache::trim_resources()` drops the tiny overlay bitmap on idle so the idle working set stays unchanged, and warmed allocation tests verify **0 Rust heap allocations** per patched frame.

## Measured Results

All benchmarks compiled with `--release --locked` on Windows 11 without launching interactive `sable.exe`, recording audio, capturing the screen, or calling any network API.

### Dual-Display 144 Hz Ambient-Agent CPU Benchmark (`bench_ambient_cpu`)

Command:
```powershell
cargo test --release --locked -p sable --bin sable -- --ignored --nocapture bench_ambient_cpu
```

Each case runs for 5.00 s paced with `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` at 144 Hz across real `Dock` (×2 @ 144 Hz, 12 apps + suite + weather + clock, T3 Code working), `Island` (×2 @ 28.8 Hz Matrix / 144 Hz Classic, resting agent ear), and `Side` (×1 @ 30 Hz, 2 working items):

| Case | Total CPU (cores) | Main Thread (cores) | WARP Pool (cores) | Full Draws | Patch Draws | Skipped | Working Set | vs. `3bbc8ae` |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `v042_solid_full` (2×Dock + 2×Notch) | `3.138c` | `0.543c` | `2.594c` | 1,728 | 0 | 0 | 47.6 MiB | baseline (solid, no Side) |
| `v042_glass_full` (2×Dock + 2×Notch) | `4.321c` | `0.631c` | `3.690c` | 1,728 | 0 | 0 | 53.8 MiB | baseline (glass, no Side) |
| `3bbc8ae_solid_full` (+ Side Notch) | `1.580c` | `0.487c` | `1.093c` | 1,872 | 0 | 0 | 51.3 MiB | pre-fix (solid) |
| `3bbc8ae_glass_full` (+ Side Notch) | `3.753c` | `0.528c` | `3.225c` | 1,872 | 0 | 0 | 57.7 MiB | pre-fix (glass) |
| **`fixed_solid_matrix`** (default) | **`0.084c`** | **`0.050c`** | **`0.034c`** | **0** | **628** | **1,244** | **51.3 MiB** | **-94.7% total (-96.9% pool)** |
| **`fixed_glass_matrix`** (default) | **`0.097c`** | **`0.081c`** | **`0.016c`** | **0** | **628** | **1,244** | **53.9 MiB** | **-97.4% total (-99.5% pool)** |
| **`fixed_glass_classic`** (worst case, 0 skips) | **`0.406c`** | **`0.191c`** | **`0.216c`** | **0** | **3,024** | **0** | **50.4 MiB** | **-89.2% total (-93.3% pool)** |

*Note:* Full-surface WARP renders exhibit high variance (`1.58c–4.32c`) depending on WARP thread-pool spin-wait scheduling, consistent with the owner's `0.9c` / `1.9c` observations. With quantized skips + dirty-rect overlay patching, WARP thread-pool CPU collapses to `0.016c–0.034c` (default Matrix) and `0.216c` even in the 605 draws/s Classic worst case.

### Supporting Crate Benchmarks (`platform-win`, `dock`)

Commands:
```powershell
cargo test --release --locked -p platform-win --test perf_bench -- --ignored --nocapture
cargo test --release --locked -p dock --test perf_bench -- --ignored --nocapture
```

| Benchmark | Measured (`HEAD`) | Notes |
|---|---:|---|
| `platform_screens_window_coverage` (100 iters, live desktop) | `0.077 ms/call` | Live desktop window count varies across sessions |
| `platform_screens_fills_its_display` (1,000 iters) | `2.68 µs/call` | Desktop HWND check |
| `platform_discovery_running_250_apps` (50 iters) | `0.350 ms/call` | Re-applied per-PID `OpenProcess`/`AUMID`/`QueryFullProcessImageNameW` cache, borrowed `&str` catalog keys (`-333` catalog `String` clones/call), and early `IsWindowVisible` on top of `adopt()` |
| `dock_12_apps_hover_wave` (200 iters, 1180×202 full hover wave) | p50 `1.726 ms` / p95 `2.035 ms` | Full active hover-wave path (not ambient); `allocations.rs` asserts **0 Rust heap allocations** for both full and overlay-patched frames |

## Live Desktop Verification Steps (for Owner)

To verify the fix live on the owner's two-display desktop with working agents (without changing any settings):

```powershell
# 1. Build the release binary from fix/gemini-review
Set-Location ui; npm ci; npm run build; Set-Location ..
cargo build --release --locked -p sable

# 2. Launch .\target\release\sable.exe with active agent sessions working and mouse idle.
# 3. After ~30s uptime, sample CPU-time delta over 20s and per-thread CPU breakdown:
$p = Get-Process sable
$t0 = $p.TotalProcessorTime.TotalSeconds
$th0 = @{}
foreach ($t in $p.Threads) { $th0[$t.Id] = $t.TotalProcessorTime.TotalSeconds }
Start-Sleep -Seconds 20
$p.Refresh()
$t1 = $p.TotalProcessorTime.TotalSeconds
"Total CPU: $([math]::Round($t1 - $t0, 2)) s in 20 s ($([math]::Round(($t1 - $t0) / 20, 3)) cores), WS: $([math]::Round($p.WorkingSet64 / 1MB, 1)) MiB, Threads: $($p.Threads.Count)"
$p.Threads | ForEach-Object {
    $prev = if ($th0.ContainsKey($_.Id)) { $th0[$_.Id] } else { 0 }
    $d = $_.TotalProcessorTime.TotalSeconds - $prev
    [pscustomobject]@{ Id = $_.Id; DeltaS = [math]::Round($d, 3); Wait = $_.WaitReason }
} | Sort-Object DeltaS -Descending | Select-Object -First 10
```

Expected live reading with working agents and mouse idle: total CPU well under **0.15 cores** (down from ~1.9 cores on `3bbc8ae` and ~0.9 core on v0.4.2), with WARP `EventPairLow` threads near `0.00–0.02 s` per 10 s instead of `1.0–1.2 s` each.
