# Agent & Developer Handoff — U3Picasa

> **Purpose**: This handoff document gives any incoming AI agent or engineer complete architectural context, non-negotiable invariants, exact verification commands, known trade-offs, and a prioritized roadmap to continue developing **U3Picasa** cleanly without re-discovering context.

---

## 1. Project Summary & User Decisions

**U3Picasa** is an ultra-fast, cross-platform photo organizer, instant viewer, and non-destructive editor written in **100% Rust**, inspired by **Google Picasa 3**.

Key requirements explicitly agreed with the user:
1. **Language & UI Stack**: Pure Rust native GPU GUI using **`egui` / `eframe`** (single native binary, minimal RAM, instant startup, 60–144 FPS GPU rendering).
2. **Feature Scope & Priority Order**:
   - **Priority #1 (Most Important)**: Ultra-fast parallel folder scanner, live filesystem watcher, virtualized timeline/grouped-folder grid, instant search & filtering, SIMD disk thumbnail cache + bounded LRU GPU texture cache.
   - **Priority #2**: Classic Picasa-style instant Photo Viewer (zoom/pan, bottom filmstrip, live EXIF + RGB histogram inspector, editable captions/tags, slideshow).
   - **Priority #3**: Non-destructive Photo Editor (originals untouched; JSON recipes in SQLite; Undo/Redo; Before/After; Basic Fixes + "I'm Feeling Lucky" auto-enhance, Tuning, Picasa Effects; Export).
   - **Priority #4**: Duplicate Photo Finder (exact BLAKE3 + perceptual 64-bit dHash + safe OS Trash), Virtual Albums, Tags, Stars, Batch Rename (with collision preview), and Rayon-parallel Batch Export.
   - *Explicitly deferred to Phase 2*: Local AI face detection/People grouping (ONNX), Video thumbnails/playback (FFmpeg), RAW/HEIC decoding.
3. **Automated Documentation**: **`rustdoc`** (`cargo doc --workspace --no-deps`) verified warning-free in CI and auto-deployed to GitHub Pages, supplemented by Markdown architecture docs in `docs/`.
4. **Target Platforms & VCS**: Cross-platform (**Windows**, **Linux**, **macOS**), Git VCS (`master` branch), and GitHub Actions workflows for CI, Docs, and Release builds.

---

## 2. Workspace Architecture & File Map

```text
Cargo.toml                                   # Workspace root (Edition 2024, MSRV 1.85, release LTO, dev deps opt-level=2)
├── crates/
│   ├── u3picasa-core/                       # Pure domain & imaging (ZERO GUI, ZERO SQLite)
│   │   └── src/
│   │       ├── lib.rs                       # CoreError, SUPPORTED_EXTENSIONS, doc-tested helpers
│   │       ├── model.rs                     # PhotoRecord, ExifMetadata, Album, FolderSummary, SearchFilter, DuplicateGroup
│   │       ├── edit.rs                      # EditParams (non-destructive JSON recipe), CropRect, ColorEffect, EditHistory
│   │       ├── pipeline.rs                  # fast_image_resize SIMD resize, Rayon apply_edits, auto-enhance, RgbHistogram, export_photo
│   │       ├── exif.rs                      # Fast 16 KiB buffered EXIF header parser (kamadak-exif)
│   │       ├── hash.rs                      # Streaming BLAKE3 + 64-bit dHash + Union-Find visual duplicate clustering
│   │       ├── picasa_ini.rs                # Read-only legacy Google Picasa 3 `.picasa.ini` importer
│   │       └── batch.rs                     # Tokenized batch rename planner + collision/invalid-char validation
│   ├── u3picasa-index/                      # Indexing, catalog DB, thumbnail cache & live watcher (ZERO GUI)
│   │   └── src/
│   │       ├── lib.rs                       # IndexError, AppPaths (platform local data & cache dirs)
│   │       ├── db.rs                        # CatalogDb (SQLite WAL, 64 MiB cache, mmap, FTS5 instant search, CRUD)
│   │       ├── scanner.rs                   # Work-stealing Rayon dir walker, O(1) incremental diff, parallel hasher
│   │       ├── thumb_cache.rs               # 2-level sharded BLAKE3-keyed JPEG disk cache using SIMD resize
│   │       └── watcher.rs                   # Debounced (350ms) cross-platform notify::RecommendedWatcher
│   └── u3picasa-app/                        # Native GPU desktop UI (binary: `u3picasa`)
│       └── src/
│           ├── main.rs                      # Tracing init, procedural Picasa-inspired icon, eframe launcher
│           ├── app.rs                       # U3PicasaApp state, worker channels, polling, shortcuts, eframe::App
│           ├── theme.rs                     # Dark Studio & Classic Light AppPalette + egui Style
│           ├── textures.rs                  # Bounded LRU GPU TextureHandle cache (640 cap) + viewport-gen pruning pool
│           └── views/
│               ├── mod.rs
│               ├── toolbar.rs               # Top navigation, live FTS5 search, filters, sort, zoom slider, scan controls
│               ├── sidebar.rs               # Smart library, watched roots, virtual albums, folder list, tags
│               ├── library.rs               # O(visible) virtualized Grouped-Folder / Timeline grid + Picasa Selection Tray
│               ├── viewer.rs                # Full-canvas viewer, zoom/pan, filmstrip, EXIF + RGB Histogram, slideshow
│               ├── editor.rs                # 3-tab Non-Destructive Editor (Basic Fixes, Tuning, Effects) + Before/After
│               ├── duplicates.rs            # Exact + Visual Duplicate Finder + safe OS Recycle Bin / Trash removal
│               └── dialogs.rs               # Modals: New Album, Add Tag, Batch Rename, Parallel Batch Export
├── .github/workflows/
│   ├── ci.yml                               # Format, Clippy (-D warnings), Test, rustdoc across Win/Ubuntu/macOS
│   ├── docs.yml                             # Automated rustdoc HTML -> GitHub Pages deploy
│   └── release.yml                          # Tagged (v*) cross-platform release archives
└── docs/
    ├── ARCHITECTURE.md                      # System diagram, threading sequence, SQLite schema
    ├── PERFORMANCE.md                       # Speed optimizations & profiling guide
    ├── USER_GUIDE.md                        # Workflows & keyboard shortcuts
    └── CONTRIBUTING.md                      # Toolchain, rustdoc & commit guidelines
```

---

## 3. Critical Invariants (Do Not Break)

1. **Originals Are Sacred**: Never overwrite or mutate original photo files during scanning, organization, tagging, starring, or editing. `export_photo` explicitly refuses `src_path == dst_path`. Only explicit **Batch Rename** and **Move to Recycle Bin / Trash** modify files on disk.
2. **Never Block the GPU/UI Thread**: No `image::open`, `fs::read_dir`, `compute_blake3`, or pixel loops on `eframe::App::update`. Always spawn background workers communicating via `crossbeam-channel` and trigger `ctx.request_repaint()`.
3. **Preserve O(Visible) Grid Virtualization**: `views/library.rs` flattens visible rows into `Vec<VirtualRow>` with prefix-sum Y offsets and slices via `partition_point` inside `ScrollArea::show_viewport`. Never switch this to an unvirtualized loop over `app.photos`.
4. **Keep SQLite FTS5 Synchronized**: Whenever `photos` rows are inserted, updated, renamed, deleted, captioned, or tagged in `u3picasa-index::db`, update `photos_fts` (keyed by `rowid = photos.id`).
5. **Keep GPU VRAM Bounded**: `ThumbnailManager` caps GPU textures at `MAX_GPU_TEXTURES` (640) via `LruCache` and drops scrolled-past requests using `latest_generation`. Do not store unbounded `TextureHandle` maps.
6. **Keep Crate Boundaries Clean**: `u3picasa-core` must remain GUI-free and SQLite-free so unit tests, doc-tests, benchmarks, and future CLI tools run instantaneously.

---

## 4. Runtime Storage & Database Location

Resolved via `directories::ProjectDirs::from("com", "U3Picasa", "U3Picasa")`:
- **Windows**:
  - Catalog DB: `%LOCALAPPDATA%\U3Picasa\U3Picasa\data\catalog.sqlite`
  - Thumbnails: `%LOCALAPPDATA%\U3Picasa\U3Picasa\cache\thumbs\<xx>\<hash>.jpg`
- **Linux**:
  - Catalog DB: `~/.local/share/u3picasa/catalog.sqlite`
  - Thumbnails: `~/.cache/u3picasa/thumbs/<xx>/<hash>.jpg`
- **macOS**:
  - Catalog DB: `~/Library/Application Support/com.U3Picasa.U3Picasa/catalog.sqlite`
  - Thumbnails: `~/Library/Caches/com.U3Picasa.U3Picasa/thumbs/<xx>/<hash>.jpg`

---

## 5. Build, Verification & Documentation Commands

```bash
# 1. Format check
cargo fmt --all -- --check

# 2. Strict Clippy lints (matches GitHub Actions CI)
cargo clippy --workspace --all-targets -- -D warnings

# 3. Run all unit, integration, and doc tests
cargo test --workspace

# 4. Build automated rustdoc HTML with warning checks
# PowerShell:
$env:RUSTDOCFLAGS="-D warnings"; cargo doc --workspace --no-deps
# Bash:
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# 5. Build optimized release executable
cargo build --release --bin u3picasa
```

---

## 6. Known Limitations & Trade-Offs (v0.1.0)

Be aware of these intentional v0.1.0 simplifications before changing them:
- **Settings Persistence**: Theme (`dark_mode`), `thumb_size`, `layout_mode`, and `collapsed_folders` reset to defaults on restart. Adding a lightweight `settings` key-value table in `CatalogDb` or enabling `eframe` persistence is an easy next step.
- **On-Canvas Crop Handles**: The Editor currently supports aspect-ratio presets + numeric X/Y/W/H sliders + rule-of-thirds overlay, rather than dragging crop corners directly on the canvas.
- **Cursor-Anchored Viewer Zoom**: Mouse-wheel zoom in `views/viewer.rs` scales smoothly around the canvas center rather than anchoring the exact pixel under the mouse cursor.
- **Visual Duplicate Clustering Scale**: `u3picasa_core::hash::cluster_visual_duplicates` runs an $O(N^2)$ pairwise Hamming loop. In release Rust this handles ~20,000 photos in < 100 ms, but for 200,000+ photos it should be replaced with a **Multi-Index Hashing (MIH)** table or **BK-tree**.
- **`.picasa.ini` Write-Back**: Legacy `.picasa.ini` files are imported read-only on first scan; edits/stars made in U3Picasa are stored only in SQLite (`catalog.sqlite`).
- **Virtual Row Caching**: `build_virtual_rows` currently recomputes `Vec<VirtualRow>` per frame in $O(N)$ microseconds. For 200,000+ photos, memoize `Vec<VirtualRow>` and `row_tops` on `(photos_revision, cols, layout_mode, collapsed_folders)` so per-frame overhead becomes strict $O(\log N + \text{visible})$.

---

## 7. Prioritized Roadmap for Next Agent

### P0 — Quick Wins & Polish
1. **Memoize `VirtualRow` layout** in `U3PicasaApp` (`library_layout_cache`) so 250k+ photo libraries stay < 0.2 ms/frame during scroll.
2. **Persist UI Preferences** (`dark_mode`, `thumb_size`, `layout_mode`, `sort_field`, `sort_order`, last window size) in a `settings` table in `CatalogDb`.
3. **Interactive Canvas Crop Box** in `views/editor.rs` with draggable corner/edge handles and aspect-ratio lock.
4. **Pointer-Anchored Zoom & Smooth Keyboard Pan** in `views/viewer.rs` + true OS fullscreen toggle (`ViewportCommand::Fullscreen`).

### P1 — Performance & Power-User Upgrades
5. **Multi-Index Hashing (MIH)** for `cluster_visual_duplicates` in `u3picasa-core` to scale near-duplicate clustering linearly to 500k+ photos.
6. **Persistent Background Thumbnail Pre-Warmer**: Optional low-priority idle worker that pre-generates disk thumbnails for newly scanned folders.
7. **Benchmark Suite (`criterion`)**: Add `benches/` measuring scanner throughput, FTS5 query latency, SIMD resize ms/image, and Rayon edit pipeline throughput in CI.
8. **GPU Shader Pipeline (`wgpu` / `glow` paint callback)** in the Editor for sub-millisecond 144 FPS tonal sliders even at 4K preview resolution.

### P2 — Phase 2 Classic Picasa Features
9. **RAW & HEIC/AVIF Support** (e.g., `rawloader` / `libheif-rs` / `rav1d` behind Cargo feature flags).
10. **Video Thumbnails & Playback** (FFmpeg / GStreamer optional feature).
11. **Local AI Face Detection & People Albums** (optional `ort` ONNX Runtime crate + RetinaFace/ArcFace embeddings + HDBSCAN clustering in SQLite).
12. **Collage Maker & Contact Sheet PDF/Image Exporter** (classic Picasa collage templates!).

---

## 8. Verification Snapshot (Last Updated: 2026-12-19)

Verified cleanly on `rustc 1.100.1` (`x86_64-pc-windows-msvc`):
- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
- `cargo test --workspace`: **PASS** (22/22 tests: 9 `u3picasa-core` unit tests, 3 `u3picasa-index` unit tests, 1 end-to-end 61-photo workflow integration test in `0.17s`, 9 `u3picasa-core` doc-tests)
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: **PASS** (0 warnings; HTML generated at `target/doc/`)
- `cargo build --bin u3picasa`: **PASS** (`target/debug/u3picasa.exe` linked cleanly)

