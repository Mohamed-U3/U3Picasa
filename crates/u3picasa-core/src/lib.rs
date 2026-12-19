//! # `u3picasa-core`
//!
//! Core domain types, non-destructive image processing pipeline, EXIF parser,
//! perceptual/exact hashing, legacy Google Picasa 3 `.picasa.ini` importer,
//! and batch rename planning for **U3Picasa**.
//!
//! This crate has **zero GUI dependencies** and **zero database dependencies**,
//! making it fast to test, benchmark, and reuse across desktop, CLI, or headless tools.
//!
//! ## Key Modules
//!
//! - [`model`]: Canonical records (`PhotoRecord`, `ExifMetadata`, `Album`, `SearchFilter`, `DuplicateGroup`).
//! - [`edit`]: Serializable non-destructive [`edit::EditParams`] recipes and [`edit::EditHistory`] undo/redo stack.
//! - [`pipeline`]: Rayon-parallel pixel pipeline, SIMD resizing (`fast_image_resize`), "I'm Feeling Lucky" auto-enhance, RGB histograms, and export.
//! - [`exif`]: Fast EXIF metadata extraction and orientation handling.
//! - [`hash`]: Streaming BLAKE3 exact content hashing and 64-bit dHash perceptual duplicate clustering.
//! - [`picasa_ini`]: Compatibility reader for Google Picasa 3 `.picasa.ini` sidecar files.
//! - [`batch`]: Token-based batch rename planning and collision validation.
//!
//! ## Quick Example
//!
//! ```rust
//! use u3picasa_core::edit::EditParams;
//! use u3picasa_core::is_supported_image_extension;
//!
//! assert!(is_supported_image_extension("jpg"));
//! assert!(is_supported_image_extension("WEBP"));
//! assert!(!is_supported_image_extension("txt"));
//!
//! let mut edits = EditParams::default();
//! assert!(edits.is_identity());
//! edits.exposure = 0.35;
//! assert!(!edits.is_identity());
//! ```

pub mod batch;
pub mod edit;
pub mod exif;
pub mod hash;
pub mod model;
pub mod picasa_ini;
pub mod pipeline;

use std::path::Path;
use thiserror::Error;

/// File extensions recognized as supported raster image formats.
///
/// Extensions are lowercase and compared case-insensitively by
/// [`is_supported_image_extension`] and [`is_supported_image_path`].
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jfif", "jpe", "png", "webp", "gif", "bmp", "tif", "tiff", "ico", "tga", "qoi",
    "pnm", "pbm", "pgm", "ppm",
];

/// Errors produced by `u3picasa-core` operations.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Filesystem I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Image decoding or encoding failure.
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),

    /// SIMD image resize failure.
    #[error("Image resize error: {0}")]
    Resize(String),

    /// Invalid user parameter or batch pattern.
    #[error("Invalid parameter: {0}")]
    InvalidInput(String),
}

/// Returns `true` if the provided file extension (without leading dot) is a supported image format.
///
/// Comparison is ASCII case-insensitive.
///
/// ```rust
/// use u3picasa_core::is_supported_image_extension;
/// assert!(is_supported_image_extension("JPEG"));
/// assert!(is_supported_image_extension("png"));
/// assert!(!is_supported_image_extension("mp4"));
/// ```
#[inline]
pub fn is_supported_image_extension(ext: &str) -> bool {
    SUPPORTED_EXTENSIONS
        .iter()
        .any(|candidate| ext.eq_ignore_ascii_case(candidate))
}

/// Returns `true` if `path` has a supported image file extension.
#[inline]
pub fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(is_supported_image_extension)
}
