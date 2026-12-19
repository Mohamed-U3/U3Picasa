# Changelog

All notable changes to **U3Picasa** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
