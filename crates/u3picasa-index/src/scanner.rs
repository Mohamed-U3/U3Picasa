//! Ultra-fast work-stealing parallel folder scanner and batch duplicate hasher.
//!
//! ## Speed Optimizations
//!
//! 1. **Work-stealing directory walk**: Traverses nested directories concurrently on Rayon's
//!    thread pool using raw `std::fs::read_dir` calls.
//! 2. **Incremental diffing**: Unchanged files matching `(file_size, modified_ts)` in SQLite
//!    are skipped immediately with zero disk image reads.
//! 3. **Header-only inspection**: Reads dimensions via `image::image_dimensions` and EXIF
//!    via buffered 16 KiB header reads — no full pixel decoding during indexing!
//! 4. **Batched SQLite transactions**: Commits chunks of 500 photos per WAL transaction.

use crate::IndexError;
use crate::db::{CatalogDb, ScannedPhoto, path_to_key};
use crossbeam_channel::Sender;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};
use u3picasa_core::exif::extract_exif;
use u3picasa_core::hash::{compute_blake3, compute_dhash};
use u3picasa_core::is_supported_image_path;
use u3picasa_core::model::PhotoId;
use u3picasa_core::picasa_ini::{PicasaPhotoMeta, read_folder_picasa_ini};
use u3picasa_core::pipeline::{
    apply_exif_orientation, open_image_smart, oriented_dimensions, read_image_dimensions_smart,
};

/// Directory names skipped during recursive photo library walks.
const SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "$RECYCLE.BIN",
    "System Volume Information",
    ".picasaoriginals",
    ".u3picasa",
    "__MACOSX",
];

/// Real-time progress telemetry emitted during library scans and hash passes.
#[derive(Debug, Clone)]
pub enum ScanProgress {
    /// Walking filesystem directories to discover candidate image files.
    Discovering {
        /// Number of image files discovered so far.
        discovered: usize,
    },
    /// Extracting headers and updating the SQLite catalog.
    Indexing {
        /// Files processed so far.
        processed: usize,
        /// Total files discovered.
        total: usize,
        /// Newly inserted or updated files.
        indexed: usize,
        /// Unchanged files skipped via incremental diff.
        skipped: usize,
    },
    /// Computing BLAKE3 + dHash fingerprints for duplicate detection.
    Hashing {
        /// Files hashed so far.
        processed: usize,
        /// Total unhashed photos.
        total: usize,
    },
    /// Scan completed cleanly.
    Completed(ScanSummary),
}

/// Aggregate performance and change statistics returned after a library scan.
#[derive(Debug, Clone, Default)]
pub struct ScanSummary {
    /// Total image files discovered across all roots.
    pub total_discovered: usize,
    /// Newly inserted photos.
    pub newly_indexed: usize,
    /// Modified photos re-indexed.
    pub updated: usize,
    /// Unchanged photos skipped via incremental cache.
    pub skipped: usize,
    /// Missing photos pruned from catalog.
    pub pruned: usize,
    /// Total elapsed wall-clock milliseconds.
    pub elapsed_ms: u128,
}

impl ScanSummary {
    /// Effective throughput in photos processed per second.
    pub fn photos_per_sec(&self) -> f64 {
        if self.elapsed_ms == 0 {
            self.total_discovered as f64 * 1000.0
        } else {
            (self.total_discovered as f64 * 1000.0) / self.elapsed_ms as f64
        }
    }
}

#[derive(Debug, Clone)]
struct DiscoveredFile {
    path: PathBuf,
    folder: PathBuf,
    file_name: String,
    file_size: u64,
    modified_ts: i64,
}

/// Scans all provided `roots` in parallel and synchronizes the SQLite catalog at `db_path`.
pub fn scan_roots(
    db_path: &Path,
    roots: &[PathBuf],
    progress_tx: Option<&Sender<ScanProgress>>,
    cancel: &AtomicBool,
) -> Result<ScanSummary, IndexError> {
    let start = Instant::now();
    let mut db = CatalogDb::open(db_path)?;
    let existing = db.load_scan_index()?;

    let mut summary = ScanSummary::default();

    for root in roots {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !root.exists() {
            continue;
        }

        let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        let discovered = discover_images_parallel(&canonical_root, progress_tx, cancel);
        summary.total_discovered += discovered.len();

        let seen_paths: HashSet<String> = discovered.iter().map(|d| path_to_key(&d.path)).collect();

        // Partition into unchanged (instant skip!) vs needs header extraction
        let mut to_index: Vec<DiscoveredFile> = Vec::new();
        for f in discovered {
            let key = path_to_key(&f.path);
            if let Some(fp) = existing.get(&key) {
                if fp.file_size == f.file_size && fp.modified_ts == f.modified_ts {
                    summary.skipped += 1;
                    continue;
                }
            }
            to_index.push(f);
        }

        // Pre-load legacy .picasa.ini metadata once per unique folder containing new files
        let unique_folders: HashSet<PathBuf> = to_index.iter().map(|f| f.folder.clone()).collect();
        let picasa_map: HashMap<PathBuf, HashMap<String, PicasaPhotoMeta>> = unique_folders
            .into_par_iter()
            .filter_map(|folder| {
                let meta = read_folder_picasa_ini(&folder);
                if meta.is_empty() {
                    None
                } else {
                    Some((folder, meta))
                }
            })
            .collect();

        // Extract dimensions + EXIF in parallel across all CPU cores in chunks of 500
        let total = summary.total_discovered;
        let processed_counter = AtomicUsize::new(summary.skipped);

        for chunk in to_index.chunks(500) {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let scanned_batch: Vec<ScannedPhoto> = chunk
                .par_iter()
                .map(|file| {
                    let meta = picasa_map
                        .get(&file.folder)
                        .and_then(|m| m.get(&file.file_name.to_ascii_lowercase()));
                    inspect_discovered_file(file, meta)
                })
                .collect();

            let (ins, upd) = db.upsert_scanned_batch(&scanned_batch)?;
            summary.newly_indexed += ins;
            summary.updated += upd;

            let processed =
                processed_counter.fetch_add(chunk.len(), Ordering::Relaxed) + chunk.len();
            if let Some(tx) = progress_tx {
                let _ = tx.try_send(ScanProgress::Indexing {
                    processed,
                    total,
                    indexed: summary.newly_indexed + summary.updated,
                    skipped: summary.skipped,
                });
            }
        }

        if !cancel.load(Ordering::Relaxed) {
            summary.pruned += db.prune_missing_in_root(&canonical_root, &seen_paths)?;
            let _ = db.touch_watched_folder_scanned(root);
        }
    }

    summary.elapsed_ms = start.elapsed().as_millis();
    if let Some(tx) = progress_tx {
        let _ = tx.send(ScanProgress::Completed(summary.clone()));
    }
    Ok(summary)
}

/// Inspects a single image file on disk (used by the live filesystem watcher).
pub fn inspect_single_path(path: &Path) -> Option<ScannedPhoto> {
    if !is_supported_image_path(path) {
        return None;
    }
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let folder = canonical.parent()?.to_path_buf();
    let file_name = canonical.file_name()?.to_str()?.to_string();
    let modified_ts = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let discovered = DiscoveredFile {
        path: canonical,
        folder: folder.clone(),
        file_name: file_name.clone(),
        file_size: meta.len(),
        modified_ts,
    };
    let picasa = read_folder_picasa_ini(&folder);
    let p_meta = picasa.get(&file_name.to_ascii_lowercase());
    Some(inspect_discovered_file(&discovered, p_meta))
}

/// Fast non-recursive folder loader for Picasa Photo Viewer mode ("Open With" / drag-and-drop /
/// Open File).
///
/// Indexes all sibling image files directly inside `target_file`'s parent directory in parallel
/// (skipping unchanged files already in SQLite), persists them so Stars/Captions/Tags/Edits work
/// immediately, and returns `(folder_photos, target_index)`.
pub fn load_folder_for_quick_view(
    db: &mut CatalogDb,
    target_file: &Path,
) -> Result<(Vec<u3picasa_core::model::PhotoRecord>, usize), IndexError> {
    let canonical_target =
        fs::canonicalize(target_file).unwrap_or_else(|_| target_file.to_path_buf());
    let target_key = path_to_key(&canonical_target);
    let Some(folder) = canonical_target.parent().map(Path::to_path_buf) else {
        return Ok((Vec::new(), 0));
    };

    let existing = db.load_scan_index()?;
    let mut candidates: Vec<DiscoveredFile> = Vec::new();
    let mut target_seen = false;

    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_file() {
                continue;
            }
            let raw_path = entry.path();
            let path = fs::canonicalize(&raw_path).unwrap_or(raw_path);
            let is_target = path_to_key(&path) == target_key;
            if !is_target && !is_supported_image_path(&path) {
                continue;
            }
            if is_target {
                target_seen = true;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let Some(file_name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
            else {
                continue;
            };
            let modified_ts = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            let key = path_to_key(&path);
            if let Some(fp) = existing.get(&key) {
                if fp.file_size == meta.len() && fp.modified_ts == modified_ts {
                    continue;
                }
            }
            candidates.push(DiscoveredFile {
                path,
                folder: folder.clone(),
                file_name,
                file_size: meta.len(),
                modified_ts,
            });
        }
    }

    if !target_seen && canonical_target.is_file() {
        if let Ok(meta) = fs::metadata(&canonical_target) {
            if let Some(file_name) = canonical_target
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
            {
                let modified_ts = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                candidates.push(DiscoveredFile {
                    path: canonical_target.clone(),
                    folder: folder.clone(),
                    file_name,
                    file_size: meta.len(),
                    modified_ts,
                });
            }
        }
    }

    if !candidates.is_empty() {
        let picasa = read_folder_picasa_ini(&folder);
        let scanned: Vec<ScannedPhoto> = candidates
            .par_iter()
            .map(|file| {
                let p_meta = picasa.get(&file.file_name.to_ascii_lowercase());
                inspect_discovered_file(file, p_meta)
            })
            .collect();
        db.upsert_scanned_batch(&scanned)?;
    }

    let filter = u3picasa_core::model::SearchFilter {
        folder: Some(folder),
        include_subfolders: false,
        sort_field: u3picasa_core::model::SortField::FileName,
        sort_order: u3picasa_core::model::SortOrder::Asc,
        ..Default::default()
    };
    let photos = db.query_photos(&filter)?;
    let target_idx = photos
        .iter()
        .position(|p| path_to_key(&p.path).eq_ignore_ascii_case(&target_key))
        .unwrap_or(0);

    Ok((photos, target_idx))
}

/// Computes BLAKE3 exact hashes and 64-bit dHash perceptual hashes in parallel for all
/// unhashed photos in the catalog.
pub fn compute_missing_hashes(
    db_path: &Path,
    progress_tx: Option<&Sender<ScanProgress>>,
    cancel: &AtomicBool,
) -> Result<usize, IndexError> {
    let mut db = CatalogDb::open(db_path)?;
    let pending = db.list_photos_needing_hashes()?;
    let total = pending.len();
    if total == 0 {
        return Ok(0);
    }

    let processed = AtomicUsize::new(0);
    let mut total_hashed = 0usize;

    for chunk in pending.chunks(128) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let batch: Vec<(PhotoId, String, u64)> = chunk
            .par_iter()
            .filter_map(|(id, path, orientation)| {
                let b3 = compute_blake3(path).ok()?;
                let img = open_image_smart(path).ok()?;
                let oriented = apply_exif_orientation(img, *orientation);
                let dh = compute_dhash(&oriented);
                Some((*id, b3, dh))
            })
            .collect();

        db.update_hashes_batch(&batch)?;
        total_hashed += batch.len();

        let done = processed.fetch_add(chunk.len(), Ordering::Relaxed) + chunk.len();
        if let Some(tx) = progress_tx {
            let _ = tx.try_send(ScanProgress::Hashing {
                processed: done,
                total,
            });
        }
    }

    Ok(total_hashed)
}

fn inspect_discovered_file(
    file: &DiscoveredFile,
    picasa: Option<&PicasaPhotoMeta>,
) -> ScannedPhoto {
    let exif = extract_exif(&file.path);
    let (raw_w, raw_h) = read_image_dimensions_smart(&file.path).unwrap_or((0, 0));
    let (width, height) = oriented_dimensions(raw_w, raw_h, exif.orientation);

    ScannedPhoto {
        path: file.path.clone(),
        folder: file.folder.clone(),
        file_name: file.file_name.clone(),
        file_size: file.file_size,
        modified_ts: file.modified_ts,
        width,
        height,
        exif,
        picasa_starred: picasa.is_some_and(|m| m.starred),
        picasa_caption: picasa.and_then(|m| m.caption.clone()),
        picasa_keywords: picasa.map(|m| m.keywords.clone()).unwrap_or_default(),
    }
}

/// Work-stealing parallel recursive directory walker using `rayon::scope`.
fn discover_images_parallel(
    root: &Path,
    progress_tx: Option<&Sender<ScanProgress>>,
    cancel: &AtomicBool,
) -> Vec<DiscoveredFile> {
    let results: Mutex<Vec<DiscoveredFile>> = Mutex::new(Vec::with_capacity(1024));
    let counter = AtomicUsize::new(0);

    fn walk_dir<'s>(
        s: &rayon::Scope<'s>,
        dir: PathBuf,
        results: &'s Mutex<Vec<DiscoveredFile>>,
        counter: &'s AtomicUsize,
        progress_tx: Option<&'s Sender<ScanProgress>>,
        cancel: &'s AtomicBool,
    ) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(read_dir) = fs::read_dir(&dir) else {
            return;
        };

        let mut local_files = Vec::new();
        for entry in read_dir.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            // Avoid symlink loops
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                let skip = entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| SKIPPED_DIRS.iter().any(|d| d.eq_ignore_ascii_case(name)));
                if !skip {
                    s.spawn(move |scope| {
                        walk_dir(scope, path, results, counter, progress_tx, cancel);
                    });
                }
            } else if ft.is_file() && is_supported_image_path(&path) {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let Some(file_name) = entry.file_name().to_str().map(ToString::to_string) else {
                    continue;
                };
                let modified_ts = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);

                local_files.push(DiscoveredFile {
                    path,
                    folder: dir.clone(),
                    file_name,
                    file_size: meta.len(),
                    modified_ts,
                });
            }
        }

        if !local_files.is_empty() {
            let added = local_files.len();
            if let Ok(mut guard) = results.lock() {
                guard.extend(local_files);
            }
            let total = counter.fetch_add(added, Ordering::Relaxed) + added;
            if let Some(tx) = progress_tx {
                if total % 250 < added {
                    let _ = tx.try_send(ScanProgress::Discovering { discovered: total });
                }
            }
        }
    }

    rayon::scope(|s| {
        walk_dir(
            s,
            root.to_path_buf(),
            &results,
            &counter,
            progress_tx,
            cancel,
        );
    });

    results.into_inner().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use tempfile::TempDir;
    use u3picasa_core::model::SearchFilter;

    #[test]
    fn parallel_scanner_indexes_and_incrementally_skips() {
        let dir = TempDir::new().unwrap();
        let photos_root = dir.path().join("Photos");
        let sub = photos_root.join("Trip");
        fs::create_dir_all(&sub).unwrap();

        // Write 6 real PNG images + a legacy .picasa.ini file
        for i in 0..6 {
            let img = RgbImage::from_pixel(64, 48, Rgb([(i * 40) as u8, 120, 200]));
            img.save(sub.join(format!("img_{i}.png"))).unwrap();
        }
        fs::write(
            sub.join(".picasa.ini"),
            "[img_0.png]\nstar=yes\ncaption=Hero Shot\nkeywords=best,trip\n",
        )
        .unwrap();

        let db_path = dir.path().join("catalog.sqlite");
        let cancel = AtomicBool::new(false);

        // First scan: indexes all 6 images
        let s1 = scan_roots(&db_path, std::slice::from_ref(&photos_root), None, &cancel).unwrap();
        assert_eq!(s1.total_discovered, 6);
        assert_eq!(s1.newly_indexed, 6);
        assert_eq!(s1.skipped, 0);

        // Verify .picasa.ini metadata imported cleanly
        let db = CatalogDb::open(&db_path).unwrap();
        let starred = db
            .query_photos(&SearchFilter {
                starred_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(starred.len(), 1);
        assert_eq!(starred[0].caption, "Hero Shot");
        assert!(starred[0].tags.contains(&"best".to_string()));

        // Second scan: skips all 6 unchanged images instantaneously
        let s2 = scan_roots(&db_path, &[photos_root], None, &cancel).unwrap();
        assert_eq!(s2.newly_indexed, 0);
        assert_eq!(s2.skipped, 6);
    }
}
