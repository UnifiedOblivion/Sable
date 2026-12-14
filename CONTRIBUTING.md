# Contributing to Sable

Sable is a native Rust desktop shell for Windows 11 built directly on Win32, Direct2D, DirectComposition, Windows Graphics Capture, Media Foundation, and WASAPI. Every pull request keeps the idle footprint low, avoids adding heavy runtime dependencies, and passes the workspace checks below.

## Prerequisites

- **OS:** Windows 11 (x64, Windows 11 SDK installed with MSVC build tools)
- **Rust:** Stable toolchain (`rustfmt` and `clippy` components installed)
- **Node.js:** Node 20+ and `npm` (for the on-demand Svelte 5 Settings and Annotation Editor bundles in `ui/`)

## Build and verify

1. Build and type-check the embedded Svelte 5 UI bundle first (`crates/host` embeds `ui/dist/` at compile time):

   ```powershell
   Set-Location ui
   npm ci
   npm run check
   npm run build
   Set-Location ..
   ```

2. Run the Rust formatting, lint, test, and release checks:

   ```powershell
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo build --release
   ```

## Automated proof suites

Sable includes built-in verification binaries that exercise real Win32 surfaces, handle counts, idle memory/CPU budgets, Tier 0 search latency, capture/OCR, voice FFT/WASAPI teardown, and out-of-process recording/editing without modifying your Windows settings:

```powershell
.\target\release\sable.exe --phase0-proof proof
.\target\release\sable.exe --phase1-proof proof-phase1
.\target\release\sable.exe --phase2-proof proof-phase2
```

Deterministic media frames for the avatar and dock can be regenerated without hotkeys or audio sessions:

```powershell
.\target\release\sable.exe --export-avatar-frames target\avatar-frames
.\target\release\sable.exe --export-dock-frames target\dock-frames
```

## Engineering standards

- **Keep dependencies tight:** Avoid adding new third-party Rust crates when Win32 / WinRT APIs through `windows` or small pure-Rust modules solve the problem cleanly.
- **Zero idle polling and zero leaks:** Audio sessions, Direct3D devices, WebView2 child processes, and capture workers must tear down cleanly when idle.
- **No secrets or local paths:** Never commit API keys, Credential Manager exports, proof output folders, or user-specific filesystem paths.
- **Focused pull requests:** Include a short summary of the behavior change, the checks you ran, and before/after visuals for rendering or UI changes.
