# Changelog

All notable changes to **U3Picasa** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-19

### Added
- **True Picasa Photo Viewer Direct-Open Mode**: Passing an image file via Windows **"Open with → u3picasa.exe"**, CLI arguments, **Drag & Drop**, or **`Ctrl+O` (Open Image)** now opens directly into full-canvas Photo Viewer mode with instant sibling-folder filmstrip navigation.
- **Drag & Drop Overlay**: Drop any image onto the window to view it immediately, or drop any folder to add and index it.
- **Cursor-Anchored Zoom & Viewer Controls**: Mouse-wheel zoom now anchors smoothly to the mouse pointer, plus on-canvas Prev/Next hover arrows, instant non-destructive 90° rotate (`R` / `Shift+R`), and Recycle Bin trash (`Del`).
- **One-Click Onboarding**: Welcome screen now detects your OS `Pictures` folder ("Scan My Pictures Folder") alongside Custom Folder and Open Single Image.
- **Wider Format Support**: Added `.jfif`, `.jpe`, `.tga`, `.qoi`, `.pnm`/`.pbm`/`.pgm`/`.ppm` and **magic-byte format sniffing** (`ImageReader::with_guessed_format`) so web downloads with mismatched extensions (e.g., WebP/PNG saved as `.jpg`) open cleanly.

### Fixed
- **Thumbnail Worker Cancellation Bug**: Replaced aggressive per-frame generation cancellation with scroll/navigation epoch pruning so idle repaints and spinners never cancel in-flight thumbnail decodes.
- **Viewer & Editor Error Reporting**: Decode failures now show an explicit actionable message instead of spinning indefinitely.

## [0.1.0] - 2026-12-19

### Added
- **Workspace Architecture**: Modular 3-crate Cargo workspace (`u3picasa-core`, `u3picasa-index`, `u3picasa-app`).
- **Ultra-Fast Library & Indexing**:
  - Work-stealing parallel folder scanner (`rayon`) with O(1) incremental `(file_size, modified_ts)` diffing and header-only dimension/EXIF reading.
  - SQLite WAL + FTS5 catalog with sub-millisecond prefix search across filename, folder, camera, caption, and tags.
  - Content-addressed 2-level sharded SIMD disk thumbnail cache (`fast_image_resize`).
  - Debounced live filesystem watcher (`notify`) with automatic `.picasa.ini` star/caption/keyword import.
  - True O(visible) viewport-virtualized photo grid supporting classic Picasa Grouped Folder View and Flat Timeline View, bounded LRU GPU VRAM cache (640 textures), and bottom Selection Tray.
- **Classic Photo Viewer**:
  - Instant thumbnail-to-full-res progressive loading, smooth mouse-wheel zoom & pan, bottom filmstrip, EXIF & live RGB Histogram inspector, inline caption/tag editing, and Slideshow mode.
- **Non-Destructive Photo Editor**:
  - Originals on disk are never overwritten; JSON recipes saved to SQLite with Undo/Redo and Compare Original toggle.
  - Basic Fixes (`I'm Feeling Lucky` Auto Enhance, Rotate 90°, Flip H/V, auto-inscribed Straighten, aspect-ratio Crop presets), Tuning (Exposure, Contrast, Fill Light/Shadows, Highlights, Saturation, Temperature, Tint, Sharpen, Vignette), and Effects (B&W, High-Contrast B&W, Sepia, Warmify, Cool Tone, Invert).
- **Duplicate Finder & Batch Tools**:
  - Parallel BLAKE3 exact duplicate finder + 64-bit dHash perceptual near-duplicate clustering with safe OS Recycle Bin / Trash removal.
  - Virtual Albums, Tags, Stars, validated tokenized Batch Rename, and Rayon-parallel Batch Export (JPEG/PNG/WebP + optional resize).
- **Automation, Docs & Handoff**:
  - Comprehensive `rustdoc` API documentation + runnable doc-tests, Markdown guides in `docs/`, GitHub Actions workflows (`ci.yml`, `docs.yml`, `release.yml`), and `HANDOFF.md`.
