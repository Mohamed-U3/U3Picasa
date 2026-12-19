//! Safe token-based batch rename planning and collision validation.
//!
//! Supported pattern tokens:
//! - `{name}`: Original file stem (without extension)
//! - `{ext}`: Original file extension (lowercase)
//! - `{index}`: Sequential counter (`1`, `2`, `3`, ...)
//! - `{index:02}`, `{index:03}`, `{index:04}`: Zero-padded sequential counter
//! - `{date}`: Photo date (`YYYY-MM-DD`)
//! - `{year}` / `{month}` / `{day}`: Photo date components
//! - `{folder}`: Parent directory name

use crate::model::{PhotoId, PhotoRecord};
use chrono::{DateTime, Datelike};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Preview of a single planned rename operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePreview {
    /// Photo catalog ID.
    pub photo_id: PhotoId,
    /// Original absolute path.
    pub old_path: PathBuf,
    /// Target absolute path in the same parent folder.
    pub new_path: PathBuf,
    /// Original file name.
    pub old_name: String,
    /// Planned new file name.
    pub new_name: String,
    /// Validation error (e.g., collision or illegal filename character), if any.
    pub error: Option<String>,
}

/// Builds a validated batch rename plan for `photos` using `pattern` and `start_index`.
///
/// The extension is automatically preserved if `{ext}` is not explicitly present in `pattern`.
///
/// ```rust
/// use std::path::{Path, PathBuf};
/// use u3picasa_core::batch::build_rename_plan;
/// use u3picasa_core::model::{ExifMetadata, PhotoRecord};
///
/// let p = PhotoRecord {
///     id: 1,
///     path: PathBuf::from("/photos/Trip/DSC_01.jpg"),
///     folder: PathBuf::from("/photos/Trip"),
///     file_name: "DSC_01.jpg".into(),
///     file_size: 1024,
///     modified_ts: 1700000000,
///     taken_ts: Some(1700000000),
///     width: 100,
///     height: 100,
///     starred: false,
///     caption: String::new(),
///     tags: vec![],
///     has_edits: false,
///     blake3_hash: None,
///     dhash: None,
///     exif: ExifMetadata::default(),
/// };
/// let plan = build_rename_plan(&[p], "{folder}_{date}_{index:03}", 1);
/// assert_eq!(plan[0].error, None);
/// assert_eq!(plan[0].new_name, "Trip_2023-11-14_001.jpg");
/// ```
pub fn build_rename_plan(
    photos: &[PhotoRecord],
    pattern: &str,
    start_index: usize,
) -> Vec<RenamePreview> {
    let trimmed = pattern.trim();
    let mut seen_targets: HashSet<PathBuf> = HashSet::with_capacity(photos.len());
    let source_set: HashSet<PathBuf> = photos.iter().map(|p| p.path.clone()).collect();
    let mut previews = Vec::with_capacity(photos.len());

    for (offset, photo) in photos.iter().enumerate() {
        let index = start_index + offset;
        let stem = photo
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("photo");
        let ext = photo
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg");
        let folder_name = photo
            .folder
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("folder");

        let dt = DateTime::from_timestamp(photo.effective_timestamp(), 0)
            .unwrap_or(DateTime::UNIX_EPOCH);
        let date_str = format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day());

        let has_ext_token = trimmed.contains("{ext}");
        let mut rendered = trimmed
            .replace("{name}", stem)
            .replace("{ext}", &ext.to_ascii_lowercase())
            .replace("{index:04}", &format!("{index:04}"))
            .replace("{index:03}", &format!("{index:03}"))
            .replace("{index:02}", &format!("{index:02}"))
            .replace("{index}", &index.to_string())
            .replace("{date}", &date_str)
            .replace("{year}", &format!("{:04}", dt.year()))
            .replace("{month}", &format!("{:02}", dt.month()))
            .replace("{day}", &format!("{:02}", dt.day()))
            .replace("{folder}", folder_name);

        if !has_ext_token && !rendered.is_empty() {
            rendered.push('.');
            rendered.push_str(ext);
        }

        let new_path = photo.folder.join(&rendered);
        let mut error = None;

        if trimmed.is_empty() || rendered.is_empty() {
            error = Some("Filename cannot be empty".to_string());
        } else if has_invalid_filename_chars(&rendered) {
            error = Some("Contains illegal filename characters".to_string());
        } else if !seen_targets.insert(normalize_collision_key(&new_path)) {
            error = Some("Duplicate target filename in batch".to_string());
        } else if new_path != photo.path && new_path.exists() && !source_set.contains(&new_path) {
            error = Some("Target file already exists on disk".to_string());
        }

        previews.push(RenamePreview {
            photo_id: photo.id,
            old_path: photo.path.clone(),
            new_path,
            old_name: photo.file_name.clone(),
            new_name: rendered,
            error,
        });
    }

    previews
}

fn has_invalid_filename_chars(name: &str) -> bool {
    const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'];
    name.chars().any(|c| FORBIDDEN.contains(&c)) || name == "." || name == ".."
}

fn normalize_collision_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ExifMetadata;

    fn sample_photo(id: i64, name: &str) -> PhotoRecord {
        PhotoRecord {
            id,
            path: PathBuf::from(format!("/tmp/Album/{name}")),
            folder: PathBuf::from("/tmp/Album"),
            file_name: name.to_string(),
            file_size: 2048,
            modified_ts: 1700000000,
            taken_ts: Some(1700000000),
            width: 800,
            height: 600,
            starred: false,
            caption: String::new(),
            tags: vec![],
            has_edits: false,
            blake3_hash: None,
            dhash: None,
            exif: ExifMetadata::default(),
        }
    }

    #[test]
    fn detects_batch_collisions() {
        let photos = vec![sample_photo(1, "a.jpg"), sample_photo(2, "b.jpg")];
        let plan = build_rename_plan(&photos, "same_name", 1);
        assert_eq!(plan[0].error, None);
        assert!(plan[1].error.is_some());
    }
}
