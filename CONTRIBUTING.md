# Contributing to Sable

Sable is a native Rust desktop shell for Windows 11 built directly on Win32, Direct2D, DirectComposition, Windows Graphics Capture, Media Foundation, and WASAPI. Every pull request keeps the idle footprint low, avoids adding heavy runtime dependencies, and passes the workspace checks below.

## Prerequisites

- **OS:** Windows 11 (x64, Windows 11 SDK installed with MSVC build tools)
- **Rust:** Stable toolchain (`rustfmt` and `clippy` components installed)
- **Node.js:** Node 22 and `npm` (for the on-demand Svelte 5 Settings and Annotation Editor bundles in `ui/`)

Use a checkout and temporary folder on a local drive other than D. Sable excludes that volume in tests and in the application.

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
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked --workspace -- --test-threads=1
   cargo test --locked -p sable --bin sable -- --ignored --exact updates::tests::running_binary_can_be_replaced
   cargo build --locked --release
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

`.\scripts\make-media.ps1 -Out docs\media` makes every picture and film of the README again, with Node.js and an FFmpeg that has libwebp and libx264.
The shell's own code draws them from made-up data in [`crates/host/src/scenes`](crates/host/src/scenes), without a window or a network.
Add `-Only hero,dock` for some of them. `settings.webp` is filmed only with `-Harness`, which names a folder outside the repository.

## Releases

1. Bump the workspace version in `Cargo.toml` and refresh `Cargo.lock`. Run the checks above and follow the [benchmark procedure](docs/performance.md).
2. Tag the verified commit with its matching stable version, for example `v0.2.0`. The Windows workflow checks the version and prepares a build artifact.
3. In PowerShell 7.2 or newer, run `./scripts/package-portable.ps1` against the clean release build. It creates `target/release/Sable-portable-x64.zip` and verifies all four entries. Use a clean output directory for a new package.
4. Run `./scripts/package-installer.ps1` against the same build. It needs [Inno Setup 6](https://jrsoftware.org/isinfo.php), creates `target/release/Sable-Setup-x64.exe` and checks its version. Install it once, start Sable from the Start menu, then remove it from Installed apps.
5. Attach the tested `sable.exe`, `Sable-portable-x64.zip` and `Sable-Setup-x64.exe` directly to the release. Keep the name `sable.exe`: the in-app updater downloads the asset with that exact name. Compare the sizes and SHA-256 digests on GitHub with the local files before publishing.
6. Check the stable release after publication with `cargo test --locked -p sable --bin sable -- --ignored --exact updates::tests::verify_published_release --nocapture`. This downloads and verifies the file without executing it.

## Engineering standards

- **Keep dependencies tight:** Avoid adding new third-party Rust crates when Win32 / WinRT APIs through `windows` or small pure-Rust modules solve the problem cleanly.
- **Zero idle polling and zero leaks:** Audio sessions, Direct3D devices, WebView2 child processes, and capture workers must tear down cleanly when idle.
- **No secrets or local paths:** Never commit API keys, Credential Manager exports, proof output folders, or user-specific filesystem paths.
- **Focused pull requests:** Include a short summary of the behavior change, the checks you ran, and before/after visuals for rendering or UI changes.
