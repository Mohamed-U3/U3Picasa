# U3Picasa User Guide

Welcome to **U3Picasa**, a fast, native Rust photo organizer inspired by Google Picasa 3.

---

## Getting Started

1. Launch **U3Picasa** (`cargo run --release` or the prebuilt binary).
2. Click **`+ Add Your First Photo Folder`** (or **`+ Folder`** in the top toolbar) and select any directory containing photos (`.jpg`, `.jpeg`, `.png`, `.webp`, `.gif`, `.bmp`, `.tif`, `.tiff`, `.ico`).
3. U3Picasa immediately indexes the folder tree in parallel across all CPU cores and watches it live for newly added, modified, or deleted photos.
4. If your folders contain legacy Google Picasa 3 `.picasa.ini` files, your **stars**, **captions**, and **keywords** are imported automatically.

> **Safety Guarantee**: U3Picasa never modifies or overwrites your original photo files during organization or editing. Only explicit **Batch Rename** or **Move to Recycle Bin** (in Duplicate Finder) alters files on disk.

---

## Core Workflows

### 1. Library & Instant Search
- **Grouped Folders vs. Timeline**: Click **`Folders` / `Timeline`** in the toolbar to switch between Picasa's classic flat-folder view (with collapsible folder headers) and a continuous chronological wall.
- **Instant Search**: Type in the top search bar to filter instantaneously by filename, folder name, camera model, caption, or tag.
- **Multi-Select**: Click to select, `Ctrl+Click` (or `Cmd+Click`) to toggle, `Shift+Click` for ranges, `Ctrl+A` to select all, or click **`Select All`** on any folder header.
- **Selection Tray**: Selected photos activate the bottom tray for one-click **Star**, **Add to Album**, **Tag**, **Batch Rename**, and **Batch Export**.

### 2. Photo Viewer
- Double-click any photo (or select it and press `Enter`) to launch the full-canvas Photo Viewer.
- Scroll the mouse wheel to zoom smoothly; click and drag to pan; double-click to toggle **Fit** vs **100%**.
- Use the bottom **Filmstrip** to scrub across adjacent photos, toggle **Slideshow**, or inspect live **EXIF metadata, RGB Histogram, Captions, and Tags** in the right sidebar.

### 3. Non-Destructive Photo Editor
- Click **`✎ Edit Photo`** from the Viewer or right-click menu.
- **Basic Fixes**: One-click **`✦ I'm Feeling Lucky`** auto-enhance, 90° rotate, horizontal/vertical flip, horizon straighten (auto-inscribed with no black borders), and crop aspect-ratio presets (`1:1`, `4:3`, `3:2`, `16:9`, `9:16`).
- **Tuning**: Exposure, Contrast, Fill Light (Shadows), Highlights, Saturation, Color Temperature, Tint, Sharpen, and Vignette. Double-click any slider or its label to reset it.
- **Effects**: Black & White, High-Contrast B&W, Sepia, Warmify, Cool Tone, and Invert.
- Click **`Compare Original`** to toggle Before/After, **`↩ Undo` / `↪ Redo`**, or **`Export Edited...`** to save a full-resolution JPEG, PNG, or WebP copy.

### 4. Duplicate Finder & Batch Tools
- Open **`⧉ Duplicate Finder`** in the sidebar and click **`Scan & Fingerprint Library`** to compute fast parallel **BLAKE3** exact hashes and **64-bit dHash** perceptual signatures.
- Switch between **Exact (BLAKE3)** and **Visual Similar (dHash)** with adjustable bit-difference sensitivity.
- Use **`Auto-Select Lower Quality Copies`** to keep the highest-resolution copy in every group and move redundant copies safely to your OS **Recycle Bin / Trash**.
- Use **`Batch Rename`** from the Selection Tray to rename groups safely with live collision checking (`{folder}`, `{date}`, `{year}`, `{index:03}`, `{name}`, `{ext}`).

---

## Keyboard Shortcuts

| Mode | Shortcut | Action |
| :--- | :--- | :--- |
| **Library** | `Enter` | Open selected photo in Photo Viewer |
| **Library** | `S` | Star / unstar selected photos |
| **Library** | `Ctrl+A` / `Cmd+A` | Select all visible photos |
| **Library** | `Escape` | Clear selection |
| **Viewer** | `←` / `→` | Previous / Next photo |
| **Viewer** | `↑` / `↓` | Zoom In / Zoom Out |
| **Viewer** | `Space` | Play / Pause animated GIF or slideshow |
| **Viewer** | `F` or `0` | Toggle Fit / 100% zoom |
| **Viewer** | `S` | Toggle Star |
| **Viewer** | `E` | Open in Non-Destructive Editor |
| **Viewer** | `I` | Toggle EXIF & Histogram inspector |
| **Viewer** | `Escape` | Return to Library |
| **Editor** | `Ctrl+Z` / `Cmd+Z` | Undo edit |
| **Editor** | `Ctrl+Y` / `Cmd+Y` | Redo edit |
| **Editor** | `Escape` | Return to Library |
