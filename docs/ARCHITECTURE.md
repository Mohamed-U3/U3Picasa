# U3Picasa Architecture

**U3Picasa** is an ultra-fast, cross-platform native Rust photo organizer, smoked-glass Photo Viewer, animated GIF/WebP player, and non-destructive editor inspired by Google Picasa 3.

---

## 1. Workspace & Packaging Structure

The project compiles into **a single standalone native binary (`u3picasa`)** backed by two internal library crates:

```mermaid
flowchart TD
    APP["u3picasa-app (Single binary: u3picasa)<br/>egui/eframe GPU UI, Transparent Smoked-Glass Viewer,<br/>Vector Icons, O(visible) Grid & Non-Destructive Editor"]
    IDX["u3picasa-index (Library)<br/>Rayon Scanner, SQLite WAL + FTS5 Catalog,<br/>SIMD Thumb Cache, Animated GIF/WebP Loader, notify Watcher"]
    CORE["u3picasa-core (Library)<br/>Domain Models, EditParams & EditHistory, Rayon Pixel Pipeline,<br/>Magic-Byte Decoder, EXIF, BLAKE3/dHash, .picasa.ini, Batch Rename"]
    INST["installer/windows/u3picasa.iss<br/>Inno Setup 6 Windows Installer + 'Open with' Integration"]

    APP --> IDX
    APP --> CORE
    IDX --> CORE
    INST -. packages .-> APP
```

| Crate / Directory | Role | Dependencies / Isolation |
| :--- | :--- | :--- |
| `u3picasa-core` | Pure domain records, non-destructive `EditParams` & `EditHistory`, Rayon pixel pipeline, SIMD resize, magic-byte image reader, EXIF parser, BLAKE3 + 64-bit dHash, `.picasa.ini` reader, batch rename planner | File I/O only; **zero GUI / zero SQLite** |
| `u3picasa-index` | Work-stealing parallel folder scanner, quick-view flat sibling loader, SQLite WAL + FTS5 catalog, sharded JPEG disk thumbnail cache, multi-frame animated GIF/WebP decoder, debounced `notify` watcher | SQLite + filesystem watcher; **zero GUI** |
| `u3picasa-app` | `egui`/`eframe` native GPU desktop app, transparent borderless smoked-glass Photo Viewer, custom DPI-independent vector icons (`icons.rs`), bounded LRU GPU texture manager (`textures.rs`), Library/Viewer/Editor/Duplicates views, Windows icon embedding (`build.rs`) | Native GPU + `rfd` + `trash` + `winresource` (Windows only) |
| `assets/` | Supersampled official shutter logo (`logo.png`, `logo_64.png`, multi-size `logo.ico`) | Embedded into `u3picasa.exe` at build time |
| `installer/windows/` | Inno Setup 6 installer script (`u3picasa.iss`) | Compiled automatically by `.github/workflows/release.yml` |

---

## 2. Launch Modes & Transparent Smoked-Glass Viewer

U3Picasa adapts its window chrome seamlessly depending on how it is launched:

- **Direct Image Launch ("Open with" / CLI file argument / Drag & Drop)**:
  - Launches a **borderless, maximized transparent window** (`with_transparent(true)`, `with_decorations(false)`, `with_maximized(true)`, `clear_color = [0, 0, 0, 0]`).
  - Immediately runs `load_folder_for_quick_view` (fast flat sibling scan) and opens the clicked image directly over a dark smoked-glass backdrop dimming your live desktop.
  - Features a **corner-flush transparent Exit (`×`) tab** (Fitts's Law: dead top-right pixel), **auto-hiding minimal crystal-glass bottom console** (file info + controls + optional filmstrip), **pop-open (`180 ms`)** and **flash-free zoom-out close (`95 ms`)** animations, cursor-anchored spring zoom, `↑`/`↓` keyboard zoom, and corner Mini-Navigator.
- **Library Organizer Launch (no file argument, or clicking `Edit` / `Library`)**:
  - Uses standard decorated window chrome (`Decorations(true)`) with full opaque panels for the virtualized Library Grid, Non-Destructive Editor, and Duplicate Finder.

---

## 3. Concurrency & Threading Model

The GPU/UI thread **never blocks** on filesystem walks, image decoding, GIF frame unpacking, hashing, or export. All background work runs on worker threads communicating via `crossbeam-channel` and waking the UI via `egui::Context::request_repaint()`.

```mermaid
sequenceDiagram
    participant UI as Main GPU Thread (egui)
    participant TH as Thumbnail Pool (2-6 workers)
    participant VL as Viewer Media Worker (Static RGBA / Animated GIF)
    participant SC as Parallel Scanner (Rayon)
    participant WT as Live Watcher (notify + 350ms debouncer)
    participant DB as SQLite Catalog (WAL + FTS5)

    UI->>SC: Incremental scan (watched roots)
    SC->>DB: Load path -> (size, mtime) snapshot
    SC->>SC: Parallel read_dir + magic-byte dimensions + EXIF
    SC->>DB: Batch upsert (500 rows / WAL tx)
    SC-->>UI: ScanProgress + ScanSummary

    UI->>TH: Request visible tile ThumbKey (scroll-epoch guarded)
    TH->>TH: Disk sharded JPEG cache hit OR SIMD fast_image_resize
    TH-->>UI: DecodedRgba (uploaded up to 20/frame into 640-cap LRU)

    UI->>VL: Request active Viewer photo (generation-guarded)
    VL->>VL: Magic-byte sniff -> Static RGBA or Animated GIF/WebP frames
    VL-->>UI: LoadedMedia (Static or Vec<(Texture, Duration)>)

    WT-->>UI: Coalesced WatchBatch
    UI->>DB: Incremental upsert/delete -> live grid update
```

---

## 4. SQLite Catalog Schema

Stored in `<local_data_dir>/U3Picasa/catalog.sqlite` with performance tuning (`journal_mode = WAL`, `synchronous = NORMAL`, 64 MiB page cache, 256 MiB mmap, 5s busy timeout):

- `watched_folders`: Canonicalized root directories and scan timestamps.
- `photos`: Path, folder, file name, size, `modified_ts`, `taken_ts`, oriented dimensions, `starred`, `caption`, `has_edits`, JSON `edit_json`, `blake3_hash`, `dhash`, EXIF fields, `orientation`.
- `albums` & `album_photos`: Virtual collections (never duplicate files on disk).
- `tags` & `photo_tags`: Case-insensitive tags.
- `photos_fts` (**FTS5**): Unicode-tokenized full-text search index across `file_name`, `folder`, `caption`, `camera_model`, and `tags_text`.

---

## 5. Non-Destructive Editing & Legacy `.picasa.ini`

- **Originals are strictly read-only** during browsing, starring, tagging, and editing (`export_photo` explicitly rejects `src_path == dst_path`).
- Interactive editing runs on a 1400 px working proxy via Rayon row-parallel chunks with atomic generation cancellation, persisting JSON `EditParams` into SQLite and incrementing the photo's thumbnail cache revision.
- Legacy Google Picasa 3 `.picasa.ini` / `Picasa.ini` files are imported read-only on first scan (`star`, `caption`, `keywords`).
