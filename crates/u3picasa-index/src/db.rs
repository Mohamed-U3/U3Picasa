//! High-throughput SQLite catalog database with WAL mode, memory-mapped I/O, and FTS5 search.

use crate::IndexError;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use u3picasa_core::edit::EditParams;
use u3picasa_core::hash::cluster_visual_duplicates;
use u3picasa_core::model::{
    Album, AlbumId, DuplicateGroup, DuplicateKind, ExifMetadata, FolderSummary, PhotoId,
    PhotoRecord, SearchFilter, SortField, SortOrder, TagSummary, WatchedFolder,
};

/// Normalized scanned photo payload passed from the parallel scanner into batch SQLite upserts.
#[derive(Debug, Clone)]
pub struct ScannedPhoto {
    /// Absolute file path on disk.
    pub path: PathBuf,
    /// Parent directory path.
    pub folder: PathBuf,
    /// File name including extension.
    pub file_name: String,
    /// File size in bytes.
    pub file_size: u64,
    /// Filesystem last-modified timestamp (Unix seconds).
    pub modified_ts: i64,
    /// Oriented image width in pixels.
    pub width: u32,
    /// Oriented image height in pixels.
    pub height: u32,
    /// Extracted EXIF metadata.
    pub exif: ExifMetadata,
    /// Optional legacy `.picasa.ini` star flag (applied on initial insert).
    pub picasa_starred: bool,
    /// Optional legacy `.picasa.ini` caption (applied on initial insert).
    pub picasa_caption: Option<String>,
    /// Optional legacy `.picasa.ini` keywords (applied on initial insert).
    pub picasa_keywords: Vec<String>,
}

/// Snapshot entry used by the scanner to skip unchanged files in O(1).
#[derive(Debug, Clone, Copy)]
pub struct ExistingFileFingerprint {
    /// Catalog photo ID.
    pub id: PhotoId,
    /// Last indexed file size.
    pub file_size: u64,
    /// Last indexed modified timestamp.
    pub modified_ts: i64,
}

/// Handle to the persistent SQLite photo catalog.
pub struct CatalogDb {
    conn: Connection,
}

impl CatalogDb {
    /// Opens (or creates) the SQLite catalog at `path`, applies performance PRAGMAs,
    /// and ensures the schema and FTS5 index are initialized.
    pub fn open(path: &Path) -> Result<Self, IndexError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.configure_pragmas()?;
        db.init_schema()?;
        Ok(db)
    }

    /// Opens an in-memory SQLite catalog (fast isolated fixture for tests).
    pub fn open_in_memory() -> Result<Self, IndexError> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.configure_pragmas()?;
        db.init_schema()?;
        Ok(db)
    }

    fn configure_pragmas(&self) -> Result<(), IndexError> {
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -65536;
            PRAGMA mmap_size = 268435456;
            PRAGMA busy_timeout = 5000;
            ",
        )?;
        Ok(())
    }

    fn init_schema(&self) -> Result<(), IndexError> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS watched_folders (
                id              INTEGER PRIMARY KEY AUTOINCREMENT,
                path            TEXT NOT NULL UNIQUE,
                enabled         INTEGER NOT NULL DEFAULT 1,
                last_scanned_ts INTEGER
            );

            CREATE TABLE IF NOT EXISTS photos (
                id              INTEGER PRIMARY KEY AUTOINCREMENT,
                path            TEXT NOT NULL UNIQUE,
                folder          TEXT NOT NULL,
                file_name       TEXT NOT NULL,
                file_size       INTEGER NOT NULL,
                modified_ts     INTEGER NOT NULL,
                taken_ts        INTEGER,
                width           INTEGER NOT NULL DEFAULT 0,
                height          INTEGER NOT NULL DEFAULT 0,
                starred         INTEGER NOT NULL DEFAULT 0,
                caption         TEXT NOT NULL DEFAULT '',
                has_edits       INTEGER NOT NULL DEFAULT 0,
                edit_json       TEXT,
                blake3_hash     TEXT,
                dhash           INTEGER,
                camera_make     TEXT,
                camera_model    TEXT,
                lens_model      TEXT,
                focal_length    TEXT,
                aperture        TEXT,
                exposure_time   TEXT,
                iso             INTEGER,
                orientation     INTEGER NOT NULL DEFAULT 1
            );

            CREATE INDEX IF NOT EXISTS idx_photos_folder      ON photos(folder);
            CREATE INDEX IF NOT EXISTS idx_photos_taken       ON photos(COALESCE(taken_ts, modified_ts) DESC);
            CREATE INDEX IF NOT EXISTS idx_photos_modified    ON photos(modified_ts DESC);
            CREATE INDEX IF NOT EXISTS idx_photos_file_name   ON photos(file_name COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_photos_starred     ON photos(starred) WHERE starred = 1;
            CREATE INDEX IF NOT EXISTS idx_photos_edited      ON photos(has_edits) WHERE has_edits = 1;
            CREATE INDEX IF NOT EXISTS idx_photos_blake3      ON photos(blake3_hash) WHERE blake3_hash IS NOT NULL;
            CREATE INDEX IF NOT EXISTS idx_photos_dhash       ON photos(dhash) WHERE dhash IS NOT NULL;

            CREATE TABLE IF NOT EXISTS albums (
                id              INTEGER PRIMARY KEY AUTOINCREMENT,
                name            TEXT NOT NULL UNIQUE,
                description     TEXT NOT NULL DEFAULT '',
                created_ts      INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS album_photos (
                album_id        INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
                photo_id        INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
                added_ts        INTEGER NOT NULL,
                PRIMARY KEY (album_id, photo_id)
            );

            CREATE TABLE IF NOT EXISTS tags (
                id              INTEGER PRIMARY KEY AUTOINCREMENT,
                name            TEXT NOT NULL UNIQUE COLLATE NOCASE
            );

            CREATE TABLE IF NOT EXISTS photo_tags (
                photo_id        INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
                tag_id          INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                PRIMARY KEY (photo_id, tag_id)
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS photos_fts USING fts5(
                file_name,
                folder,
                caption,
                camera_model,
                tags_text,
                tokenize='unicode61 remove_diacritics 2'
            );
            ",
        )?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Watched Folders
    // -------------------------------------------------------------------------

    /// Registers a directory as a watched library root (idempotent).
    pub fn add_watched_folder(&self, path: &Path) -> Result<i64, IndexError> {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let key = path_to_key(&canonical);
        self.conn.execute(
            "INSERT INTO watched_folders (path, enabled) VALUES (?1, 1)
             ON CONFLICT(path) DO UPDATE SET enabled = 1",
            params![key],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM watched_folders WHERE path = ?1",
            params![key],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    /// Removes a watched folder and optionally purges its photos from the catalog.
    pub fn remove_watched_folder(&mut self, id: i64, purge_photos: bool) -> Result<(), IndexError> {
        let path_opt: Option<String> = self
            .conn
            .query_row(
                "SELECT path FROM watched_folders WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;

        self.conn
            .execute("DELETE FROM watched_folders WHERE id = ?1", params![id])?;

        if purge_photos {
            if let Some(root) = path_opt {
                let prefix = folder_prefix_like(&root);
                let mut stmt = self
                    .conn
                    .prepare("SELECT id FROM photos WHERE folder = ?1 OR folder LIKE ?2")?;
                let ids: Vec<PhotoId> = stmt
                    .query_map(params![root, prefix], |r| r.get(0))?
                    .filter_map(Result::ok)
                    .collect();
                drop(stmt);
                self.delete_photos_by_ids(&ids)?;
            }
        }
        Ok(())
    }

    /// Lists all configured watched folders.
    pub fn list_watched_folders(&self) -> Result<Vec<WatchedFolder>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, enabled, last_scanned_ts FROM watched_folders ORDER BY path ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(WatchedFolder {
                    id: r.get(0)?,
                    path: PathBuf::from(r.get::<_, String>(1)?),
                    enabled: r.get::<_, i64>(2)? != 0,
                    last_scanned_ts: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Updates `last_scanned_ts` for a watched folder.
    pub fn touch_watched_folder_scanned(&self, path: &Path) -> Result<(), IndexError> {
        let now = Utc::now().timestamp();
        self.conn.execute(
            "UPDATE watched_folders SET last_scanned_ts = ?1 WHERE path = ?2",
            params![now, path_to_key(path)],
        )?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Scanning & Incremental Sync
    // -------------------------------------------------------------------------

    /// Loads an in-memory lookup map of `path -> (id, file_size, modified_ts)` for instant
    /// incremental scanning.
    pub fn load_scan_index(&self) -> Result<HashMap<String, ExistingFileFingerprint>, IndexError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path, file_size, modified_ts FROM photos")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(1)?,
                ExistingFileFingerprint {
                    id: r.get(0)?,
                    file_size: r.get::<_, i64>(2)? as u64,
                    modified_ts: r.get(3)?,
                },
            ))
        })?;
        for row in rows {
            let (path, fp) = row?;
            map.insert(path, fp);
        }
        Ok(map)
    }

    /// Inserts or updates a batch of scanned photos in a single high-speed transaction.
    ///
    /// Returns `(inserted_count, updated_count)`.
    pub fn upsert_scanned_batch(
        &mut self,
        photos: &[ScannedPhoto],
    ) -> Result<(usize, usize), IndexError> {
        if photos.is_empty() {
            return Ok((0, 0));
        }

        let tx = self.conn.transaction()?;
        let mut inserted = 0usize;
        let mut updated = 0usize;

        {
            let mut select_id = tx.prepare_cached("SELECT id FROM photos WHERE path = ?1")?;
            let mut insert_photo = tx.prepare_cached(
                "INSERT INTO photos (
                    path, folder, file_name, file_size, modified_ts, taken_ts,
                    width, height, starred, caption,
                    camera_make, camera_model, lens_model, focal_length,
                    aperture, exposure_time, iso, orientation
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18
                )",
            )?;
            let mut update_photo = tx.prepare_cached(
                "UPDATE photos SET
                    folder = ?2, file_name = ?3, file_size = ?4, modified_ts = ?5,
                    taken_ts = ?6, width = ?7, height = ?8,
                    camera_make = ?9, camera_model = ?10, lens_model = ?11,
                    focal_length = ?12, aperture = ?13, exposure_time = ?14,
                    iso = ?15, orientation = ?16,
                    blake3_hash = NULL, dhash = NULL
                WHERE id = ?1",
            )?;
            let mut insert_tag =
                tx.prepare_cached("INSERT OR IGNORE INTO tags (name) VALUES (?1)")?;
            let mut select_tag_id = tx.prepare_cached("SELECT id FROM tags WHERE name = ?1")?;
            let mut link_tag = tx.prepare_cached(
                "INSERT OR IGNORE INTO photo_tags (photo_id, tag_id) VALUES (?1, ?2)",
            )?;
            let mut delete_fts = tx.prepare_cached("DELETE FROM photos_fts WHERE rowid = ?1")?;
            let mut insert_fts = tx.prepare_cached(
                "INSERT INTO photos_fts (rowid, file_name, folder, caption, camera_model, tags_text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;

            for p in photos {
                let path_str = path_to_key(&p.path);
                let folder_str = path_to_key(&p.folder);
                let existing_id: Option<PhotoId> = select_id
                    .query_row(params![path_str], |r| r.get(0))
                    .optional()?;

                let photo_id = if let Some(id) = existing_id {
                    update_photo.execute(params![
                        id,
                        folder_str,
                        p.file_name,
                        p.file_size as i64,
                        p.modified_ts,
                        p.exif.date_taken_ts,
                        p.width as i64,
                        p.height as i64,
                        p.exif.camera_make,
                        p.exif.camera_model,
                        p.exif.lens_model,
                        p.exif.focal_length,
                        p.exif.aperture,
                        p.exif.exposure_time,
                        p.exif.iso.map(|v| v as i64),
                        p.exif.orientation as i64,
                    ])?;
                    updated += 1;
                    id
                } else {
                    let caption = p.picasa_caption.as_deref().unwrap_or("");
                    insert_photo.execute(params![
                        path_str,
                        folder_str,
                        p.file_name,
                        p.file_size as i64,
                        p.modified_ts,
                        p.exif.date_taken_ts,
                        p.width as i64,
                        p.height as i64,
                        if p.picasa_starred { 1i64 } else { 0i64 },
                        caption,
                        p.exif.camera_make,
                        p.exif.camera_model,
                        p.exif.lens_model,
                        p.exif.focal_length,
                        p.exif.aperture,
                        p.exif.exposure_time,
                        p.exif.iso.map(|v| v as i64),
                        p.exif.orientation as i64,
                    ])?;
                    let new_id = tx.last_insert_rowid();
                    for kw in &p.picasa_keywords {
                        let norm = kw.trim();
                        if norm.is_empty() {
                            continue;
                        }
                        insert_tag.execute(params![norm])?;
                        if let Ok(tag_id) =
                            select_tag_id.query_row(params![norm], |r| r.get::<_, i64>(0))
                        {
                            link_tag.execute(params![new_id, tag_id])?;
                        }
                    }
                    inserted += 1;
                    new_id
                };

                let camera_str = p.exif.camera_display().unwrap_or_default();
                let tags_str = p.picasa_keywords.join(" ");
                let caption = p.picasa_caption.as_deref().unwrap_or("");
                delete_fts.execute(params![photo_id])?;
                insert_fts.execute(params![
                    photo_id,
                    p.file_name,
                    folder_str,
                    caption,
                    camera_str,
                    tags_str,
                ])?;
            }
        }

        tx.commit()?;
        Ok((inserted, updated))
    }

    /// Deletes catalog entries under `root` whose paths are no longer present in `seen_paths`.
    pub fn prune_missing_in_root(
        &mut self,
        root: &Path,
        seen_paths: &HashSet<String>,
    ) -> Result<usize, IndexError> {
        let root_key = path_to_key(root);
        let prefix = folder_prefix_like(&root_key);
        let mut stmt = self
            .conn
            .prepare("SELECT id, path FROM photos WHERE folder = ?1 OR folder LIKE ?2")?;
        let missing_ids: Vec<PhotoId> = stmt
            .query_map(params![root_key, prefix], |r| {
                Ok((r.get::<_, PhotoId>(0)?, r.get::<_, String>(1)?))
            })?
            .filter_map(Result::ok)
            .filter(|(_, p)| !seen_paths.contains(p))
            .map(|(id, _)| id)
            .collect();
        drop(stmt);

        let count = missing_ids.len();
        self.delete_photos_by_ids(&missing_ids)?;
        Ok(count)
    }

    /// Deletes photos matching exact filesystem paths (used by live filesystem watcher).
    pub fn delete_photos_by_paths(&mut self, paths: &[PathBuf]) -> Result<usize, IndexError> {
        if paths.is_empty() {
            return Ok(0);
        }
        let mut ids = Vec::new();
        let mut stmt = self.conn.prepare("SELECT id FROM photos WHERE path = ?1")?;
        for p in paths {
            if let Ok(Some(id)) = stmt
                .query_row(params![path_to_key(p)], |r| r.get::<_, PhotoId>(0))
                .optional()
            {
                ids.push(id);
            }
        }
        drop(stmt);
        let count = ids.len();
        self.delete_photos_by_ids(&ids)?;
        Ok(count)
    }

    /// Deletes photos by catalog IDs, keeping the FTS5 index synchronized.
    pub fn delete_photos_by_ids(&mut self, ids: &[PhotoId]) -> Result<(), IndexError> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut del_fts = tx.prepare_cached("DELETE FROM photos_fts WHERE rowid = ?1")?;
            let mut del_photo = tx.prepare_cached("DELETE FROM photos WHERE id = ?1")?;
            for &id in ids {
                del_fts.execute(params![id])?;
                del_photo.execute(params![id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Queries & Instant FTS5 Search
    // -------------------------------------------------------------------------

    /// Returns the total number of indexed photos in the catalog.
    pub fn total_photo_count(&self) -> Result<usize, IndexError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM photos", [], |r| r.get(0))?;
        Ok(count.max(0) as usize)
    }

    /// Queries photos matching `filter`, ordered according to `sort_field` and `sort_order`.
    pub fn query_photos(&self, filter: &SearchFilter) -> Result<Vec<PhotoRecord>, IndexError> {
        let mut sql = String::from(
            "SELECT
                p.id, p.path, p.folder, p.file_name, p.file_size, p.modified_ts, p.taken_ts,
                p.width, p.height, p.starred, p.caption, p.has_edits, p.blake3_hash, p.dhash,
                p.camera_make, p.camera_model, p.lens_model, p.focal_length, p.aperture,
                p.exposure_time, p.iso, p.orientation,
                COALESCE(GROUP_CONCAT(t.name, '\x1f'), '') AS tags_joined
             FROM photos p
             LEFT JOIN photo_tags pt ON pt.photo_id = p.id
             LEFT JOIN tags t ON t.id = pt.tag_id ",
        );

        let mut joins = String::new();
        let mut wheres: Vec<String> = Vec::new();
        let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();

        if let Some(album_id) = filter.album_id {
            joins.push_str("INNER JOIN album_photos ap ON ap.photo_id = p.id ");
            wheres.push("ap.album_id = ?".to_string());
            bind_values.push(album_id.into());
        }

        if let Some(ref tag) = filter.tag {
            joins.push_str(
                "INNER JOIN photo_tags pt_f ON pt_f.photo_id = p.id
                 INNER JOIN tags t_f ON t_f.id = pt_f.tag_id ",
            );
            wheres.push("t_f.name = ?".to_string());
            bind_values.push(tag.clone().into());
        }

        if let Some(ref fts_query) = build_fts_query(&filter.query) {
            joins.push_str("INNER JOIN photos_fts fts ON fts.rowid = p.id ");
            wheres.push("photos_fts MATCH ?".to_string());
            bind_values.push(fts_query.clone().into());
        }

        if let Some(ref folder) = filter.folder {
            let folder_key = path_to_key(folder);
            if filter.include_subfolders {
                wheres.push("(p.folder = ? OR p.folder LIKE ?)".to_string());
                bind_values.push(folder_key.clone().into());
                bind_values.push(folder_prefix_like(&folder_key).into());
            } else {
                wheres.push("p.folder = ?".to_string());
                bind_values.push(folder_key.into());
            }
        }

        if filter.starred_only {
            wheres.push("p.starred = 1".to_string());
        }

        if filter.edited_only {
            wheres.push("p.has_edits = 1".to_string());
        }

        sql.push_str(&joins);
        if !wheres.is_empty() {
            sql.push_str("WHERE ");
            sql.push_str(&wheres.join(" AND "));
            sql.push(' ');
        }

        sql.push_str("GROUP BY p.id ");

        let dir = match filter.sort_order {
            SortOrder::Desc => "DESC",
            SortOrder::Asc => "ASC",
        };
        let order_expr = match filter.sort_field {
            SortField::DateTaken => {
                format!("COALESCE(p.taken_ts, p.modified_ts) {dir}, p.file_name ASC")
            }
            SortField::DateModified => format!("p.modified_ts {dir}, p.file_name ASC"),
            SortField::FileName => format!("p.file_name COLLATE NOCASE {dir}"),
            SortField::FileSize => format!("p.file_size {dir}, p.file_name ASC"),
        };
        sql.push_str("ORDER BY ");
        sql.push_str(&order_expr);

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_values), row_to_photo_record)?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Loads folder summaries ordered by most recent photo timestamp descending.
    pub fn list_folder_summaries(&self) -> Result<Vec<FolderSummary>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT
                folder,
                COUNT(*) AS cnt,
                MAX(COALESCE(taken_ts, modified_ts)) AS latest_ts,
                MIN(COALESCE(taken_ts, modified_ts)) AS earliest_ts
             FROM photos
             GROUP BY folder
             ORDER BY latest_ts DESC, folder ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let folder_str: String = r.get(0)?;
                let folder = PathBuf::from(&folder_str);
                let display_name = folder
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| folder_str.clone());
                Ok(FolderSummary {
                    folder,
                    display_name,
                    photo_count: r.get::<_, i64>(1)? as usize,
                    latest_ts: r.get(2)?,
                    earliest_ts: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Fetches a single photo record by ID.
    pub fn get_photo(&self, id: PhotoId) -> Result<Option<PhotoRecord>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT
                p.id, p.path, p.folder, p.file_name, p.file_size, p.modified_ts, p.taken_ts,
                p.width, p.height, p.starred, p.caption, p.has_edits, p.blake3_hash, p.dhash,
                p.camera_make, p.camera_model, p.lens_model, p.focal_length, p.aperture,
                p.exposure_time, p.iso, p.orientation,
                COALESCE(GROUP_CONCAT(t.name, '\x1f'), '') AS tags_joined
             FROM photos p
             LEFT JOIN photo_tags pt ON pt.photo_id = p.id
             LEFT JOIN tags t ON t.id = pt.tag_id
             WHERE p.id = ?1
             GROUP BY p.id",
        )?;
        Ok(stmt
            .query_row(params![id], row_to_photo_record)
            .optional()?)
    }

    // -------------------------------------------------------------------------
    // Stars, Captions, Non-Destructive Edits & Renames
    // -------------------------------------------------------------------------

    /// Sets the starred/favorite state for one or more photos in a single transaction.
    pub fn set_starred(&mut self, ids: &[PhotoId], starred: bool) -> Result<(), IndexError> {
        if ids.is_empty() {
            return Ok(());
        }
        let val = if starred { 1i64 } else { 0i64 };
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached("UPDATE photos SET starred = ?1 WHERE id = ?2")?;
            for &id in ids {
                stmt.execute(params![val, id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Updates a photo's caption and refreshes its FTS5 entry.
    pub fn set_caption(&mut self, id: PhotoId, caption: &str) -> Result<(), IndexError> {
        self.conn.execute(
            "UPDATE photos SET caption = ?1 WHERE id = ?2",
            params![caption, id],
        )?;
        self.refresh_fts_row(id)?;
        Ok(())
    }

    /// Loads the saved non-destructive [`EditParams`] for `id`, or neutral defaults if unedited.
    pub fn get_edit_params(&self, id: PhotoId) -> Result<EditParams, IndexError> {
        let json_opt: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT edit_json FROM photos WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        match json_opt.flatten() {
            Some(json) if !json.is_empty() => Ok(serde_json::from_str(&json)?),
            _ => Ok(EditParams::default()),
        }
    }

    /// Saves a non-destructive [`EditParams`] recipe for `id` (clears it if neutral/identity).
    pub fn save_edit_params(&self, id: PhotoId, params_val: &EditParams) -> Result<(), IndexError> {
        if params_val.is_identity() {
            self.conn.execute(
                "UPDATE photos SET has_edits = 0, edit_json = NULL WHERE id = ?1",
                params![id],
            )?;
        } else {
            let json = serde_json::to_string(params_val)?;
            self.conn.execute(
                "UPDATE photos SET has_edits = 1, edit_json = ?1 WHERE id = ?2",
                params![json, id],
            )?;
        }
        Ok(())
    }

    /// Updates the stored path and filename after a successful batch rename on disk.
    pub fn update_photo_path(&mut self, id: PhotoId, new_path: &Path) -> Result<(), IndexError> {
        let path_str = path_to_key(new_path);
        let folder_str = new_path.parent().map(path_to_key).unwrap_or_default();
        let file_name = new_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        self.conn.execute(
            "UPDATE photos SET path = ?1, folder = ?2, file_name = ?3 WHERE id = ?4",
            params![path_str, folder_str, file_name, id],
        )?;
        self.refresh_fts_row(id)?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Virtual Albums
    // -------------------------------------------------------------------------

    /// Lists all virtual albums with their current photo counts.
    pub fn list_albums(&self) -> Result<Vec<Album>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, a.name, a.description, a.created_ts, COUNT(ap.photo_id)
             FROM albums a
             LEFT JOIN album_photos ap ON ap.album_id = a.id
             GROUP BY a.id
             ORDER BY a.name COLLATE NOCASE ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Album {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    created_ts: r.get(3)?,
                    photo_count: r.get::<_, i64>(4)? as usize,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Creates a new virtual album and returns its ID.
    pub fn create_album(&self, name: &str, description: &str) -> Result<AlbumId, IndexError> {
        let now = Utc::now().timestamp();
        self.conn.execute(
            "INSERT INTO albums (name, description, created_ts) VALUES (?1, ?2, ?3)",
            params![name.trim(), description.trim(), now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Renames an existing virtual album.
    pub fn rename_album(&self, id: AlbumId, new_name: &str) -> Result<(), IndexError> {
        self.conn.execute(
            "UPDATE albums SET name = ?1 WHERE id = ?2",
            params![new_name.trim(), id],
        )?;
        Ok(())
    }

    /// Deletes a virtual album (never touches underlying photo files).
    pub fn delete_album(&self, id: AlbumId) -> Result<(), IndexError> {
        self.conn
            .execute("DELETE FROM albums WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Adds photos to a virtual album.
    pub fn add_photos_to_album(
        &mut self,
        album_id: AlbumId,
        photo_ids: &[PhotoId],
    ) -> Result<(), IndexError> {
        let now = Utc::now().timestamp();
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO album_photos (album_id, photo_id, added_ts) VALUES (?1, ?2, ?3)",
            )?;
            for &pid in photo_ids {
                stmt.execute(params![album_id, pid, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes photos from a virtual album.
    pub fn remove_photos_from_album(
        &mut self,
        album_id: AlbumId,
        photo_ids: &[PhotoId],
    ) -> Result<(), IndexError> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx
                .prepare_cached("DELETE FROM album_photos WHERE album_id = ?1 AND photo_id = ?2")?;
            for &pid in photo_ids {
                stmt.execute(params![album_id, pid])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Tags
    // -------------------------------------------------------------------------

    /// Lists all tags in use along with photo counts.
    pub fn list_tags(&self) -> Result<Vec<TagSummary>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name, COUNT(pt.photo_id) AS cnt
             FROM tags t
             INNER JOIN photo_tags pt ON pt.tag_id = t.id
             GROUP BY t.id
             ORDER BY cnt DESC, t.name COLLATE NOCASE ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(TagSummary {
                    name: r.get(0)?,
                    photo_count: r.get::<_, i64>(1)? as usize,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Attaches `tag_name` to all specified photos and updates their FTS5 entries.
    pub fn add_tag_to_photos(
        &mut self,
        photo_ids: &[PhotoId],
        tag_name: &str,
    ) -> Result<(), IndexError> {
        let norm = tag_name.trim();
        if norm.is_empty() || photo_ids.is_empty() {
            return Ok(());
        }
        {
            let tx = self.conn.transaction()?;
            tx.execute(
                "INSERT OR IGNORE INTO tags (name) VALUES (?1)",
                params![norm],
            )?;
            let tag_id: i64 =
                tx.query_row("SELECT id FROM tags WHERE name = ?1", params![norm], |r| {
                    r.get(0)
                })?;
            {
                let mut stmt = tx.prepare_cached(
                    "INSERT OR IGNORE INTO photo_tags (photo_id, tag_id) VALUES (?1, ?2)",
                )?;
                for &pid in photo_ids {
                    stmt.execute(params![pid, tag_id])?;
                }
            }
            tx.commit()?;
        }
        for &pid in photo_ids {
            self.refresh_fts_row(pid)?;
        }
        Ok(())
    }

    /// Removes `tag_name` from a photo and refreshes its FTS5 entry.
    pub fn remove_tag_from_photo(
        &mut self,
        photo_id: PhotoId,
        tag_name: &str,
    ) -> Result<(), IndexError> {
        self.conn.execute(
            "DELETE FROM photo_tags WHERE photo_id = ?1 AND tag_id IN (SELECT id FROM tags WHERE name = ?2)",
            params![photo_id, tag_name.trim()],
        )?;
        self.refresh_fts_row(photo_id)?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Hashes & Duplicate Detection
    // -------------------------------------------------------------------------

    /// Returns `(photo_id, path, orientation)` for photos missing either BLAKE3 or dHash.
    pub fn list_photos_needing_hashes(&self) -> Result<Vec<(PhotoId, PathBuf, u8)>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, path, orientation FROM photos WHERE blake3_hash IS NULL OR dhash IS NULL",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, PhotoId>(0)?,
                    PathBuf::from(r.get::<_, String>(1)?),
                    r.get::<_, i64>(2)? as u8,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Persists computed `(photo_id, blake3_hex, dhash)` tuples in a single batch transaction.
    pub fn update_hashes_batch(
        &mut self,
        hashes: &[(PhotoId, String, u64)],
    ) -> Result<(), IndexError> {
        if hashes.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt =
                tx.prepare_cached("UPDATE photos SET blake3_hash = ?1, dhash = ?2 WHERE id = ?3")?;
            for (id, b3, dhash) in hashes {
                stmt.execute(params![b3, *dhash as i64, id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Finds groups of bit-for-bit identical photos sharing the same BLAKE3 hash.
    pub fn find_exact_duplicates(&self) -> Result<Vec<DuplicateGroup>, IndexError> {
        let mut stmt = self.conn.prepare(
            "SELECT blake3_hash FROM photos
             WHERE blake3_hash IS NOT NULL
             GROUP BY blake3_hash
             HAVING COUNT(*) >= 2",
        )?;
        let hashes: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let mut groups = Vec::with_capacity(hashes.len());
        for (idx, h) in hashes.into_iter().enumerate() {
            let mut q = self.conn.prepare(
                "SELECT
                    p.id, p.path, p.folder, p.file_name, p.file_size, p.modified_ts, p.taken_ts,
                    p.width, p.height, p.starred, p.caption, p.has_edits, p.blake3_hash, p.dhash,
                    p.camera_make, p.camera_model, p.lens_model, p.focal_length, p.aperture,
                    p.exposure_time, p.iso, p.orientation,
                    COALESCE(GROUP_CONCAT(t.name, '\x1f'), '') AS tags_joined
                 FROM photos p
                 LEFT JOIN photo_tags pt ON pt.photo_id = p.id
                 LEFT JOIN tags t ON t.id = pt.tag_id
                 WHERE p.blake3_hash = ?1
                 GROUP BY p.id
                 ORDER BY (p.width * p.height) DESC, p.file_size DESC, p.path ASC",
            )?;
            let photos: Vec<PhotoRecord> = q
                .query_map(params![h], row_to_photo_record)?
                .collect::<Result<Vec<_>, _>>()?;
            if photos.len() >= 2 {
                groups.push(DuplicateGroup {
                    group_id: idx + 1,
                    kind: DuplicateKind::Exact,
                    photos,
                });
            }
        }
        Ok(groups)
    }

    /// Finds clusters of visually similar photos within `max_distance` Hamming bits on 64-bit dHash.
    pub fn find_visual_duplicates(
        &self,
        max_distance: u32,
    ) -> Result<Vec<DuplicateGroup>, IndexError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, dhash FROM photos WHERE dhash IS NOT NULL")?;
        let items: Vec<(PhotoId, u64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let clusters = cluster_visual_duplicates(&items, max_distance);
        let mut groups = Vec::with_capacity(clusters.len());
        for (idx, cluster_ids) in clusters.into_iter().enumerate() {
            let mut photos = Vec::with_capacity(cluster_ids.len());
            for id in cluster_ids {
                if let Some(p) = self.get_photo(id)? {
                    photos.push(p);
                }
            }
            photos.sort_by(|a, b| {
                let pa = (a.width as u64) * (a.height as u64);
                let pb = (b.width as u64) * (b.height as u64);
                pb.cmp(&pa).then_with(|| b.file_size.cmp(&a.file_size))
            });
            if photos.len() >= 2 {
                groups.push(DuplicateGroup {
                    group_id: idx + 1,
                    kind: DuplicateKind::Visual { max_distance },
                    photos,
                });
            }
        }
        Ok(groups)
    }

    // -------------------------------------------------------------------------
    // Internal Helpers
    // -------------------------------------------------------------------------

    fn refresh_fts_row(&self, photo_id: PhotoId) -> Result<(), IndexError> {
        let Some(p) = self.get_photo(photo_id)? else {
            return Ok(());
        };
        self.conn
            .execute("DELETE FROM photos_fts WHERE rowid = ?1", params![photo_id])?;
        let camera = p.exif.camera_display().unwrap_or_default();
        let tags_text = p.tags.join(" ");
        self.conn.execute(
            "INSERT INTO photos_fts (rowid, file_name, folder, caption, camera_model, tags_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                photo_id,
                p.file_name,
                path_to_key(&p.folder),
                p.caption,
                camera,
                tags_text,
            ],
        )?;
        Ok(())
    }
}

fn row_to_photo_record(r: &rusqlite::Row<'_>) -> rusqlite::Result<PhotoRecord> {
    let tags_joined: String = r.get(22)?;
    let tags: Vec<String> = if tags_joined.is_empty() {
        Vec::new()
    } else {
        tags_joined
            .split('\x1f')
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect()
    };

    let taken_ts: Option<i64> = r.get(6)?;
    let dhash_raw: Option<i64> = r.get(13)?;

    Ok(PhotoRecord {
        id: r.get(0)?,
        path: PathBuf::from(r.get::<_, String>(1)?),
        folder: PathBuf::from(r.get::<_, String>(2)?),
        file_name: r.get(3)?,
        file_size: r.get::<_, i64>(4)? as u64,
        modified_ts: r.get(5)?,
        taken_ts,
        width: r.get::<_, i64>(7)? as u32,
        height: r.get::<_, i64>(8)? as u32,
        starred: r.get::<_, i64>(9)? != 0,
        caption: r.get(10)?,
        tags,
        has_edits: r.get::<_, i64>(11)? != 0,
        blake3_hash: r.get(12)?,
        dhash: dhash_raw.map(|v| v as u64),
        exif: ExifMetadata {
            date_taken_ts: taken_ts,
            camera_make: r.get(14)?,
            camera_model: r.get(15)?,
            lens_model: r.get(16)?,
            focal_length: r.get(17)?,
            aperture: r.get(18)?,
            exposure_time: r.get(19)?,
            iso: r.get::<_, Option<i64>>(20)?.map(|v| v as u32),
            orientation: r.get::<_, i64>(21)? as u8,
        },
    })
}

/// Builds a safe FTS5 prefix MATCH expression from raw user search input.
///
/// Each whitespace-separated word is sanitized and suffixed with `*` for instant search-as-you-type.
fn build_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

/// Converts a filesystem path to a normalized UTF-8 key string for SQLite storage.
pub fn path_to_key(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    // Strip Windows extended-length prefix if canonicalize produced one
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        s
    }
}

fn folder_prefix_like(folder_key: &str) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    if folder_key.ends_with(sep) || folder_key.ends_with('/') || folder_key.ends_with('\\') {
        format!("{folder_key}%")
    } else {
        format!("{folder_key}{sep}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_scanned(folder: &str, name: &str, ts: i64) -> ScannedPhoto {
        let f = PathBuf::from(folder);
        ScannedPhoto {
            path: f.join(name),
            folder: f,
            file_name: name.to_string(),
            file_size: 4096,
            modified_ts: ts,
            width: 1920,
            height: 1080,
            exif: ExifMetadata {
                date_taken_ts: Some(ts),
                camera_make: Some("Canon".into()),
                camera_model: Some("EOS R6".into()),
                orientation: 1,
                ..Default::default()
            },
            picasa_starred: false,
            picasa_caption: Some("Summer vacation".into()),
            picasa_keywords: vec!["travel".into(), "beach".into()],
        }
    }

    #[test]
    fn fts5_search_albums_tags_and_edits_roundtrip() {
        let mut db = CatalogDb::open_in_memory().unwrap();
        let batch = vec![
            sample_scanned("/photos/Italy", "sunset_rome.jpg", 1_700_000_100),
            sample_scanned("/photos/Japan", "kyoto_temple.jpg", 1_700_000_200),
        ];
        let (ins, upd) = db.upsert_scanned_batch(&batch).unwrap();
        assert_eq!((ins, upd), (2, 0));

        // Instant FTS5 prefix search by filename and camera
        let found = db
            .query_photos(&SearchFilter {
                query: "kyot eos".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file_name, "kyoto_temple.jpg");

        // Star, Album, Tag, and Non-destructive Edit roundtrip
        let pid = found[0].id;
        db.set_starred(&[pid], true).unwrap();
        db.add_tag_to_photos(&[pid], "architecture").unwrap();
        let album_id = db.create_album("Favorites 2026", "Best shots").unwrap();
        db.add_photos_to_album(album_id, &[pid]).unwrap();

        let edits = EditParams {
            exposure: 0.4,
            ..Default::default()
        };
        db.save_edit_params(pid, &edits).unwrap();
        assert_eq!(db.get_edit_params(pid).unwrap(), edits);

        let filtered = db
            .query_photos(&SearchFilter {
                album_id: Some(album_id),
                starred_only: true,
                edited_only: true,
                tag: Some("architecture".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, pid);
    }
}
