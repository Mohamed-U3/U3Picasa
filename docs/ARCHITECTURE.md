# U3Picasa Architecture

**U3Picasa** is an ultra-fast, cross-platform photo organizer, instant viewer, and non-destructive editor written entirely in Rust and inspired by Google Picasa 3.

---

## 1. Workspace Structure

The repository is organized as a three-crate Cargo workspace separating pure domain logic, high-throughput indexing/storage, and the GPU desktop UI:

```mermaid
flowchart TD
    APP["u3picasa-app (egui / eframe native GPU desktop UI)"]
    IDX["u3picasa-index (Rayon scanner, SQLite WAL + FTS5, SIMD thumb cache, notify watcher)"]
    CORE["u3picasa-core (Domain models, EditParams, Rayon pixel pipeline, EXIF, BLAKE3/dHash, .picasa.ini, batch rename)"]

    APP --> IDX
    APP --> CORE
    IDX --> CORE
```

| Crate | Purpose | External I/O / GUI? |
| :--- | :--- | :--- |
| `u3picasa-core` | Domain structs, non-destructive `EditParams` & `EditHistory`, Rayon pixel pipeline, SIMD resize, EXIF header parser, BLAKE3 + 64-bit dHash, `.picasa.ini` importer, batch rename planner | File read/write only; **zero GUI / zero DB** |
| `u3picasa-index` | Work-stealing parallel folder scanner, SQLite WAL + FTS5 catalog, content-addressed sharded JPEG thumbnail cache, debounced live filesystem watcher | SQLite + OS filesystem watcher; **zero GUI** |
| `u3picasa-app` | `egui` / `eframe` GPU desktop shell, O(visible) virtualized grid, bounded LRU VRAM texture manager, Photo Viewer, Non-Destructive Editor, Duplicate Finder, Batch dialogs | Native GPU rendering + native file dialogs |

---

## 2. Concurrency & Threading Model

The UI thread **never performs blocking disk decoding, directory walks, hashing, or pixel math**. All heavy work executes on background threads communicating through lock-free `crossbeam-channel` queues and calling `egui::Context::request_repaint()` when results are ready.

```mermaid
sequenceDiagram
    participant UI as Main GPU Thread (egui)
    participant TH as Thumbnail Pool (2-6 workers)
    participant SC as Parallel Scanner (Rayon)
    participant WT as Live Watcher (notify + debouncer)
    participant DB as SQLite Catalog (WAL mode)

    UI->>SC: Start incremental scan (watched roots)
    SC->>DB: Load path -> (size, mtime) map
    SC->>SC: Parallel read_dir + header-only dimensions + EXIF
    SC->>DB: Batch upsert (500 rows / WAL tx)
    SC-->>UI: ScanProgress + Completed(ScanSummary)

    UI->>TH: Request visible tile ThumbKey (with viewport generation)
    TH->>TH: Drop stale off-screen jobs if generation moved ahead
    TH->>TH: Hit sharded JPEG disk cache OR SIMD fast_image_resize
    TH-->>UI: DecodedRgba (uploaded up to 16/frame into LRU GPU cache)

    WT-->>UI: Debounced WatchBatch (350ms window)
    UI->>DB: Incremental upsert/prune -> instant grid refresh
```

---

## 3. SQLite Catalog Schema

The persistent catalog (`catalog.sqlite` in the platform local data directory) runs in **WAL mode** (`journal_mode = WAL`, `synchronous = NORMAL`, 64 MiB page cache, 256 MiB mmap) so concurrent UI queries and background indexing never stall each other.

- `watched_folders`: Configured root directories and last scan timestamps.
- `photos`: Canonical file path, parent folder, file size, `modified_ts`, EXIF `taken_ts`, oriented `width`/`height`, `starred`, `caption`, `has_edits`, serialized JSON `edit_json`, `blake3_hash`, 64-bit `dhash`, camera/lens/exposure EXIF fields, and EXIF `orientation`.
- `albums` & `album_photos`: Virtual collections (many-to-many) that never duplicate files on disk.
- `tags` & `photo_tags`: Case-insensitive user tags imported from `.picasa.ini` or added in-app.
- `photos_fts` (**SQLite FTS5**): Unicode-tokenized full-text index covering `file_name`, `folder`, `caption`, `camera_model`, and `tags_text` for sub-millisecond prefix search (`term*`).

---

## 4. Non-Destructive Editing Architecture

Following Google Picasa 3's golden rule, **original image files are treated as immutable**.

1. Every adjustment (crop, rotate 90°, flip, straighten, exposure, contrast, Fill Light/shadows, highlights, saturation, temperature, tint, sharpen, vignette, color effect) modifies an in-memory `EditParams` struct.
2. Interactive editing runs on a **1400 px working proxy** on a dedicated background thread with atomic generation cancellation, recomputing via Rayon row-parallel chunks in a few milliseconds.
3. On commit (slider release / button click), `EditParams` is serialized as JSON into `photos.edit_json`, pushed onto the `EditHistory` undo/redo stack, and the photo's thumbnail cache revision is incremented so the Library grid automatically shows the edited thumbnail.
4. Exporting runs `u3picasa_core::pipeline::export_photo` on the original full-resolution file in parallel across CPU cores via Rayon, writing to a user-chosen destination folder while refusing to overwrite the source file.

---

## 5. Legacy Google Picasa 3 Compatibility

When scanning any directory containing a `.picasa.ini` or `Picasa.ini` file, `u3picasa_core::picasa_ini` automatically parses per-image sections and imports:
- `star=yes` -> U3Picasa Starred status
- `caption=...` -> Searchable photo caption
- `keywords=a,b,c` -> U3Picasa Tags

The original `.picasa.ini` file is strictly read-only.
