//! Content-addressed, SIMD-accelerated disk thumbnail cache and animated media loader.
//!
//! - **Grid Thumbnails**: Stored as fast JPEG files inside a 2-level hex fanout tree
//!   (`<cache>/thumbs/<xx>/<hash>.jpg`) keyed by `(path, file_size, modified_ts, max_edge, edit_hash)`.
//! - **Viewer Media ([`LoadedMedia`])**: Supports both static images (preserving full RGBA
//!   transparency for PNG/WebP/ICO) and **multi-frame animated GIF / animated WebP** playback
//!   with accurate per-frame timing delays.

use crate::IndexError;
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, DynamicImage, ImageFormat, ImageReader, RgbImage, RgbaImage};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::Duration;
use u3picasa_core::edit::EditParams;
use u3picasa_core::pipeline::{
    RgbHistogram, apply_edits, apply_exif_orientation, compute_histogram, fast_resize_rgb,
    fast_resize_rgb_image, open_image_smart,
};

/// Maximum animated frames decoded into GPU memory to protect RAM on massive video-length GIFs.
const MAX_ANIMATION_FRAMES: usize = 450;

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
    /// Converts an [`RgbImage`] into tightly packed opaque RGBA8 pixels.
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

    /// Wraps an [`RgbaImage`] directly, preserving alpha transparency.
    pub fn from_rgba_image(rgba: RgbaImage) -> Self {
        let (w, h) = rgba.dimensions();
        Self {
            width: w as usize,
            height: h as usize,
            pixels: rgba.into_raw(),
        }
    }
}

/// A single decoded animation frame with its display duration.
#[derive(Debug, Clone)]
pub struct AnimatedFrame {
    /// Frame RGBA8 pixels (alpha preserved).
    pub rgba: DecodedRgba,
    /// Native display duration of this frame.
    pub delay: Duration,
}

/// Decoded image payload for the Photo Viewer (either a single frame or an animated sequence).
#[derive(Debug, Clone)]
pub enum LoadedMedia {
    /// Single static image frame (with full alpha transparency preserved when unedited).
    Static {
        /// RGBA8 pixel buffer.
        rgba: DecodedRgba,
        /// Precomputed RGB + luminance histogram.
        histogram: RgbHistogram,
    },
    /// Multi-frame animated GIF or animated WebP sequence.
    Animated {
        /// Ordered sequence of animation frames with native delays.
        frames: Vec<AnimatedFrame>,
        /// Histogram computed from the first frame.
        histogram: RgbHistogram,
    },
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
            if let Ok(img) = open_image_smart(&cached) {
                return Ok(DecodedRgba::from_rgb(&img.to_rgb8()));
            }
        }

        // Slow path: decode source (magic-byte sniffing), apply EXIF orientation, SIMD resize
        let img = open_image_smart(source_path)?;
        let oriented = apply_exif_orientation(img, orientation);
        let mut thumb = fast_resize_rgb(&oriented, self.thumb_edge)?;

        if let Some(params) = edits {
            if !params.is_identity() {
                thumb = apply_edits(&thumb, params);
                thumb = fast_resize_rgb_image(&thumb, self.thumb_edge)?;
            }
        }

        let _ = write_jpeg_atomic(&cached, &thumb, 84);
        Ok(DecodedRgba::from_rgb(&thumb))
    }

    /// Loads a photo at full resolution or capped at `max_edge` (for Editor proxy rendering).
    pub fn load_oriented_rgb(
        source_path: &Path,
        orientation: u8,
        max_edge: Option<u32>,
    ) -> Result<RgbImage, IndexError> {
        let img = open_image_smart(source_path)?;
        let oriented = apply_exif_orientation(img, orientation);
        match max_edge {
            Some(edge) => Ok(fast_resize_rgb(&oriented, edge)?),
            None => Ok(oriented.to_rgb8()),
        }
    }

    /// Loads media for the Photo Viewer, decoding animated GIFs & animated WebPs into all frames
    /// and preserving RGBA transparency for PNG/WebP/GIF static images.
    pub fn load_viewer_media(
        source_path: &Path,
        orientation: u8,
        max_edge: u32,
        edits: &EditParams,
    ) -> Result<LoadedMedia, IndexError> {
        // Sniff actual container format via magic bytes
        let guessed_fmt = ImageReader::open(source_path)
            .ok()
            .and_then(|r| r.with_guessed_format().ok())
            .and_then(|r| r.format());

        // 1. Animated GIF path
        if guessed_fmt == Some(ImageFormat::Gif) {
            if let Ok(Some(animated)) = try_decode_animated_gif(source_path, max_edge, edits) {
                return Ok(animated);
            }
        }

        // 2. Animated WebP path
        if guessed_fmt == Some(ImageFormat::WebP) {
            if let Ok(Some(animated)) = try_decode_animated_webp(source_path, max_edge, edits) {
                return Ok(animated);
            }
        }

        // 3. Static image path (preserves RGBA alpha when unedited!)
        let decoded = open_image_smart(source_path)?;
        let oriented = apply_exif_orientation(decoded, orientation);

        if edits.is_identity() && oriented.color().has_alpha() {
            let rgba_img = fast_resize_rgba_image(&oriented.to_rgba8(), max_edge)?;
            let rgb_for_hist = DynamicImage::ImageRgba8(rgba_img.clone()).to_rgb8();
            let histogram = compute_histogram(&rgb_for_hist);
            Ok(LoadedMedia::Static {
                rgba: DecodedRgba::from_rgba_image(rgba_img),
                histogram,
            })
        } else {
            let base_rgb = fast_resize_rgb(&oriented, max_edge)?;
            let final_rgb = if edits.is_identity() {
                base_rgb
            } else {
                apply_edits(&base_rgb, edits)
            };
            let histogram = compute_histogram(&final_rgb);
            Ok(LoadedMedia::Static {
                rgba: DecodedRgba::from_rgb(&final_rgb),
                histogram,
            })
        }
    }
}

fn try_decode_animated_gif(
    path: &Path,
    max_edge: u32,
    edits: &EditParams,
) -> Result<Option<LoadedMedia>, IndexError> {
    let file = File::open(path)?;
    let decoder = GifDecoder::new(BufReader::new(file)).map_err(u3picasa_core::CoreError::from)?;
    collect_animation_frames(decoder.into_frames(), max_edge, edits)
}

fn try_decode_animated_webp(
    path: &Path,
    max_edge: u32,
    edits: &EditParams,
) -> Result<Option<LoadedMedia>, IndexError> {
    let file = File::open(path)?;
    let decoder = WebPDecoder::new(BufReader::new(file)).map_err(u3picasa_core::CoreError::from)?;
    if !decoder.has_animation() {
        return Ok(None);
    }
    collect_animation_frames(decoder.into_frames(), max_edge, edits)
}

fn collect_animation_frames(
    frames_iter: image::Frames<'_>,
    max_edge: u32,
    edits: &EditParams,
) -> Result<Option<LoadedMedia>, IndexError> {
    let anim_max_edge = max_edge.min(1600);
    let mut frames: Vec<AnimatedFrame> = Vec::new();
    let mut first_hist: Option<RgbHistogram> = None;

    for frame_res in frames_iter.take(MAX_ANIMATION_FRAMES) {
        let Ok(frame) = frame_res else {
            break;
        };
        let (num, den) = frame.delay().numer_denom_ms();
        let raw_ms = if den == 0 {
            100u32
        } else {
            (num as f64 / den as f64).round() as u32
        };
        // Standard browser/Picasa GIF rule: 0ms or <20ms delays default to 100ms
        let delay_ms = if raw_ms < 20 { 100 } else { raw_ms.min(5000) };
        let delay = Duration::from_millis(delay_ms as u64);

        let rgba_buf = frame.into_buffer();
        let resized = fast_resize_rgba_image(&rgba_buf, anim_max_edge)?;

        let decoded_rgba = if edits.is_identity() {
            if first_hist.is_none() {
                let rgb = DynamicImage::ImageRgba8(resized.clone()).to_rgb8();
                first_hist = Some(compute_histogram(&rgb));
            }
            DecodedRgba::from_rgba_image(resized)
        } else {
            let rgb = DynamicImage::ImageRgba8(resized).to_rgb8();
            let edited = apply_edits(&rgb, edits);
            if first_hist.is_none() {
                first_hist = Some(compute_histogram(&edited));
            }
            DecodedRgba::from_rgb(&edited)
        };

        frames.push(AnimatedFrame {
            rgba: decoded_rgba,
            delay,
        });
    }

    if frames.len() <= 1 {
        return Ok(None);
    }

    let histogram = first_hist.unwrap_or(RgbHistogram {
        r: [0; 256],
        g: [0; 256],
        b: [0; 256],
        luma: [0; 256],
        peak: 1,
    });

    Ok(Some(LoadedMedia::Animated { frames, histogram }))
}

/// SIMD-accelerated proportional downscale preserving full RGBA8 alpha transparency.
fn fast_resize_rgba_image(rgba: &RgbaImage, max_edge: u32) -> Result<RgbaImage, IndexError> {
    let (src_w, src_h) = rgba.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err(u3picasa_core::CoreError::Resize("Zero-dimension image".into()).into());
    }
    let longest = src_w.max(src_h);
    if longest <= max_edge || max_edge == 0 {
        return Ok(rgba.clone());
    }

    let scale = max_edge as f64 / longest as f64;
    let dst_w = ((src_w as f64 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f64 * scale).round() as u32).max(1);

    let src_image = ImageRef::new(src_w, src_h, rgba.as_raw(), PixelType::U8x4)
        .map_err(|e| u3picasa_core::CoreError::Resize(e.to_string()))?;
    let mut dst_image = Image::new(dst_w, dst_h, PixelType::U8x4);

    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
        fast_image_resize::FilterType::Bilinear,
    ));
    resizer
        .resize(&src_image, &mut dst_image, Some(&options))
        .map_err(|e| u3picasa_core::CoreError::Resize(e.to_string()))?;

    RgbaImage::from_raw(dst_w, dst_h, dst_image.into_vec()).ok_or_else(|| {
        u3picasa_core::CoreError::Resize("Failed to construct RgbaImage".into()).into()
    })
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
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame, Rgb, Rgba};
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

    #[test]
    fn viewer_media_decodes_multi_frame_animated_gif() {
        let dir = TempDir::new().unwrap();
        let gif_path = dir.path().join("anim.gif");
        {
            let file = File::create(&gif_path).unwrap();
            let mut enc = GifEncoder::new(file);
            for i in 0..4u8 {
                let buf = RgbaImage::from_pixel(48, 32, Rgba([i * 60, 120, 220, 255]));
                let frame = Frame::from_parts(buf, 0, 0, Delay::from_numer_denom_ms(80, 1));
                enc.encode_frame(frame).unwrap();
            }
        }

        let media =
            ThumbnailCache::load_viewer_media(&gif_path, 1, 1600, &EditParams::default()).unwrap();

        match media {
            LoadedMedia::Animated { frames, .. } => {
                assert_eq!(frames.len(), 4);
                assert_eq!((frames[0].rgba.width, frames[0].rgba.height), (48, 32));
                assert!(frames[0].delay >= Duration::from_millis(60));
            }
            LoadedMedia::Static { .. } => panic!("Expected animated GIF to decode multiple frames"),
        }
    }
}
