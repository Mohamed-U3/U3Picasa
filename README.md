<div align="center">

<img src="assets/logo.png" alt="U3Picasa Logo" width="120" height="120" />

# U3Picasa

**Ultra-fast, cross-platform native Rust photo organizer, smoked-glass Photo Viewer, and non-destructive editor inspired by Google Picasa 3.**

[![Rust 1.85+](https://img.shields.io/badge/Rust-1.85%2B%20(Edition%202024)-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platforms](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20macOS-blue)](#download--install)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Docs: rustdoc](https://img.shields.io/badge/Docs-rustdoc%20%2B%20Guides-6366f1)](#documentation)

*Single ~12 MB native executable • Zero Electron / WebView overhead • Originals on disk are never modified*

[Download Installer](#-download--install) • [Features](#-features) • [Shortcuts](#-keyboard-shortcuts) • [Architecture](#-architecture) • [Build from Source](#-build-from-source) • [Documentation](#-documentation)

</div>

---

## Why U3Picasa?

Google Picasa 3 & Picasa Photo Viewer were famous for being **instantaneous, effortless, and beautiful**. **U3Picasa** brings that experience into the modern era in **100% native Rust**:

- Opens images **instantaneously** via Windows *"Open with"* or drag-and-drop onto a **borderless transparent smoked-glass backdrop** over your desktop.
- Scans and scrolls through **100,000+ photos at 60–144 FPS** using work-stealing `rayon` threads, SQLite WAL + FTS5 instant search, SIMD `fast_image_resize` thumbnail caching, and O(visible) GPU grid virtualization.
- Plays **animated GIFs & animated WebPs** at native frame delays and preserves alpha transparency on PNG/WebP/ICO files.
- Edits photos **100% non-destructively** (just like Picasa 3 — originals on disk are never overwritten) and automatically imports legacy Google Picasa 3 `.picasa.ini` stars, captions, and tags.

---

## ✨ Features

| Pillar | Capabilities |
| :--- | :--- |
| **Smoked-Glass Photo Viewer** | Borderless transparent smoked-glass overlay over your live desktop • Smooth pop-open (`180 ms`) & flash-free zoom-out close (`95 ms`) • Corner-flush Fitts's-Law transparent Exit (`×`) tab • Auto-hiding minimal crystal-glass bottom console (file info + controls + optional filmstrip) • Cursor-anchored spring mouse-wheel zoom + `↑`/`↓` arrow zoom + corner Mini-Navigator • Auto-fading side nav arrows • Live EXIF & RGB Histogram card • Slideshow mode |
| **Animated GIF & Format Support** | Full multi-frame **animated GIF** and **animated WebP** playback with accurate per-frame millisecond timing (`Space` to pause/play) • Full RGBA transparency preservation • **Magic-byte format sniffing** (opens misnamed `.jpg` web downloads cleanly) • Supports `.jpg`, `.jpeg`, `.jfif`, `.jpe`, `.png`, `.webp`, `.gif`, `.bmp`, `.tif`, `.tiff`, `.ico`, `.qoi`, `.tga`, `.pnm` |
| **Ultra-Fast Library & Search** | Work-stealing `rayon` parallel scanner with O(1) incremental `(size, mtime)` skipping & header-only dimension/EXIF inspection • Live debounced filesystem watcher (`notify`) • True **O(visible)** row-virtualized **Grouped Folder View** & **Flat Timeline** • Sub-millisecond **SQLite WAL + FTS5** search across filename, folder, camera, caption, and tags • Sharded SIMD disk thumbnail cache + bounded 640-texture LRU GPU VRAM cache • Read-only legacy `.picasa.ini` importer |
| **Non-Destructive Photo Editor** | Originals are **never overwritten** — lightweight JSON recipes saved in SQLite with Undo/Redo & Compare Original • **Basic Fixes**: *"I'm Feeling Lucky"* Auto Enhance, 90° Rotate, Flip H/V, auto-inscribed Straighten, aspect-ratio Crop presets • **Tuning**: Exposure, Contrast, Fill Light (Shadows), Highlights, Saturation, Temperature, Tint, Sharpen, Vignette • **Effects**: B&W, High-Contrast B&W, Sepia, Warmify, Cool Tone, Invert |
| **Duplicates & Batch Tools** | Parallel **BLAKE3** exact duplicate finder + **64-bit dHash** perceptual near-duplicate clustering with safe OS Recycle Bin / Trash removal • Virtual Albums, Tags, Stars, and Picasa Selection Tray • Tokenized **Batch Rename** with live collision validation • Parallel Rayon **Batch Export** (JPEG/PNG/WebP + resize) |

---

## 📦 Download & Install

Every push to `master` or version tag (`v*`) automatically builds and publishes releases via [`.github/workflows/release.yml`](.github/workflows/release.yml):

1. Go to the repository's **Releases** page on GitHub.
2. Choose the package for your platform:
   - **Windows Installer (Recommended)**: `U3Picasa-Setup-vX.Y.Z-windows-x86_64.exe`
     - Modern Inno Setup wizard (supports per-user install without admin rights or system-wide install).
     - Installs U3Picasa with our custom shutter logo, Start Menu/Desktop shortcuts, and registers **U3Picasa Photo Viewer** in Windows **"Open with"** for all supported image formats.
   - **Windows Portable**: `u3picasa-vX.Y.Z-windows-x86_64.zip` (unzip and run `u3picasa.exe` directly).
   - **Linux (`x86_64`)**: `u3picasa-vX.Y.Z-linux-x86_64.tar.gz`
   - **macOS (Apple Silicon)**: `u3picasa-vX.Y.Z-macos-aarch64.tar.gz`
3. Verify integrity anytime against `SHA256SUMS.txt`.

> **Tip (Windows):** After installing, right-click any photo or `.gif` → **Open with → U3Picasa Photo Viewer** (or set it as your default image viewer) for the instant smoked-glass experience!

---

## ⌨️ Keyboard Shortcuts

| Mode | Shortcut | Action |
| :--- | :--- | :--- |
| **Global** | `Ctrl+O` / `Cmd+O` | Open any image directly in Photo Viewer |
| **Viewer** | `←` / `→` | Previous / Next image in folder |
| **Viewer** | `↑` / `↓` (or `+` / `-`) | Smooth Zoom In / Zoom Out |
| **Viewer** | `Mouse Wheel` / `Double-Click` | Cursor-anchored zoom / Toggle Fit ↔ 100% |
| **Viewer** | `Space` | Pause/Play animated GIF (or Slideshow on static photos) |
| **Viewer** | `R` / `Shift+R` | Instant non-destructive Rotate 90° CW / CCW |
| **Viewer** | `B` / `I` | Toggle Filmstrip / Toggle EXIF & RGB Histogram card |
| **Viewer** | `S` / `E` / `Del` | Star / Open Non-Destructive Editor / Move to Recycle Bin |
| **Viewer** | `Esc` (or click dark glass / top-right `×`) | Fast zoom-out close |
| **Library** | `Enter` / `S` / `Ctrl+A` | Open Viewer / Star selected / Select all visible |
| **Editor** | `Ctrl+Z` / `Ctrl+Y` | Undo / Redo edit |

See [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md) for full workflows and tips.

---

## 🏗️ Architecture

U3Picasa compiles into **one single native binary (`u3picasa`)** organized internally as a clean three-crate Cargo workspace so core imaging and indexing remain GUI-free, fast to test, and reusable:

```mermaid
flowchart LR
    APP["u3picasa-app<br/>(egui/eframe GPU UI,<br/>Smoked-Glass Viewer,<br/>Virtualized Grid & Editor)"]
    IDX["u3picasa-index<br/>(Rayon Parallel Scanner,<br/>SQLite WAL + FTS5,<br/>SIMD Thumb Cache & Animated Loader,<br/>Debounced notify Watcher)"]
    CORE["u3picasa-core<br/>(Domain Models, EditParams,<br/>Rayon Pixel Pipeline, EXIF,<br/>BLAKE3/dHash, .picasa.ini,<br/>Batch Rename Engine)"]

    APP --> IDX
    APP --> CORE
    IDX --> CORE
```

```text
├── assets/                          # Official U3Picasa shutter logo (logo.png, logo_64.png, logo.ico)
├── crates/
│   ├── u3picasa-core/               # Pure domain models, editing math, EXIF, hashing, .picasa.ini, batch rename
│   ├── u3picasa-index/              # Parallel scanner, SQLite WAL + FTS5 DB, SIMD thumb & GIF loader, live watcher
│   └── u3picasa-app/                # Native GPU desktop executable (`u3picasa`) + Windows icon resource build.rs
├── installer/windows/
│   └── u3picasa.iss                 # Inno Setup 6 Windows installer definition
├── .github/workflows/
│   ├── ci.yml                       # Cross-platform rustfmt, Clippy (-D warnings), tests & rustdoc CI
│   ├── docs.yml                     # Automated rustdoc API reference -> GitHub Pages
│   └── release.yml                  # Automated Windows Installer (.exe) + cross-platform release publisher
├── docs/                            # Architecture, Performance, User Guide & Contributing docs
├── CHANGELOG.md                     # Versioned release history
└── HANDOFF.md                       # Complete handoff guide for AI agents & engineers
```

---

## 🛠️ Build from Source

### Prerequisites
- **Rust `1.85+`** (Edition 2024) via [rustup.rs](https://rustup.rs/)
- **Windows**: Visual Studio Build Tools (MSVC) + Windows SDK
- **Linux**: `sudo apt install libgtk-3-dev libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libwayland-dev libgl1-mesa-dev pkg-config`
- **macOS**: Xcode Command Line Tools

### Commands

```bash
# Run the desktop app in dev mode (image & SQLite crates are pre-optimized at opt-level=2)
cargo run --bin u3picasa

# Open a specific image directly in smoked-glass Photo Viewer mode
cargo run --release --bin u3picasa -- "path/to/photo.gif"

# Build the maximum-speed LTO release executable
cargo build --release --bin u3picasa

# Run all 24 unit, integration, and doc tests
cargo test --workspace

# Run strict Clippy & formatting checks (exact CI parity)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Generate and open automated rustdoc API documentation
cargo doc --workspace --no-deps --open
```

### Building the Windows Installer Locally (Optional)
With [Inno Setup 6](https://jrsoftware.org/isinfo.php) installed:

```powershell
cargo build --release --bin u3picasa
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" "/DMyAppVersion=0.5.0" "installer\windows\u3picasa.iss"
```

---

## 📚 Documentation

- **System Architecture & Threading**: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- **Performance Engineering**: [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md)
- **User Guide & Shortcuts**: [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md)
- **Contributing Guide**: [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)
- **Automated API Docs (`rustdoc`)**: Run `cargo doc --workspace --no-deps --open` (or enable GitHub Pages in **Settings → Pages → Source: GitHub Actions** for live online docs via [`.github/workflows/docs.yml`](.github/workflows/docs.yml)).
- **Changelog**: [`CHANGELOG.md`](CHANGELOG.md)
- **Agent & Developer Handoff**: [`HANDOFF.md`](HANDOFF.md)

## License

MIT — see [`LICENSE`](LICENSE).
