# Agent & Developer Handoff — U3Picasa

> **Purpose**: Complete architectural map, non-negotiable invariants, exact verification/release commands, known trade-offs, and prioritized Phase 2 roadmap so any incoming AI agent or engineer can continue developing **U3Picasa** immediately without re-discovering context.

---

## 1. Project Summary & User Decisions

**U3Picasa** is an ultra-fast, cross-platform native Rust photo organizer, smoked-glass Photo Viewer, animated GIF/WebP player, and non-destructive editor inspired by **Google Picasa 3**.

Key decisions explicitly aligned with the user:
1. **Single Native Rust Executable (`u3picasa.exe`)**: Pure Rust `egui`/`eframe` GPU binary (~12.3 MB with embedded logo & metadata), zero Electron/WebView runtime overhead. Organized internally into 3 workspace crates (`u3picasa-core`, `u3picasa-index`, `u3picasa-app`).
2. **Smoked-Glass Picasa Photo Viewer Design**:
   - Launching on an image file ("Open with" / CLI arg) opens a **borderless transparent smoked-glass overlay** over the live desktop.
   - **Zero clutter on top**: Top-left is completely empty; top-right has **only** a single large corner-flush transparent Exit (`×`) tab (`66×58 px`, Fitts's Law — zero gap at `(max.x, min.y)`).
   - **Pure borderless floating photo**: Zero drop shadows, zero background rings, zero white square border around images; full RGBA transparency preserved.
   - **Auto-hiding crystal-glass bottom console**: Hidden until mouse hovers near the bottom edge; slides & fades smoothly to show a floating file info line above one minimal crystal-glass control pill (and optional slim filmstrip).
   - **Animations & Navigation**: Smooth `180 ms` pop-open, flash-free fast `95 ms` zoom-out close (`close_cmd_sent` keeps final frame at `alpha = 0.0`), `↑`/`↓` arrow zoom + cursor-anchored spring wheel zoom, `←`/`→` photo step, multi-frame **animated GIF & WebP** playback.
3. **Full Organizer & Non-Destructive Suite**:
   - Priority #1: Work-stealing parallel folder scanner, live `notify` watcher, O(visible) virtualized Grouped-Folder / Timeline grid, SQLite WAL + FTS5 instant search, SIMD disk thumbnail cache + bounded LRU GPU VRAM cache, `.picasa.ini` read-only import.
   - Priority #2–4: Photo Viewer, Non-Destructive Editor (originals untouched), Exact (BLAKE3) + Visual (dHash) Duplicate Finder with Recycle Bin deletion, Virtual Albums, Tags, Stars, Batch Rename, and Rayon Batch Export.
4. **Automated Docs, CI/CD & Installer**:
   - Default Git branch: **`master`**.
   - `rustdoc` (`cargo doc --workspace --no-deps`) checked with `-D warnings` and auto-deployed to GitHub Pages (`.github/workflows/docs.yml`).
   - Automated **Windows Inno Setup 6 Installer (`U3Picasa-Setup-vX.Y.Z-windows-x86_64.exe`)** + Windows/Linux/macOS portable archives + `SHA256SUMS.txt` published automatically to GitHub Releases on push to `master` or `v*` tag (`.github/workflows/release.yml`).

---

## 2. Workspace Architecture & File Map

```text
Cargo.toml                                   # Workspace root (v0.5.0, Edition 2024, MSRV 1.85, release LTO)
├── assets/
│   ├── logo.png                             # 512x512 official supersampled U3Picasa shutter logo
│   ├── logo_64.png                          # 64x64 embedded runtime window/taskbar icon
│   └── logo.ico                             # Multi-resolution (16..256px) Windows .exe & installer icon
├── installer/windows/
│   └── u3picasa.iss                         # Inno Setup 6 installer script (Start Menu, Desktop, Windows "Open with")
├── crates/
│   ├── u3picasa-core/                       # Pure domain & imaging (ZERO GUI, ZERO SQLite)
│   │   └── src/
│   │       ├── lib.rs                       # CoreError, SUPPORTED_EXTENSIONS (.jpg/.jfif/.png/.gif/.webp/...)
│   │       ├── model.rs                     # PhotoRecord, ExifMetadata, Album, FolderSummary, SearchFilter, DuplicateGroup
│   │       ├── edit.rs                      # EditParams (non-destructive JSON recipe), CropRect, ColorEffect, EditHistory
│   │       ├── pipeline.rs                  # open_image_smart (magic-byte sniff), SIMD resize, Rayon apply_edits, auto-enhance, RgbHistogram, export_photo
│   │       ├── exif.rs                      # Fast 16 KiB buffered EXIF header parser (kamadak-exif)
│   │       ├── hash.rs                      # Streaming BLAKE3 + 64-bit dHash + Union-Find visual duplicate clustering
│   │       ├── picasa_ini.rs                # Read-only legacy Google Picasa 3 `.picasa.ini` importer
│   │       └── batch.rs                     # Tokenized batch rename planner + collision/invalid-char validation
│   ├── u3picasa-index/                      # Indexing, catalog DB, thumbnail/GIF loader & watcher (ZERO GUI)
│   │   └── src/
│   │       ├── lib.rs                       # IndexError, AppPaths (platform local data & cache dirs)
│   │       ├── db.rs                        # CatalogDb (SQLite WAL, 64 MiB cache, mmap, FTS5 instant search, CRUD)
│   │       ├── scanner.rs                   # Work-stealing Rayon dir walker, load_folder_for_quick_view, parallel hasher
│   │       ├── thumb_cache.rs               # 2-level sharded SIMD JPEG thumb cache + LoadedMedia (Static RGBA & Animated GIF/WebP)
│   │       └── watcher.rs                   # Debounced (350ms) cross-platform notify::RecommendedWatcher
│   └── u3picasa-app/                        # Native GPU desktop binary (`u3picasa`)
│       ├── build.rs                         # Embeds assets/logo.ico & Windows version metadata via winresource
│       └── src/
│           ├── main.rs                      # CLI Open-With arg parser, transparent borderless viewer launch, embedded logo icon
│           ├── app.rs                       # U3PicasaApp state, GIF frame ticker, close-flash-free state machine, shortcuts
│           ├── icons.rs                     # Antialiased vector icons, crystal-glass dock & corner-flush exit button
│           ├── theme.rs                     # Dark Studio & Classic Light AppPalette + glass RGBA tokens
│           ├── textures.rs                  # Bounded LRU GPU TextureHandle cache (640 cap) + scroll-epoch worker pool
│           └── views/
│               ├── mod.rs
│               ├── toolbar.rs               # Top library navigation, live FTS5 search, sort, zoom slider, Open Image
│               ├── sidebar.rs               # Smart library, watched roots, virtual albums, folder list, tags
│               ├── library.rs               # O(visible) virtualized Grouped-Folder / Timeline grid, GIF badge, Selection Tray
│               ├── viewer.rs                # Minimalist crystal-glass Photo Viewer, auto-hide bottom HUD, Up/Down zoom, GIF playback
│               ├── editor.rs                # 3-tab Non-Destructive Editor (Basic Fixes, Tuning, Effects) + Before/After
│               ├── duplicates.rs            # Exact + Visual Duplicate Finder + safe OS Recycle Bin / Trash removal
│               └── dialogs.rs               # Modals: New Album, Add Tag, Batch Rename, Parallel Batch Export
├── .github/workflows/
│   ├── ci.yml                               # Format, Clippy (-D warnings), Test, rustdoc across Win/Ubuntu/macOS (master)
│   ├── docs.yml                             # Automated rustdoc HTML -> GitHub Pages deploy (master)
│   └── release.yml                          # Auto Windows Inno Setup Installer (.exe) + Win/Linux/macOS archives on push/tag
└── docs/
    ├── ARCHITECTURE.md
    ├── PERFORMANCE.md
    ├── USER_GUIDE.md
    └── CONTRIBUTING.md
```

---

## 3. Critical Invariants (Do Not Break)

1. **Originals Are Sacred**: Never overwrite original photo files during scanning, organizing, or editing. `export_photo` explicitly rejects `src_path == dst_path`.
2. **Never Block the GPU/UI Thread**: Keep all disk I/O, magic-byte decoding, GIF unpacking, scanning, hashing, and exports on background threads communicating via `crossbeam-channel`.
3. **Preserve O(Visible) Grid Virtualization**: `views/library.rs` renders only visible `VirtualRow`s via `partition_point` inside `ScrollArea::show_viewport`.
4. **Keep SQLite FTS5 Synchronized**: Update `photos_fts` on every insert, update, caption/tag edit, rename, and delete.
5. **Keep Viewer Close Flash-Free**: Never reset `viewer.closing_start = None` before `ViewportCommand::Close` exits the app; keep `anim_alpha <= 0.005` early-returning cleanly.
6. **Keep Thumbnail Cancellation Epoch-Based**: Never cancel thumbnail jobs based on per-frame counters; only bump `ThumbnailManager::active_epoch` on actual query/folder navigation (`reload_photos` / `clear`).
7. **Keep Viewer Top-Right Corner Minimal & Flush**: Maintain the single corner-flush transparent Exit (`×`) tab at `(screen.max.x - 66.0, screen.min.y)` and keep images border-free/ring-free.
8. **Keep `u3picasa-core` Pure**: Zero GUI and zero SQLite dependencies.

---

## 4. Build, Verification & Release Commands

```powershell
# 1. Format & strict lints
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 2. Full unit, integration & doc tests
cargo test --workspace

# 3. Automated rustdoc HTML build
$env:RUSTDOCFLAGS="-D warnings"; cargo doc --workspace --no-deps

# 4. Release binary (embeds Windows logo.ico automatically via build.rs)
cargo build --release --bin u3picasa

# 5. Push to GitHub -> triggers CI, rustdoc Pages, and automated Windows Installer Release!
git push -u origin master --tags
```

---

## 5. Known Limitations & Prioritized Phase 2 Roadmap

### Known Trade-Offs (v0.5.0)
- **Settings Persistence**: `dark_mode`, `thumb_size`, `layout_mode`, and `collapsed_folders` reset to defaults on restart (easy win: `settings` KV table in `CatalogDb`).
- **On-Canvas Crop Handles**: Editor currently uses aspect-ratio presets + numeric sliders rather than draggable crop corner handles.
- **Visual Duplicate Clustering Scale**: `cluster_visual_duplicates` is $O(N^2)$ pairwise Hamming (fast up to ~20k photos; upgrade to Multi-Index Hashing / BK-tree for 200k+ photos).
- **Virtual Row Memoization**: `build_virtual_rows` runs in $O(N)$ microseconds per frame; cache on `(photos_rev, cols, layout_mode, collapsed_folders)` for 250k+ libraries.
- **Windows SmartScreen**: Unsigned GitHub Actions installers trigger a Windows SmartScreen "More info -> Run anyway" prompt until signed with a code-signing certificate (e.g., SignPath / Azure Trusted Signing).

### Prioritized Next Steps
1. **P0**: Persist UI preferences in SQLite; memoize `VirtualRow` layout cache; interactive drag-corner crop box in Editor.
2. **P1**: Multi-Index Hashing (MIH) for 500k+ visual duplicate clustering; `criterion` benchmark suite; GPU shader pipeline (`glow`/`wgpu`) for 4K 144 FPS editor sliders.
3. **P2**: RAW (`CR2`/`NEF`/`ARW`/`DNG`) & HEIC/AVIF decoding behind feature flags; Video thumbnailing/playback (FFmpeg); Local ONNX AI face clustering ("People" albums); Picasa Collage Maker.

---

## 6. Verification Snapshot (Last Updated: 2026-12-19 — v0.5.0)

Verified cleanly on `rustc 1.100.1` (`x86_64-pc-windows-msvc`):
- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings)
- `cargo test --workspace`: **PASS** (24/24 tests: 9 `u3picasa-core` unit, 4 `u3picasa-index` unit incl. multi-frame animated GIF, 2 end-to-end integration tests incl. misnamed `.jpg`/`.jfif` quick-view, 9 `u3picasa-core` doc-tests)
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: **PASS** (0 warnings)
- `cargo build --release --bin u3picasa`: **PASS** (`12.28 MB` with embedded `logo.ico` + Windows metadata `U3Picasa 0.5.0`)
