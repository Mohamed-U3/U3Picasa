# Changelog

All notable changes to **U3Picasa** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.5.1] - 2026-12-19

### Changed
- **Stop at First & Last Image**: Disabled wrap-around looping when navigating with `←` / `→` keyboard arrows, edge hover arrows, bottom dock arrows, or slideshow — navigation now stops cleanly at the first and last image in the folder (and hides/dims boundary arrows automatically).

## [0.5.0] - 2026-12-19

### Added
- **Official U3Picasa Shutter Logo**: Created supersampled `assets/logo.png` (`512×512`), `assets/logo_64.png`, and multi-resolution `assets/logo.ico` (`16`–`256 px`), embedded directly into `u3picasa.exe` via `build.rs` (`winresource`) so Windows File Explorer, Taskbar, Alt+Tab, and "Open with" display the custom icon alongside Windows version metadata.
- **Automated Windows Installer & GitHub Releases**: Added Inno Setup 6 installer script (`installer/windows/u3picasa.iss`) with Start Menu/Desktop shortcuts and Windows *"Open with"* image registration, built and published automatically to GitHub Releases by `.github/workflows/release.yml` on push to `master` or `v*` tags.

### Fixed
- **Close Flash / Blink Eliminated**: Fixed the 1-frame flash right before closing by keeping `closing_start` latched on app exit and short-circuiting rendering at `alpha = 0.0` while the OS finishes closing. Tuned the close animation to a crisp, fast `95 ms` subtle zoom-out (`1.0 -> 0.91`).

## [0.4.1] - 2026-12-19

### Changed
- **Borderless Floating Images**: Removed the 1px white square outline around images in the Photo Viewer so photos and transparent PNGs/GIFs float completely border-free over the smoked glass.

## [0.4.0] - 2026-12-19

### Changed
- **Corner-Flush Exit Tab (Fitts's Law)**: Pinned the large transparent glass Exit (`×`) button flush to the dead top-right screen corner (`66×58 px` quarter-rounded glass corner) so throwing the mouse blindly into the top-right corner always closes cleanly.
- **Zero Photo Shadow / Ring Artifacts**: Removed stepped drop shadows and concentric background halo rings behind photos so images render razor-clean on pure smooth smoked glass.
- **Minimal Crystal-Glass Bottom Console**: Simplified the auto-hiding bottom bar into a whisper-clean floating file info line above a single airy, truly translucent crystal-glass control pill (with optional slim crystal-glass filmstrip toggled via `B` or the filmstrip icon).
- **Keyboard Up/Down Arrow Zoom**: Added classic Picasa Photo Viewer `↑` / `↓` arrow key zoom-in / zoom-out (plus `+` / `-`), smoothly stepping from the current fitted scale.

## [0.3.0] - 2026-12-19

### Changed
- **Ultra-Minimalist Top Bar**: Removed top-left file info pill and top-right minimize/maximize/fullscreen/library/open buttons from the Photo Viewer, leaving only a single large (`54×54 px`) transparent frosted-glass Exit (`×`) button in the top-right corner with a luminous ruby hover glow.
- **Auto-Hiding Bottom Liquid-Glass Console**: Moved the file info capsule (filename, counter, dimensions, file size, `GIF` playback pill) down above the action dock; the entire bottom console (filmstrip, file info, and action dock) now stays completely hidden until the mouse moves into the bottom zone, gliding smoothly into view with liquid-glass reflections and luminous button hover halos.
- **Cinema Ambient Photo Aura**: Automatically extracts a soft dominant ambient color from each photo's histogram to cast a subtle matching glow behind the floating photo's deep drop shadow on the smoked-glass desktop backdrop.
- **Auto-Fading Edge Navigation**: Left/right edge navigation circles now fade in smoothly only when hovering near the side edges.

## [0.2.0] - 2026-12-19

### Added
- **Iconic Picasa Smoked-Glass Photo Viewer**: Launching on an image ("Open with") opens a borderless transparent smoked-glass overlay over your live desktop with a gallery drop shadow, crisp glass rim, floating top HUD pills, floating translucent filmstrip, and Picasa's signature floating bottom glass control dock.
- **Smooth Opening, Closing & Zoom Animations**: 220 ms cubic ease-out pop-in scale/fade animation on open, 150 ms zoom-out fade on close (clicking the dark glass backdrop or pressing `Esc`), springy mouse-wheel zoom interpolation, fading zoom percentage HUD pill, and a corner **Mini Picture-in-Picture Navigator** when zoomed in.
- **Full Animated GIF & Animated WebP Playback**: Decodes multi-frame GIF and animated WebP sequences preserving alpha transparency and exact per-frame millisecond timing delays (`Space` or `GIF` pill to pause/play; `GIF` badge in Library grid).
- **Custom DPI-Independent Vector Icons**: Replaced uneven Unicode symbols across the Photo Viewer dock and Library tile overlays with crisp custom-painted geometric vector icons (`icons.rs`).
- **RGBA Transparency Preservation**: Static transparent PNG, WebP, and ICO images now render cleanly over the glass backdrop without opaque black backgrounds.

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
