//! Canonical domain models shared across the catalog indexer and desktop UI.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Primary key for a photo row in the SQLite catalog.
pub type PhotoId = i64;

/// Primary key for a virtual album row in the SQLite catalog.
pub type AlbumId = i64;

/// Parsed EXIF metadata extracted from an image file header.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExifMetadata {
    /// Original capture timestamp (Unix epoch seconds, UTC) if present in EXIF.
    pub date_taken_ts: Option<i64>,
    /// Camera manufacturer (e.g., `"Canon"`, `"Nikon"`, `"Apple"`).
    pub camera_make: Option<String>,
    /// Camera model (e.g., `"EOS R5"`, `"iPhone 16 Pro"`).
    pub camera_model: Option<String>,
    /// Lens model name if reported in EXIF.
    pub lens_model: Option<String>,
    /// Focal length formatted for display (e.g., `"50mm"`).
    pub focal_length: Option<String>,
    /// Aperture formatted for display (e.g., `"f/1.8"`).
    pub aperture: Option<String>,
    /// Shutter speed formatted for display (e.g., `"1/250s"`).
    pub exposure_time: Option<String>,
    /// ISO sensitivity value (e.g., `400`).
    pub iso: Option<u32>,
    /// EXIF Orientation tag (`1..=8`, defaults to `1` = Normal).
    pub orientation: u8,
}

impl ExifMetadata {
    /// Returns a concise human-readable camera summary string (e.g., `"Canon EOS R5"`).
    pub fn camera_display(&self) -> Option<String> {
        match (&self.camera_make, &self.camera_model) {
            (Some(make), Some(model)) => {
                let make_t = make.trim();
                let model_t = model.trim();
                if model_t
                    .to_ascii_lowercase()
                    .starts_with(&make_t.to_ascii_lowercase())
                {
                    Some(model_t.to_string())
                } else {
                    Some(format!("{make_t} {model_t}"))
                }
            }
            (None, Some(model)) => Some(model.trim().to_string()),
            (Some(make), None) => Some(make.trim().to_string()),
            (None, None) => None,
        }
    }

    /// Returns a compact exposure summary (e.g., `"50mm  f/1.8  1/250s  ISO 400"`).
    pub fn exposure_summary(&self) -> String {
        let mut parts = Vec::with_capacity(4);
        if let Some(ref f) = self.focal_length {
            parts.push(f.clone());
        }
        if let Some(ref a) = self.aperture {
            parts.push(a.clone());
        }
        if let Some(ref e) = self.exposure_time {
            parts.push(e.clone());
        }
        if let Some(iso) = self.iso {
            parts.push(format!("ISO {iso}"));
        }
        parts.join("  •  ")
    }
}

/// Complete catalog record for a single indexed image file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoRecord {
    /// Stable SQLite row identifier.
    pub id: PhotoId,
    /// Absolute canonical path on disk.
    pub path: PathBuf,
    /// Parent directory path (used for Picasa's signature grouped-folder view).
    pub folder: PathBuf,
    /// File name including extension.
    pub file_name: String,
    /// File size in bytes.
    pub file_size: u64,
    /// Filesystem last-modified timestamp (Unix epoch seconds).
    pub modified_ts: i64,
    /// EXIF capture timestamp (Unix epoch seconds), if available.
    pub taken_ts: Option<i64>,
    /// Oriented pixel width.
    pub width: u32,
    /// Oriented pixel height.
    pub height: u32,
    /// Whether the photo is starred / favorited.
    pub starred: bool,
    /// User caption (compatible with `.picasa.ini` captions).
    pub caption: String,
    /// Assigned user tags.
    pub tags: Vec<String>,
    /// Whether non-destructive edits exist for this photo.
    pub has_edits: bool,
    /// Hex-encoded BLAKE3 exact content hash, populated on-demand or during duplicate scans.
    pub blake3_hash: Option<String>,
    /// 64-bit perceptual difference hash (dHash) for visual similarity / near-duplicate matching.
    pub dhash: Option<u64>,
    /// Parsed EXIF metadata.
    pub exif: ExifMetadata,
}

impl PhotoRecord {
    /// Returns the best available chronological timestamp (`taken_ts` falling back to `modified_ts`).
    #[inline]
    pub fn effective_timestamp(&self) -> i64 {
        self.taken_ts.unwrap_or(self.modified_ts)
    }

    /// Returns pixel aspect ratio (`width / height`), safely defaulting to `1.0` if unknown.
    #[inline]
    pub fn aspect_ratio(&self) -> f32 {
        if self.height == 0 || self.width == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }

    /// Returns a human-readable file size string (e.g., `"4.2 MB"`).
    pub fn formatted_size(&self) -> String {
        format_bytes(self.file_size)
    }
}

/// Formats a byte count into a concise human-readable unit string.
///
/// ```rust
/// use u3picasa_core::model::format_bytes;
/// assert_eq!(format_bytes(512), "512 B");
/// assert_eq!(format_bytes(2048), "2.0 KB");
/// assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
/// ```
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// A root directory watched and indexed by U3Picasa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedFolder {
    /// Database identifier.
    pub id: i64,
    /// Root folder path.
    pub path: PathBuf,
    /// Whether live watching / scanning is active for this folder.
    pub enabled: bool,
    /// Last completed scan timestamp (Unix epoch seconds).
    pub last_scanned_ts: Option<i64>,
}

/// Aggregated summary of a leaf folder containing indexed photos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSummary {
    /// Full directory path.
    pub folder: PathBuf,
    /// Short display name (directory basename).
    pub display_name: String,
    /// Number of photos directly inside this folder.
    pub photo_count: usize,
    /// Most recent photo timestamp in this folder.
    pub latest_ts: i64,
    /// Earliest photo timestamp in this folder.
    pub earliest_ts: i64,
}

/// Virtual album grouping photos without moving or duplicating files on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    /// Database identifier.
    pub id: AlbumId,
    /// Album title.
    pub name: String,
    /// Optional user description.
    pub description: String,
    /// Number of photos currently in the album.
    pub photo_count: usize,
    /// Creation timestamp (Unix epoch seconds).
    pub created_ts: i64,
}

/// Tag summary for sidebar filtering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagSummary {
    /// Normalized tag name.
    pub name: String,
    /// Number of photos tagged with this tag.
    pub photo_count: usize,
}

/// Sort column for library queries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortField {
    /// Sort by EXIF date taken (falling back to modified time).
    #[default]
    DateTaken,
    /// Sort by filesystem last-modified timestamp.
    DateModified,
    /// Sort lexicographically by filename.
    FileName,
    /// Sort by file size in bytes.
    FileSize,
}

impl SortField {
    /// Human-readable label for UI dropdowns.
    pub const fn label(self) -> &'static str {
        match self {
            Self::DateTaken => "Date Taken",
            Self::DateModified => "Date Modified",
            Self::FileName => "File Name",
            Self::FileSize => "File Size",
        }
    }
}

/// Sort direction for library queries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    /// Newest / largest / Z-to-A first.
    #[default]
    Desc,
    /// Oldest / smallest / A-to-Z first.
    Asc,
}

/// Grid presentation mode in the library view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibraryLayoutMode {
    /// Classic Picasa continuous flat-folder view with collapsible folder headers.
    #[default]
    GroupedByFolder,
    /// Pure flat chronological/sorted thumbnail wall without folder headers.
    FlatTimeline,
}

/// Active query parameters used to filter and sort the photo library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilter {
    /// Free-text search query matched via FTS5 against filename, folder, caption, camera, and tags.
    pub query: String,
    /// Restrict results to a specific folder (or prefix subtree if `include_subfolders` is true).
    pub folder: Option<PathBuf>,
    /// When `folder` is set, whether to include nested subfolders.
    pub include_subfolders: bool,
    /// Restrict results to a specific virtual album.
    pub album_id: Option<AlbumId>,
    /// Restrict results to photos having this tag.
    pub tag: Option<String>,
    /// Show only starred photos.
    pub starred_only: bool,
    /// Show only photos with non-destructive edits.
    pub edited_only: bool,
    /// Sort field.
    pub sort_field: SortField,
    /// Sort direction.
    pub sort_order: SortOrder,
}

/// Classification of a detected duplicate group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DuplicateKind {
    /// Bit-for-bit identical file contents (matching BLAKE3 digest).
    Exact,
    /// Visually similar images clustered by 64-bit dHash Hamming distance.
    Visual {
        /// Maximum Hamming distance used for clustering.
        max_distance: u32,
    },
}

/// A cluster of two or more exact or visually similar photos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateGroup {
    /// Unique group index within a scan result.
    pub group_id: usize,
    /// Exact or visual similarity match type.
    pub kind: DuplicateKind,
    /// Matching photos ordered by resolution descending, then file size descending.
    pub photos: Vec<PhotoRecord>,
}

impl DuplicateGroup {
    /// Total reclaimable bytes if only the first (highest quality) copy is kept.
    pub fn reclaimable_bytes(&self) -> u64 {
        self.photos.iter().skip(1).map(|p| p.file_size).sum()
    }
}
