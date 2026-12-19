//! Crisp, DPI-independent custom vector icons and Picasa-style translucent glass buttons.
//!
//! Draws geometric icons directly via `egui::Painter` so every button renders cleanly across
//! Windows, Linux, and macOS without relying on uneven OS Unicode glyph fonts.

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::f32::consts::{PI, TAU};

/// Vector icon glyphs used across the Photo Viewer glass dock, Library toolbar, and window chrome.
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
    Library,
    Filmstrip,
    OpenImage,
    Fullscreen,
    Minimize,
    Maximize,
    Close,
}

/// Paints a soft multi-layered cinematic drop shadow beneath `rect`.
pub fn paint_soft_shadow(painter: &Painter, rect: Rect, rounding: u8, spread: f32, max_alpha: u8) {
    let layers = 5usize;
    for i in (1..=layers).rev() {
        let t = i as f32 / layers as f32;
        let expand = spread * t;
        let y_off = spread * 0.25 * t;
        let alpha = ((1.0 - t * 0.78) * max_alpha as f32).round() as u8;
        let r = rect.expand(expand).translate(Vec2::new(0.0, y_off));
        painter.rect_filled(
            r,
            CornerRadius::same(rounding.saturating_add((expand * 0.45) as u8)),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }
}

/// Paints a sleek dark smoked-glass container (Picasa floating HUD panel style) with subtle
/// top specular highlight and soft drop shadow.
pub fn paint_glass_panel(painter: &Painter, rect: Rect, rounding: u8) {
    paint_soft_shadow(painter, rect, rounding, 14.0, 52);
    painter.rect_filled(
        rect,
        CornerRadius::same(rounding),
        Color32::from_rgba_unmultiplied(18, 21, 29, 216),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(rounding),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34)),
        StrokeKind::Inside,
    );
    // Subtle top specular glass sheen line
    let inset = (rounding as f32).min(rect.width() * 0.25);
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.min.y + 1.0),
            Pos2::new(rect.max.x - inset, rect.min.y + 1.0),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
    );
}

/// Renders a circular or rounded-square translucent glass icon button.
pub fn glass_icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    active: bool,
    tint: Option<Color32>,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered();
    let bg = if active {
        Color32::from_rgba_unmultiplied(59, 130, 246, 95)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 34)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same((size * 0.5) as u8), bg);
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same((size * 0.5) as u8),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(96, 165, 250, 180)),
            StrokeKind::Inside,
        );
    }

    let color = tint.unwrap_or_else(|| {
        if active || hovered {
            Color32::WHITE
        } else {
            Color32::from_rgb(220, 226, 238)
        }
    });
    paint_icon(ui.painter(), icon, rect.center(), size * 0.44, color);

    resp.on_hover_text(tooltip)
}

/// Renders a compact glass pill button with an icon + crisp label.
pub fn glass_pill_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    accent_color: Option<Color32>,
    tooltip: &str,
) -> Response {
    let text_w = label.len() as f32 * 7.0 + 18.0;
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let size = Vec2::new((text_w + icon_w).max(52.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let hovered = resp.hovered();
    let fill = if active {
        accent_color
            .unwrap_or(Color32::from_rgb(59, 130, 246))
            .linear_multiply(0.85)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 34)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(15),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, if hovered || active { 64 } else { 26 }),
        ),
        StrokeKind::Inside,
    );

    let fg = if active || hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(228, 233, 242)
    };

    if let Some(ic) = icon {
        let ic_center = Pos2::new(rect.min.x + 15.0, rect.center().y);
        paint_icon(
            ui.painter(),
            ic,
            ic_center,
            13.0,
            accent_color.unwrap_or(fg),
        );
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
    let stroke = Stroke::new((s * 0.115).clamp(1.4_f32, 2.2_f32), color);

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
                Pos2::new(c.x - r * 0.45, c.y - r * 0.68),
                Pos2::new(c.x + r * 0.65, c.y),
                Pos2::new(c.x - r * 0.45, c.y + r * 0.68),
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
            // Horizontal bar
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
        Icon::Fit | Icon::Fullscreen => {
            let d = r * 0.78;
            let arm = r * 0.42;
            // 4 corner brackets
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
                // Draw 5 triangles from center so the concave star fills cleanly!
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
            // 3 modern adjustment sliders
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
            // Lid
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
            // Body
            let body = Rect::from_min_max(
                Pos2::new(c.x - r * 0.54, c.y - r * 0.42),
                Pos2::new(c.x + r * 0.54, c.y + r * 0.76),
            );
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
        }
        Icon::Export => {
            // Arrow up out of tray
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
        Icon::Library => {
            let cell = r * 0.68;
            let off = r * 0.46;
            for dx in [-off, off] {
                for dy in [-off, off] {
                    let sq =
                        Rect::from_center_size(Pos2::new(c.x + dx, c.y + dy), Vec2::splat(cell));
                    painter.rect_stroke(sq, CornerRadius::same(2), stroke, StrokeKind::Inside);
                }
            }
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
        Icon::OpenImage => {
            let outer = Rect::from_center_size(c, Vec2::new(r * 1.6, r * 1.25));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.circle_filled(
                Pos2::new(
                    outer.min.x + outer.width() * 0.28,
                    outer.min.y + outer.height() * 0.32,
                ),
                r * 0.16,
                color,
            );
            painter.add(Shape::line(
                vec![
                    Pos2::new(outer.min.x + 1.0, outer.max.y - 2.0),
                    Pos2::new(
                        outer.min.x + outer.width() * 0.42,
                        outer.min.y + outer.height() * 0.52,
                    ),
                    Pos2::new(
                        outer.min.x + outer.width() * 0.62,
                        outer.min.y + outer.height() * 0.70,
                    ),
                    Pos2::new(
                        outer.min.x + outer.width() * 0.80,
                        outer.min.y + outer.height() * 0.42,
                    ),
                    Pos2::new(outer.max.x - 1.0, outer.max.y - 2.0),
                ],
                stroke,
            ));
        }
        Icon::Minimize => {
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.65, c.y + r * 0.25),
                    Pos2::new(c.x + r * 0.65, c.y + r * 0.25),
                ],
                stroke,
            );
        }
        Icon::Maximize => {
            let sq = Rect::from_center_size(c, Vec2::splat(r * 1.25));
            painter.rect_stroke(sq, CornerRadius::same(2), stroke, StrokeKind::Inside);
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
