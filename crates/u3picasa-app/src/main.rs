//! # U3Picasa — Ultra-Fast Native Rust Photo Organizer, Viewer & Non-Destructive Editor
//!
//! Inspired by Google Picasa 3 & Picasa Photo Viewer, built natively in Rust with `egui`/`eframe`,
//! Rayon parallel indexing, SQLite WAL + FTS5 instant search, SIMD thumbnail caching,
//! animated GIF/WebP playback, transparent smoked-glass Photo Viewer, and non-destructive editing.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod textures;
mod theme;
mod views;

use app::U3PicasaApp;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Parse optional file or folder path passed via CLI or Windows "Open with..."
    let initial_path: Option<PathBuf> = std::env::args_os()
        .skip(1)
        .find(|arg| !arg.to_string_lossy().starts_with('-'))
        .map(PathBuf::from);

    let launched_as_viewer = initial_path.as_ref().is_some_and(|p| p.is_file());

    let initial_title = match &initial_path {
        Some(p) if p.is_file() => {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("Image");
            format!("{name} — U3Picasa Photo Viewer")
        }
        _ => "U3Picasa — Ultra-Fast Photo Organizer".to_string(),
    };

    let icon = build_app_icon();

    // When opened directly on an image file ("Open with"), launch like classic Google Picasa
    // Photo Viewer: a borderless, transparent dark-smoked glass overlay over the desktop!
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(initial_title)
        .with_transparent(true)
        .with_drag_and_drop(true)
        .with_icon(icon);

    viewport = if launched_as_viewer {
        viewport
            .with_decorations(false)
            .with_maximized(true)
            .with_min_inner_size([640.0, 420.0])
    } else {
        viewport
            .with_decorations(true)
            .with_inner_size([1380.0, 860.0])
            .with_min_inner_size([840.0, 540.0])
    };

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "U3Picasa",
        native_options,
        Box::new(move |cc| Ok(Box::new(U3PicasaApp::new(cc, initial_path)))),
    )
}

/// Loads the embedded 64x64 U3Picasa shutter logo for the OS window, taskbar, and Alt+Tab icon.
fn build_app_icon() -> egui::IconData {
    const LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo_64.png");
    let img = image::load_from_memory(LOGO_PNG)
        .expect("Embedded logo_64.png must be valid")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}
