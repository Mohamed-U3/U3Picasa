# Performance Engineering in U3Picasa

Speed is the #1 design priority of U3Picasa. Below are the concrete engineering decisions that keep startup, folder indexing, scrolling, searching, and editing responsive even on large libraries (100,000+ photos).

---

## 1. Ultra-Fast Parallel Indexing (`u3picasa-index::scanner`)

- **Work-Stealing Directory Walk**: Uses `rayon::scope` over native `std::fs::read_dir` handles, distributing directory traversal across all logical CPU cores while skipping symlinks and junk directories (`.git`, `node_modules`, `$RECYCLE.BIN`, `.picasaoriginals`).
- **O(1) Incremental Diffing**: Before scanning, U3Picasa loads `path -> (id, file_size, modified_ts)` into an in-memory `HashMap`. Unchanged files are skipped immediately without opening the file.
- **Header-Only Inspection**: New/modified files do **not** undergo full pixel decoding during indexing:
  - Dimensions come from `image::image_dimensions` (reads only format header bytes).
  - EXIF comes from a 16 KiB buffered header read via `kamadak-exif`.
- **Batched WAL Transactions**: Upserts commit in batches of 500 rows using prepared cached SQLite statements inside WAL transactions.

## 2. True O(Visible) Viewport Virtualization (`u3picasa-app::views::library`)

- Both **Grouped Folder View** (Picasa's signature flat-folder layout) and **Flat Timeline View** flatten into a lightweight `Vec<VirtualRow>` with precomputed Y-offset prefix sums.
- Inside `egui::ScrollArea::show_viewport`, U3Picasa binary-searches (`partition_point`) for the exact range of rows intersecting the visible viewport plus a 1.5-row prefetch margin.
- Widgets and draw calls are only emitted for the ~30–60 tiles actually on screen, keeping frame cost constant regardless of whether the library holds 500 or 200,000 photos.

## 3. SIMD Disk Thumbnail Cache + Bounded LRU VRAM

- **SIMD Downscaling**: `fast_image_resize` uses AVX2 / SSE4.1 / NEON instructions to downscale decoded photos 5–10x faster than scalar resizing.
- **2-Level Sharded Disk Cache**: Thumbnails are cached as quality-84 JPEGs under `<cache>/thumbs/<xx>/<blake3_key>.jpg`, preventing giant single-directory slowdown on NTFS/ext4/APFS.
- **Automatic Invalidation**: The BLAKE3 cache key mixes `(path, file_size, modified_ts, thumb_edge, edit_fingerprint)`, so edited or modified files automatically refresh without stale thumbnails.
- **Scroll-Epoch Cancellation**: When navigating to a new folder or search query, `ThumbnailManager::bump_epoch()` discards queued jobs from previous views without ever cancelling visible in-flight thumbnails during idle repaints or animations.
- **Bounded VRAM Budget**: `ThumbnailManager` caps GPU textures at **640** via an `LruCache` and uploads at most 20 textures per frame to prevent frame-time spikes.
- **Zero-Spin Animated GIF Playback**: Animated GIF and WebP frames are pre-decoded on a background thread and scheduled with exact `ctx.request_repaint_after(remaining_delay)` timers so the GPU sleeps cleanly between frames.

## 4. Sub-Millisecond Live Search (SQLite FTS5)

- Every keystroke in the search bar runs a sanitized FTS5 prefix query (`"term1"* "term2"*`) against `photos_fts` backed by 64 MiB SQLite cache + 256 MiB memory-mapped I/O.

## 5. Optimized Build Profiles

- **Release builds** enable `opt-level = 3`, `lto = "thin"`, and `codegen-units = 1` for maximum runtime throughput.
- **Dev builds** compile dependencies (`image`, `fast_image_resize`, `rusqlite`, `blake3`) at `opt-level = 2` via `[profile.dev.package."*"]` so `cargo run` feels snappy even during development.

## 6. Running Local Speed Verification

Run the built-in tests and release build:

```bash
cargo test --workspace --release
cargo build --release --bin u3picasa
```

After scanning a folder inside the app, the bottom status bar displays live throughput (`photos/sec`) alongside total indexed count and resident GPU cache usage.
