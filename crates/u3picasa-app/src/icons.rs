//! Crisp, DPI-independent custom vector icons and liquid smoked-glass Picasa HUD components.
//!
//! Draws geometric icons and multi-layered refractive glass containers directly via
//! `egui::Painter` so every control looks crisp, luminous, and native across all platforms.

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::f32::consts::{PI, TAU};

/// Vector icon glyphs used across the Photo Viewer glass dock and Library overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    ChevronLeft,
    ChevronRight,
    Play,
    Pause,
    ZoomIn,
    ZoomOut,
    Fit,
    RotateCcw,
    RotateCw,
    StarFilled,
    StarOutline,
    Edit,
    Info,
    Trash,
    Export,
    Filmstrip,
    Close,
}

/// Paints a soft multi-layered cinematic drop shadow beneath `rect`.
pub fn paint_soft_shadow(painter: &Painter, rect: Rect, rounding: u8, spread: f32, max_alpha: u8) {
    if max_alpha == 0 {
        return;
    }
    let layers = 6usize;
    for i in (1..=layers).rev() {
        let t = i as f32 / layers as f32;
        let expand = spread * t;
        let y_off = spread * 0.28 * t;
        let alpha = ((1.0 - t * 0.76) * max_alpha as f32).round() as u8;
        let r = rect.expand(expand).translate(Vec2::new(0.0, y_off));
        painter.rect_filled(
            r,
            CornerRadius::same(rounding.saturating_add((expand * 0.45) as u8)),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }
}

/// Paints a multi-layered liquid smoked-glass container with drop shadow, subtle upper glossy
/// reflection band, refractive inner rim, and crisp top specular edge highlight.
pub fn paint_glass_panel(painter: &Painter, rect: Rect, rounding: u8) {
    paint_glass_panel_alpha(painter, rect, rounding, 1.0);
}

/// Paints a liquid smoked-glass container scaled by overall `opacity` (`0.0..=1.0`) for silky
/// auto-hide fade animations.
pub fn paint_glass_panel_alpha(painter: &Painter, rect: Rect, rounding: u8, opacity: f32) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 0.01 {
        return;
    }

    paint_soft_shadow(painter, rect, rounding, 18.0, (64.0 * op).round() as u8);

    // Deep smoked-glass body
    painter.rect_filled(
        rect,
        CornerRadius::same(rounding),
        Color32::from_rgba_unmultiplied(15, 18, 26, (214.0 * op).round() as u8),
    );

    // Subtle upper-half liquid glass reflection sheen
    let sheen_rect = Rect::from_min_max(
        rect.min + Vec2::new(1.0, 1.0),
        Pos2::new(rect.max.x - 1.0, rect.min.y + rect.height() * 0.46),
    );
    painter.rect_filled(
        sheen_rect,
        CornerRadius {
            nw: rounding.saturating_sub(1),
            ne: rounding.saturating_sub(1),
            sw: 2,
            se: 2,
        },
        Color32::from_rgba_unmultiplied(255, 255, 255, (14.0 * op).round() as u8),
    );

    // Refractive outer glass rim
    painter.rect_stroke(
        rect,
        CornerRadius::same(rounding),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (44.0 * op).round() as u8),
        ),
        StrokeKind::Inside,
    );

    // Crisp bright top specular glint
    let inset = (rounding as f32).min(rect.width() * 0.22);
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.min.y + 1.0),
            Pos2::new(rect.max.x - inset, rect.min.y + 1.0),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (86.0 * op).round() as u8),
        ),
    );
}

/// Paints a soft ambient color aura glowing behind a floating photo (like cinema Ambilight).
pub fn paint_ambient_aura(painter: &Painter, photo_rect: Rect, color: Color32, opacity: f32) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 0.01 {
        return;
    }
    let radius_base = photo_rect.width().max(photo_rect.height()) * 0.42;
    for (scale, a) in [(1.32, 9.0), (1.05, 14.0), (0.78, 18.0)] {
        let alpha = (a * op).round() as u8;
        if alpha > 0 {
            painter.circle_filled(
                photo_rect.center(),
                radius_base * scale,
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
            );
        }
    }
}

/// Renders the signature large, ultra-clean transparent glass Exit (`×`) button for the top-right
/// corner of the Photo Viewer.
pub fn big_transparent_exit_button(ui: &mut Ui, opacity: f32) -> Response {
    let op = opacity.clamp(0.0, 1.0);
    let size = 54.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    let center = rect.center();
    let radius = size * 0.5;

    if hovered {
        // Luminous ruby frosted glass halo on hover
        painter.circle_filled(
            center,
            radius + 6.0,
            Color32::from_rgba_unmultiplied(239, 68, 68, (38.0 * op).round() as u8),
        );
        painter.circle_filled(
            center,
            radius,
            Color32::from_rgba_unmultiplied(220, 48, 56, (150.0 * op).round() as u8),
        );
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                1.4_f32,
                Color32::from_rgba_unmultiplied(255, 200, 205, (180.0 * op).round() as u8),
            ),
        );
    } else {
        // Pure ultra-minimal transparent frosted glass circle at rest
        painter.circle_filled(
            center,
            radius,
            Color32::from_rgba_unmultiplied(255, 255, 255, (16.0 * op).round() as u8),
        );
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                1.2_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (52.0 * op).round() as u8),
            ),
        );
    }

    let icon_size = if hovered { 22.0 } else { 20.0 };
    let icon_color = Color32::from_rgba_unmultiplied(
        255,
        255,
        255,
        ((if hovered { 255.0 } else { 218.0 }) * op).round() as u8,
    );
    paint_icon(painter, Icon::Close, center, icon_size, icon_color);

    resp.on_hover_text("Close (Esc)")
}

/// Renders a luminous circular translucent glass icon button scaled by `opacity`.
pub fn glass_icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    active: bool,
    tint: Option<Color32>,
    opacity: f32,
    tooltip: &str,
) -> Response {
    let op = opacity.clamp(0.0, 1.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    let rad = size * 0.5;

    if active {
        painter.circle_filled(
            rect.center(),
            rad,
            Color32::from_rgba_unmultiplied(66, 146, 255, (110.0 * op).round() as u8),
        );
        painter.circle_stroke(
            rect.center(),
            rad,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(130, 190, 255, (195.0 * op).round() as u8),
            ),
        );
    } else if hovered {
        let glow_col = tint.unwrap_or(Color32::WHITE);
        painter.circle_filled(
            rect.center(),
            rad + 2.0,
            Color32::from_rgba_unmultiplied(
                glow_col.r(),
                glow_col.g(),
                glow_col.b(),
                (28.0 * op).round() as u8,
            ),
        );
        painter.circle_filled(
            rect.center(),
            rad,
            Color32::from_rgba_unmultiplied(255, 255, 255, (38.0 * op).round() as u8),
        );
        painter.circle_stroke(
            rect.center(),
            rad,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (65.0 * op).round() as u8),
            ),
        );
    }

    let base_col = tint.unwrap_or_else(|| {
        if active || hovered {
            Color32::WHITE
        } else {
            Color32::from_rgb(220, 228, 242)
        }
    });
    let color = Color32::from_rgba_unmultiplied(
        base_col.r(),
        base_col.g(),
        base_col.b(),
        (base_col.a() as f32 * op).round() as u8,
    );
    let icon_sz = size * if hovered { 0.47 } else { 0.44 };
    paint_icon(painter, icon, rect.center(), icon_sz, color);

    resp.on_hover_text(tooltip)
}

/// Renders a compact liquid-glass pill button with an icon + crisp label, scaled by `opacity`.
pub fn glass_pill_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    accent_color: Option<Color32>,
    opacity: f32,
    tooltip: &str,
) -> Response {
    let op = opacity.clamp(0.0, 1.0);
    let text_w = label.len() as f32 * 7.0 + 18.0;
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let size = Vec2::new((text_w + icon_w).max(52.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let hovered = resp.hovered();
    let fill = if active {
        let c = accent_color.unwrap_or(Color32::from_rgb(66, 146, 255));
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (175.0 * op).round() as u8)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, (42.0 * op).round() as u8)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, (16.0 * op).round() as u8)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(15),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                ((if hovered || active { 78.0 } else { 32.0 }) * op).round() as u8,
            ),
        ),
        StrokeKind::Inside,
    );

    let fg_base = if active || hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(230, 236, 246)
    };
    let fg = Color32::from_rgba_unmultiplied(
        fg_base.r(),
        fg_base.g(),
        fg_base.b(),
        (255.0 * op).round() as u8,
    );

    if let Some(ic) = icon {
        let ic_center = Pos2::new(rect.min.x + 15.0, rect.center().y);
        let ic_base = accent_color.unwrap_or(fg_base);
        let ic_col = Color32::from_rgba_unmultiplied(
            ic_base.r(),
            ic_base.g(),
            ic_base.b(),
            (255.0 * op).round() as u8,
        );
        paint_icon(ui.painter(), ic, ic_center, 13.0, ic_col);
        ui.painter().text(
            Pos2::new(rect.min.x + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            fg,
        );
    } else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.5),
            fg,
        );
    }

    resp.on_hover_text(tooltip)
}

/// Paints a crisp antialiased vector [`Icon`] centered at `c` with diameter `s`.
pub fn paint_icon(painter: &Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let r = s * 0.5;
    let stroke = Stroke::new((s * 0.115).clamp(1.4_f32, 2.3_f32), color);

    match icon {
        Icon::ChevronLeft => {
            let pts = vec![
                Pos2::new(c.x + r * 0.35, c.y - r * 0.7),
                Pos2::new(c.x - r * 0.38, c.y),
                Pos2::new(c.x + r * 0.35, c.y + r * 0.7),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::ChevronRight => {
            let pts = vec![
                Pos2::new(c.x - r * 0.35, c.y - r * 0.7),
                Pos2::new(c.x + r * 0.38, c.y),
                Pos2::new(c.x - r * 0.35, c.y + r * 0.7),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Play => {
            let pts = vec![
                Pos2::new(c.x - r * 0.42, c.y - r * 0.68),
                Pos2::new(c.x + r * 0.66, c.y),
                Pos2::new(c.x - r * 0.42, c.y + r * 0.68),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Pause => {
            let w = r * 0.34;
            let h = r * 1.3;
            let left = Rect::from_center_size(Pos2::new(c.x - r * 0.36, c.y), Vec2::new(w, h));
            let right = Rect::from_center_size(Pos2::new(c.x + r * 0.36, c.y), Vec2::new(w, h));
            painter.rect_filled(left, CornerRadius::same(2), color);
            painter.rect_filled(right, CornerRadius::same(2), color);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            let lens_c = Pos2::new(c.x - r * 0.16, c.y - r * 0.16);
            let lens_r = r * 0.56;
            painter.circle_stroke(lens_c, lens_r, stroke);
            painter.line_segment(
                [
                    Pos2::new(lens_c.x + lens_r * 0.72, lens_c.y + lens_r * 0.72),
                    Pos2::new(c.x + r * 0.82, c.y + r * 0.82),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(lens_c.x - lens_r * 0.45, lens_c.y),
                    Pos2::new(lens_c.x + lens_r * 0.45, lens_c.y),
                ],
                stroke,
            );
            if icon == Icon::ZoomIn {
                painter.line_segment(
                    [
                        Pos2::new(lens_c.x, lens_c.y - lens_r * 0.45),
                        Pos2::new(lens_c.x, lens_c.y + lens_r * 0.45),
                    ],
                    stroke,
                );
            }
        }
        Icon::Fit => {
            let d = r * 0.78;
            let arm = r * 0.42;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = Pos2::new(c.x + sx * d, c.y + sy * d);
                painter.line_segment([corner, Pos2::new(corner.x - sx * arm, corner.y)], stroke);
                painter.line_segment([corner, Pos2::new(corner.x, corner.y - sy * arm)], stroke);
            }
        }
        Icon::RotateCcw => {
            draw_arc(painter, c, r * 0.72, -0.35 * PI, 1.25 * PI, stroke);
            let tip = Pos2::new(
                c.x + (r * 0.72) * (1.25 * PI).cos(),
                c.y + (r * 0.72) * (1.25 * PI).sin(),
            );
            painter.line_segment([tip, tip + Vec2::new(-r * 0.08, -r * 0.45)], stroke);
            painter.line_segment([tip, tip + Vec2::new(r * 0.44, -r * 0.08)], stroke);
        }
        Icon::RotateCw => {
            draw_arc(painter, c, r * 0.72, -0.25 * PI, 1.35 * PI, stroke);
            let tip = Pos2::new(
                c.x + (r * 0.72) * (-0.25 * PI).cos(),
                c.y + (r * 0.72) * (-0.25 * PI).sin(),
            );
            painter.line_segment([tip, tip + Vec2::new(r * 0.08, -r * 0.45)], stroke);
            painter.line_segment([tip, tip + Vec2::new(-r * 0.44, -r * 0.08)], stroke);
        }
        Icon::StarFilled | Icon::StarOutline => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let ang = -PI * 0.5 + (i as f32) * (TAU / 10.0);
                let rad = if i % 2 == 0 { r * 0.92 } else { r * 0.40 };
                pts.push(Pos2::new(c.x + rad * ang.cos(), c.y + rad * ang.sin()));
            }
            if icon == Icon::StarFilled {
                for i in 0..10 {
                    let a = pts[i];
                    let b = pts[(i + 1) % 10];
                    painter.add(Shape::convex_polygon(vec![c, a, b], color, Stroke::NONE));
                }
            } else {
                pts.push(pts[0]);
                painter.add(Shape::line(pts, stroke));
            }
        }
        Icon::Edit => {
            for (idx, knob_x) in [(-0.55, -0.25), (0.0, 0.35), (0.55, -0.10)] {
                let y = c.y + r * idx;
                painter.line_segment(
                    [Pos2::new(c.x - r * 0.8, y), Pos2::new(c.x + r * 0.8, y)],
                    stroke,
                );
                painter.circle_filled(Pos2::new(c.x + r * knob_x, y), r * 0.22, color);
            }
        }
        Icon::Info => {
            painter.circle_stroke(c, r * 0.82, stroke);
            painter.circle_filled(Pos2::new(c.x, c.y - r * 0.36), r * 0.13, color);
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.08),
                    Pos2::new(c.x, c.y + r * 0.46),
                ],
                stroke,
            );
        }
        Icon::Trash => {
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.72, c.y - r * 0.45),
                    Pos2::new(c.x + r * 0.72, c.y - r * 0.45),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.28, c.y - r * 0.74),
                    Pos2::new(c.x + r * 0.28, c.y - r * 0.74),
                ],
                stroke,
            );
            let body = Rect::from_min_max(
                Pos2::new(c.x - r * 0.54, c.y - r * 0.42),
                Pos2::new(c.x + r * 0.54, c.y + r * 0.76),
            );
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
        }
        Icon::Export => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + r * 0.28),
                    Pos2::new(c.x, c.y - r * 0.72),
                ],
                stroke,
            );
            painter.add(Shape::line(
                vec![
                    Pos2::new(c.x - r * 0.42, c.y - r * 0.30),
                    Pos2::new(c.x, c.y - r * 0.74),
                    Pos2::new(c.x + r * 0.42, c.y - r * 0.30),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    Pos2::new(c.x - r * 0.75, c.y + r * 0.22),
                    Pos2::new(c.x - r * 0.75, c.y + r * 0.72),
                    Pos2::new(c.x + r * 0.75, c.y + r * 0.72),
                    Pos2::new(c.x + r * 0.75, c.y + r * 0.22),
                ],
                stroke,
            ));
        }
        Icon::Filmstrip => {
            let outer = Rect::from_center_size(c, Vec2::new(r * 1.65, r * 1.15));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, StrokeKind::Inside);
            for frac in [-0.28, 0.28] {
                let x = c.x + outer.width() * frac;
                painter.line_segment(
                    [Pos2::new(x, outer.min.y), Pos2::new(x, outer.max.y)],
                    stroke,
                );
            }
        }
        Icon::Close => {
            let d = r * 0.62;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
        }
    }
}

fn draw_arc(painter: &Painter, c: Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    let steps = 16usize;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start + (end - start) * t;
            Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin())
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}
