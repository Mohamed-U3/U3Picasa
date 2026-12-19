//! Visual theme tokens and modern glass styling for U3Picasa (Dark Studio & Classic Light).

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

/// Theme color palette inspired by Google Picasa 3's signature glass aesthetic with modern polish.
#[derive(Debug, Clone, Copy)]
pub struct AppPalette {
    /// Main photo grid canvas background.
    pub canvas_bg: Color32,
    /// Sidebar & inspector panel background.
    pub panel_bg: Color32,
    /// Elevated top bar / glass surface tint.
    pub surface_bg: Color32,
    /// Photo tile frame background.
    pub tile_bg: Color32,
    /// Photo tile border color.
    pub tile_border: Color32,
    /// Primary brand accent (Picasa-modern luminous blue).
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
    /// Translucent smoked-glass viewer backdrop RGBA over the OS desktop.
    pub viewer_glass_rgba: [u8; 4],
}

impl AppPalette {
    /// Sleek obsidian studio palette so photos glow with true color accuracy.
    pub const DARK: Self = Self {
        canvas_bg: Color32::from_rgb(15, 17, 22),
        panel_bg: Color32::from_rgb(22, 25, 33),
        surface_bg: Color32::from_rgb(28, 32, 42),
        tile_bg: Color32::from_rgb(26, 30, 39),
        tile_border: Color32::from_rgb(46, 52, 66),
        accent: Color32::from_rgb(66, 146, 255),
        accent_soft: Color32::from_rgba_premultiplied(66, 146, 255, 48),
        star_gold: Color32::from_rgb(250, 190, 42),
        edited_green: Color32::from_rgb(52, 211, 153),
        muted_text: Color32::from_rgb(142, 152, 172),
        text: Color32::from_rgb(240, 244, 250),
        header_bg: Color32::from_rgb(24, 28, 37),
        danger: Color32::from_rgb(244, 82, 82),
        viewer_glass_rgba: [10, 12, 18, 202],
    };

    /// Crisp frosted-light classic Picasa palette.
    pub const LIGHT: Self = Self {
        canvas_bg: Color32::from_rgb(240, 243, 248),
        panel_bg: Color32::from_rgb(251, 252, 255),
        surface_bg: Color32::from_rgb(255, 255, 255),
        tile_bg: Color32::from_rgb(255, 255, 255),
        tile_border: Color32::from_rgb(212, 218, 229),
        accent: Color32::from_rgb(37, 99, 235),
        accent_soft: Color32::from_rgba_premultiplied(37, 99, 235, 34),
        star_gold: Color32::from_rgb(230, 160, 15),
        edited_green: Color32::from_rgb(16, 163, 92),
        muted_text: Color32::from_rgb(98, 108, 128),
        text: Color32::from_rgb(20, 25, 36),
        header_bg: Color32::from_rgb(230, 235, 244),
        danger: Color32::from_rgb(220, 38, 38),
        viewer_glass_rgba: [12, 15, 22, 196],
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
    visuals.faint_bg_color = pal.surface_bg;
    visuals.selection.bg_fill = pal.accent;
    visuals.selection.stroke = Stroke::new(1.5_f32, Color32::WHITE);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.tile_border);
    visuals.widgets.inactive.bg_fill = pal.surface_bg;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.tile_border);
    visuals.widgets.hovered.bg_fill = if dark_mode {
        Color32::from_rgb(40, 46, 60)
    } else {
        Color32::from_rgb(226, 232, 244)
    };
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);
    visuals.widgets.open.corner_radius = CornerRadius::same(7);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0_f32, pal.tile_border);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(11.0, 6.0);
    style.spacing.scroll.bar_width = 9.0;
    style.spacing.scroll.floating = true;

    ctx.set_style(style);
}
