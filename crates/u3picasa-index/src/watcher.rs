//! Live cross-platform filesystem watcher with event debouncing.
//!
//! Monitors watched library roots using `notify::RecommendedWatcher`, coalesces rapid bursts
//! of filesystem notifications (such as copying photos from a camera card), and delivers
//! clean [`WatchBatch`] deltas to the catalog sync layer.

use crate::IndexError;
use crossbeam_channel::{Receiver, Sender, unbounded};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};
use u3picasa_core::is_supported_image_path;

/// Debounced batch of filesystem changes affecting supported image files.
#[derive(Debug, Clone, Default)]
pub struct WatchBatch {
    /// Image paths created or modified that should be inspected and upserted.
    pub upserted: Vec<PathBuf>,
    /// Image paths deleted or moved away that should be pruned from the catalog.
    pub removed: Vec<PathBuf>,
}

/// Active live filesystem watcher for U3Picasa watched folders.
pub struct LibraryWatcher {
    watcher: RecommendedWatcher,
    watched_roots: HashSet<PathBuf>,
    batch_rx: Receiver<WatchBatch>,
}

impl LibraryWatcher {
    /// Starts a new live watcher with a 350 ms debounce window.
    pub fn new() -> Result<Self, IndexError> {
        let (raw_tx, raw_rx) = unbounded::<Event>();
        let (batch_tx, batch_rx) = unbounded::<WatchBatch>();

        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let _ = raw_tx.send(event);
            }
        })?;

        spawn_debouncer(raw_rx, batch_tx, Duration::from_millis(350));

        Ok(Self {
            watcher,
            watched_roots: HashSet::new(),
            batch_rx,
        })
    }

    /// Synchronizes the watched directories with the current set of enabled roots.
    pub fn sync_roots(&mut self, desired_roots: &[PathBuf]) {
        let desired: HashSet<PathBuf> = desired_roots
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect();

        // Unwatch removed roots
        let to_remove: Vec<PathBuf> = self.watched_roots.difference(&desired).cloned().collect();
        for root in to_remove {
            let _ = self.watcher.unwatch(&root);
            self.watched_roots.remove(&root);
        }

        // Watch newly added roots
        for root in desired {
            if !self.watched_roots.contains(&root)
                && self.watcher.watch(&root, RecursiveMode::Recursive).is_ok()
            {
                self.watched_roots.insert(root);
            }
        }
    }

    /// Non-blocking poll for any debounced filesystem change batches.
    pub fn poll_batches(&self) -> Vec<WatchBatch> {
        let mut out = Vec::new();
        while let Ok(batch) = self.batch_rx.try_recv() {
            out.push(batch);
        }
        out
    }
}

fn spawn_debouncer(raw_rx: Receiver<Event>, batch_tx: Sender<WatchBatch>, window: Duration) {
    thread::Builder::new()
        .name("u3picasa-watch-debounce".into())
        .spawn(move || {
            let mut pending_upserts: HashSet<PathBuf> = HashSet::new();
            let mut pending_removes: HashSet<PathBuf> = HashSet::new();
            let mut deadline: Option<Instant> = None;

            loop {
                let wait = deadline
                    .map(|d| d.saturating_duration_since(Instant::now()))
                    .unwrap_or(Duration::from_secs(3600));

                match raw_rx.recv_timeout(wait) {
                    Ok(event) => {
                        let mut relevant = false;
                        match event.kind {
                            EventKind::Create(_) | EventKind::Modify(_) => {
                                for p in event.paths {
                                    if is_supported_image_path(&p) {
                                        if p.exists() {
                                            pending_removes.remove(&p);
                                            pending_upserts.insert(p);
                                        } else {
                                            pending_upserts.remove(&p);
                                            pending_removes.insert(p);
                                        }
                                        relevant = true;
                                    }
                                }
                            }
                            EventKind::Remove(_) => {
                                for p in event.paths {
                                    if is_supported_image_path(&p) {
                                        pending_upserts.remove(&p);
                                        pending_removes.insert(p);
                                        relevant = true;
                                    }
                                }
                            }
                            _ => {}
                        }
                        if relevant {
                            deadline = Some(Instant::now() + window);
                        }
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                        if !pending_upserts.is_empty() || !pending_removes.is_empty() {
                            let batch = WatchBatch {
                                upserted: pending_upserts.drain().collect(),
                                removed: pending_removes.drain().collect(),
                            };
                            if batch_tx.send(batch).is_err() {
                                break;
                            }
                        }
                        deadline = None;
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .ok();
}
