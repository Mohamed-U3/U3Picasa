//! Bounded LRU GPU texture cache and multi-threaded viewport-prioritized thumbnail loader.
//!
//! ## Performance Design
//!
//! - **VRAM Budget**: Holds at most `MAX_GPU_TEXTURES` (640) thumbnails in GPU memory using an
//!   LRU eviction policy so browsing 100,000+ photos never exhausts GPU RAM.
//! - **Scroll-Epoch Pruning**: Workers only drop queued jobs when the user actively navigates
//!   to a new filter/folder or jumps far down the grid (`bump_epoch`). Idle repaints, hover,
//!   and spinners never cancel in-flight thumbnail decodes.
//! - **Zero Main-Thread Blocking**: All image decoding, EXIF orientation, SIMD downscaling,
//!   and edit previews run on dedicated background worker threads.

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use lru::LruCache;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use u3picasa_core::edit::EditParams;
use u3picasa_core::model::{PhotoId, PhotoRecord};
use u3picasa_index::db::CatalogDb;
use u3picasa_index::thumb_cache::{DecodedRgba, ThumbnailCache};

/// Maximum number of thumbnail textures kept resident in GPU VRAM simultaneously.
const MAX_GPU_TEXTURES: usize = 640;

/// Cache key combining photo ID and local edit revision counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    /// Catalog photo ID.
    pub photo_id: PhotoId,
    /// Incremented whenever the photo's edit recipe changes so GPU textures auto-refresh.
    pub edit_rev: u64,
}

#[derive(Debug, Clone)]
struct ThumbJob {
    key: ThumbKey,
    path: PathBuf,
    file_size: u64,
    modified_ts: i64,
    orientation: u8,
    has_edits: bool,
    epoch: u64,
}

enum ThumbOutcome {
    Ready(DecodedRgba),
    Failed,
    Skipped,
}

struct ThumbResult {
    key: ThumbKey,
    outcome: ThumbOutcome,
}

/// Manages asynchronous background thumbnail decoding and LRU GPU texture caching.
pub struct ThumbnailManager {
    gpu_cache: LruCache<ThumbKey, TextureHandle>,
    failed: HashSet<ThumbKey>,
    in_flight: HashSet<ThumbKey>,
    edit_revisions: HashMap<PhotoId, u64>,
    job_tx: Sender<ThumbJob>,
    result_rx: Receiver<ThumbResult>,
    active_epoch: Arc<AtomicU64>,
}

impl ThumbnailManager {
    /// Spawns background thumbnail worker threads backed by `thumb_cache` and `db_path`.
    pub fn new(thumb_cache: ThumbnailCache, db_path: PathBuf, egui_ctx: Context) -> Self {
        let (job_tx, job_rx) = unbounded::<ThumbJob>();
        let (result_tx, result_rx) = unbounded::<ThumbResult>();
        let active_epoch = Arc::new(AtomicU64::new(1));

        let worker_count = thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6))
            .unwrap_or(4);

        for worker_idx in 0..worker_count {
            let rx = job_rx.clone();
            let tx = result_tx.clone();
            let cache = thumb_cache.clone();
            let db_p = db_path.clone();
            let ctx = egui_ctx.clone();
            let epoch_ref = Arc::clone(&active_epoch);

            let _ = thread::Builder::new()
                .name(format!("u3picasa-thumb-{worker_idx}"))
                .spawn(move || {
                    let db_opt = CatalogDb::open(&db_p).ok();
                    while let Ok(job) = rx.recv() {
                        // Drop stale queued jobs only when user navigated or jumped far away
                        let current_epoch = epoch_ref.load(Ordering::Relaxed);
                        if current_epoch.saturating_sub(job.epoch) > 1 {
                            let _ = tx.send(ThumbResult {
                                key: job.key,
                                outcome: ThumbOutcome::Skipped,
                            });
                            continue;
                        }

                        let edits: Option<EditParams> = if job.has_edits {
                            db_opt
                                .as_ref()
                                .and_then(|db| db.get_edit_params(job.key.photo_id).ok())
                        } else {
                            None
                        };

                        let outcome = match cache.get_or_generate(
                            &job.path,
                            job.file_size,
                            job.modified_ts,
                            job.orientation,
                            edits.as_ref(),
                        ) {
                            Ok(rgba) => ThumbOutcome::Ready(rgba),
                            Err(_) => ThumbOutcome::Failed,
                        };

                        let _ = tx.send(ThumbResult {
                            key: job.key,
                            outcome,
                        });
                        ctx.request_repaint();
                    }
                });
        }

        Self {
            gpu_cache: LruCache::new(NonZeroUsize::new(MAX_GPU_TEXTURES).unwrap()),
            failed: HashSet::new(),
            in_flight: HashSet::new(),
            edit_revisions: HashMap::new(),
            job_tx,
            result_rx,
            active_epoch,
        }
    }

    /// Bumps the cancellation epoch when the active query/folder changes or user jumps far in scroll.
    pub fn bump_epoch(&self) {
        self.active_epoch.fetch_add(1, Ordering::Relaxed);
    }

    /// Uploads completed thumbnail RGBA buffers into GPU textures (capped per frame to keep UI smooth).
    pub fn begin_frame(&mut self, ctx: &Context) {
        let mut uploaded = 0usize;
        while uploaded < 20 {
            let Ok(res) = self.result_rx.try_recv() else {
                break;
            };
            self.in_flight.remove(&res.key);
            match res.outcome {
                ThumbOutcome::Ready(rgba) => {
                    let image =
                        ColorImage::from_rgba_unmultiplied([rgba.width, rgba.height], &rgba.pixels);
                    let tex = ctx.load_texture(
                        format!("thumb-{}-{}", res.key.photo_id, res.key.edit_rev),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.gpu_cache.put(res.key, tex);
                    self.failed.remove(&res.key);
                    uploaded += 1;
                }
                ThumbOutcome::Failed => {
                    self.failed.insert(res.key);
                }
                ThumbOutcome::Skipped => {}
            }
        }
        if uploaded >= 20 {
            ctx.request_repaint();
        }
    }

    /// Invalidates the cached GPU thumbnail for `photo_id` (e.g., after saving non-destructive edits).
    pub fn invalidate_photo(&mut self, photo_id: PhotoId) {
        let rev = self.edit_revisions.entry(photo_id).or_insert(0);
        *rev += 1;
        self.failed.retain(|k| k.photo_id != photo_id);
    }

    /// Clears all GPU textures (e.g., after removing a watched root).
    pub fn clear(&mut self) {
        self.gpu_cache.clear();
        self.in_flight.clear();
        self.failed.clear();
        self.bump_epoch();
    }

    /// Returns `true` if decoding `photo` previously failed.
    pub fn is_failed(&self, photo_id: PhotoId) -> bool {
        let rev = *self.edit_revisions.get(&photo_id).unwrap_or(&0);
        self.failed.contains(&ThumbKey {
            photo_id,
            edit_rev: rev,
        })
    }

    /// Returns a cached GPU texture for `photo` if ready, otherwise enqueues a background load.
    pub fn get_or_request(&mut self, photo: &PhotoRecord) -> Option<TextureHandle> {
        let rev = *self.edit_revisions.get(&photo.id).unwrap_or(&0);
        let key = ThumbKey {
            photo_id: photo.id,
            edit_rev: rev,
        };

        if let Some(tex) = self.gpu_cache.get(&key) {
            return Some(tex.clone());
        }

        if !self.in_flight.contains(&key) && !self.failed.contains(&key) {
            self.in_flight.insert(key);
            let epoch = self.active_epoch.load(Ordering::Relaxed);
            let _ = self.job_tx.send(ThumbJob {
                key,
                path: photo.path.clone(),
                file_size: photo.file_size,
                modified_ts: photo.modified_ts,
                orientation: photo.exif.orientation,
                has_edits: photo.has_edits,
                epoch,
            });
        }
        None
    }

    /// Number of thumbnail textures currently resident in GPU VRAM.
    pub fn resident_count(&self) -> usize {
        self.gpu_cache.len()
    }
}
