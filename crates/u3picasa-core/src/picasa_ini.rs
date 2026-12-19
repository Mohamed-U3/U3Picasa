//! Read-only compatibility parser for legacy Google Picasa 3 `.picasa.ini` files.
//!
//! When U3Picasa scans a directory previously managed by Google Picasa 3, it can import
//! existing **stars**, **captions**, and **keywords/tags** automatically without modifying
//! the legacy `.picasa.ini` file.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Metadata extracted for a single image entry inside a `.picasa.ini` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PicasaPhotoMeta {
    /// `star=yes` in `.picasa.ini`.
    pub starred: bool,
    /// `caption=...` in `.picasa.ini`.
    pub caption: Option<String>,
    /// Comma-separated `keywords=...` in `.picasa.ini`.
    pub keywords: Vec<String>,
    /// Raw `filters=...` string if the photo had Picasa 3 edits.
    pub raw_filters: Option<String>,
}

/// Parses `.picasa.ini` inside `folder` if present, returning a map keyed by lowercase filename.
pub fn read_folder_picasa_ini(folder: &Path) -> HashMap<String, PicasaPhotoMeta> {
    for candidate in [".picasa.ini", "Picasa.ini"] {
        let path = folder.join(candidate);
        if let Ok(content) = fs::read_to_string(&path) {
            return parse_picasa_ini(&content);
        }
    }
    HashMap::new()
}

/// Parses the text content of a `.picasa.ini` file into a map of lowercase filename -> metadata.
///
/// ```rust
/// use u3picasa_core::picasa_ini::parse_picasa_ini;
///
/// let ini = "\
/// [Picasa]
/// name=Vacation 2012
/// [IMG_0042.JPG]
/// star=yes
/// caption=Sunset at the beach
/// keywords=vacation,beach,sunset
/// ";
/// let map = parse_picasa_ini(ini);
/// let meta = map.get("img_0042.jpg").unwrap();
/// assert!(meta.starred);
/// assert_eq!(meta.caption.as_deref(), Some("Sunset at the beach"));
/// assert_eq!(meta.keywords, vec!["vacation", "beach", "sunset"]);
/// ```
pub fn parse_picasa_ini(content: &str) -> HashMap<String, PicasaPhotoMeta> {
    let mut entries: HashMap<String, PicasaPhotoMeta> = HashMap::new();
    let mut current_section: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
            let name = line[1..line.len() - 1].trim();
            if name.eq_ignore_ascii_case("Picasa") || name.eq_ignore_ascii_case("Contacts2") {
                current_section = None;
            } else {
                current_section = Some(name.to_ascii_lowercase());
            }
            continue;
        }

        let Some(ref section) = current_section else {
            continue;
        };

        if let Some((key, val)) = line.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            let entry = entries.entry(section.clone()).or_default();

            if key.eq_ignore_ascii_case("star") {
                entry.starred = val.eq_ignore_ascii_case("yes")
                    || val == "1"
                    || val.eq_ignore_ascii_case("true");
            } else if key.eq_ignore_ascii_case("caption") && !val.is_empty() {
                entry.caption = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("keywords") && !val.is_empty() {
                entry.keywords = val
                    .split(',')
                    .map(|k| k.trim().to_string())
                    .filter(|k| !k.is_empty())
                    .collect();
            } else if key.eq_ignore_ascii_case("filters") && !val.is_empty() {
                entry.raw_filters = Some(val.to_string());
            }
        }
    }

    entries
}
