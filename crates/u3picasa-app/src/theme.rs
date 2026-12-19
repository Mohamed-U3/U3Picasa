//! Visual theme tokens and styling for U3Picasa (Dark Studio & Classic Light).

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

/// Theme color palette inspired by Google Picasa 3 with crisp modern contrast.
#[derive(Debug, Clone, Copy)]
pub struct AppPalette {
    /// Main photo grid canvas background.
    pub canvas_bg: Color32,
    /// Sidebar & inspector panel background.
    pub panel_bg: Color32,
    /// Photo tile frame background.
    pub tile_bg: Color32,
    /// Photo tile border color.
    pub tile_border: Color32,
    /// Primary brand accent (Picasa-modern cobalt blue).
    pub accent: Color32,
    /// Subtle accent fill for selected rows/chips.
    pub accent_soft: Color32,
    /// Star / favorite badge gold.
    pub star_gold: Color32,
    /// Edited photo indicator emerald.
    pub edited_green: Color32,
    /// Muted secondary text.
    pub muted_text: Color32,
    /// Primary foreground text.
    pub text: Color32,
    /// Folder section header background.
    pub header_bg: Color32,
    /// Destructive action red.
    pub danger: Color32,
}

impl AppPalette {
    /// Neutral dark studio palette so photo colors read accurately.
    pub const DARK: Self = Self {
        canvas_bg: Color32::from_rgb(20, 22, 27),
        panel_bg: Color32::from_rgb(28, 31, 38),
        tile_bg: Color32::from_rgb(33, 37, 45),
        tile_border: Color32::from_rgb(52, 57, 69),
        accent: Color32::from_rgb(59, 130, 246),
        accent_soft: Color32::from_rgba_premultiplied(59, 130, 246, 46),
        star_gold: Color32::from_rgb(245, 180, 35),
        edited_green: Color32::from_rgb(34, 197, 94),
        muted_text: Color32::from_rgb(148, 157, 174),
        text: Color32::from_rgb(236, 240, 246),
        header_bg: Color32::from_rgb(30, 34, 42),
        danger: Color32::from_rgb(239, 68, 68),
    };

    /// Clean classic Picasa-inspired light palette.
    pub const LIGHT: Self = Self {
        canvas_bg: Color32::from_rgb(241, 243, 247),
        panel_bg: Color32::from_rgb(252, 253, 255),
        tile_bg: Color32::from_rgb(255, 255, 255),
        tile_border: Color32::from_rgb(214, 219, 228),
        accent: Color32::from_rgb(37, 99, 235),
        accent_soft: Color32::from_rgba_premultiplied(37, 99, 235, 34),
        star_gold: Color32::from_rgb(225, 155, 12),
        edited_green: Color32::from_rgb(22, 163, 74),
        muted_text: Color32::from_rgb(100, 110, 128),
        text: Color32::from_rgb(24, 29, 39),
        header_bg: Color32::from_rgb(232, 236, 244),
        danger: Color32::from_rgb(220, 38, 38),
    };

    /// Returns the palette matching `dark_mode`.
    pub const fn for_mode(dark_mode: bool) -> Self {
        if dark_mode { Self::DARK } else { Self::LIGHT }
    }
}

/// Applies the selected dark/light theme cleanly to the `egui::Context`.
pub fn apply_theme(ctx: &egui::Context, dark_mode: bool) {
    let pal = AppPalette::for_mode(dark_mode);
    let mut style = Style::default();
    let mut visuals = if dark_mode {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = pal.panel_bg;
    visuals.window_fill = pal.panel_bg;
    visuals.extreme_bg_color = pal.canvas_bg;
    visuals.selection.bg_fill = pal.accent;
    visuals.selection.stroke = Stroke::new(1.5_f32, Color32::WHITE);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.tile_border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);
    visuals.window_corner_radius = CornerRadius::same(10);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.scroll.bar_width = 10.0;

    ctx.set_style(style);
}
