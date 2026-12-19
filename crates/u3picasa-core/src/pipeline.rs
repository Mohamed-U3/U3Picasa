//! High-performance non-destructive image processing pipeline.
//!
//! Uses `fast_image_resize` for SIMD-accelerated thumbnail/proxy generation and `rayon`
//! row-parallel processing for real-time tone/color/effect adjustments, histogram computation,
//! "I'm Feeling Lucky" auto-enhance, and full-resolution export.

use crate::CoreError;
use crate::edit::{ColorEffect, CropRect, EditParams};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{DynamicImage, ImageFormat, ImageReader, RgbImage, imageops};
use rayon::prelude::*;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// 256-bin RGB + luminance histogram for the Photo Viewer & Editor inspector.
#[derive(Debug, Clone)]
pub struct RgbHistogram {
    /// Red channel bin counts.
    pub r: [u32; 256],
    /// Green channel bin counts.
    pub g: [u32; 256],
    /// Blue channel bin counts.
    pub b: [u32; 256],
    /// Rec.709 luminance bin counts.
    pub luma: [u32; 256],
    /// Peak count across channels (excluding extreme clipped bins 0 and 255 when possible) for scaling.
    pub peak: u32,
}

/// Output format for non-destructive export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// JPEG with quality `1..=100`.
    Jpeg {
        /// Encoder quality (`85..=95` recommended).
        quality: u8,
    },
    /// Lossless PNG.
    Png,
    /// Lossless/standard WebP.
    Webp,
}

impl ExportFormat {
    /// File extension associated with this format.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg { .. } => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
        }
    }
}

/// Options controlling photo export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOptions {
    /// Target image file format.
    pub format: ExportFormat,
    /// Optional maximum edge size in pixels (preserves aspect ratio; never upscales).
    pub max_edge: Option<u32>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::Jpeg { quality: 92 },
            max_edge: None,
        }
    }
}

/// Decodes an image from disk by sniffing its magic bytes rather than trusting only the file
/// extension.
///
/// This gracefully opens misnamed web downloads (e.g., WebP or PNG files saved with a `.jpg`
/// extension) as well as `.jfif` and `.jpe` JPEG variants.
pub fn open_image_smart(path: &Path) -> Result<DynamicImage, CoreError> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    Ok(reader.decode()?)
}

/// Reads image `(width, height)` from file headers only using magic-byte format detection.
pub fn read_image_dimensions_smart(path: &Path) -> Result<(u32, u32), CoreError> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    Ok(reader.into_dimensions()?)
}

/// Applies EXIF Orientation tags (`1..=8`) so photos render upright.
pub fn apply_exif_orientation(img: DynamicImage, orientation: u8) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// Returns `(width, height)` after applying EXIF orientation tag `1..=8`.
#[inline]
pub const fn oriented_dimensions(width: u32, height: u32, orientation: u8) -> (u32, u32) {
    match orientation {
        5..=8 => (height, width),
        _ => (width, height),
    }
}

/// Resizes an image proportionally so its longest side is at most `max_edge`, using
/// SIMD-accelerated `fast_image_resize`.
///
/// Images already smaller than or equal to `max_edge` are returned directly as RGB8 without upscaling.
pub fn fast_resize_rgb(img: &DynamicImage, max_edge: u32) -> Result<RgbImage, CoreError> {
    let rgb = img.to_rgb8();
    fast_resize_rgb_image(&rgb, max_edge)
}

/// SIMD-accelerated proportional downscale operating directly on an [`RgbImage`].
pub fn fast_resize_rgb_image(rgb: &RgbImage, max_edge: u32) -> Result<RgbImage, CoreError> {
    let (src_w, src_h) = rgb.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err(CoreError::Resize("Zero-dimension image".into()));
    }
    let longest = src_w.max(src_h);
    if longest <= max_edge || max_edge == 0 {
        return Ok(rgb.clone());
    }

    let scale = max_edge as f64 / longest as f64;
    let dst_w = ((src_w as f64 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f64 * scale).round() as u32).max(1);

    let src_image = ImageRef::new(src_w, src_h, rgb.as_raw(), PixelType::U8x3)
        .map_err(|e| CoreError::Resize(e.to_string()))?;
    let mut dst_image = Image::new(dst_w, dst_h, PixelType::U8x3);

    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
        fast_image_resize::FilterType::Bilinear,
    ));
    resizer
        .resize(&src_image, &mut dst_image, Some(&options))
        .map_err(|e| CoreError::Resize(e.to_string()))?;

    RgbImage::from_raw(dst_w, dst_h, dst_image.into_vec())
        .ok_or_else(|| CoreError::Resize("Failed to construct RgbImage from resized buffer".into()))
}

/// Computes a 256-bin RGB + luminance histogram for an [`RgbImage`].
pub fn compute_histogram(img: &RgbImage) -> RgbHistogram {
    let mut r = [0u32; 256];
    let mut g = [0u32; 256];
    let mut b = [0u32; 256];
    let mut luma = [0u32; 256];

    // Stride-sample very large images for instant UI responsiveness while staying accurate
    let raw = img.as_raw();
    let pixel_count = raw.len() / 3;
    let step = (pixel_count / 200_000).max(1);

    let mut idx = 0;
    while idx < pixel_count {
        let base = idx * 3;
        let pr = raw[base];
        let pg = raw[base + 1];
        let pb = raw[base + 2];
        let l = ((pr as u32 * 54 + pg as u32 * 183 + pb as u32 * 19) >> 8).min(255) as usize;
        r[pr as usize] += 1;
        g[pg as usize] += 1;
        b[pb as usize] += 1;
        luma[l] += 1;
        idx += step;
    }

    let mut peak = 1u32;
    for i in 2..254 {
        peak = peak.max(r[i]).max(g[i]).max(b[i]).max(luma[i]);
    }

    RgbHistogram {
        r,
        g,
        b,
        luma,
        peak,
    }
}

/// Computes Picasa's iconic **"I'm Feeling Lucky"** one-click auto-enhance parameters.
///
/// Analyzes the luminance distribution (2nd / 98th percentile dynamic range) and RGB channel
/// averages (mild Gray-World white balance) to produce natural, non-destructive [`EditParams`]
/// preserving existing geometry (rotation/crop/straighten).
pub fn compute_auto_enhance(img: &RgbImage, existing: &EditParams) -> EditParams {
    let hist = compute_histogram(img);
    let total: u64 = hist.luma.iter().map(|&v| v as u64).sum();
    if total == 0 {
        return existing.clone();
    }

    let mut p_low = 0u32;
    let mut p_high = 255u32;
    let low_target = total / 50; // 2%
    let high_target = total * 49 / 50; // 98%
    let mut acc = 0u64;
    let mut found_low = false;

    for (bin, &count) in hist.luma.iter().enumerate() {
        acc += count as u64;
        if !found_low && acc >= low_target {
            p_low = bin as u32;
            found_low = true;
        }
        if acc >= high_target {
            p_high = bin as u32;
            break;
        }
    }

    // Channel means for subtle white balance correction
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    for i in 0..256 {
        sum_r += i as u64 * hist.r[i] as u64;
        sum_g += i as u64 * hist.g[i] as u64;
        sum_b += i as u64 * hist.b[i] as u64;
    }
    let mean_r = sum_r as f32 / total as f32;
    let mean_g = sum_g as f32 / total as f32;
    let mean_b = sum_b as f32 / total as f32;
    let mean_luma = (mean_r * 0.2126 + mean_g * 0.7152 + mean_b * 0.0722) / 255.0;

    // Gentle exposure correction toward balanced midtones (~0.48)
    let exposure = ((0.48 - mean_luma) * 0.85).clamp(-0.6, 0.7);

    // Gentle contrast boost if dynamic range is compressed
    let span = (p_high.saturating_sub(p_low)) as f32 / 255.0;
    let contrast = if span < 0.78 {
        ((0.82 - span) * 0.75).clamp(0.05, 0.35)
    } else {
        0.08
    };

    // Subtle Fill Light if deep shadows dominate
    let shadows = if p_low < 15 && mean_luma < 0.42 {
        0.22
    } else {
        0.08
    };

    // Subtle Gray-World temperature nudge (capped gently so sunsets stay warm!)
    let rb_diff = (mean_b - mean_r) / 255.0;
    let temperature = (rb_diff * 0.45).clamp(-0.22, 0.22);

    let mut out = existing.clone();
    out.exposure = exposure;
    out.contrast = contrast;
    out.shadows = shadows;
    out.highlights = -0.05;
    out.saturation = 0.12;
    out.temperature = temperature;
    out.sharpen = 0.15;
    out.clamp();
    out
}

/// Applies the full non-destructive [`EditParams`] pipeline to `source` and returns a new [`RgbImage`].
///
/// The color/tone stage is fused into a single Rayon-parallel pass over image rows so interactive
/// previews update in a few milliseconds.
pub fn apply_edits(source: &RgbImage, params: &EditParams) -> RgbImage {
    if params.is_identity() {
        return source.clone();
    }

    // 1. Geometry: 90-degree rotations + flips
    let mut img = match params.rotation_quarters % 4 {
        1 => imageops::rotate90(source),
        2 => imageops::rotate180(source),
        3 => imageops::rotate270(source),
        _ => source.clone(),
    };
    if params.flip_horizontal {
        img = imageops::flip_horizontal(&img);
    }
    if params.flip_vertical {
        img = imageops::flip_vertical(&img);
    }

    // 2. Fine horizon straighten (bilinear interpolation + auto-inscribed zoom to avoid black corners)
    if params.straighten_deg.abs() > 0.05 {
        img = straighten_inscribed(&img, params.straighten_deg);
    }

    // 3. Normalized crop
    if let Some(crop) = params.crop {
        if !crop.is_full() {
            img = apply_crop(&img, crop);
        }
    }

    // 4. Fused Rayon-parallel tonal, white-balance, saturation, effect & vignette pass
    let has_pixel_ops = params.exposure.abs() > 1e-4
        || params.contrast.abs() > 1e-4
        || params.highlights.abs() > 1e-4
        || params.shadows.abs() > 1e-4
        || params.saturation.abs() > 1e-4
        || params.temperature.abs() > 1e-4
        || params.tint.abs() > 1e-4
        || params.vignette > 1e-4
        || params.effect != ColorEffect::None;

    if has_pixel_ops {
        apply_pixel_adjustments_in_place(&mut img, params);
    }

    // 5. Optional unsharp-mask sharpening
    if params.sharpen > 1e-3 {
        img = apply_unsharp_mask(&img, params.sharpen);
    }

    img
}

fn apply_crop(img: &RgbImage, crop: CropRect) -> RgbImage {
    let (w, h) = img.dimensions();
    let c = CropRect::clamped(crop.x, crop.y, crop.w, crop.h);
    let x0 = ((c.x * w as f32).round() as u32).min(w.saturating_sub(1));
    let y0 = ((c.y * h as f32).round() as u32).min(h.saturating_sub(1));
    let cw = ((c.w * w as f32).round() as u32).clamp(1, w - x0);
    let ch = ((c.h * h as f32).round() as u32).clamp(1, h - y0);
    imageops::crop_imm(img, x0, y0, cw, ch).to_image()
}

fn straighten_inscribed(img: &RgbImage, angle_deg: f32) -> RgbImage {
    let (w, h) = img.dimensions();
    if w < 4 || h < 4 {
        return img.clone();
    }

    let theta = angle_deg.to_radians();
    let cos_t = theta.cos();
    let sin_t = theta.sin();
    let abs_cos = cos_t.abs();
    let abs_sin = sin_t.abs();

    // Scale inward so rotated image cleanly fills frame without black triangular borders
    let wf = w as f32;
    let hf = h as f32;
    let zoom = (abs_cos + abs_sin * (hf / wf)).max(abs_cos + abs_sin * (wf / hf));
    let inv_zoom = 1.0 / zoom.max(1.0);

    let cx = (wf - 1.0) * 0.5;
    let cy = (hf - 1.0) * 0.5;
    let src_raw = img.as_raw();
    let stride = (w * 3) as usize;
    let mut dst_buf = vec![0u8; (w * h * 3) as usize];

    dst_buf
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = (y as f32 - cy) * inv_zoom;
            for x in 0..w as usize {
                let dx = (x as f32 - cx) * inv_zoom;
                let sx = (dx * cos_t + dy * sin_t + cx).clamp(0.0, wf - 1.001);
                let sy = (-dx * sin_t + dy * cos_t + cy).clamp(0.0, hf - 1.001);

                let x0 = sx.floor() as usize;
                let y0 = sy.floor() as usize;
                let x1 = (x0 + 1).min(w as usize - 1);
                let y1 = (y0 + 1).min(h as usize - 1);
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;

                let i00 = y0 * stride + x0 * 3;
                let i10 = y0 * stride + x1 * 3;
                let i01 = y1 * stride + x0 * 3;
                let i11 = y1 * stride + x1 * 3;

                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;

                let out = x * 3;
                for c in 0..3 {
                    let val = src_raw[i00 + c] as f32 * w00
                        + src_raw[i10 + c] as f32 * w10
                        + src_raw[i01 + c] as f32 * w01
                        + src_raw[i11 + c] as f32 * w11;
                    row[out + c] = val.round().clamp(0.0, 255.0) as u8;
                }
            }
        });

    RgbImage::from_raw(w, h, dst_buf).unwrap_or_else(|| img.clone())
}

fn apply_pixel_adjustments_in_place(img: &mut RgbImage, p: &EditParams) {
    let (w, h) = img.dimensions();
    let exp_mult = 2.0f32.powf(p.exposure);
    let contrast_slope = (1.0 + p.contrast).max(0.05);
    let sat_mult = (1.0 + p.saturation).max(0.0);
    let temp = p.temperature;
    let tint = p.tint;
    let shadows = p.shadows;
    let highlights = p.highlights;
    let vignette = p.vignette;
    let effect = p.effect;

    let inv_half_w = 2.0 / (w.max(1) as f32);
    let inv_half_h = 2.0 / (h.max(1) as f32);
    let stride = (w * 3) as usize;

    img.as_mut()
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = y as f32 * inv_half_h - 1.0;
            let ny2 = ny * ny;

            for x in 0..w as usize {
                let idx = x * 3;
                let mut r = row[idx] as f32 * (1.0 / 255.0);
                let mut g = row[idx + 1] as f32 * (1.0 / 255.0);
                let mut b = row[idx + 2] as f32 * (1.0 / 255.0);

                // Exposure
                r *= exp_mult;
                g *= exp_mult;
                b *= exp_mult;

                // White balance (temperature + tint)
                if temp.abs() > 1e-4 || tint.abs() > 1e-4 {
                    r *= 1.0 + temp * 0.28 + tint * 0.10;
                    g *= 1.0 - tint * 0.16;
                    b *= 1.0 - temp * 0.28 + tint * 0.10;
                }

                // Fill Light (shadows) & Highlights recovery
                if shadows.abs() > 1e-4 || highlights.abs() > 1e-4 {
                    let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
                    let shadow_weight = (1.0 - luma) * (1.0 - luma);
                    let high_weight = luma * luma;
                    let delta = shadows * 0.38 * shadow_weight + highlights * 0.35 * high_weight;
                    r += delta;
                    g += delta;
                    b += delta;
                }

                // Contrast around mid-gray 0.5
                if p.contrast.abs() > 1e-4 {
                    r = (r - 0.5) * contrast_slope + 0.5;
                    g = (g - 0.5) * contrast_slope + 0.5;
                    b = (b - 0.5) * contrast_slope + 0.5;
                }

                // Saturation
                if p.saturation.abs() > 1e-4 {
                    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    r = luma + (r - luma) * sat_mult;
                    g = luma + (g - luma) * sat_mult;
                    b = luma + (b - luma) * sat_mult;
                }

                // Stylized Picasa effects
                match effect {
                    ColorEffect::None => {}
                    ColorEffect::BlackAndWhite => {
                        let l = 0.299 * r + 0.587 * g + 0.114 * b;
                        r = l;
                        g = l;
                        b = l;
                    }
                    ColorEffect::HighContrastBw => {
                        let l = 0.299 * r + 0.587 * g + 0.114 * b;
                        let s = ((l - 0.5) * 1.55 + 0.5).clamp(0.0, 1.0);
                        r = s;
                        g = s;
                        b = s;
                    }
                    ColorEffect::Sepia => {
                        let sr = r * 0.393 + g * 0.769 + b * 0.189;
                        let sg = r * 0.349 + g * 0.686 + b * 0.168;
                        let sb = r * 0.272 + g * 0.534 + b * 0.131;
                        r = sr;
                        g = sg;
                        b = sb;
                    }
                    ColorEffect::Warmify => {
                        r = r * 1.10 + 0.025;
                        g = g * 1.03 + 0.008;
                        b *= 0.90;
                    }
                    ColorEffect::CoolTone => {
                        r *= 0.92;
                        g = g * 1.01 + 0.005;
                        b = b * 1.12 + 0.025;
                    }
                    ColorEffect::Invert => {
                        r = 1.0 - r.clamp(0.0, 1.0);
                        g = 1.0 - g.clamp(0.0, 1.0);
                        b = 1.0 - b.clamp(0.0, 1.0);
                    }
                }

                // Radial Vignette
                if vignette > 1e-4 {
                    let nx = x as f32 * inv_half_w - 1.0;
                    let dist2 = (nx * nx + ny2) * 0.5;
                    let falloff = (1.0 - vignette * 0.85 * dist2 * dist2).clamp(0.15, 1.0);
                    r *= falloff;
                    g *= falloff;
                    b *= falloff;
                }

                row[idx] = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                row[idx + 1] = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                row[idx + 2] = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        });
}

/// Fast 3x3 unsharp-mask sharpen filter parallelized across rows.
fn apply_unsharp_mask(img: &RgbImage, amount: f32) -> RgbImage {
    let (w, h) = img.dimensions();
    if w < 3 || h < 3 {
        return img.clone();
    }
    let strength = amount * 1.4;
    let src = img.as_raw();
    let stride = (w * 3) as usize;
    let mut dst = src.to_vec();

    dst.par_chunks_mut(stride).enumerate().for_each(|(y, row)| {
        if y == 0 || y + 1 >= h as usize {
            return;
        }
        let prev = (y - 1) * stride;
        let curr = y * stride;
        let next = (y + 1) * stride;
        for x in 1..(w as usize - 1) {
            let c0 = x * 3;
            let left = (x - 1) * 3;
            let right = (x + 1) * 3;
            for ch in 0..3 {
                let center = src[curr + c0 + ch] as f32;
                let blur = (src[prev + left + ch] as f32
                    + src[prev + c0 + ch] as f32
                    + src[prev + right + ch] as f32
                    + src[curr + left + ch] as f32
                    + center
                    + src[curr + right + ch] as f32
                    + src[next + left + ch] as f32
                    + src[next + c0 + ch] as f32
                    + src[next + right + ch] as f32)
                    * (1.0 / 9.0);
                let sharpened = center + (center - blur) * strength;
                row[c0 + ch] = sharpened.round().clamp(0.0, 255.0) as u8;
            }
        }
    });

    RgbImage::from_raw(w, h, dst).unwrap_or_else(|| img.clone())
}

/// Renders a photo from disk at full resolution with EXIF orientation, non-destructive
/// [`EditParams`], and optional resize, saving the result to `dst_path`.
///
/// The original source file at `src_path` is strictly read-only and never modified.
pub fn export_photo(
    src_path: &Path,
    dst_path: &Path,
    exif_orientation: u8,
    params: &EditParams,
    options: ExportOptions,
) -> Result<(), CoreError> {
    if src_path == dst_path {
        return Err(CoreError::InvalidInput(
            "Export destination must not overwrite the original photo".into(),
        ));
    }

    let decoded = open_image_smart(src_path)?;
    let oriented = apply_exif_orientation(decoded, exif_orientation);
    let mut rgb = apply_edits(&oriented.to_rgb8(), params);

    if let Some(max_edge) = options.max_edge {
        rgb = fast_resize_rgb_image(&rgb, max_edge)?;
    }

    if let Some(parent) = dst_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let file = File::create(dst_path)?;
    let mut writer = BufWriter::new(file);

    match options.format {
        ExportFormat::Jpeg { quality } => {
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut writer,
                quality.clamp(1, 100),
            );
            enc.encode_image(&DynamicImage::ImageRgb8(rgb))?;
        }
        ExportFormat::Png => {
            DynamicImage::ImageRgb8(rgb).write_to(&mut writer, ImageFormat::Png)?;
        }
        ExportFormat::Webp => {
            DynamicImage::ImageRgb8(rgb).write_to(&mut writer, ImageFormat::WebP)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn gradient_image(w: u32, h: u32) -> RgbImage {
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(
                    x,
                    y,
                    Rgb([
                        ((x * 255) / w.max(1)) as u8,
                        ((y * 255) / h.max(1)) as u8,
                        120,
                    ]),
                );
            }
        }
        img
    }

    #[test]
    fn identity_edit_returns_exact_copy() {
        let img = gradient_image(64, 48);
        let out = apply_edits(&img, &EditParams::default());
        assert_eq!(out.dimensions(), img.dimensions());
        assert_eq!(out.as_raw(), img.as_raw());
    }

    #[test]
    fn rotation_crop_and_effects_work() {
        let img = gradient_image(80, 40);
        let mut p = EditParams::default();
        p.rotate_cw();
        p.exposure = 0.25;
        p.shadows = 0.2;
        p.vignette = 0.4;
        p.sharpen = 0.5;
        p.effect = ColorEffect::Sepia;
        p.crop = Some(CropRect::clamped(0.1, 0.1, 0.5, 0.5));

        let out = apply_edits(&img, &p);
        // After 90 deg rotation: 40x80, then 50% crop -> 20x40
        assert_eq!(out.dimensions(), (20, 40));
    }

    #[test]
    fn auto_enhance_produces_valid_clamped_params() {
        let img = gradient_image(64, 64);
        let enhanced = compute_auto_enhance(&img, &EditParams::default());
        assert!(!enhanced.is_identity());
        assert!((-2.0..=2.0).contains(&enhanced.exposure));
    }

    #[test]
    fn simd_resize_preserves_aspect_ratio() {
        let img = gradient_image(200, 100);
        let resized = fast_resize_rgb_image(&img, 50).unwrap();
        assert_eq!(resized.dimensions(), (50, 25));
    }
}
