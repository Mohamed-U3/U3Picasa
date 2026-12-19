//! Crisp, DPI-independent custom vector icons and crystal-clear minimal glass HUD components.
//!
//! Draws geometric icons and pure transparent frosted-glass panels via `egui::Painter` with
//! zero banded shadows or ring artifacts.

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

/// Paints a pure, ultra-clean crystal-glass pill container (no banded shadow rings!).
pub fn paint_crystal_glass(painter: &Painter, rect: Rect, rounding: u8, opacity: f32) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 0.01 {
        return;
    }

    // Airy, genuinely translucent crystal smoked glass
    painter.rect_filled(
        rect,
        CornerRadius::same(rounding),
        Color32::from_rgba_unmultiplied(18, 22, 32, (132.0 * op).round() as u8),
    );

    // Subtle upper-half glass sheen
    let sheen = Rect::from_min_max(
        rect.min + Vec2::new(1.0, 1.0),
        Pos2::new(rect.max.x - 1.0, rect.min.y + rect.height() * 0.48),
    );
    painter.rect_filled(
        sheen,
        CornerRadius {
            nw: rounding.saturating_sub(1),
            ne: rounding.saturating_sub(1),
            sw: 2,
            se: 2,
        },
        Color32::from_rgba_unmultiplied(255, 255, 255, (16.0 * op).round() as u8),
    );

    // Crisp luminous outer glass hairline
    painter.rect_stroke(
        rect,
        CornerRadius::same(rounding),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (62.0 * op).round() as u8),
        ),
        StrokeKind::Inside,
    );

    // Delicate top specular highlight
    let inset = (rounding as f32).min(rect.width() * 0.2);
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.min.y + 1.0),
            Pos2::new(rect.max.x - inset, rect.min.y + 1.0),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (105.0 * op).round() as u8),
        ),
    );
}

/// Renders a large transparent frosted-glass Exit (`×`) corner tab pinned **flush to the extreme
/// top-right pixel** of the viewport so throwing the mouse blindly into the top-right corner
/// always hits it immediately (Fitts's Law).
pub fn corner_flush_exit_button(ui: &mut Ui, opacity: f32) -> Response {
    let op = opacity.clamp(0.0, 1.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(66.0, 58.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();

    // Flush against top & right edges; smooth glass quarter-curve on bottom-left corner
    let rounding = CornerRadius {
        nw: 0,
        ne: 0,
        sw: 28,
        se: 0,
    };

    if hovered {
        painter.rect_filled(
            rect,
            rounding,
            Color32::from_rgba_unmultiplied(220, 48, 56, (148.0 * op).round() as u8),
        );
        painter.rect_stroke(
            rect,
            rounding,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 210, 215, (140.0 * op).round() as u8),
            ),
            StrokeKind::Inside,
        );
    } else {
        painter.rect_filled(
            rect,
            rounding,
            Color32::from_rgba_unmultiplied(255, 255, 255, (18.0 * op).round() as u8),
        );
        painter.rect_stroke(
            rect,
            rounding,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (52.0 * op).round() as u8),
            ),
            StrokeKind::Inside,
        );
    }

    // Center the × slightly toward the inner corner visual center
    let icon_center = Pos2::new(rect.center().x + 2.0, rect.center().y - 1.0);
    let icon_size = if hovered { 22.0 } else { 20.0 };
    let icon_color = Color32::from_rgba_unmultiplied(
        255,
        255,
        255,
        ((if hovered { 255.0 } else { 224.0 }) * op).round() as u8,
    );
    paint_icon(painter, Icon::Close, icon_center, icon_size, icon_color);

    resp.on_hover_text("Close (Esc)")
}

/// Renders a crisp, minimal circular glass icon button with subtle hover illumination.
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
            Color32::from_rgba_unmultiplied(66, 146, 255, (118.0 * op).round() as u8),
        );
        painter.circle_stroke(
            rect.center(),
            rad,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(150, 205, 255, (180.0 * op).round() as u8),
            ),
        );
    } else if hovered {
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
                Color32::from_rgba_unmultiplied(255, 255, 255, (72.0 * op).round() as u8),
            ),
        );
    }

    let base_col = tint.unwrap_or_else(|| {
        if active || hovered {
            Color32::WHITE
        } else {
            Color32::from_rgb(232, 238, 248)
        }
    });
    let color = Color32::from_rgba_unmultiplied(
        base_col.r(),
        base_col.g(),
        base_col.b(),
        (base_col.a() as f32 * op).round() as u8,
    );
    paint_icon(painter, icon, rect.center(), size * 0.45, color);

    resp.on_hover_text(tooltip)
}

/// Renders a minimal translucent text pill button (used for Fit / 100% zoom and GIF badge).
pub fn glass_text_pill(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Option<Color32>,
    opacity: f32,
    tooltip: &str,
) -> Response {
    let op = opacity.clamp(0.0, 1.0);
    let w = (label.len() as f32 * 6.8 + 18.0).max(42.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    let hovered = resp.hovered();

    let fill = if active {
        let c = accent.unwrap_or(Color32::from_rgb(66, 146, 255));
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (150.0 * op).round() as u8)
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, (42.0 * op).round() as u8)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, (16.0 * op).round() as u8)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(13), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(13),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                ((if hovered || active { 84.0 } else { 36.0 }) * op).round() as u8,
            ),
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.8),
        Color32::from_rgba_unmultiplied(245, 248, 255, (255.0 * op).round() as u8),
    );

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
