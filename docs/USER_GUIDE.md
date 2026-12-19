# U3Picasa User Guide

Welcome to **U3Picasa** — an ultra-fast native Rust photo organizer, smoked-glass Photo Viewer, and non-destructive editor inspired by Google Picasa 3.

---

## Installation & Quick Start

### Windows (Recommended)
1. Download and run **`U3Picasa-Setup-vX.Y.Z-windows-x86_64.exe`** from GitHub Releases.
2. Keep **"Register U3Picasa in Windows 'Open with' menu"** checked during setup.
3. Right-click any image or animated `.gif` → **Open with → U3Picasa Photo Viewer** (or set U3Picasa as your default Windows image viewer).

### Portable / macOS / Linux
Extract the archive for your OS and launch `u3picasa` (or run `cargo run --release --bin u3picasa`).

> **Safety Guarantee**: U3Picasa never overwrites your original photo files during viewing, organizing, or editing. Only explicit **Batch Rename** or **Move to Recycle Bin** modifies files on disk.

---

## Core Workflows

### 1. Smoked-Glass Photo Viewer ("Open with" / Double-Click / Drag & Drop)
- Opening any image file launches directly into the borderless translucent smoked-glass viewer over your desktop and loads sibling images in the same folder automatically.
- **Close Instantly**: Throw your mouse blindly to the **extreme top-right corner** (flush glass `×` tab), press `Esc`, or click the dark smoked glass outside the image.
- **Auto-Hiding Crystal-Glass Bottom Console**: Move your mouse to the bottom edge of the screen to smoothly reveal the floating file info line (`name · index · resolution · size`) and minimal crystal-glass control pill (Prev/Next, Play/Pause, Zoom, Rotate, Star, Edit, Export, Filmstrip, Info, Trash).
- **Zoom & Pan**: Roll the mouse wheel (anchored on your cursor), press **`↑` / `↓` arrows** (or `+` / `-`), double-click to toggle Fit ↔ 100%, drag to pan, or drag inside the corner **Mini-Navigator**.
- **Animated GIFs & WebPs**: Play automatically at native frame speed; press `Space` (or click the `GIF` pill) to pause/resume.

### 2. Ultra-Fast Library & Instant Search
- Launch `u3picasa` directly (without a file argument) to open the full Library Organizer.
- Click **`Scan My Pictures Folder`** or **`+ Folder`** (or drag & drop any folder onto the window). Legacy `.picasa.ini` stars, captions, and keywords import automatically.
- Toggle **`Folders` / `Timeline`** for Picasa's classic grouped-folder view or flat chronological wall.
- Type in the top search bar for sub-millisecond FTS5 search across filenames, folders, cameras, captions, and tags.
- Multi-select (`Click`, `Ctrl+Click`, `Shift+Click`, `Ctrl+A`, or folder **`Select All`**) to use the bottom Selection Tray for **Star**, **Add to Album**, **Tag**, **Batch Rename**, and **Batch Export**.

### 3. Non-Destructive Photo Editor
- Press `E` from the Viewer or right-click any photo → **Edit Non-Destructively...**
- **Basic Fixes**: One-click **`✦ I'm Feeling Lucky`** auto-enhance, 90° Rotate, Flip H/V, auto-inscribed Straighten, and Crop presets (`1:1`, `4:3`, `3:2`, `16:9`, `9:16`).
- **Tuning**: Exposure, Contrast, Fill Light (Shadows), Highlights, Saturation, Temperature, Tint, Sharpen, and Vignette (double-click any slider/label to reset).
- **Effects**: Black & White, High-Contrast B&W, Sepia, Warmify, Cool Tone, and Invert.
- Toggle **`Compare Original`**, use **`Undo` / `Redo`** (`Ctrl+Z` / `Ctrl+Y`), or click **`Export Edited...`** to save JPEG, PNG, or WebP copies.

### 4. Duplicate Finder & Batch Tools
- Open **`Duplicate Finder`** in the sidebar and click **`Scan & Fingerprint Library`** for parallel **BLAKE3** exact duplicate and **64-bit dHash** visual near-duplicate detection.
- Click **`Auto-Select Lower Quality Copies`** to keep the highest-resolution copy in every group and move redundant duplicates safely to your OS **Recycle Bin / Trash**.
- Use **`Batch Rename`** (`{folder}`, `{date}`, `{year}`, `{index:03}`, `{name}`, `{ext}`) with live collision validation before touching disk.

---

## Keyboard Shortcuts

| Mode | Shortcut | Action |
| :--- | :--- | :--- |
| **Global** | `Ctrl+O` / `Cmd+O` | Open any image file directly in Photo Viewer |
| **Library** | `Enter` | Open selected photo in Photo Viewer |
| **Library** | `S` | Star / unstar selected photos |
| **Library** | `Ctrl+A` / `Cmd+A` | Select all visible photos |
| **Library** | `Escape` | Clear selection |
| **Viewer** | `←` / `→` | Previous / Next image |
| **Viewer** | `↑` / `↓` (or `+` / `-`) | Smooth Zoom In / Zoom Out |
| **Viewer** | `F` or `0` | Toggle Fit ↔ 100% zoom |
| **Viewer** | `Space` | Pause/Play animated GIF or Slideshow |
| **Viewer** | `R` / `Shift+R` | Non-destructive Rotate 90° CW / CCW |
| **Viewer** | `B` | Toggle Filmstrip |
| **Viewer** | `I` | Toggle EXIF & RGB Histogram card |
| **Viewer** | `S` | Toggle Star |
| **Viewer** | `E` | Open in Non-Destructive Editor |
| **Viewer** | `Delete` | Move photo safely to OS Recycle Bin / Trash |
| **Viewer** | `F11` | Toggle OS Fullscreen |
| **Viewer** | `Escape` | Fast zoom-out close (or return to Library) |
| **Editor** | `Ctrl+Z` / `Ctrl+Y` | Undo / Redo edit |
| **Editor** | `Escape` | Return to Library |
