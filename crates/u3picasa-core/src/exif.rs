//! Fast EXIF metadata extraction using `kamadak-exif`.
//!
//! Only the file header bytes required by the container format (JPEG/TIFF/WebP/HEIF)
//! are read via a small buffered reader, keeping scan latency minimal.

use crate::model::ExifMetadata;
use chrono::NaiveDateTime;
use exif::{In, Tag, Value};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Extracts EXIF metadata from `path`.
///
/// Formats without EXIF headers (e.g., PNG, BMP, GIF) or malformed headers gracefully
/// return default [`ExifMetadata`] with `orientation = 1`.
pub fn extract_exif(path: &Path) -> ExifMetadata {
    let mut meta = ExifMetadata {
        orientation: 1,
        ..Default::default()
    };

    let Ok(file) = File::open(path) else {
        return meta;
    };
    let mut reader = BufReader::with_capacity(16 * 1024, file);
    let Ok(exif_data) = exif::Reader::new().read_from_container(&mut reader) else {
        return meta;
    };

    if let Some(field) = exif_data.get_field(Tag::Orientation, In::PRIMARY) {
        if let Some(v) = field.value.get_uint(0) {
            if (1..=8).contains(&v) {
                meta.orientation = v as u8;
            }
        }
    }

    // Prefer DateTimeOriginal, fall back to DateTimeDigitized or DateTime
    let date_field = exif_data
        .get_field(Tag::DateTimeOriginal, In::PRIMARY)
        .or_else(|| exif_data.get_field(Tag::DateTimeDigitized, In::PRIMARY))
        .or_else(|| exif_data.get_field(Tag::DateTime, In::PRIMARY));

    if let Some(field) = date_field {
        let raw = field.display_value().to_string();
        meta.date_taken_ts = parse_exif_datetime(&raw);
    }

    meta.camera_make = get_clean_string(&exif_data, Tag::Make);
    meta.camera_model = get_clean_string(&exif_data, Tag::Model);
    meta.lens_model = get_clean_string(&exif_data, Tag::LensModel);

    if let Some(field) = exif_data.get_field(Tag::FocalLength, In::PRIMARY) {
        if let Value::Rational(ref vals) = field.value {
            if let Some(r) = vals.first() {
                if r.denom > 0 {
                    let mm = r.num as f64 / r.denom as f64;
                    if (mm - mm.round()).abs() < 0.05 {
                        meta.focal_length = Some(format!("{}mm", mm.round() as i64));
                    } else {
                        meta.focal_length = Some(format!("{mm:.1}mm"));
                    }
                }
            }
        }
    }

    if let Some(field) = exif_data.get_field(Tag::FNumber, In::PRIMARY) {
        if let Value::Rational(ref vals) = field.value {
            if let Some(r) = vals.first() {
                if r.denom > 0 {
                    let f = r.num as f64 / r.denom as f64;
                    meta.aperture = Some(format!("f/{f:.1}"));
                }
            }
        }
    }

    if let Some(field) = exif_data.get_field(Tag::ExposureTime, In::PRIMARY) {
        if let Value::Rational(ref vals) = field.value {
            if let Some(r) = vals.first() {
                if r.denom > 0 && r.num > 0 {
                    if r.num < r.denom {
                        let inv = (r.denom as f64 / r.num as f64).round() as u64;
                        meta.exposure_time = Some(format!("1/{inv}s"));
                    } else {
                        let secs = r.num as f64 / r.denom as f64;
                        meta.exposure_time = Some(format!("{secs:.1}s"));
                    }
                }
            }
        }
    }

    if let Some(field) = exif_data.get_field(Tag::PhotographicSensitivity, In::PRIMARY) {
        if let Some(iso) = field.value.get_uint(0) {
            meta.iso = Some(iso);
        }
    }

    meta
}

fn get_clean_string(exif_data: &exif::Exif, tag: Tag) -> Option<String> {
    let field = exif_data.get_field(tag, In::PRIMARY)?;
    let s = field
        .display_value()
        .to_string()
        .trim()
        .trim_matches('"')
        .trim()
        .to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Parses EXIF timestamp formats (`"YYYY-MM-DD HH:MM:SS"` or `"YYYY:MM:DD HH:MM:SS"`)
/// into Unix epoch seconds.
///
/// ```rust
/// use u3picasa_core::exif::parse_exif_datetime;
/// assert!(parse_exif_datetime("2025:06:15 14:30:00").is_some());
/// assert!(parse_exif_datetime("2025-06-15 14:30:00").is_some());
/// assert!(parse_exif_datetime("invalid").is_none());
/// ```
pub fn parse_exif_datetime(raw: &str) -> Option<i64> {
    let cleaned = raw.trim().trim_matches('"');
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y:%m:%d %H:%M:%S"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(cleaned, fmt) {
            return Some(dt.and_utc().timestamp());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_exif_dates() {
        let ts1 = parse_exif_datetime("2024:12:25 08:15:30").unwrap();
        let ts2 = parse_exif_datetime("2024-12-25 08:15:30").unwrap();
        assert_eq!(ts1, ts2);
        assert_eq!(parse_exif_datetime("0000:00:00 00:00:00"), None);
    }
}
