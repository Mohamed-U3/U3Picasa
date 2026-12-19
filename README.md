<p align="center">
  <img src="assets/logo.png" alt="U3Picasa Logo" width="108" height="108" />
</p>

# U3Picasa

**Ultra-fast, cross-platform native Rust photo organizer, instant viewer, and non-destructive editor inspired by Google Picasa 3.**

Built as a clean three-crate Rust workspace using `egui`/`eframe` GPU rendering, `rayon` work-stealing parallelism, SQLite WAL + FTS5 instant search, SIMD-accelerated `fast_image_resize` thumbnail caching, and live filesystem watching.

---

## Highlights

- **Ultra-Fast Library & Instant Search (Priority #1)**
  - Work-stealing parallel folder scanning (`rayon`) with O(1) incremental `(size, mtime)` skipping and header-only dimension/EXIF inspection.
  - Classic Picasa **Grouped Folder View** (collapsible folder headers with date ranges & photo counts) + **Flat Timeline View**.
  - True **O(visible) viewport virtualization** — smooth 60–144 FPS scrolling across 100,000+ photos.
  - Sub-millisecond **SQLite FTS5** search across filename, folder, camera model, captions, and tags.
  - **SIMD sharded disk thumbnail cache** (`fast_image_resize`) + **bounded LRU GPU VRAM texture cache** with fast-scroll stale-job cancellation.
  - Debounced **live filesystem watcher** (`notify`) + automatic read-only import of legacy Google Picasa 3 **`.picasa.ini`** stars, captions, and keywords.
- **Classic Picasa Photo Viewer**
  - Opens instantaneously from cached GPU thumbnails while streaming high-resolution edited previews on a background thread.
  - Smooth mouse-wheel zoom, drag-to-pan, bottom filmstrip, live **EXIF + RGB Histogram** inspector, editable captions/tags, and configurable **Slideshow** mode.
- **Non-Destructive Photo Editor**
  - **Original files on disk are never overwritten.** Edits are saved as lightweight JSON recipes in SQLite with full **Undo/Redo** history and instant **Compare Original** toggle.
  - Picasa-style 3-tab workflow: **Basic Fixes** (`✦ I'm Feeling Lucky` auto-enhance, 90° rotate, flip, horizon straighten, aspect-ratio crops), **Tuning** (Exposure, Contrast, Fill Light/Shadows, Highlights, Saturation, Temperature, Tint, Sharpen, Vignette), and **Effects** (B&W, High-Contrast B&W, Sepia, Warmify, Cool Tone, Invert).
- **Duplicate Finder & Batch Tools**
  - Parallel **BLAKE3** exact duplicate detection + **64-bit dHash** perceptual near-duplicate clustering with safe OS **Recycle Bin / Trash** cleanup.
  - **Virtual Albums**, **Tags**, **Stars**, token-based **Batch Rename** with collision validation, and Rayon-parallel **Batch Export** (JPEG/PNG/WebP with optional resize).

---

## Quick Start

```bash
# Run in development mode (image & SQLite deps are pre-tuned to opt-level=2)
cargo run --bin u3picasa

# Build maximum-speed release binary (LTO + opt-level=3)
cargo build --release --bin u3picasa

# Run unit, integration, and doc tests across the entire workspace
cargo test --workspace

# Generate and open automated rustdoc API documentation
cargo doc --workspace --no-deps --open
```

---

## Workspace Layout

```text
├── crates/
│   ├── u3picasa-core/     # Domain models, EditParams, Rayon pipeline, EXIF, BLAKE3/dHash, .picasa.ini, batch rename
│   ├── u3picasa-index/    # Parallel scanner, SQLite WAL + FTS5 catalog, SIMD thumbnail cache, live notify watcher
│   └── u3picasa-app/      # Native Rust GPU desktop app (egui / eframe)
├── docs/
│   ├── ARCHITECTURE.md    # System design, Mermaid diagrams, threading & SQLite schema
│   ├── PERFORMANCE.md     # Performance architecture & virtualization mechanics
│   ├── USER_GUIDE.md      # Workflows & keyboard shortcuts
│   └── CONTRIBUTING.md    # Developer workflow & rustdoc standards
├── .github/workflows/
│   ├── ci.yml             # Cross-platform format, clippy, test & rustdoc CI (Win/Linux/macOS)
│   ├── docs.yml           # Automated rustdoc generation -> GitHub Pages
│   └── release.yml        # Tagged cross-platform release artifacts
└── HANDOFF.md             # Comprehensive handoff guide for agents & contributors
```

---

## Documentation & Agent Handoff

- **Architecture & Threading**: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- **Performance Engineering**: [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md)
- **User Guide & Shortcuts**: [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md)
- **Contributing**: [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)
- **Automated API Reference**: Run `cargo doc --workspace --no-deps --open` (or deployed via `.github/workflows/docs.yml`)
- **Agent / Developer Handoff**: [`HANDOFF.md`](HANDOFF.md)

## License

MIT — see [`LICENSE`](LICENSE).
