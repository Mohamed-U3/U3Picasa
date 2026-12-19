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
