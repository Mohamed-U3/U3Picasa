//! Content-addressed, SIMD-accelerated disk thumbnail cache.
//!
//! Thumbnails are stored as high-speed JPEG files inside a 2-level hex fanout tree
//! (`<cache>/thumbs/<xx>/<hash>.jpg`) keyed by `(path, file_size, modified_ts, max_edge, edit_hash)`.
//! Because the key includes the photo's modification metadata and edit recipe hash,
//! stale thumbnails are automatically invalidated without manual cache purging.

use crate::IndexError;
use image::{DynamicImage, RgbImage};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use u3picasa_core::edit::EditParams;
use u3picasa_core::pipeline::{
    apply_edits, apply_exif_orientation, fast_resize_rgb, fast_resize_rgb_image,
};

/// Decoded RGBA8 pixel buffer ready for direct zero-copy upload to GPU textures (`egui::ColorImage`).
#[derive(Debug, Clone)]
pub struct DecodedRgba {
    /// Pixel width.
    pub width: usize,
    /// Pixel height.
    pub height: usize,
    /// Tightly packed `width * height * 4` RGBA8 bytes.
    pub pixels: Vec<u8>,
}

impl DecodedRgba {
    /// Converts an [`RgbImage`] into tightly packed RGBA8 pixels.
    pub fn from_rgb(rgb: &RgbImage) -> Self {
        let (w, h) = rgb.dimensions();
        let raw = rgb.as_raw();
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for chunk in raw.chunks_exact(3) {
            pixels.push(chunk[0]);
            pixels.push(chunk[1]);
            pixels.push(chunk[2]);
            pixels.push(255);
        }
        Self {
            width: w as usize,
            height: h as usize,
            pixels,
        }
    }
}

/// Persistent disk-backed thumbnail cache.
#[derive(Debug, Clone)]
pub struct ThumbnailCache {
    root: PathBuf,
    /// Default longest edge for grid thumbnails in pixels.
    pub thumb_edge: u32,
}

impl ThumbnailCache {
    /// Initializes a thumbnail cache at `root` with the given `thumb_edge` (recommended: `320`).
    pub fn new(root: PathBuf, thumb_edge: u32) -> Result<Self, IndexError> {
        fs::create_dir_all(&root)?;
        Ok(Self { root, thumb_edge })
    }

    /// Computes the deterministic content-addressed path for a thumbnail on disk.
    pub fn cache_path(
        &self,
        source_path: &Path,
        file_size: u64,
        modified_ts: i64,
        edit_fingerprint: u64,
    ) -> PathBuf {
        let mut hasher = blake3::Hasher::new();
        hasher.update(source_path.to_string_lossy().as_bytes());
        hasher.update(&file_size.to_le_bytes());
        hasher.update(&modified_ts.to_le_bytes());
        hasher.update(&self.thumb_edge.to_le_bytes());
        hasher.update(&edit_fingerprint.to_le_bytes());
        let hex = hasher.finalize().to_hex();
        let hex_str = hex.as_str();
        let shard = &hex_str[..2];
        self.root
            .join(shard)
            .join(format!("{}.jpg", &hex_str[..32]))
    }

    /// Loads a thumbnail from disk cache if present, or generates, caches, and returns it
    /// using SIMD-accelerated `fast_image_resize`.
    pub fn get_or_generate(
        &self,
        source_path: &Path,
        file_size: u64,
        modified_ts: i64,
        orientation: u8,
        edits: Option<&EditParams>,
    ) -> Result<DecodedRgba, IndexError> {
        let edit_fp = compute_edit_fingerprint(edits);
        let cached = self.cache_path(source_path, file_size, modified_ts, edit_fp);

        // Fast path: cached JPEG thumbnail hit (< 1 ms)
        if cached.exists() {
            if let Ok(img) = image::open(&cached) {
                return Ok(DecodedRgba::from_rgb(&img.to_rgb8()));
            }
        }

        // Slow path: decode source, apply EXIF orientation, SIMD resize, optional edit recipe
        let img = image::open(source_path).map_err(u3picasa_core::CoreError::from)?;
        let oriented = apply_exif_orientation(img, orientation);
        let mut thumb = fast_resize_rgb(&oriented, self.thumb_edge)?;

        if let Some(params) = edits {
            if !params.is_identity() {
                thumb = apply_edits(&thumb, params);
                thumb = fast_resize_rgb_image(&thumb, self.thumb_edge)?;
            }
        }

        // Persist atomically to disk cache (ignore non-fatal cache write races)
        let _ = write_jpeg_atomic(&cached, &thumb, 84);

        Ok(DecodedRgba::from_rgb(&thumb))
    }

    /// Loads a photo at full resolution or capped at `max_edge` (for instant Viewer/Editor proxy).
    pub fn load_oriented_rgb(
        source_path: &Path,
        orientation: u8,
        max_edge: Option<u32>,
    ) -> Result<RgbImage, IndexError> {
        let img = image::open(source_path).map_err(u3picasa_core::CoreError::from)?;
        let oriented = apply_exif_orientation(img, orientation);
        match max_edge {
            Some(edge) => Ok(fast_resize_rgb(&oriented, edge)?),
            None => Ok(oriented.to_rgb8()),
        }
    }
}

/// Computes a stable 64-bit hash of an optional [`EditParams`] recipe for cache invalidation.
pub fn compute_edit_fingerprint(edits: Option<&EditParams>) -> u64 {
    let Some(params) = edits else {
        return 0;
    };
    if params.is_identity() {
        return 0;
    }
    let json = serde_json::to_vec(params).unwrap_or_default();
    let hash = blake3::hash(&json);
    let bytes = hash.as_bytes();
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

fn write_jpeg_atomic(target: &Path, rgb: &RgbImage, quality: u8) -> Result<(), IndexError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension(format!("tmp.{}", std::process::id()));
    {
        let file = File::create(&tmp)?;
        let mut writer = BufWriter::new(file);
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, quality);
        enc.encode_image(&DynamicImage::ImageRgb8(rgb.clone()))
            .map_err(u3picasa_core::CoreError::from)?;
    }
    if fs::rename(&tmp, target).is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;
    use tempfile::TempDir;

    #[test]
    fn thumbnail_cache_generates_and_reuses_disk_entry() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("sample.png");
        let img = RgbImage::from_pixel(640, 360, Rgb([50, 140, 220]));
        img.save(&src).unwrap();

        let cache = ThumbnailCache::new(dir.path().join("thumbs"), 160).unwrap();
        let first = cache.get_or_generate(&src, 1000, 100, 1, None).unwrap();
        assert_eq!((first.width, first.height), (160, 90));

        let cached_file = cache.cache_path(&src, 1000, 100, 0);
        assert!(cached_file.exists());

        let second = cache.get_or_generate(&src, 1000, 100, 1, None).unwrap();
        assert_eq!((second.width, second.height), (160, 90));
    }
}
