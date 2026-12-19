//! Top-level application state, background worker orchestration, animated media playback,
//! CLI/drag-drop handling, and transparent Picasa glass window management.

use crate::textures::ThumbnailManager;
use crate::theme::{AppPalette, apply_theme};
use crate::views;
use crossbeam_channel::{Receiver, unbounded};
use directories::UserDirs;
use egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, FontId, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Vec2, ViewportCommand,
};
use image::RgbImage;
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use u3picasa_core::SUPPORTED_EXTENSIONS;
use u3picasa_core::edit::{EditHistory, EditParams};
use u3picasa_core::model::{
    Album, AlbumId, DuplicateGroup, FolderSummary, LibraryLayoutMode, PhotoId, PhotoRecord,
    SearchFilter, TagSummary, WatchedFolder,
};
use u3picasa_core::pipeline::{
    ExportOptions, RgbHistogram, apply_edits, compute_auto_enhance, compute_histogram, export_photo,
};
use u3picasa_index::AppPaths;
use u3picasa_index::db::CatalogDb;
use u3picasa_index::scanner::{
    ScanProgress, ScanSummary, compute_missing_hashes, inspect_single_path,
    load_folder_for_quick_view, scan_roots,
};
use u3picasa_index::thumb_cache::{DecodedRgba, LoadedMedia, ThumbnailCache};
use u3picasa_index::watcher::LibraryWatcher;

/// Active top-level workspace mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    /// Main ultra-fast virtualized photo library grid.
    Library,
    /// Full-canvas transparent smoked-glass Picasa Photo Viewer with animations & GIF playback.
    Viewer,
    /// Non-destructive photo editor with live preview and export.
    Editor,
    /// Exact (BLAKE3) and Visual (dHash) duplicate photo finder.
    Duplicates,
}

/// Active tab in the non-destructive editor sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTab {
    /// Crop, Rotate, Straighten, "I'm Feeling Lucky" Auto Enhance.
    BasicFixes,
    /// Exposure, Contrast, Fill Light, Highlights, Saturation, White Balance, Sharpen, Vignette.
    Tuning,
    /// Stylized Picasa color effects (B&W, Sepia, Warmify, Cool Tone, Invert).
    Effects,
}

/// Duplicate detection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateScanMode {
    /// Bit-for-bit identical files via BLAKE3.
    Exact,
    /// Visually similar photos clustered by 64-bit dHash Hamming distance.
    Visual,
}

pub(crate) struct ViewerLoadResult {
    pub generation: u64,
    pub photo_id: PhotoId,
    pub outcome: Result<LoadedMedia, String>,
}

pub(crate) struct EditorLoadResult {
    pub photo_id: PhotoId,
    pub outcome: Result<(Arc<RgbImage>, DecodedRgba, EditParams), String>,
}

pub(crate) struct EditorRenderResult {
    pub generation: u64,
    pub photo_id: PhotoId,
    pub rgba: DecodedRgba,
    pub histogram: RgbHistogram,
}

pub(crate) enum HashWorkerMsg {
    Progress(usize, usize),
    Finished(Result<usize, String>),
}

pub(crate) enum ExportWorkerMsg {
    Progress(usize, usize),
    Finished {
        exported: usize,
        failed: usize,
        dest_dir: PathBuf,
    },
}

/// Interactive state for the Picasa Photo Viewer mode (with opening animation & animated GIFs).
pub struct ViewerState {
    pub photo_index: usize,
    pub loaded_photo_id: Option<PhotoId>,
    pub full_texture: Option<TextureHandle>,
    /// Decoded multi-frame textures + native delays for animated GIF / WebP playback.
    pub anim_frames: Vec<(TextureHandle, Duration)>,
    pub anim_index: usize,
    pub anim_last_tick: Instant,
    pub anim_paused: bool,

    pub histogram: Option<RgbHistogram>,
    pub load_error: Option<String>,

    /// Target zoom multiplier, smoothly interpolated visual zoom, and last computed fit scale.
    pub zoom: f32,
    pub display_zoom: f32,
    pub last_fit_scale: f32,
    pub fit_to_window: bool,
    pub pan: Vec2,
    pub zoom_hud_until: Option<Instant>,

    /// Opening pop-in & closing pop-out animation timestamps.
    pub open_anim_start: Instant,
    pub closing_start: Option<Instant>,
    pub close_to_app_exit: bool,
    pub close_cmd_sent: bool,

    /// Smoothly animated visibility (`0.0..=1.0`) of the auto-hiding bottom dock + file info bar.
    pub bottom_hud_alpha: f32,
    /// Smoothly animated visibility (`0.0..=1.0`) of the left/right edge navigation arrows.
    pub edge_arrows_alpha: f32,
    /// Last frame timestamp for frame-rate-independent HUD easing.
    pub last_hud_tick: Instant,

    pub show_info_panel: bool,
    pub show_filmstrip: bool,
    pub is_borderless_glass: bool,
    pub is_fullscreen: bool,

    pub slideshow_active: bool,
    pub slideshow_interval_secs: f32,
    pub slideshow_last_step: Instant,
    pub caption_draft: String,
    pub new_tag_draft: String,
    pub req_gen: Arc<AtomicU64>,
    pub result_rx: Option<Receiver<ViewerLoadResult>>,
}

impl Default for ViewerState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            photo_index: 0,
            loaded_photo_id: None,
            full_texture: None,
            anim_frames: Vec::new(),
            anim_index: 0,
            anim_last_tick: now,
            anim_paused: false,
            histogram: None,
            load_error: None,
            zoom: 1.0,
            display_zoom: 1.0,
            last_fit_scale: 1.0,
            fit_to_window: true,
            pan: Vec2::ZERO,
            zoom_hud_until: None,
            open_anim_start: now,
            closing_start: None,
            close_to_app_exit: false,
            close_cmd_sent: false,
            bottom_hud_alpha: 0.0,
            edge_arrows_alpha: 0.0,
            last_hud_tick: now,
            show_info_panel: false,
            show_filmstrip: false,
            is_borderless_glass: false,
            is_fullscreen: false,
            slideshow_active: false,
            slideshow_interval_secs: 3.0,
            slideshow_last_step: now,
            caption_draft: String::new(),
            new_tag_draft: String::new(),
            req_gen: Arc::new(AtomicU64::new(0)),
            result_rx: None,
        }
    }
}

impl ViewerState {
    /// Returns the currently active texture (animated GIF frame or static full-res texture).
    pub fn active_texture(&self) -> Option<TextureHandle> {
        if !self.anim_frames.is_empty() {
            let idx = self.anim_index.min(self.anim_frames.len() - 1);
            Some(self.anim_frames[idx].0.clone())
        } else {
            self.full_texture.clone()
        }
    }

    /// Returns `true` if the currently loaded photo is a multi-frame animation (GIF / WebP).
    pub fn is_animated(&self) -> bool {
        self.anim_frames.len() > 1
    }
}

/// Interactive state for the Non-Destructive Editor mode.
pub struct EditorState {
    pub photo_id: Option<PhotoId>,
    pub photo_record: Option<PhotoRecord>,
    pub proxy_rgb: Option<Arc<RgbImage>>,
    pub original_texture: Option<TextureHandle>,
    pub preview_texture: Option<TextureHandle>,
    pub histogram: Option<RgbHistogram>,
    pub load_error: Option<String>,
    pub params: EditParams,
    pub history: EditHistory,
    pub tab: EditorTab,
    pub show_before: bool,
    pub show_crop_guides: bool,
    pub render_gen: Arc<AtomicU64>,
    pub load_rx: Option<Receiver<EditorLoadResult>>,
    pub render_rx: Option<Receiver<EditorRenderResult>>,
    pub is_loading: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            photo_id: None,
            photo_record: None,
            proxy_rgb: None,
            original_texture: None,
            preview_texture: None,
            histogram: None,
            load_error: None,
            params: EditParams::default(),
            history: EditHistory::new(EditParams::default()),
            tab: EditorTab::BasicFixes,
            show_before: false,
            show_crop_guides: true,
            render_gen: Arc::new(AtomicU64::new(0)),
            load_rx: None,
            render_rx: None,
            is_loading: false,
        }
    }
}

/// State for the Duplicate Finder view.
pub struct DuplicatesState {
    pub mode: DuplicateScanMode,
    pub visual_threshold: u32,
    pub groups: Vec<DuplicateGroup>,
    pub selected_for_trash: HashSet<PhotoId>,
    pub hashing_active: bool,
    pub hash_progress: Option<(usize, usize)>,
    pub hash_rx: Option<Receiver<HashWorkerMsg>>,
    pub hash_cancel: Arc<AtomicBool>,
}

impl Default for DuplicatesState {
    fn default() -> Self {
        Self {
            mode: DuplicateScanMode::Exact,
            visual_threshold: 6,
            groups: Vec::new(),
            selected_for_trash: HashSet::new(),
            hashing_active: false,
            hash_progress: None,
            hash_rx: None,
            hash_cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Modal dialog state for Albums, Tags, Batch Rename, and Batch Export.
pub struct DialogState {
    pub new_album_open: bool,
    pub new_album_name: String,
    pub new_album_desc: String,

    pub add_tag_open: bool,
    pub add_tag_input: String,
    pub add_tag_targets: Vec<PhotoId>,

    pub batch_rename_open: bool,
    pub rename_pattern: String,
    pub rename_start_index: usize,

    pub batch_export_open: bool,
    pub export_format_idx: usize,
    pub export_quality: u8,
    pub export_max_edge_idx: usize,
    pub export_targets: Vec<PhotoId>,
}

impl Default for DialogState {
    fn default() -> Self {
        Self {
            new_album_open: false,
            new_album_name: String::new(),
            new_album_desc: String::new(),
            add_tag_open: false,
            add_tag_input: String::new(),
            add_tag_targets: Vec::new(),
            batch_rename_open: false,
            rename_pattern: "{folder}_{date}_{index:03}".to_string(),
            rename_start_index: 1,
            batch_export_open: false,
            export_format_idx: 0,
            export_quality: 92,
            export_max_edge_idx: 0,
            export_targets: Vec::new(),
        }
    }
}

/// Main U3Picasa desktop application controller.
pub struct U3PicasaApp {
    pub paths: AppPaths,
    pub db: CatalogDb,
    pub watcher: Option<LibraryWatcher>,
    pub thumbs: ThumbnailManager,

    pub dark_mode: bool,
    pub mode: AppMode,
    /// `true` when launched via OS "Open with" on a single image file (standalone Photo Viewer).
    pub launched_as_viewer: bool,

    // Library catalog views
    pub watched_folders: Vec<WatchedFolder>,
    pub folders: Vec<FolderSummary>,
    pub albums: Vec<Album>,
    pub tags: Vec<TagSummary>,
    pub filter: SearchFilter,
    pub photos: Vec<PhotoRecord>,
    pub total_library_count: usize,

    // Grid presentation & selection
    pub layout_mode: LibraryLayoutMode,
    pub thumb_size: f32,
    pub collapsed_folders: HashSet<PathBuf>,
    pub selected_ids: HashSet<PhotoId>,
    pub last_selected_index: Option<usize>,

    // Sub-views
    pub viewer: ViewerState,
    pub editor: EditorState,
    pub duplicates: DuplicatesState,
    pub dialogs: DialogState,

    // Background indexing & export
    pub scan_active: bool,
    pub scan_progress: Option<ScanProgress>,
    pub last_scan_summary: Option<ScanSummary>,
    pub scan_rx: Option<Receiver<ScanProgress>>,
    pub scan_cancel: Arc<AtomicBool>,

    pub export_active: bool,
    pub export_progress: Option<(usize, usize)>,
    pub export_rx: Option<Receiver<ExportWorkerMsg>>,

    // Live UI feedback
    pub status_toast: Option<(String, Instant)>,
    last_watch_poll: Instant,
    last_window_title: String,
}

impl U3PicasaApp {
    /// Initializes storage, SQLite WAL catalog, SIMD thumbnail cache, live watcher,
    /// and immediately opens `initial_path` if launched via OS "Open with" or CLI argument.
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let dark_mode = true;
        apply_theme(&cc.egui_ctx, dark_mode);

        let paths = AppPaths::resolve().expect("Failed to resolve U3Picasa data directories");
        let db = CatalogDb::open(&paths.catalog_db_path()).expect("Failed to open SQLite catalog");
        let thumb_cache = ThumbnailCache::new(paths.thumbnails_dir(), 320)
            .expect("Failed to initialize thumbnail cache");
        let thumbs =
            ThumbnailManager::new(thumb_cache, paths.catalog_db_path(), cc.egui_ctx.clone());
        let watcher = LibraryWatcher::new().ok();

        let launched_as_viewer = initial_path.as_ref().is_some_and(|p| p.is_file());

        let mut app = Self {
            paths,
            db,
            watcher,
            thumbs,
            dark_mode,
            mode: AppMode::Library,
            launched_as_viewer,
            watched_folders: Vec::new(),
            folders: Vec::new(),
            albums: Vec::new(),
            tags: Vec::new(),
            filter: SearchFilter::default(),
            photos: Vec::new(),
            total_library_count: 0,
            layout_mode: LibraryLayoutMode::GroupedByFolder,
            thumb_size: 175.0,
            collapsed_folders: HashSet::new(),
            selected_ids: HashSet::new(),
            last_selected_index: None,
            viewer: ViewerState {
                is_borderless_glass: launched_as_viewer,
                ..Default::default()
            },
            editor: EditorState::default(),
            duplicates: DuplicatesState::default(),
            dialogs: DialogState::default(),
            scan_active: false,
            scan_progress: None,
            last_scan_summary: None,
            scan_rx: None,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            export_active: false,
            export_progress: None,
            export_rx: None,
            status_toast: None,
            last_watch_poll: Instant::now(),
            last_window_title: String::new(),
        };

        app.reload_metadata();
        app.sync_watcher_roots();

        // Handle OS "Open with" / CLI file or folder launch immediately!
        if let Some(path) = initial_path {
            if path.is_file() {
                app.open_image_file(&path, &cc.egui_ctx);
                return app;
            } else if path.is_dir() {
                app.add_and_scan_folder(&path, &cc.egui_ctx);
                return app;
            }
        }

        app.reload_photos();

        if !app.watched_folders.is_empty() {
            app.start_library_scan(&cc.egui_ctx);
        }

        app
    }

    /// Returns the active visual palette for the current dark/light theme.
    pub fn palette(&self) -> AppPalette {
        AppPalette::for_mode(self.dark_mode)
    }

    /// Shows a transient status toast at the bottom of the screen for 4.5 seconds.
    pub fn toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    /// Switches into standard decorated window chrome for Library / Editor / Duplicates modes.
    pub fn switch_to_decorated_mode(&mut self, target: AppMode, ctx: &Context) {
        self.viewer.slideshow_active = false;
        self.viewer.closing_start = None;
        self.viewer.close_cmd_sent = false;
        self.launched_as_viewer = false;
        if self.viewer.is_borderless_glass {
            self.viewer.is_borderless_glass = false;
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
        }
        if self.viewer.is_fullscreen {
            self.viewer.is_fullscreen = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        self.mode = target;
        if target == AppMode::Library {
            self.reload_photos();
        }
    }

    /// Starts the smooth Picasa zoom-out close animation (either closing standalone Photo Viewer
    /// or returning gracefully to the Library).
    pub fn begin_viewer_close(&mut self, ctx: &Context) {
        self.viewer.slideshow_active = false;
        if self.viewer.closing_start.is_none() {
            self.viewer.closing_start = Some(Instant::now());
            self.viewer.close_to_app_exit = self.launched_as_viewer;
            ctx.request_repaint();
        }
    }

    /// Reloads sidebar collections (watched folders, folder tree, albums, tags, total count).
    pub fn reload_metadata(&mut self) {
        self.watched_folders = self.db.list_watched_folders().unwrap_or_default();
        self.folders = self.db.list_folder_summaries().unwrap_or_default();
        self.albums = self.db.list_albums().unwrap_or_default();
        self.tags = self.db.list_tags().unwrap_or_default();
        self.total_library_count = self.db.total_photo_count().unwrap_or(0);
    }

    /// Executes the active [`SearchFilter`] against SQLite (with FTS5 when searching).
    pub fn reload_photos(&mut self) {
        self.thumbs.bump_epoch();
        self.photos = self.db.query_photos(&self.filter).unwrap_or_default();
        let valid: HashSet<PhotoId> = self.photos.iter().map(|p| p.id).collect();
        self.selected_ids.retain(|id| valid.contains(id));
    }

    /// Synchronizes live OS filesystem watchers with the active watched folder roots.
    pub fn sync_watcher_roots(&mut self) {
        if let Some(ref mut watcher) = self.watcher {
            let roots: Vec<PathBuf> = self
                .watched_folders
                .iter()
                .filter(|w| w.enabled)
                .map(|w| w.path.clone())
                .collect();
            watcher.sync_roots(&roots);
        }
    }

    /// Instantly opens any single image file on disk in Picasa Photo Viewer mode, automatically
    /// loading all sibling photos in its parent folder for instant arrow & filmstrip navigation.
    pub fn open_image_file(&mut self, path: &Path, ctx: &Context) {
        match load_folder_for_quick_view(&mut self.db, path) {
            Ok((folder_photos, target_idx)) if !folder_photos.is_empty() => {
                self.reload_metadata();
                self.photos = folder_photos;
                self.open_viewer_at(target_idx, ctx);
            }
            Ok(_) => {
                self.toast(format!("Could not read image: {}", path.display()));
            }
            Err(e) => {
                self.toast(format!("Failed to open {}: {e}", path.display()));
            }
        }
    }

    /// Opens a native OS file picker to view any image immediately without importing a folder.
    pub fn prompt_open_image_file(&mut self, ctx: &Context) {
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Open Image in U3Picasa Photo Viewer")
            .add_filter("Images", SUPPORTED_EXTENSIONS)
            .pick_file()
        {
            self.open_image_file(&file, ctx);
        }
    }

    /// Adds a directory to watched roots, switches to Library view, and scans it immediately.
    pub fn add_and_scan_folder(&mut self, folder: &Path, ctx: &Context) {
        if let Err(e) = self.db.add_watched_folder(folder) {
            self.toast(format!("Failed to add folder: {e}"));
            return;
        }
        self.switch_to_decorated_mode(AppMode::Library, ctx);
        self.reload_metadata();
        self.reload_photos();
        self.sync_watcher_roots();
        self.toast(format!("Scanning folder: {}", folder.display()));
        self.start_library_scan(ctx);
    }

    /// One-click classic Picasa onboarding: adds and scans the OS user's standard Pictures folder.
    pub fn add_system_pictures_folder(&mut self, ctx: &Context) {
        if let Some(pic_dir) = UserDirs::new().and_then(|u| u.picture_dir().map(Path::to_path_buf))
        {
            if pic_dir.exists() {
                self.add_and_scan_folder(&pic_dir, ctx);
                return;
            }
        }
        self.prompt_add_watched_folder(ctx);
    }

    /// Returns the OS standard Pictures directory path if available.
    pub fn system_pictures_dir() -> Option<PathBuf> {
        UserDirs::new()
            .and_then(|u| u.picture_dir().map(Path::to_path_buf))
            .filter(|p| p.exists())
    }

    /// Opens a native OS folder picker to add a new watched library root and scans it immediately.
    pub fn prompt_add_watched_folder(&mut self, ctx: &Context) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose Photo Folder to Watch & Index")
            .pick_folder()
        {
            self.add_and_scan_folder(&folder, ctx);
        }
    }

    /// Spawns a non-blocking Rayon parallel scan across all enabled watched folders.
    pub fn start_library_scan(&mut self, ctx: &Context) {
        if self.scan_active {
            return;
        }
        let roots: Vec<PathBuf> = self
            .watched_folders
            .iter()
            .filter(|w| w.enabled)
            .map(|w| w.path.clone())
            .collect();
        if roots.is_empty() {
            return;
        }

        let db_path = self.paths.catalog_db_path();
        let (tx, rx) = unbounded::<ScanProgress>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let ctx_clone = ctx.clone();

        self.scan_active = true;
        self.scan_progress = Some(ScanProgress::Discovering { discovered: 0 });
        self.scan_rx = Some(rx);
        self.scan_cancel = cancel;

        let _ = thread::Builder::new()
            .name("u3picasa-scanner".into())
            .spawn(move || {
                let _ = scan_roots(&db_path, &roots, Some(&tx), &cancel_worker);
                ctx_clone.request_repaint();
            });
    }

    /// Opens the Photo Viewer focused on `index` in `self.photos` with Picasa's signature
    /// pop-open animation and smoked glass presentation.
    pub fn open_viewer_at(&mut self, index: usize, ctx: &Context) {
        if self.photos.is_empty() {
            return;
        }
        let idx = index.min(self.photos.len() - 1);
        self.viewer.photo_index = idx;
        self.viewer.fit_to_window = true;
        self.viewer.zoom = 1.0;
        self.viewer.display_zoom = 1.0;
        self.viewer.pan = Vec2::ZERO;
        self.viewer.slideshow_active = false;
        self.viewer.load_error = None;
        self.viewer.closing_start = None;
        self.viewer.close_cmd_sent = false;
        self.viewer.open_anim_start = Instant::now();
        self.viewer.bottom_hud_alpha = 0.0;
        self.viewer.edge_arrows_alpha = 0.0;
        self.viewer.last_hud_tick = Instant::now();
        self.mode = AppMode::Viewer;
        self.request_viewer_photo(ctx);
        ctx.request_repaint();
    }

    /// Triggers an asynchronous decode (static RGBA or animated GIF/WebP frames) for the viewer.
    pub fn request_viewer_photo(&mut self, ctx: &Context) {
        let Some(photo) = self.photos.get(self.viewer.photo_index).cloned() else {
            return;
        };
        self.viewer.caption_draft = photo.caption.clone();
        self.viewer.new_tag_draft.clear();
        self.viewer.loaded_photo_id = None;
        self.viewer.full_texture = None;
        self.viewer.anim_frames.clear();
        self.viewer.anim_index = 0;
        self.viewer.anim_paused = false;
        self.viewer.histogram = None;
        self.viewer.load_error = None;
        self.viewer.open_anim_start = Instant::now();

        let gen_id = self.viewer.req_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let gen_ref = Arc::clone(&self.viewer.req_gen);
        let (tx, rx) = unbounded::<ViewerLoadResult>();
        self.viewer.result_rx = Some(rx);

        let db_path = self.paths.catalog_db_path();
        let ctx_clone = ctx.clone();

        let _ = thread::Builder::new()
            .name("u3picasa-viewer-load".into())
            .spawn(move || {
                if gen_ref.load(Ordering::SeqCst) != gen_id {
                    return;
                }
                let edits = if photo.has_edits {
                    CatalogDb::open(&db_path)
                        .ok()
                        .and_then(|db| db.get_edit_params(photo.id).ok())
                        .unwrap_or_default()
                } else {
                    EditParams::default()
                };

                let outcome = ThumbnailCache::load_viewer_media(
                    &photo.path,
                    photo.exif.orientation,
                    3200,
                    &edits,
                )
                .map_err(|e| e.to_string());

                if gen_ref.load(Ordering::SeqCst) == gen_id {
                    let _ = tx.send(ViewerLoadResult {
                        generation: gen_id,
                        photo_id: photo.id,
                        outcome,
                    });
                    ctx_clone.request_repaint();
                }
            });
    }

    /// Classic Picasa Photo Viewer instant 90-degree non-destructive rotation right from the Viewer.
    pub fn viewer_quick_rotate(&mut self, clockwise: bool, ctx: &Context) {
        let Some(photo) = self.photos.get(self.viewer.photo_index).cloned() else {
            return;
        };
        let mut edits = self.db.get_edit_params(photo.id).unwrap_or_default();
        if clockwise {
            edits.rotate_cw();
        } else {
            edits.rotate_ccw();
        }
        if let Err(e) = self.db.save_edit_params(photo.id, &edits) {
            self.toast(format!("Rotation failed: {e}"));
            return;
        }
        let has_edits = !edits.is_identity();
        if let Some(p) = self.photos.get_mut(self.viewer.photo_index) {
            p.has_edits = has_edits;
        }
        self.thumbs.invalidate_photo(photo.id);
        self.request_viewer_photo(ctx);
    }

    /// Moves the currently viewed photo safely to the OS Recycle Bin / Trash and advances cleanly.
    pub fn viewer_trash_current(&mut self, ctx: &Context) {
        let Some(photo) = self.photos.get(self.viewer.photo_index).cloned() else {
            return;
        };
        match trash::delete(&photo.path) {
            Ok(()) => {
                let _ = self.db.delete_photos_by_ids(&[photo.id]);
                self.photos.remove(self.viewer.photo_index);
                self.reload_metadata();
                self.toast(format!("Moved '{}' to Recycle Bin", photo.file_name));
                if self.photos.is_empty() {
                    self.switch_to_decorated_mode(AppMode::Library, ctx);
                } else {
                    if self.viewer.photo_index >= self.photos.len() {
                        self.viewer.photo_index = self.photos.len() - 1;
                    }
                    self.request_viewer_photo(ctx);
                }
            }
            Err(e) => self.toast(format!("Could not move to Recycle Bin: {e}")),
        }
    }

    /// Smoothly steps the viewer zoom by `factor` (used by Up/Down arrow keys and dock buttons).
    pub fn viewer_step_zoom(&mut self, factor: f32, ctx: &Context) {
        let base = if self.viewer.fit_to_window {
            self.viewer.display_zoom = self.viewer.last_fit_scale;
            self.viewer.last_fit_scale
        } else {
            self.viewer.zoom
        };
        let next = (base * factor).clamp(0.08, 12.0);
        self.viewer.fit_to_window = false;
        self.viewer.zoom = next;
        self.viewer.zoom_hud_until = Some(Instant::now() + Duration::from_millis(1050));
        ctx.request_repaint();
    }

    /// Toggles borderless smoked-glass overlay mode in the Photo Viewer.
    pub fn toggle_viewer_glass_fullscreen(&mut self, ctx: &Context) {
        self.viewer.is_fullscreen = !self.viewer.is_fullscreen;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.viewer.is_fullscreen));
    }

    /// Opens the Non-Destructive Editor for `photo`.
    pub fn open_editor(&mut self, photo: PhotoRecord, ctx: &Context) {
        self.switch_to_decorated_mode(AppMode::Editor, ctx);
        self.editor = EditorState {
            photo_id: Some(photo.id),
            photo_record: Some(photo.clone()),
            is_loading: true,
            ..Default::default()
        };

        let (tx, rx) = unbounded::<EditorLoadResult>();
        self.editor.load_rx = Some(rx);

        let db_path = self.paths.catalog_db_path();
        let ctx_clone = ctx.clone();
        let _ = thread::Builder::new()
            .name("u3picasa-editor-load".into())
            .spawn(move || {
                let initial_params = CatalogDb::open(&db_path)
                    .ok()
                    .and_then(|db| db.get_edit_params(photo.id).ok())
                    .unwrap_or_default();

                let outcome = ThumbnailCache::load_oriented_rgb(
                    &photo.path,
                    photo.exif.orientation,
                    Some(1400),
                )
                .map(|proxy| {
                    let original_rgba = DecodedRgba::from_rgb(&proxy);
                    (Arc::new(proxy), original_rgba, initial_params)
                })
                .map_err(|e| e.to_string());

                let _ = tx.send(EditorLoadResult {
                    photo_id: photo.id,
                    outcome,
                });
                ctx_clone.request_repaint();
            });
    }

    /// Schedules a fast background Rayon render of the active editor proxy with current `EditParams`.
    pub fn schedule_editor_render(&mut self, ctx: &Context) {
        let Some(photo_id) = self.editor.photo_id else {
            return;
        };
        let Some(proxy) = self.editor.proxy_rgb.clone() else {
            return;
        };
        let params = self.editor.params.clone();
        let gen_id = self.editor.render_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let gen_ref = Arc::clone(&self.editor.render_gen);
        let (tx, rx) = unbounded::<EditorRenderResult>();
        self.editor.render_rx = Some(rx);
        let ctx_clone = ctx.clone();

        let _ = thread::Builder::new()
            .name("u3picasa-editor-render".into())
            .spawn(move || {
                if gen_ref.load(Ordering::SeqCst) != gen_id {
                    return;
                }
                let rendered = apply_edits(&proxy, &params);
                if gen_ref.load(Ordering::SeqCst) != gen_id {
                    return;
                }
                let histogram = compute_histogram(&rendered);
                let rgba = DecodedRgba::from_rgb(&rendered);
                let _ = tx.send(EditorRenderResult {
                    generation: gen_id,
                    photo_id,
                    rgba,
                    histogram,
                });
                ctx_clone.request_repaint();
            });
    }

    /// Persists the current non-destructive edit recipe to SQLite, pushes Undo history,
    /// and refreshes the photo's thumbnail in the library grid.
    pub fn commit_editor_params(&mut self, ctx: &Context) {
        self.editor.params.clamp();
        self.editor.history.push(self.editor.params.clone());
        if let Some(pid) = self.editor.photo_id {
            if let Err(e) = self.db.save_edit_params(pid, &self.editor.params) {
                self.toast(format!("Failed to save edit recipe: {e}"));
                return;
            }
            self.thumbs.invalidate_photo(pid);
            let has_edits = !self.editor.params.is_identity();
            if let Some(p) = self.photos.iter_mut().find(|p| p.id == pid) {
                p.has_edits = has_edits;
            }
            if let Some(ref mut rec) = self.editor.photo_record {
                rec.has_edits = has_edits;
            }
        }
        self.schedule_editor_render(ctx);
    }

    /// Runs Picasa's "I'm Feeling Lucky" auto-enhance on the currently loaded editor proxy.
    pub fn run_auto_enhance(&mut self, ctx: &Context) {
        if let Some(ref proxy) = self.editor.proxy_rgb {
            let enhanced = compute_auto_enhance(proxy, &self.editor.params);
            self.editor.params = enhanced;
            self.commit_editor_params(ctx);
            self.toast("Applied 'I'm Feeling Lucky' Auto Enhance");
        }
    }

    /// Toggles starred state on a batch of photo IDs and updates in-memory state immediately.
    pub fn set_starred(&mut self, ids: &[PhotoId], starred: bool) {
        if ids.is_empty() {
            return;
        }
        if let Err(e) = self.db.set_starred(ids, starred) {
            self.toast(format!("Star update failed: {e}"));
            return;
        }
        let id_set: HashSet<PhotoId> = ids.iter().copied().collect();
        for p in &mut self.photos {
            if id_set.contains(&p.id) {
                p.starred = starred;
            }
        }
        if self.filter.starred_only && !starred {
            self.reload_photos();
        }
    }

    /// Starts parallel BLAKE3 + dHash computation and then refreshes duplicate groups.
    pub fn start_duplicate_scan(&mut self, ctx: &Context) {
        if self.duplicates.hashing_active {
            return;
        }
        let db_path = self.paths.catalog_db_path();
        let (tx, rx) = unbounded::<HashWorkerMsg>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_w = Arc::clone(&cancel);
        let ctx_clone = ctx.clone();

        self.duplicates.hashing_active = true;
        self.duplicates.hash_progress = Some((0, 0));
        self.duplicates.hash_rx = Some(rx);
        self.duplicates.hash_cancel = cancel;

        let _ = thread::Builder::new()
            .name("u3picasa-hasher".into())
            .spawn(move || {
                let (ptx, prx) = unbounded::<ScanProgress>();
                let tx_fwd = tx.clone();
                let ctx_p = ctx_clone.clone();
                let fwd = thread::spawn(move || {
                    while let Ok(msg) = prx.recv() {
                        if let ScanProgress::Hashing { processed, total } = msg {
                            let _ = tx_fwd.try_send(HashWorkerMsg::Progress(processed, total));
                            ctx_p.request_repaint();
                        }
                    }
                });

                let res = compute_missing_hashes(&db_path, Some(&ptx), &cancel_w)
                    .map_err(|e| e.to_string());
                drop(ptx);
                let _ = fwd.join();
                let _ = tx.send(HashWorkerMsg::Finished(res));
                ctx_clone.request_repaint();
            });
    }

    /// Queries SQLite for exact or visual duplicate clusters using already-computed hashes.
    pub fn refresh_duplicate_groups(&mut self) {
        self.duplicates.selected_for_trash.clear();
        self.duplicates.groups = match self.duplicates.mode {
            DuplicateScanMode::Exact => self.db.find_exact_duplicates().unwrap_or_default(),
            DuplicateScanMode::Visual => self
                .db
                .find_visual_duplicates(self.duplicates.visual_threshold)
                .unwrap_or_default(),
        };
    }

    /// Starts a parallel Rayon batch export of `photo_ids` into `dest_dir` with non-destructive edits.
    pub fn start_batch_export(
        &mut self,
        photo_ids: Vec<PhotoId>,
        dest_dir: PathBuf,
        options: ExportOptions,
        ctx: &Context,
    ) {
        if self.export_active || photo_ids.is_empty() {
            return;
        }
        let mut jobs: Vec<(PhotoRecord, EditParams)> = Vec::with_capacity(photo_ids.len());
        for pid in photo_ids {
            if let Ok(Some(rec)) = self.db.get_photo(pid) {
                let edits = self.db.get_edit_params(pid).unwrap_or_default();
                jobs.push((rec, edits));
            }
        }
        let total = jobs.len();
        if total == 0 {
            return;
        }

        let (tx, rx) = unbounded::<ExportWorkerMsg>();
        self.export_active = true;
        self.export_progress = Some((0, total));
        self.export_rx = Some(rx);
        let ctx_clone = ctx.clone();

        let _ = thread::Builder::new()
            .name("u3picasa-export".into())
            .spawn(move || {
                let done = AtomicU64::new(0);
                let ok_count = AtomicU64::new(0);
                let fail_count = AtomicU64::new(0);
                let ext = options.format.extension();

                jobs.par_iter().for_each(|(photo, edits)| {
                    let stem = photo
                        .path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("photo");
                    let mut target = dest_dir.join(format!("{stem}.{ext}"));
                    if target == photo.path {
                        target = dest_dir.join(format!("{stem}_edited.{ext}"));
                    }
                    if target.exists() {
                        target = dest_dir.join(format!("{stem}_{}.{ext}", photo.id));
                    }

                    match export_photo(&photo.path, &target, photo.exif.orientation, edits, options)
                    {
                        Ok(()) => {
                            ok_count.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(_) => {
                            fail_count.fetch_add(1, Ordering::Relaxed);
                        }
                    }

                    let finished = done.fetch_add(1, Ordering::Relaxed) as usize + 1;
                    let _ = tx.try_send(ExportWorkerMsg::Progress(finished, total));
                    ctx_clone.request_repaint();
                });

                let _ = tx.send(ExportWorkerMsg::Finished {
                    exported: ok_count.load(Ordering::Relaxed) as usize,
                    failed: fail_count.load(Ordering::Relaxed) as usize,
                    dest_dir,
                });
                ctx_clone.request_repaint();
            });
    }

    /// Handles drag-and-drop of image files or folders directly onto the U3Picasa window.
    fn handle_drag_and_drop(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });

        for path in dropped {
            if path.is_file() {
                self.open_image_file(&path, ctx);
                break;
            } else if path.is_dir() {
                self.add_and_scan_folder(&path, ctx);
                break;
            }
        }

        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if is_hovering {
            let pal = self.palette();
            let rect = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("u3picasa_drop_overlay"),
            ));
            painter.rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(10, 14, 24, 195),
            );
            painter.rect_stroke(
                rect.shrink(18.0),
                CornerRadius::same(16),
                Stroke::new(2.5_f32, pal.accent),
                StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Drop an image to view instantly, or drop a folder to add to your Library",
                FontId::proportional(20.0),
                Color32::WHITE,
            );
        }
    }

    /// Keeps the OS window title synced with the active photo or workspace mode.
    fn sync_window_title(&mut self, ctx: &Context) {
        let desired = match self.mode {
            AppMode::Viewer => {
                if let Some(p) = self.photos.get(self.viewer.photo_index) {
                    format!(
                        "{} ({}/{}) — U3Picasa Photo Viewer",
                        p.file_name,
                        self.viewer.photo_index + 1,
                        self.photos.len()
                    )
                } else {
                    "U3Picasa Photo Viewer".to_string()
                }
            }
            AppMode::Editor => {
                if let Some(ref p) = self.editor.photo_record {
                    format!("Editing {} — U3Picasa", p.file_name)
                } else {
                    "U3Picasa Editor".to_string()
                }
            }
            AppMode::Duplicates => "Duplicate Finder — U3Picasa".to_string(),
            AppMode::Library => "U3Picasa — Ultra-Fast Photo Organizer".to_string(),
        };
        if desired != self.last_window_title {
            self.last_window_title = desired.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(desired));
        }
    }

    /// Advances animated GIF/WebP frames and handles Picasa's closing animation completion.
    fn tick_viewer_animations(&mut self, ctx: &Context) {
        if self.mode != AppMode::Viewer {
            return;
        }

        // Complete fast subtle zoom-out close animation WITHOUT resetting `closing_start`
        // on app exit, so the final pre-close frame stays at alpha 0.0 (zero blink/flash!).
        if let Some(start) = self.viewer.closing_start {
            let elapsed = start.elapsed().as_secs_f32();
            if elapsed >= 0.095 {
                if self.viewer.close_to_app_exit {
                    if !self.viewer.close_cmd_sent {
                        self.viewer.close_cmd_sent = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                } else {
                    self.viewer.closing_start = None;
                    self.switch_to_decorated_mode(AppMode::Library, ctx);
                }
                return;
            }
            ctx.request_repaint();
        }

        // Opening zoom-in animation (~220ms)
        if self.viewer.open_anim_start.elapsed() < Duration::from_millis(240) {
            ctx.request_repaint();
        }

        // Smooth zoom interpolation
        if !self.viewer.fit_to_window {
            let diff = self.viewer.zoom - self.viewer.display_zoom;
            if diff.abs() > 0.002 {
                self.viewer.display_zoom += diff * 0.32;
                ctx.request_repaint();
            } else {
                self.viewer.display_zoom = self.viewer.zoom;
            }
        }

        // Zoom HUD fadeout repaint
        if let Some(until) = self.viewer.zoom_hud_until {
            if Instant::now() < until {
                ctx.request_repaint();
            } else {
                self.viewer.zoom_hud_until = None;
            }
        }

        // Animated GIF / WebP frame scheduler (zero CPU spin between frames!)
        if self.viewer.is_animated() && !self.viewer.anim_paused {
            let delay = self.viewer.anim_frames[self.viewer.anim_index].1;
            let elapsed = self.viewer.anim_last_tick.elapsed();
            if elapsed >= delay {
                self.viewer.anim_index =
                    (self.viewer.anim_index + 1) % self.viewer.anim_frames.len();
                self.viewer.anim_last_tick = Instant::now();
                let next_delay = self.viewer.anim_frames[self.viewer.anim_index].1;
                ctx.request_repaint_after(next_delay);
            } else {
                ctx.request_repaint_after(delay - elapsed);
            }
        }
    }

    /// Polls all asynchronous channels (thumbnails, scanner, watcher, viewer, editor, hasher, export).
    fn poll_background_tasks(&mut self, ctx: &Context) {
        self.thumbs.begin_frame(ctx);
        self.tick_viewer_animations(ctx);

        // 1. Poll parallel library scanner
        let mut scan_done: Option<ScanSummary> = None;
        if let Some(ref rx) = self.scan_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ScanProgress::Completed(summary) => {
                        scan_done = Some(summary);
                    }
                    other => {
                        self.scan_progress = Some(other);
                    }
                }
            }
        }
        if let Some(summary) = scan_done {
            self.scan_active = false;
            self.scan_rx = None;
            self.scan_progress = None;
            let msg = format!(
                "Scanned {} photos in {:.2}s ({:.0} photos/sec — {} new, {} updated, {} skipped)",
                summary.total_discovered,
                summary.elapsed_ms as f64 / 1000.0,
                summary.photos_per_sec(),
                summary.newly_indexed,
                summary.updated,
                summary.skipped
            );
            self.last_scan_summary = Some(summary);
            self.reload_metadata();
            if self.mode != AppMode::Viewer {
                self.reload_photos();
            }
            self.toast(msg);
        }

        // 2. Poll live filesystem watcher every 400ms
        if self.last_watch_poll.elapsed() >= Duration::from_millis(400) {
            self.last_watch_poll = Instant::now();
            let batches = self
                .watcher
                .as_ref()
                .map(|w| w.poll_batches())
                .unwrap_or_default();
            if !batches.is_empty() {
                let mut changed = false;
                for batch in batches {
                    if !batch.removed.is_empty() {
                        if let Ok(n) = self.db.delete_photos_by_paths(&batch.removed) {
                            if n > 0 {
                                changed = true;
                            }
                        }
                    }
                    if !batch.upserted.is_empty() {
                        let scanned: Vec<_> = batch
                            .upserted
                            .par_iter()
                            .filter_map(|p| inspect_single_path(p))
                            .collect();
                        if !scanned.is_empty() && self.db.upsert_scanned_batch(&scanned).is_ok() {
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.reload_metadata();
                    if self.mode == AppMode::Library {
                        self.reload_photos();
                    }
                }
            }
        }

        // 3. Poll Viewer media decode (static RGBA or multi-frame animated GIF/WebP!)
        if let Some(ref rx) = self.viewer.result_rx {
            while let Ok(res) = rx.try_recv() {
                if res.generation == self.viewer.req_gen.load(Ordering::SeqCst) {
                    match res.outcome {
                        Ok(LoadedMedia::Static { rgba, histogram }) => {
                            let img = ColorImage::from_rgba_unmultiplied(
                                [rgba.width, rgba.height],
                                &rgba.pixels,
                            );
                            self.viewer.full_texture = Some(ctx.load_texture(
                                format!("viewer-full-{}-{}", res.photo_id, res.generation),
                                img,
                                TextureOptions::LINEAR,
                            ));
                            self.viewer.anim_frames.clear();
                            self.viewer.histogram = Some(histogram);
                            self.viewer.loaded_photo_id = Some(res.photo_id);
                            self.viewer.load_error = None;
                        }
                        Ok(LoadedMedia::Animated { frames, histogram }) => {
                            let mut gpu_frames = Vec::with_capacity(frames.len());
                            for (idx, frame) in frames.into_iter().enumerate() {
                                let img = ColorImage::from_rgba_unmultiplied(
                                    [frame.rgba.width, frame.rgba.height],
                                    &frame.rgba.pixels,
                                );
                                let tex = ctx.load_texture(
                                    format!(
                                        "viewer-anim-{}-{}-{}",
                                        res.photo_id, res.generation, idx
                                    ),
                                    img,
                                    TextureOptions::LINEAR,
                                );
                                gpu_frames.push((tex, frame.delay));
                            }
                            let first_delay = gpu_frames
                                .first()
                                .map(|(_, d)| *d)
                                .unwrap_or(Duration::from_millis(100));
                            self.viewer.full_texture = None;
                            self.viewer.anim_frames = gpu_frames;
                            self.viewer.anim_index = 0;
                            self.viewer.anim_last_tick = Instant::now();
                            self.viewer.anim_paused = false;
                            self.viewer.histogram = Some(histogram);
                            self.viewer.loaded_photo_id = Some(res.photo_id);
                            self.viewer.load_error = None;
                            ctx.request_repaint_after(first_delay);
                        }
                        Err(err_msg) => {
                            self.viewer.full_texture = None;
                            self.viewer.anim_frames.clear();
                            self.viewer.loaded_photo_id = Some(res.photo_id);
                            self.viewer.load_error = Some(err_msg);
                        }
                    }
                }
            }
        }

        // 4. Poll Editor proxy load
        let mut editor_loaded: Option<EditorLoadResult> = None;
        if let Some(ref rx) = self.editor.load_rx {
            if let Ok(res) = rx.try_recv() {
                editor_loaded = Some(res);
            }
        }
        if let Some(res) = editor_loaded {
            if self.editor.photo_id == Some(res.photo_id) {
                self.editor.is_loading = false;
                self.editor.load_rx = None;
                match res.outcome {
                    Ok((proxy_rgb, original_rgba, initial_params)) => {
                        let orig_img = ColorImage::from_rgba_unmultiplied(
                            [original_rgba.width, original_rgba.height],
                            &original_rgba.pixels,
                        );
                        self.editor.original_texture = Some(ctx.load_texture(
                            format!("editor-orig-{}", res.photo_id),
                            orig_img,
                            TextureOptions::LINEAR,
                        ));
                        self.editor.proxy_rgb = Some(proxy_rgb);
                        self.editor.params = initial_params.clone();
                        self.editor.history = EditHistory::new(initial_params);
                        self.editor.load_error = None;
                        self.schedule_editor_render(ctx);
                    }
                    Err(e) => {
                        self.editor.load_error = Some(e);
                    }
                }
            }
        }

        // 5. Poll Editor live preview render
        if let Some(ref rx) = self.editor.render_rx {
            while let Ok(res) = rx.try_recv() {
                if res.generation == self.editor.render_gen.load(Ordering::SeqCst)
                    && self.editor.photo_id == Some(res.photo_id)
                {
                    let img = ColorImage::from_rgba_unmultiplied(
                        [res.rgba.width, res.rgba.height],
                        &res.rgba.pixels,
                    );
                    self.editor.preview_texture = Some(ctx.load_texture(
                        format!("editor-prev-{}-{}", res.photo_id, res.generation),
                        img,
                        TextureOptions::LINEAR,
                    ));
                    self.editor.histogram = Some(res.histogram);
                }
            }
        }

        // 6. Poll Duplicate hasher
        let mut hash_done: Option<Result<usize, String>> = None;
        if let Some(ref rx) = self.duplicates.hash_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    HashWorkerMsg::Progress(done, total) => {
                        self.duplicates.hash_progress = Some((done, total));
                    }
                    HashWorkerMsg::Finished(res) => {
                        hash_done = Some(res);
                    }
                }
            }
        }
        if let Some(res) = hash_done {
            self.duplicates.hashing_active = false;
            self.duplicates.hash_rx = None;
            self.duplicates.hash_progress = None;
            match res {
                Ok(n) => {
                    self.refresh_duplicate_groups();
                    self.toast(format!(
                        "Duplicate scan ready ({n} newly fingerprinted, {} groups found)",
                        self.duplicates.groups.len()
                    ));
                }
                Err(e) => self.toast(format!("Hashing failed: {e}")),
            }
        }

        // 7. Poll Batch Export
        let mut export_done: Option<(usize, usize, PathBuf)> = None;
        if let Some(ref rx) = self.export_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ExportWorkerMsg::Progress(done, total) => {
                        self.export_progress = Some((done, total));
                    }
                    ExportWorkerMsg::Finished {
                        exported,
                        failed,
                        dest_dir,
                    } => {
                        export_done = Some((exported, failed, dest_dir));
                    }
                }
            }
        }
        if let Some((exported, failed, dest_dir)) = export_done {
            self.export_active = false;
            self.export_rx = None;
            self.export_progress = None;
            if failed == 0 {
                self.toast(format!(
                    "Exported {exported} photo(s) to {}",
                    dest_dir.display()
                ));
            } else {
                self.toast(format!(
                    "Exported {exported} photo(s) ({failed} failed) to {}",
                    dest_dir.display()
                ));
            }
        }

        if let Some((_, at)) = self.status_toast {
            if at.elapsed() > Duration::from_millis(4500) {
                self.status_toast = None;
            }
        }

        if self.mode == AppMode::Viewer && self.viewer.slideshow_active && !self.photos.is_empty() {
            let interval = Duration::from_secs_f32(self.viewer.slideshow_interval_secs.max(1.0));
            if self.viewer.slideshow_last_step.elapsed() >= interval {
                self.viewer.slideshow_last_step = Instant::now();
                self.viewer.photo_index = (self.viewer.photo_index + 1) % self.photos.len();
                self.request_viewer_photo(ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        if self.watcher.is_some() && !self.watched_folders.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(800));
        }
    }

    /// Global keyboard shortcuts respecting text-input focus.
    fn handle_shortcuts(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() {
            return;
        }

        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
            self.prompt_open_image_file(ctx);
            return;
        }

        match self.mode {
            AppMode::Library => {
                if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                    self.selected_ids = self.photos.iter().map(|p| p.id).collect();
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.selected_ids.clear();
                }
                if ctx.input(|i| i.key_pressed(egui::Key::S)) && !self.selected_ids.is_empty() {
                    let ids: Vec<PhotoId> = self.selected_ids.iter().copied().collect();
                    let any_unstarred = self
                        .photos
                        .iter()
                        .any(|p| self.selected_ids.contains(&p.id) && !p.starred);
                    self.set_starred(&ids, any_unstarred);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if let Some(idx) = self.last_selected_index {
                        self.open_viewer_at(idx, ctx);
                    } else if let Some(first_id) = self.selected_ids.iter().next().copied() {
                        if let Some(pos) = self.photos.iter().position(|p| p.id == first_id) {
                            self.open_viewer_at(pos, ctx);
                        }
                    }
                }
            }
            AppMode::Viewer => {
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.begin_viewer_close(ctx);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight))
                    && !self.photos.is_empty()
                {
                    self.viewer.photo_index = (self.viewer.photo_index + 1) % self.photos.len();
                    self.viewer.fit_to_window = true;
                    self.viewer.zoom = 1.0;
                    self.viewer.display_zoom = 1.0;
                    self.viewer.pan = Vec2::ZERO;
                    self.request_viewer_photo(ctx);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft))
                    && !self.photos.is_empty()
                {
                    self.viewer.photo_index = if self.viewer.photo_index == 0 {
                        self.photos.len() - 1
                    } else {
                        self.viewer.photo_index - 1
                    };
                    self.viewer.fit_to_window = true;
                    self.viewer.zoom = 1.0;
                    self.viewer.display_zoom = 1.0;
                    self.viewer.pan = Vec2::ZERO;
                    self.request_viewer_photo(ctx);
                } else if ctx.input(|i| {
                    i.key_pressed(egui::Key::ArrowUp)
                        || i.key_pressed(egui::Key::Plus)
                        || i.key_pressed(egui::Key::Equals)
                }) {
                    self.viewer_step_zoom(1.25, ctx);
                } else if ctx.input(|i| {
                    i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::Minus)
                }) {
                    self.viewer_step_zoom(1.0 / 1.25, ctx);
                } else if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                    if self.viewer.is_animated() {
                        self.viewer.anim_paused = !self.viewer.anim_paused;
                        self.viewer.anim_last_tick = Instant::now();
                    } else {
                        self.viewer.slideshow_active = !self.viewer.slideshow_active;
                        self.viewer.slideshow_last_step = Instant::now();
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::I)) {
                    self.viewer.show_info_panel = !self.viewer.show_info_panel;
                } else if ctx.input(|i| i.key_pressed(egui::Key::B)) {
                    self.viewer.show_filmstrip = !self.viewer.show_filmstrip;
                } else if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
                    self.toggle_viewer_glass_fullscreen(ctx);
                } else if ctx.input(|i| i.key_pressed(egui::Key::S)) {
                    if let Some(p) = self.photos.get(self.viewer.photo_index) {
                        let id = p.id;
                        let target = !p.starred;
                        self.set_starred(&[id], target);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::E)) {
                    if let Some(p) = self.photos.get(self.viewer.photo_index).cloned() {
                        self.open_editor(p, ctx);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::R)) {
                    let shift = ctx.input(|i| i.modifiers.shift);
                    self.viewer_quick_rotate(!shift, ctx);
                } else if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                    self.viewer_trash_current(ctx);
                } else if ctx
                    .input(|i| i.key_pressed(egui::Key::Num0) || i.key_pressed(egui::Key::F))
                {
                    self.viewer.fit_to_window = !self.viewer.fit_to_window;
                    self.viewer.zoom = 1.0;
                    self.viewer.display_zoom = 1.0;
                    self.viewer.pan = Vec2::ZERO;
                }
            }
            AppMode::Editor => {
                if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                    if let Some(prev) = self.editor.history.undo() {
                        self.editor.params = prev;
                        if let Some(pid) = self.editor.photo_id {
                            let _ = self.db.save_edit_params(pid, &self.editor.params);
                            self.thumbs.invalidate_photo(pid);
                        }
                        self.schedule_editor_render(ctx);
                    }
                } else if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                    if let Some(next) = self.editor.history.redo() {
                        self.editor.params = next;
                        if let Some(pid) = self.editor.photo_id {
                            let _ = self.db.save_edit_params(pid, &self.editor.params);
                            self.thumbs.invalidate_photo(pid);
                        }
                        self.schedule_editor_render(ctx);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.switch_to_decorated_mode(AppMode::Library, ctx);
                }
            }
            AppMode::Duplicates => {
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.switch_to_decorated_mode(AppMode::Library, ctx);
                }
            }
        }
    }

    /// Toggles Dark Studio vs Classic Light theme.
    pub fn toggle_theme(&mut self, ctx: &Context) {
        self.dark_mode = !self.dark_mode;
        apply_theme(ctx, self.dark_mode);
    }

    /// Collects currently selected [`PhotoRecord`]s in display order.
    pub fn selected_photos(&self) -> Vec<PhotoRecord> {
        self.photos
            .iter()
            .filter(|p| self.selected_ids.contains(&p.id))
            .cloned()
            .collect()
    }

    /// Opens the system file manager revealing `path` (or its parent folder).
    pub fn reveal_in_file_manager(&mut self, path: &Path) {
        let target = path.parent().unwrap_or(path);
        if let Err(e) = open::that(target) {
            self.toast(format!("Could not open folder: {e}"));
        }
    }

    /// Adds selected photos to a virtual album.
    pub fn add_photos_to_album(&mut self, album_id: AlbumId, ids: &[PhotoId]) {
        if ids.is_empty() {
            return;
        }
        match self.db.add_photos_to_album(album_id, ids) {
            Ok(()) => {
                self.reload_metadata();
                self.toast(format!("Added {} photo(s) to album", ids.len()));
            }
            Err(e) => self.toast(format!("Failed to add to album: {e}")),
        }
    }
}

impl eframe::App for U3PicasaApp {
    /// Returns fully transparent clear color so Picasa Photo Viewer's smoked-glass backdrop
    /// blends smoothly over the live Windows/OS desktop!
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_background_tasks(ctx);
        self.handle_shortcuts(ctx);
        self.sync_window_title(ctx);

        if self.mode != AppMode::Viewer {
            views::toolbar::show_toolbar(self, ctx);
        }

        if matches!(self.mode, AppMode::Library | AppMode::Duplicates) {
            views::sidebar::show_sidebar(self, ctx);
        }

        if self.mode == AppMode::Library {
            views::library::show_bottom_tray(self, ctx);
        }

        match self.mode {
            AppMode::Library => views::library::show_library_grid(self, ctx),
            AppMode::Viewer => views::viewer::show_viewer(self, ctx),
            AppMode::Editor => views::editor::show_editor(self, ctx),
            AppMode::Duplicates => views::duplicates::show_duplicates(self, ctx),
        }

        views::dialogs::show_dialogs(self, ctx);
        self.handle_drag_and_drop(ctx);
    }
}
