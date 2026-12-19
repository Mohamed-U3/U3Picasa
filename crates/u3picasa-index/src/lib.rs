//! # `u3picasa-index`
//!
//! Ultra-fast indexing, storage, live filesystem watching, and SIMD-accelerated thumbnail
//! caching engine powering **U3Picasa**.
//!
//! ## Architecture Highlights
//!
//! - **Parallel Scanner ([`scanner`])**: Work-stealing `rayon` directory traversal with
//!   header-only dimension reading (`image::image_dimensions`), incremental `(size, mtime)`
//!   diffing, and automatic legacy `.picasa.ini` metadata import.
//! - **SQLite WAL + FTS5 Catalog ([`db::CatalogDb`])**: Tuned SQLite database using WAL mode,
//!   64 MiB page cache, memory-mapped I/O, batch transactions, and an FTS5 full-text index
//!   for sub-millisecond instant search across filenames, folders, cameras, captions, and tags.
//! - **SIMD Disk Thumbnail Cache ([`thumb_cache::ThumbnailCache`])**: Content-addressed,
//!   2-level sharded JPEG thumbnail cache generated with `fast_image_resize` SIMD kernels.
//! - **Live Watcher ([`watcher::LibraryWatcher`])**: Debounced cross-platform filesystem
//!   watcher (`notify`) that detects added, modified, renamed, and deleted photos in real time.

pub mod db;
pub mod scanner;
pub mod thumb_cache;
pub mod watcher;

use directories::ProjectDirs;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Errors returned by indexing, database, caching, and filesystem watcher operations.
#[derive(Debug, Error)]
pub enum IndexError {
    /// SQLite database error.
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Filesystem I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Core image processing error.
    #[error("Core error: {0}")]
    Core(#[from] u3picasa_core::CoreError),

    /// JSON serialization error for edit recipes.
    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// Filesystem watcher error.
    #[error("Watcher error: {0}")]
    Notify(#[from] notify::Error),

    /// Platform storage directory discovery failed.
    #[error("Could not determine platform application directories")]
    NoAppDirs,
}

/// Platform-appropriate paths for U3Picasa's persistent catalog and thumbnail cache.
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Directory containing the SQLite catalog database (`catalog.sqlite`).
    pub data_dir: PathBuf,
    /// Directory containing the sharded disk thumbnail cache (`thumbs/`).
    pub cache_dir: PathBuf,
}

impl AppPaths {
    /// Resolves standard OS application data and cache directories (e.g., `%LOCALAPPDATA%\U3Picasa`
    /// on Windows, `~/.local/share/u3picasa` & `~/.cache/u3picasa` on Linux,
    /// `~/Library/Application Support` & `~/Library/Caches` on macOS).
    pub fn resolve() -> Result<Self, IndexError> {
        let dirs = ProjectDirs::from("com", "U3Picasa", "U3Picasa").ok_or(IndexError::NoAppDirs)?;
        let data_dir = dirs.data_local_dir().to_path_buf();
        let cache_dir = dirs.cache_dir().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(&cache_dir)?;
        Ok(Self {
            data_dir,
            cache_dir,
        })
    }

    /// Creates isolated paths rooted inside `base_dir` (ideal for tests and portable mode).
    pub fn from_root(base_dir: &Path) -> Result<Self, IndexError> {
        let data_dir = base_dir.join("data");
        let cache_dir = base_dir.join("cache");
        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(&cache_dir)?;
        Ok(Self {
            data_dir,
            cache_dir,
        })
    }

    /// Full path to the SQLite catalog file.
    pub fn catalog_db_path(&self) -> PathBuf {
        self.data_dir.join("catalog.sqlite")
    }

    /// Full path to the thumbnail cache root folder.
    pub fn thumbnails_dir(&self) -> PathBuf {
        self.cache_dir.join("thumbs")
    }
}
