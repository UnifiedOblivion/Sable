# Sable

Sable is a unified native Rust desktop shell (`sable.exe`) for Windows 11 that replaces separate launcher, dock, capture/OCR/recording, and voice assistant utilities with one lightweight process (`~23 MiB` settled idle RAM, `0.0%` idle CPU).

- **Multi-Monitor Dock & Top Notch:** Independent per-display surfaces sharing one decoded icon cache, per-display fullscreen hiding, live DWM window hover previews, Recycle Bin drag-to-delete, zero-polling widgets, and a unified 4×2 File Shelf with drag-in and native OLE drag-out.
- **Instant Command Bar:** Zero-allocation Tier 0 search across installed apps, MSIX/Steam/Epic titles, 220+ Windows Settings pages, scoped files, hardware quick controls, math, and saved Shelf/Voice artifacts.
- **Capture, OCR, Recording & Annotation:** Dual-monitor `Windows.Graphics.Capture` freeze-frame overlay (immediate Direct3D device release on close), `Windows.Media.Ocr`, lightweight floating pins, out-of-process H.264 MP4 recording (`--record-host`), and an on-demand Svelte 5 Annotation Editor (`--editor-host`).
- **Voice & Assistant:** Event-driven WASAPI 16 kHz capture, pure-Rust 1024-point 28-band FFT driving Notch visualizers, OpenRouter STT & web-grounded Ask, Windows speech synthesis, live Direct2D dictation strip with 5 cleanup styles, focus-verified gated paste, and Windows Credential Manager secret storage.
