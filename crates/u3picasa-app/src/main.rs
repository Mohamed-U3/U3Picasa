//! # U3Picasa — Ultra-Fast Native Rust Photo Organizer, Viewer & Non-Destructive Editor
//!
//! Inspired by Google Picasa 3 & Picasa Photo Viewer, built natively in Rust with `egui`/`eframe`,
//! Rayon parallel indexing, SQLite WAL + FTS5 instant search, SIMD thumbnail caching,
//! and a non-destructive photo editing pipeline.
//!
//! ## Launch Modes
//!
//! - **Library Organizer**: Launch `u3picasa` with no arguments to browse your indexed photo library.
//! - **Instant Photo Viewer ("Open with")**: Launch `u3picasa <path/to/photo.jpg>` (or drag-and-drop
//!   an image onto the executable/window) to open directly in Picasa Photo Viewer mode with instant
//!   folder filmstrip navigation.
//! - **Open Folder**: Launch `u3picasa <path/to/folder>` to watch and browse that directory.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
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

    // Parse optional file or folder path passed via CLI or OS "Open with..."
    let initial_path: Option<PathBuf> = std::env::args_os()
        .skip(1)
        .find(|arg| !arg.to_string_lossy().starts_with('-'))
        .map(PathBuf::from);

    let initial_title = match &initial_path {
        Some(p) if p.is_file() => {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("Image");
            format!("{name} — U3Picasa Photo Viewer")
        }
        _ => "U3Picasa — Ultra-Fast Photo Organizer".to_string(),
    };

    let icon = build_app_icon();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(initial_title)
            .with_inner_size([1400.0, 880.0])
            .with_min_inner_size([800.0, 520.0])
            .with_drag_and_drop(true)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "U3Picasa",
        native_options,
        Box::new(move |cc| Ok(Box::new(U3PicasaApp::new(cc, initial_path)))),
    )
}

/// Generates a crisp 64x64 procedural camera-shutter icon inspired by Picasa's colorful aperture.
fn build_app_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let center = size as f32 * 0.5;
    let radius = size as f32 * 0.44;
    let inner = size as f32 * 0.16;

    // 5 colorful Picasa-inspired aperture sectors
    let palette: [[u8; 3]; 5] = [
        [234, 67, 53],  // Red
        [251, 188, 5],  // Amber
        [52, 168, 83],  // Green
        [66, 133, 244], // Blue
        [154, 78, 224], // Violet
    ];

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * size + x) * 4;

            if dist <= radius && dist >= inner {
                let angle = (dy.atan2(dx) + std::f32::consts::PI) / (2.0 * std::f32::consts::PI);
                let sector = ((angle * 5.0).floor() as usize).min(4);
                let edge_alpha = ((radius - dist).clamp(0.0, 1.5) / 1.5 * 255.0) as u8;
                let color = palette[sector];
                rgba[idx] = color[0];
                rgba[idx + 1] = color[1];
                rgba[idx + 2] = color[2];
                rgba[idx + 3] = edge_alpha;
            } else if dist < inner {
                rgba[idx] = 24;
                rgba[idx + 1] = 28;
                rgba[idx + 2] = 36;
                rgba[idx + 3] = 255;
            }
        }
    }

    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}
