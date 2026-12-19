//! Minimalist Crystal-Glass Picasa Photo Viewer.
//!
//! ## Design Principles
//!
//! - **Pure Clean Floating Photo**: Zero banded drop shadows or concentric rings behind the
//!   image — just your razor-sharp photo over smooth translucent smoked glass.
//! - **Fitts's-Law Top-Right Exit Corner**: A single transparent frosted-glass Exit (`×`) tab
//!   pinned flush to the extreme top-right pixel `(max.x, min.y)` so throwing the mouse blindly
//!   to the corner always closes cleanly.
//! - **Minimal Crystal-Glass Auto-Hide Bottom Bar**: Stays hidden until the mouse moves into
//!   the bottom edge zone, then smoothly glides up to reveal a whisper-clean floating file info
//!   line above a single minimal translucent crystal-glass control pill.
//! - **Classic Picasa Shortcuts**: `Up` / `Down` arrows zoom in/out, `Left` / `Right` switch
//!   photos, `Space` pauses/plays animated GIFs or slideshows, `Esc` closes smoothly.

use crate::app::{AppMode, U3PicasaApp};
use crate::icons::{
    Icon, corner_flush_exit_button, glass_icon_button, glass_text_pill, paint_crystal_glass,
    paint_icon,
};
use crate::views::library::fit_rect_preserving_aspect;
use chrono::{DateTime, Datelike, Timelike};
use egui::{
    Align2, Area, CentralPanel, Color32, Context, CornerRadius, FontId, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use std::time::{Duration, Instant};
use u3picasa_core::pipeline::RgbHistogram;

/// Renders the minimalist crystal-glass Picasa Photo Viewer.
pub fn show_viewer(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    if app.photos.is_empty() {
        app.switch_to_decorated_mode(AppMode::Library, ctx);
        return;
    }
    if app.viewer.photo_index >= app.photos.len() {
        app.viewer.photo_index = app.photos.len() - 1;
    }

    let current_photo = app.photos[app.viewer.photo_index].clone();
    let total_photos = app.photos.len();
    let has_prev = app.viewer.photo_index > 0;
    let has_next = app.viewer.photo_index + 1 < total_photos;
    let is_animated = app.viewer.is_animated();

    // Smooth pop-open / snappy pop-close animation (0.0..=1.0)
    let (anim_scale, anim_alpha) =
        compute_viewer_animation(app.viewer.open_anim_start, app.viewer.closing_start);

    // Stay 100% transparent on the final frame after close animation completes (zero flash/blink!)
    if anim_alpha <= 0.005 {
        return;
    }

    // Frame-rate-independent auto-hide easing
    let now = Instant::now();
    let dt = now
        .saturating_duration_since(app.viewer.last_hud_tick)
        .as_secs_f32()
        .clamp(0.001, 0.05);
    app.viewer.last_hud_tick = now;

    let screen = ctx.screen_rect();
    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());

    let filmstrip_active = app.viewer.show_filmstrip && total_photos > 1;
    let open_hud_height = if filmstrip_active { 166.0 } else { 104.0 };
    let trigger_zone_height = if app.viewer.bottom_hud_alpha > 0.15 {
        open_hud_height + 24.0
    } else {
        100.0
    };
    let pointer_in_bottom = pointer_pos.is_some_and(|p| p.y >= screen.max.y - trigger_zone_height);

    let target_bottom = if pointer_in_bottom && app.viewer.closing_start.is_none() {
        1.0_f32
    } else {
        0.0_f32
    };
    let bottom_speed = if target_bottom > app.viewer.bottom_hud_alpha {
        12.0
    } else {
        8.0
    };
    app.viewer.bottom_hud_alpha +=
        (target_bottom - app.viewer.bottom_hud_alpha) * (1.0 - (-bottom_speed * dt).exp());
    if (target_bottom - app.viewer.bottom_hud_alpha).abs() > 0.004 {
        ctx.request_repaint();
    } else {
        app.viewer.bottom_hud_alpha = target_bottom;
    }

    // Subtle edge arrows appear only near left/right margins
    let right_edge_x = if app.viewer.show_info_panel {
        screen.max.x - 320.0
    } else {
        screen.max.x
    };
    let pointer_near_sides = total_photos > 1
        && pointer_pos.is_some_and(|p| {
            let in_vert = p.y > screen.min.y + 80.0 && p.y < screen.max.y - 110.0;
            in_vert && (p.x <= screen.min.x + 115.0 || p.x >= right_edge_x - 115.0)
        });
    let target_arrows = if pointer_near_sides && app.viewer.closing_start.is_none() {
        1.0_f32
    } else {
        0.0_f32
    };
    app.viewer.edge_arrows_alpha +=
        (target_arrows - app.viewer.edge_arrows_alpha) * (1.0 - (-10.0 * dt).exp());
    if (target_arrows - app.viewer.edge_arrows_alpha).abs() > 0.004 {
        ctx.request_repaint();
    } else {
        app.viewer.edge_arrows_alpha = target_arrows;
    }

    let hud_opacity = app.viewer.bottom_hud_alpha * anim_alpha;
    let mut step_delta: isize = 0;
    let mut jump_to_idx: Option<usize> = None;
    let mut exit_clicked = false;

    // -------------------------------------------------------------------------
    // Full-Viewport Clean Smoked-Glass Backdrop & Floating Photo
    // -------------------------------------------------------------------------
    CentralPanel::default()
        .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            let canvas = ui.available_rect_before_wrap();
            let painter = ui.painter().clone();

            // Pure smooth translucent dark smoked-glass over the live Windows desktop (no rings!)
            let [gr, gg, gb, ga] = pal.viewer_glass_rgba;
            let base_glass_alpha = (ga as f32 * anim_alpha).round() as u8;
            painter.rect_filled(
                canvas,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(gr, gg, gb, base_glass_alpha),
            );

            let right_pad = if app.viewer.show_info_panel {
                326.0
            } else {
                36.0
            };
            let photo_stage = Rect::from_min_max(
                Pos2::new(canvas.min.x + 36.0, canvas.min.y + 28.0),
                Pos2::new(
                    (canvas.max.x - right_pad).max(canvas.min.x + 220.0),
                    (canvas.max.y - 28.0).max(canvas.min.y + 180.0),
                ),
            );

            let canvas_resp = ui.allocate_rect(canvas, Sense::click_and_drag());

            // Explicit crystal-glass error card if image failed to decode
            if let Some(err_msg) = app.viewer.load_error.clone() {
                let card = Rect::from_center_size(photo_stage.center(), Vec2::new(450.0, 168.0));
                paint_crystal_glass(&painter, card, 16, anim_alpha);
                Area::new(egui::Id::new("viewer_error_card"))
                    .fixed_pos(card.min + Vec2::new(22.0, 22.0))
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        ui.set_width(card.width() - 44.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("Cannot open '{}'", current_photo.file_name))
                                    .size(16.5)
                                    .strong()
                                    .color(pal.danger),
                            );
                            ui.add_space(6.0);
                            ui.label(RichText::new(err_msg).color(pal.muted_text).size(12.5));
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if glass_text_pill(
                                    ui,
                                    "Open with OS Default",
                                    false,
                                    None,
                                    1.0,
                                    "Launch in system default viewer",
                                )
                                .clicked()
                                {
                                    let _ = open::that(&current_photo.path);
                                }
                                if glass_text_pill(
                                    ui,
                                    "Reveal Folder",
                                    false,
                                    None,
                                    1.0,
                                    "Open containing folder",
                                )
                                .clicked()
                                {
                                    app.reveal_in_file_manager(&current_photo.path);
                                }
                            });
                        });
                    });
                return;
            }

            let tex_opt = if app.viewer.loaded_photo_id == Some(current_photo.id) {
                app.viewer.active_texture()
            } else {
                app.thumbs.get_or_request(&current_photo)
            };

            let mut rendered_photo_rect: Option<Rect> = None;

            if let Some(tex) = tex_opt {
                let img_size = tex.size_vec2();
                let fit_scale = (photo_stage.width() / img_size.x.max(1.0))
                    .min(photo_stage.height() / img_size.y.max(1.0))
                    .min(1.0);
                app.viewer.last_fit_scale = fit_scale;

                // Smooth cursor-anchored mouse-wheel zoom
                if canvas_resp.hovered() {
                    let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                    if scroll_y.abs() > 0.1 {
                        let old_scale = if app.viewer.fit_to_window {
                            fit_scale
                        } else {
                            app.viewer.zoom
                        };
                        let factor = (1.0 + scroll_y * 0.0025).clamp(0.72, 1.42);
                        let new_scale = (old_scale * factor).clamp(0.08, 12.0);

                        if let Some(pointer) = ctx.input(|i| i.pointer.hover_pos()) {
                            let rel_cursor = pointer - photo_stage.center();
                            let old_pan = if app.viewer.fit_to_window {
                                Vec2::ZERO
                            } else {
                                app.viewer.pan
                            };
                            let ratio = new_scale / old_scale.max(1e-4);
                            app.viewer.pan = rel_cursor - (rel_cursor - old_pan) * ratio;
                        }

                        if app.viewer.fit_to_window {
                            app.viewer.display_zoom = fit_scale;
                        }
                        app.viewer.fit_to_window = false;
                        app.viewer.zoom = new_scale;
                        app.viewer.zoom_hud_until =
                            Some(Instant::now() + Duration::from_millis(1100));
                        ctx.request_repaint();
                    }
                }

                // Double-click toggles Fit vs 100% 1:1
                if canvas_resp.double_clicked() {
                    app.viewer.fit_to_window = !app.viewer.fit_to_window;
                    app.viewer.zoom = 1.0;
                    app.viewer.display_zoom = if app.viewer.fit_to_window {
                        fit_scale
                    } else {
                        1.0
                    };
                    app.viewer.pan = Vec2::ZERO;
                    app.viewer.zoom_hud_until = Some(Instant::now() + Duration::from_millis(900));
                }

                // Drag to pan when zoomed
                if canvas_resp.dragged() && !app.viewer.fit_to_window {
                    app.viewer.pan += canvas_resp.drag_delta();
                }

                let eff_scale = (if app.viewer.fit_to_window {
                    fit_scale
                } else {
                    app.viewer.display_zoom
                }) * anim_scale;

                let draw_size = img_size * eff_scale;
                let center = photo_stage.center()
                    + if app.viewer.fit_to_window {
                        Vec2::ZERO
                    } else {
                        app.viewer.pan
                    };
                let draw_rect = Rect::from_center_size(center, draw_size);
                rendered_photo_rect = Some(draw_rect);

                // Razor-clean floating photo (NO shadow rectangles, NO background rings!)
                let clipped = painter.with_clip_rect(canvas);
                let img_tint = Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    (255.0 * anim_alpha).round() as u8,
                );
                clipped.image(
                    tex.id(),
                    draw_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    img_tint,
                );

                // Corner Mini Picture-in-Picture Navigator when zoomed in
                if !app.viewer.fit_to_window && app.viewer.display_zoom > fit_scale * 1.08 {
                    let nav_bottom_pad = if hud_opacity > 0.1 {
                        open_hud_height + 16.0
                    } else {
                        22.0
                    };
                    draw_mini_navigator(
                        ui,
                        &tex,
                        canvas,
                        photo_stage,
                        draw_rect,
                        app.viewer.show_info_panel,
                        nav_bottom_pad,
                        &mut app.viewer.pan,
                    );
                }

                // Fading crystal-glass Zoom Percentage pill
                if let Some(until) = app.viewer.zoom_hud_until {
                    let rem = until
                        .saturating_duration_since(Instant::now())
                        .as_secs_f32();
                    if rem > 0.0 {
                        let hud_a = (rem / 0.35).clamp(0.0, 1.0) * anim_alpha;
                        let hud_rect = Rect::from_center_size(
                            Pos2::new(photo_stage.center().x, canvas.min.y + 34.0),
                            Vec2::new(82.0, 30.0),
                        );
                        paint_crystal_glass(&painter, hud_rect, 15, hud_a);
                        painter.text(
                            hud_rect.center(),
                            Align2::CENTER_CENTER,
                            format!("{:.0}%", eff_scale * 100.0),
                            FontId::proportional(12.5),
                            Color32::from_rgba_unmultiplied(
                                245,
                                248,
                                255,
                                (255.0 * hud_a).round() as u8,
                            ),
                        );
                    }
                }
            } else {
                let pill = Rect::from_center_size(photo_stage.center(), Vec2::new(176.0, 40.0));
                paint_crystal_glass(&painter, pill, 20, anim_alpha);
                painter.text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    "Loading photo...",
                    FontId::proportional(13.0),
                    Color32::from_rgb(230, 236, 246),
                );
            }

            // Whisper-thin minimal handle indicator at very bottom edge when bottom console is hidden
            let handle_alpha = ((1.0 - app.viewer.bottom_hud_alpha) * anim_alpha).clamp(0.0, 1.0);
            if handle_alpha > 0.05 {
                let handle = Rect::from_center_size(
                    Pos2::new(canvas.center().x, canvas.max.y - 9.0),
                    Vec2::new(48.0, 3.0),
                );
                painter.rect_filled(
                    handle,
                    CornerRadius::same(2),
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        (52.0 * handle_alpha).round() as u8,
                    ),
                );
            }

            // Click smoked glass outside photo (and outside exit corner / bottom HUD) to close
            if canvas_resp.clicked() && !exit_clicked && app.viewer.fit_to_window {
                if let Some(click_pos) = canvas_resp.interact_pointer_pos() {
                    let outside_photo =
                        rendered_photo_rect.is_none_or(|r| !r.expand(16.0).contains(click_pos));
                    let in_exit_corner =
                        click_pos.x >= canvas.max.x - 68.0 && click_pos.y <= canvas.min.y + 60.0;
                    let in_bottom_hud =
                        hud_opacity > 0.1 && click_pos.y >= canvas.max.y - open_hud_height - 16.0;
                    if outside_photo && !in_exit_corner && !in_bottom_hud {
                        exit_clicked = true;
                    }
                }
            }

            // Softly auto-fading Left / Right Crystal-Glass Edge Arrows (hidden at folder boundaries)
            let arrow_op = app.viewer.edge_arrows_alpha * anim_alpha;
            if total_photos > 1 && arrow_op > 0.02 {
                let draw_edge_arrow =
                    |ui: &mut egui::Ui, center: Pos2, id_salt: &str, ic: Icon| -> bool {
                        let rect = Rect::from_center_size(center, Vec2::splat(46.0));
                        let resp = ui.interact(rect, ui.id().with(id_salt), Sense::click());
                        let hovered = resp.hovered();
                        let bg_a = ((if hovered { 155.0 } else { 88.0 }) * arrow_op).round() as u8;
                        let rim_a = ((if hovered { 115.0 } else { 52.0 }) * arrow_op).round() as u8;
                        painter.circle_filled(
                            rect.center(),
                            23.0,
                            Color32::from_rgba_unmultiplied(18, 22, 32, bg_a),
                        );
                        painter.circle_stroke(
                            rect.center(),
                            23.0,
                            Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(255, 255, 255, rim_a),
                            ),
                        );
                        paint_icon(
                            &painter,
                            ic,
                            rect.center(),
                            19.0,
                            Color32::from_rgba_unmultiplied(
                                255,
                                255,
                                255,
                                (255.0 * arrow_op).round() as u8,
                            ),
                        );
                        resp.clicked()
                    };

                if has_prev
                    && draw_edge_arrow(
                        ui,
                        Pos2::new(canvas.min.x + 34.0, photo_stage.center().y),
                        "viewer_glass_prev",
                        Icon::ChevronLeft,
                    )
                {
                    step_delta = -1;
                }
                if has_next
                    && draw_edge_arrow(
                        ui,
                        Pos2::new(
                            (right_edge_x - 34.0).max(canvas.min.x + 120.0),
                            photo_stage.center().y,
                        ),
                        "viewer_glass_next",
                        Icon::ChevronRight,
                    )
                {
                    step_delta = 1;
                }
            }
        });

    // -------------------------------------------------------------------------
    // Flush Top-Right Corner Transparent Glass Exit Button (Fitts's Law: pixel-flush!)
    // -------------------------------------------------------------------------
    Area::new(egui::Id::new("viewer_corner_exit_area"))
        .fixed_pos(Pos2::new(screen.max.x - 66.0, screen.min.y))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if corner_flush_exit_button(ui, anim_alpha).clicked() {
                exit_clicked = true;
            }
        });

    if exit_clicked {
        app.begin_viewer_close(ctx);
    }

    // -------------------------------------------------------------------------
    // Auto-Hiding Minimal Crystal-Glass Bottom Console
    // Hidden completely until mouse hovers the bottom area!
    // -------------------------------------------------------------------------
    if hud_opacity > 0.02 {
        let slide_y = (1.0 - app.viewer.bottom_hud_alpha) * 16.0;

        // Optional slim crystal-glass filmstrip (toggled via Filmstrip icon or B key)
        if filmstrip_active {
            let strip_w = (screen.width() - 140.0).clamp(300.0, 780.0);
            Area::new(egui::Id::new("viewer_floating_filmstrip"))
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -98.0 + slide_y))
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(strip_w, 56.0), Sense::hover());
                    paint_crystal_glass(ui.painter(), rect, 16, hud_opacity);

                    let mut inner = ui.new_child(
                        egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 5.0))),
                    );
                    let current_idx = app.viewer.photo_index;
                    let start = current_idx.saturating_sub(20);
                    let end = (current_idx + 21).min(app.photos.len());

                    ScrollArea::horizontal()
                        .id_salt("viewer_glass_filmstrip_scroll")
                        .show(&mut inner, |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for idx in start..end {
                                    let photo = &app.photos[idx];
                                    let active = idx == current_idx;
                                    let (t_rect, resp) = ui
                                        .allocate_exact_size(Vec2::new(58.0, 42.0), Sense::click());
                                    let draw_r = if resp.hovered() && !active {
                                        t_rect.expand(1.5)
                                    } else {
                                        t_rect
                                    };

                                    ui.painter().rect_filled(
                                        draw_r,
                                        CornerRadius::same(6),
                                        Color32::from_rgba_unmultiplied(
                                            20,
                                            24,
                                            34,
                                            (160.0 * hud_opacity).round() as u8,
                                        ),
                                    );

                                    if let Some(tex) = app.thumbs.get_or_request(photo) {
                                        let fitted = fit_rect_preserving_aspect(
                                            draw_r.shrink(2.0),
                                            tex.size_vec2(),
                                        );
                                        ui.painter().image(
                                            tex.id(),
                                            fitted,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::from_rgba_unmultiplied(
                                                255,
                                                255,
                                                255,
                                                (255.0 * hud_opacity).round() as u8,
                                            ),
                                        );
                                    }

                                    let stroke = if active {
                                        Stroke::new(
                                            2.0_f32,
                                            Color32::from_rgba_unmultiplied(
                                                pal.accent.r(),
                                                pal.accent.g(),
                                                pal.accent.b(),
                                                (255.0 * hud_opacity).round() as u8,
                                            ),
                                        )
                                    } else {
                                        Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(
                                                255,
                                                255,
                                                255,
                                                ((if resp.hovered() { 130.0 } else { 32.0 })
                                                    * hud_opacity)
                                                    .round()
                                                    as u8,
                                            ),
                                        )
                                    };
                                    ui.painter().rect_stroke(
                                        draw_r,
                                        CornerRadius::same(6),
                                        stroke,
                                        StrokeKind::Inside,
                                    );

                                    if resp.clicked() {
                                        jump_to_idx = Some(idx);
                                    }
                                }
                            });
                        });
                });
        }

        // Whisper-clean minimal floating file metadata line right above the crystal-glass dock
        // (No extra bulky container — clean floating typography + optional GIF pill!)
        Area::new(egui::Id::new("viewer_minimal_file_caption"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -70.0 + slide_y))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if is_animated {
                        let gif_lbl = if app.viewer.anim_paused {
                            "GIF · Paused"
                        } else {
                            "GIF"
                        };
                        if glass_text_pill(
                            ui,
                            gif_lbl,
                            !app.viewer.anim_paused,
                            Some(pal.accent),
                            hud_opacity,
                            "Animated GIF/WebP — click or press Space to Pause/Play",
                        )
                        .clicked()
                        {
                            app.viewer.anim_paused = !app.viewer.anim_paused;
                            app.viewer.anim_last_tick = Instant::now();
                        }
                    }

                    let dims = if current_photo.width > 0 {
                        format!("  ·  {}×{}", current_photo.width, current_photo.height)
                    } else {
                        String::new()
                    };
                    let meta = format!(
                        "{}  ·  {} / {}{}  ·  {}",
                        current_photo.file_name,
                        app.viewer.photo_index + 1,
                        total_photos,
                        dims,
                        current_photo.formatted_size()
                    );
                    ui.label(RichText::new(meta).size(12.2).color(
                        Color32::from_rgba_unmultiplied(
                            232,
                            238,
                            248,
                            (225.0 * hud_opacity).round() as u8,
                        ),
                    ));
                });
            });

        // Single Minimal Crystal-Glass Action Pill Dock
        Area::new(egui::Id::new("viewer_picasa_glass_dock"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0 + slide_y))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let dock_w = 576.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(dock_w, 46.0), Sense::hover());
                paint_crystal_glass(ui.painter(), rect, 23, hud_opacity);

                let mut inner = ui
                    .new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(14.0, 5.0))));
                inner.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;

                    if glass_icon_button(
                        ui,
                        Icon::ChevronLeft,
                        32.0,
                        false,
                        None,
                        if has_prev {
                            hud_opacity
                        } else {
                            hud_opacity * 0.28
                        },
                        if has_prev {
                            "Previous (←)"
                        } else {
                            "First image"
                        },
                    )
                    .clicked()
                        && has_prev
                    {
                        step_delta = -1;
                    }

                    let (play_icon, play_active, play_tip) = if is_animated {
                        (
                            if app.viewer.anim_paused {
                                Icon::Play
                            } else {
                                Icon::Pause
                            },
                            !app.viewer.anim_paused,
                            "Play / Pause Animation (Space)",
                        )
                    } else {
                        (
                            if app.viewer.slideshow_active {
                                Icon::Pause
                            } else {
                                Icon::Play
                            },
                            app.viewer.slideshow_active,
                            "Play / Pause Slideshow (Space)",
                        )
                    };
                    if glass_icon_button(
                        ui,
                        play_icon,
                        34.0,
                        play_active,
                        None,
                        hud_opacity,
                        play_tip,
                    )
                    .clicked()
                    {
                        if is_animated {
                            app.viewer.anim_paused = !app.viewer.anim_paused;
                            app.viewer.anim_last_tick = Instant::now();
                        } else {
                            app.viewer.slideshow_active = !app.viewer.slideshow_active;
                            app.viewer.slideshow_last_step = Instant::now();
                        }
                    }

                    if glass_icon_button(
                        ui,
                        Icon::ChevronRight,
                        32.0,
                        false,
                        None,
                        if has_next {
                            hud_opacity
                        } else {
                            hud_opacity * 0.28
                        },
                        if has_next { "Next (→)" } else { "Last image" },
                    )
                    .clicked()
                        && has_next
                    {
                        step_delta = 1;
                    }

                    dock_divider(ui, hud_opacity);

                    if glass_icon_button(
                        ui,
                        Icon::ZoomOut,
                        30.0,
                        false,
                        None,
                        hud_opacity,
                        "Zoom Out (↓)",
                    )
                    .clicked()
                    {
                        app.viewer_step_zoom(1.0 / 1.25, ctx);
                    }

                    let zoom_lbl = if app.viewer.fit_to_window {
                        "Fit".to_string()
                    } else {
                        format!("{:.0}%", app.viewer.display_zoom * 100.0)
                    };
                    if glass_text_pill(
                        ui,
                        &zoom_lbl,
                        !app.viewer.fit_to_window,
                        None,
                        hud_opacity,
                        "Toggle Fit / 100% (F)",
                    )
                    .clicked()
                    {
                        app.viewer.fit_to_window = !app.viewer.fit_to_window;
                        app.viewer.zoom = 1.0;
                        app.viewer.display_zoom = 1.0;
                        app.viewer.pan = Vec2::ZERO;
                        app.viewer.zoom_hud_until =
                            Some(Instant::now() + Duration::from_millis(900));
                    }

                    if glass_icon_button(
                        ui,
                        Icon::ZoomIn,
                        30.0,
                        false,
                        None,
                        hud_opacity,
                        "Zoom In (↑)",
                    )
                    .clicked()
                    {
                        app.viewer_step_zoom(1.25, ctx);
                    }

                    dock_divider(ui, hud_opacity);

                    if glass_icon_button(
                        ui,
                        Icon::RotateCcw,
                        30.0,
                        false,
                        None,
                        hud_opacity,
                        "Rotate Left (Shift+R)",
                    )
                    .clicked()
                    {
                        app.viewer_quick_rotate(false, ctx);
                    }
                    if glass_icon_button(
                        ui,
                        Icon::RotateCw,
                        30.0,
                        false,
                        None,
                        hud_opacity,
                        "Rotate Right (R)",
                    )
                    .clicked()
                    {
                        app.viewer_quick_rotate(true, ctx);
                    }

                    dock_divider(ui, hud_opacity);

                    let (star_ic, star_tint) = if current_photo.starred {
                        (Icon::StarFilled, Some(pal.star_gold))
                    } else {
                        (Icon::StarOutline, None)
                    };
                    if glass_icon_button(
                        ui,
                        star_ic,
                        30.0,
                        current_photo.starred,
                        star_tint,
                        hud_opacity,
                        "Star Photo (S)",
                    )
                    .clicked()
                    {
                        app.set_starred(&[current_photo.id], !current_photo.starred);
                    }

                    if glass_icon_button(
                        ui,
                        Icon::Edit,
                        30.0,
                        false,
                        Some(pal.edited_green),
                        hud_opacity,
                        "Edit Non-Destructively (E)",
                    )
                    .clicked()
                    {
                        app.open_editor(current_photo.clone(), ctx);
                    }

                    if glass_icon_button(
                        ui,
                        Icon::Export,
                        30.0,
                        false,
                        None,
                        hud_opacity,
                        "Export Photo...",
                    )
                    .clicked()
                    {
                        app.dialogs.export_targets = vec![current_photo.id];
                        app.dialogs.batch_export_open = true;
                    }

                    if glass_icon_button(
                        ui,
                        Icon::Filmstrip,
                        30.0,
                        app.viewer.show_filmstrip,
                        None,
                        hud_opacity,
                        "Toggle Filmstrip (B)",
                    )
                    .clicked()
                    {
                        app.viewer.show_filmstrip = !app.viewer.show_filmstrip;
                    }

                    if glass_icon_button(
                        ui,
                        Icon::Info,
                        30.0,
                        app.viewer.show_info_panel,
                        None,
                        hud_opacity,
                        "Photo Info & Histogram (I)",
                    )
                    .clicked()
                    {
                        app.viewer.show_info_panel = !app.viewer.show_info_panel;
                    }

                    if glass_icon_button(
                        ui,
                        Icon::Trash,
                        30.0,
                        false,
                        Some(Color32::from_rgb(248, 120, 120)),
                        hud_opacity,
                        "Move to Recycle Bin (Del)",
                    )
                    .clicked()
                    {
                        app.viewer_trash_current(ctx);
                    }
                });
            });
    }

    // -------------------------------------------------------------------------
    // Floating Crystal-Glass EXIF & RGB Histogram Inspector Card (toggled via ⓘ or I)
    // -------------------------------------------------------------------------
    if app.viewer.show_info_panel {
        let card_h = (screen.height() - 150.0).clamp(280.0, 600.0);
        Area::new(egui::Id::new("viewer_floating_exif_card"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-18.0, 74.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(290.0, card_h), Sense::hover());
                paint_crystal_glass(ui.painter(), rect, 16, anim_alpha);

                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(14.0)));
                ScrollArea::vertical().show(&mut inner, |ui| {
                    ui.label(
                        RichText::new(&current_photo.file_name)
                            .strong()
                            .size(14.5)
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(current_photo.folder.to_string_lossy())
                            .size(11.0)
                            .color(pal.muted_text),
                    );
                    ui.add_space(10.0);

                    if let Some(ref hist) = app.viewer.histogram {
                        paint_rgb_histogram(
                            ui,
                            hist,
                            Color32::from_rgba_unmultiplied(10, 12, 18, 170),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                        );
                        ui.add_space(10.0);
                    }

                    ui.label(
                        RichText::new("DETAILS")
                            .size(10.5)
                            .strong()
                            .color(pal.muted_text),
                    );
                    ui.add_space(4.0);
                    egui::Grid::new("viewer_glass_exif_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            let mp = (current_photo.width as f64 * current_photo.height as f64)
                                / 1_000_000.0;
                            ui.label(RichText::new("Dimensions").color(pal.muted_text));
                            ui.label(
                                RichText::new(format!(
                                    "{} × {} ({:.1} MP)",
                                    current_photo.width, current_photo.height, mp
                                ))
                                .color(Color32::WHITE),
                            );
                            ui.end_row();

                            ui.label(RichText::new("File Size").color(pal.muted_text));
                            ui.label(
                                RichText::new(current_photo.formatted_size()).color(Color32::WHITE),
                            );
                            ui.end_row();

                            if is_animated {
                                ui.label(RichText::new("Animation").color(pal.muted_text));
                                ui.label(
                                    RichText::new(format!(
                                        "{} frames",
                                        app.viewer.anim_frames.len()
                                    ))
                                    .color(pal.accent),
                                );
                                ui.end_row();
                            }

                            let dt =
                                DateTime::from_timestamp(current_photo.effective_timestamp(), 0)
                                    .unwrap_or(DateTime::UNIX_EPOCH);
                            ui.label(RichText::new("Date").color(pal.muted_text));
                            ui.label(
                                RichText::new(format!(
                                    "{:04}-{:02}-{:02} {:02}:{:02}",
                                    dt.year(),
                                    dt.month(),
                                    dt.day(),
                                    dt.hour(),
                                    dt.minute()
                                ))
                                .color(Color32::WHITE),
                            );
                            ui.end_row();

                            if let Some(cam) = current_photo.exif.camera_display() {
                                ui.label(RichText::new("Camera").color(pal.muted_text));
                                ui.label(RichText::new(cam).color(Color32::WHITE));
                                ui.end_row();
                            }
                            if let Some(ref lens) = current_photo.exif.lens_model {
                                ui.label(RichText::new("Lens").color(pal.muted_text));
                                ui.label(RichText::new(lens).color(Color32::WHITE));
                                ui.end_row();
                            }
                            let exp = current_photo.exif.exposure_summary();
                            if !exp.is_empty() {
                                ui.label(RichText::new("Exposure").color(pal.muted_text));
                                ui.label(RichText::new(exp).color(Color32::WHITE));
                                ui.end_row();
                            }
                        });

                    ui.add_space(10.0);
                    ui.separator();

                    ui.label(
                        RichText::new("CAPTION")
                            .size(10.5)
                            .strong()
                            .color(pal.muted_text),
                    );
                    let cap_resp = ui.add(
                        egui::TextEdit::multiline(&mut app.viewer.caption_draft)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text("Add searchable caption..."),
                    );
                    if cap_resp.lost_focus()
                        && app.viewer.caption_draft != current_photo.caption
                        && app
                            .db
                            .set_caption(current_photo.id, &app.viewer.caption_draft)
                            .is_ok()
                    {
                        if let Some(p) = app.photos.get_mut(app.viewer.photo_index) {
                            p.caption = app.viewer.caption_draft.clone();
                        }
                        app.toast("Caption saved");
                    }

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("TAGS")
                            .size(10.5)
                            .strong()
                            .color(pal.muted_text),
                    );
                    let mut remove_tag: Option<String> = None;
                    ui.horizontal_wrapped(|ui| {
                        for tag in &current_photo.tags {
                            if ui
                                .small_button(format!("#{tag} ×"))
                                .on_hover_text("Click to remove tag")
                                .clicked()
                            {
                                remove_tag = Some(tag.clone());
                            }
                        }
                    });
                    if let Some(t) = remove_tag {
                        if app.db.remove_tag_from_photo(current_photo.id, &t).is_ok() {
                            if let Some(p) = app.photos.get_mut(app.viewer.photo_index) {
                                p.tags.retain(|existing| existing != &t);
                            }
                            app.reload_metadata();
                        }
                    }

                    ui.horizontal(|ui| {
                        let tag_resp = ui.add(
                            egui::TextEdit::singleline(&mut app.viewer.new_tag_draft)
                                .hint_text("Add tag...")
                                .desired_width(150.0),
                        );
                        let enter =
                            tag_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (ui.small_button("+ Add").clicked() || enter)
                            && !app.viewer.new_tag_draft.trim().is_empty()
                        {
                            let tag_val = app.viewer.new_tag_draft.trim().to_string();
                            if app
                                .db
                                .add_tag_to_photos(&[current_photo.id], &tag_val)
                                .is_ok()
                            {
                                if let Some(p) = app.photos.get_mut(app.viewer.photo_index) {
                                    if !p.tags.iter().any(|x| x.eq_ignore_ascii_case(&tag_val)) {
                                        p.tags.push(tag_val);
                                    }
                                }
                                app.viewer.new_tag_draft.clear();
                                app.reload_metadata();
                            }
                        }
                    });

                    ui.add_space(12.0);
                    if glass_text_pill(
                        ui,
                        "Reveal in File Manager",
                        false,
                        None,
                        1.0,
                        "Open containing folder",
                    )
                    .clicked()
                    {
                        app.reveal_in_file_manager(&current_photo.path);
                    }
                });
            });
    }

    // Apply deferred filmstrip jump or prev/next step
    if let Some(idx) = jump_to_idx {
        app.viewer.photo_index = idx;
        app.viewer.fit_to_window = true;
        app.viewer.zoom = 1.0;
        app.viewer.display_zoom = 1.0;
        app.viewer.pan = Vec2::ZERO;
        app.request_viewer_photo(ctx);
    } else if step_delta > 0 && app.viewer.photo_index + 1 < total_photos {
        app.viewer.photo_index += 1;
        app.viewer.fit_to_window = true;
        app.viewer.zoom = 1.0;
        app.viewer.display_zoom = 1.0;
        app.viewer.pan = Vec2::ZERO;
        app.request_viewer_photo(ctx);
    } else if step_delta < 0 && app.viewer.photo_index > 0 {
        app.viewer.photo_index -= 1;
        app.viewer.fit_to_window = true;
        app.viewer.zoom = 1.0;
        app.viewer.display_zoom = 1.0;
        app.viewer.pan = Vec2::ZERO;
        app.request_viewer_photo(ctx);
    }
}

/// Computes smooth pop-in and fast, subtle zoom-out pop-out `(scale, alpha)` factors.
fn compute_viewer_animation(open_start: Instant, closing_start: Option<Instant>) -> (f32, f32) {
    if let Some(close_at) = closing_start {
        let t = (close_at.elapsed().as_secs_f32() / 0.095).clamp(0.0, 1.0);
        let inv = 1.0 - t;
        let ease = inv * inv;
        let scale = 0.91 + 0.09 * ease;
        return (scale, ease);
    }
    let t = (open_start.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let ease_out = 1.0 - inv * inv * inv;
    let scale = 0.88 + 0.12 * ease_out;
    (scale, ease_out)
}

fn dock_divider(ui: &mut egui::Ui, opacity: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(r.center().x, r.min.y + 2.0),
            Pos2::new(r.center().x, r.max.y - 2.0),
        ],
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (44.0 * opacity).round() as u8),
        ),
    );
}

/// Renders Picasa Photo Viewer's corner picture-in-picture zoom navigator.
#[allow(clippy::too_many_arguments)]
fn draw_mini_navigator(
    ui: &mut egui::Ui,
    tex: &egui::TextureHandle,
    screen: Rect,
    stage: Rect,
    draw_rect: Rect,
    info_open: bool,
    bottom_pad: f32,
    pan: &mut Vec2,
) {
    let right_offset = if info_open { 326.0 } else { 20.0 };
    let nav_outer = Rect::from_min_size(
        Pos2::new(
            (screen.max.x - right_offset - 144.0).max(screen.min.x + 20.0),
            (screen.max.y - bottom_pad - 98.0).max(screen.min.y + 72.0),
        ),
        Vec2::new(140.0, 92.0),
    );

    let painter = ui.painter();
    paint_crystal_glass(painter, nav_outer, 12, 1.0);

    let img_box = fit_rect_preserving_aspect(nav_outer.shrink(7.0), tex.size_vec2());
    painter.image(
        tex.id(),
        img_box,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    let nx0 = ((stage.min.x - draw_rect.min.x) / draw_rect.width().max(1.0)).clamp(0.0, 1.0);
    let ny0 = ((stage.min.y - draw_rect.min.y) / draw_rect.height().max(1.0)).clamp(0.0, 1.0);
    let nx1 = ((stage.max.x - draw_rect.min.x) / draw_rect.width().max(1.0)).clamp(0.0, 1.0);
    let ny1 = ((stage.max.y - draw_rect.min.y) / draw_rect.height().max(1.0)).clamp(0.0, 1.0);

    let view_box = Rect::from_min_max(
        Pos2::new(
            img_box.min.x + nx0 * img_box.width(),
            img_box.min.y + ny0 * img_box.height(),
        ),
        Pos2::new(
            img_box.min.x + nx1 * img_box.width(),
            img_box.min.y + ny1 * img_box.height(),
        ),
    );
    painter.rect_stroke(
        view_box,
        CornerRadius::same(2),
        Stroke::new(1.8_f32, Color32::from_rgb(96, 175, 255)),
        StrokeKind::Inside,
    );

    let nav_resp = ui.interact(
        img_box,
        ui.id().with("viewer_mini_nav"),
        Sense::click_and_drag(),
    );
    if nav_resp.clicked() || nav_resp.dragged() {
        if let Some(pos) = nav_resp.interact_pointer_pos() {
            let fx = ((pos.x - img_box.min.x) / img_box.width().max(1.0)).clamp(0.0, 1.0) - 0.5;
            let fy = ((pos.y - img_box.min.y) / img_box.height().max(1.0)).clamp(0.0, 1.0) - 0.5;
            *pan = Vec2::new(-fx * draw_rect.width(), -fy * draw_rect.height());
        }
    }
}

/// Reusable custom-painted RGB + Luminance histogram widget used in Viewer & Editor.
pub fn paint_rgb_histogram(ui: &mut egui::Ui, hist: &RgbHistogram, bg: Color32, border: Color32) {
    let width = ui.available_width().max(180.0);
    let height = 74.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(8), bg);
    let peak = hist.peak.max(1) as f32;
    let bin_w = rect.width() / 256.0;

    for i in 0..256 {
        let x0 = rect.min.x + i as f32 * bin_w;
        let x1 = (x0 + bin_w.max(1.0)).min(rect.max.x);

        let draw_bar = |val: u32, color: Color32| {
            let h = ((val as f32 / peak).min(1.0)) * (rect.height() - 6.0);
            if h > 0.5 {
                let bar = Rect::from_min_max(
                    Pos2::new(x0, rect.max.y - 2.0 - h),
                    Pos2::new(x1, rect.max.y - 2.0),
                );
                painter.rect_filled(bar, CornerRadius::ZERO, color);
            }
        };

        draw_bar(hist.r[i], Color32::from_rgba_unmultiplied(239, 68, 68, 105));
        draw_bar(hist.g[i], Color32::from_rgba_unmultiplied(34, 197, 94, 105));
        draw_bar(
            hist.b[i],
            Color32::from_rgba_unmultiplied(59, 130, 246, 115),
        );
        draw_bar(
            hist.luma[i],
            Color32::from_rgba_unmultiplied(220, 226, 236, 55),
        );
    }

    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
}
