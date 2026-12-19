//! Classic Google Picasa Photo Viewer — Reimagined in Native Rust GPU Glass.
//!
//! ## Signature Picasa Aesthetics & Interactions
//!
//! - **Transparent Smoked-Glass Backdrop**: Dims your live desktop behind a translucent obsidian
//!   glass layer with a subtle ambient spotlight behind the floating photo.
//! - **Pop-Open & Pop-Close Animations**: Smooth 220ms cubic ease-out scale + alpha fade when
//!   opening images, and a crisp 150ms zoom-out fade on close (click backdrop or press `Esc`).
//! - **Animated GIF & Animated WebP Playback**: Plays multi-frame animations at native frame
//!   delays with `Space` to pause/play and a live `GIF` badge.
//! - **Floating Glass Controls**: Zero heavy opaque toolbars — sleek translucent floating top
//!   pills, floating filmstrip, bottom Picasa glass control dock with crisp vector icons,
//!   cursor-anchored smooth zoom, fading zoom HUD badge, and mini picture-in-picture navigator.

use crate::app::{AppMode, U3PicasaApp};
use crate::icons::{
    Icon, glass_icon_button, glass_pill_button, paint_glass_panel, paint_icon, paint_soft_shadow,
};
use crate::views::library::fit_rect_preserving_aspect;
use chrono::{DateTime, Datelike, Timelike};
use egui::{
    Align2, Area, CentralPanel, Color32, Context, CornerRadius, FontId, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Vec2, ViewportCommand,
};
use std::time::{Duration, Instant};
use u3picasa_core::pipeline::RgbHistogram;

/// Renders the transparent smoked-glass Picasa Photo Viewer.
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
    let is_animated = app.viewer.is_animated();

    // Compute smooth opening / closing animation factor (0.0..=1.0)
    let (anim_scale, anim_alpha) =
        compute_viewer_animation(app.viewer.open_anim_start, app.viewer.closing_start);

    let mut step_delta: isize = 0;
    let mut jump_to_idx: Option<usize> = None;

    // -------------------------------------------------------------------------
    // Full-Viewport Transparent Smoked-Glass Canvas
    // -------------------------------------------------------------------------
    CentralPanel::default()
        .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            let screen = ui.available_rect_before_wrap();
            let painter = ui.painter().clone();

            // 1. Translucent smoked-glass backdrop over live desktop (scales alpha with open/close anim!)
            let [gr, gg, gb, ga] = pal.viewer_glass_rgba;
            let base_glass_alpha = (ga as f32 * anim_alpha).round() as u8;
            painter.rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(gr, gg, gb, base_glass_alpha),
            );

            // Subtle ambient radial spotlight behind the floating photo (pure glass polish)
            let spot_alpha = (22.0 * anim_alpha).round() as u8;
            painter.circle_filled(
                screen.center(),
                screen.width().min(screen.height()) * 0.44,
                Color32::from_rgba_unmultiplied(120, 155, 225, spot_alpha),
            );

            // Reserve comfortable margins around floating photo so it never collides with HUD pills
            let top_pad = 64.0;
            let bottom_pad = if app.viewer.show_filmstrip && total_photos > 1 {
                148.0
            } else {
                84.0
            };
            let right_pad = if app.viewer.show_info_panel {
                326.0
            } else {
                36.0
            };
            let photo_stage = Rect::from_min_max(
                Pos2::new(screen.min.x + 36.0, screen.min.y + top_pad),
                Pos2::new(
                    (screen.max.x - right_pad).max(screen.min.x + 220.0),
                    (screen.max.y - bottom_pad).max(screen.min.y + 180.0),
                ),
            );

            // Background interaction (panning, wheel zoom, click glass outside photo to close!)
            let canvas_resp = ui.allocate_rect(screen, Sense::click_and_drag());

            // Explicit error UI if decoding failed
            if let Some(err_msg) = app.viewer.load_error.clone() {
                let card = Rect::from_center_size(photo_stage.center(), Vec2::new(460.0, 170.0));
                paint_glass_panel(&painter, card, 14);
                Area::new(egui::Id::new("viewer_error_card"))
                    .fixed_pos(card.min + Vec2::new(20.0, 20.0))
                    .order(Order::Foreground)
                    .show(ctx, |ui| {
                        ui.set_width(card.width() - 40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("Cannot open '{}'", current_photo.file_name))
                                    .size(17.0)
                                    .strong()
                                    .color(pal.danger),
                            );
                            ui.add_space(6.0);
                            ui.label(RichText::new(err_msg).color(pal.muted_text).size(12.5));
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if glass_pill_button(
                                    ui,
                                    None,
                                    "Open with OS Default",
                                    false,
                                    None,
                                    "Launch in Windows default viewer",
                                )
                                .clicked()
                                {
                                    let _ = open::that(&current_photo.path);
                                }
                                if glass_pill_button(
                                    ui,
                                    None,
                                    "Reveal Folder",
                                    false,
                                    None,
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

            // Choose active GPU texture: live animated GIF frame, full-res static, or instant thumbnail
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
                            Some(Instant::now() + Duration::from_millis(1150));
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

                // Gallery-grade cinematic drop shadow + crisp 1px glass frame around floating photo
                let shadow_alpha = (72.0 * anim_alpha).round() as u8;
                let clipped = painter.with_clip_rect(screen);
                paint_soft_shadow(&clipped, draw_rect, 4, 24.0, shadow_alpha);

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

                // Subtle 1px crisp white glass rim (signature Picasa Photo Viewer floating frame!)
                clipped.rect_stroke(
                    draw_rect,
                    CornerRadius::same(2),
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(
                            255,
                            255,
                            255,
                            (46.0 * anim_alpha).round() as u8,
                        ),
                    ),
                    StrokeKind::Outside,
                );

                // Classic Picasa Mini Picture-in-Picture Navigator when zoomed in beyond fit size!
                if !app.viewer.fit_to_window && app.viewer.display_zoom > fit_scale * 1.08 {
                    draw_mini_navigator(
                        ui,
                        &tex,
                        screen,
                        photo_stage,
                        draw_rect,
                        app.viewer.show_info_panel,
                        bottom_pad,
                        &mut app.viewer.pan,
                    );
                }

                // Fading translucent Zoom Percentage HUD pill in center-top
                if let Some(until) = app.viewer.zoom_hud_until {
                    let rem = until
                        .saturating_duration_since(Instant::now())
                        .as_secs_f32();
                    if rem > 0.0 {
                        let hud_alpha = (rem / 0.35).clamp(0.0, 1.0);
                        let hud_rect = Rect::from_center_size(
                            Pos2::new(photo_stage.center().x, screen.min.y + 42.0),
                            Vec2::new(82.0, 30.0),
                        );
                        painter.rect_filled(
                            hud_rect,
                            CornerRadius::same(15),
                            Color32::from_rgba_unmultiplied(16, 20, 28, (200.0 * hud_alpha) as u8),
                        );
                        painter.text(
                            hud_rect.center(),
                            Align2::CENTER_CENTER,
                            format!("{:.0}%", eff_scale * 100.0),
                            FontId::proportional(13.0),
                            Color32::from_rgba_unmultiplied(
                                245,
                                248,
                                255,
                                (255.0 * hud_alpha) as u8,
                            ),
                        );
                    }
                }
            } else {
                // Sleek glass loading pill while large image decodes
                let pill = Rect::from_center_size(photo_stage.center(), Vec2::new(190.0, 44.0));
                paint_glass_panel(&painter, pill, 22);
                painter.text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    "Loading photo...",
                    FontId::proportional(13.5),
                    Color32::from_rgb(220, 226, 238),
                );
            }

            // Classic Picasa Photo Viewer behavior: click dark glass outside the floating photo
            // (when unzoomed) to smoothly zoom-out & close!
            if canvas_resp.clicked() && app.viewer.fit_to_window {
                if let Some(click_pos) = canvas_resp.interact_pointer_pos() {
                    let outside_photo =
                        rendered_photo_rect.is_none_or(|r| !r.expand(16.0).contains(click_pos));
                    let outside_hud = click_pos.y > screen.min.y + 56.0
                        && click_pos.y < screen.max.y - bottom_pad + 12.0;
                    if outside_photo && outside_hud {
                        app.begin_viewer_close(ctx);
                    }
                }
            }

            // Floating Glass Left / Right Edge Navigation Circles
            if total_photos > 1 {
                let left_rect = Rect::from_center_size(
                    Pos2::new(screen.min.x + 34.0, photo_stage.center().y),
                    Vec2::splat(44.0),
                );
                let right_rect = Rect::from_center_size(
                    Pos2::new(
                        (screen.max.x
                            - if app.viewer.show_info_panel {
                                324.0
                            } else {
                                34.0
                            })
                        .max(screen.min.x + 120.0),
                        photo_stage.center().y,
                    ),
                    Vec2::splat(44.0),
                );

                let left_resp =
                    ui.interact(left_rect, ui.id().with("viewer_glass_prev"), Sense::click());
                let right_resp = ui.interact(
                    right_rect,
                    ui.id().with("viewer_glass_next"),
                    Sense::click(),
                );

                for (r, resp, ic) in [
                    (left_rect, &left_resp, Icon::ChevronLeft),
                    (right_rect, &right_resp, Icon::ChevronRight),
                ] {
                    let hovered = resp.hovered();
                    let bg_a = if hovered { 215 } else { 95 };
                    painter.circle_filled(
                        r.center(),
                        22.0,
                        Color32::from_rgba_unmultiplied(18, 22, 30, bg_a),
                    );
                    painter.circle_stroke(
                        r.center(),
                        22.0,
                        Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(
                                255,
                                255,
                                255,
                                if hovered { 75 } else { 28 },
                            ),
                        ),
                    );
                    paint_icon(&painter, ic, r.center(), 18.0, Color32::WHITE);
                }

                if left_resp.clicked() {
                    step_delta = -1;
                }
                if right_resp.clicked() {
                    step_delta = 1;
                }
            }
        });

    // -------------------------------------------------------------------------
    // Floating Top-Left Glass File Pill
    // -------------------------------------------------------------------------
    let screen = ctx.screen_rect();
    Area::new(egui::Id::new("viewer_top_left_pill"))
        .fixed_pos(Pos2::new(screen.min.x + 16.0, screen.min.y + 14.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let dims = if current_photo.width > 0 {
                format!("  •  {}×{}", current_photo.width, current_photo.height)
            } else {
                String::new()
            };
            let text = format!(
                "{}   •   {} / {}{}",
                current_photo.file_name,
                app.viewer.photo_index + 1,
                total_photos,
                dims
            );
            let pill_w = (text.len() as f32 * 6.9 + if is_animated { 104.0 } else { 32.0 })
                .clamp(160.0, screen.width() * 0.48);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(pill_w, 34.0), Sense::hover());
            paint_glass_panel(ui.painter(), rect, 17);

            // Make the pill double-clickable or draggable in borderless mode
            let inner =
                ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(14.0, 2.0))));
            let mut inner = inner;
            inner.horizontal_centered(|ui| {
                if is_animated {
                    let gif_lbl = if app.viewer.anim_paused {
                        "GIF ⏸"
                    } else {
                        "GIF ▶"
                    };
                    if glass_pill_button(
                        ui,
                        None,
                        gif_lbl,
                        !app.viewer.anim_paused,
                        Some(pal.accent),
                        "Animated GIF/WebP — click or press Space to Pause/Play",
                    )
                    .clicked()
                    {
                        app.viewer.anim_paused = !app.viewer.anim_paused;
                        app.viewer.anim_last_tick = Instant::now();
                    }
                    ui.add_space(4.0);
                }
                ui.label(
                    RichText::new(text)
                        .size(12.5)
                        .strong()
                        .color(Color32::from_rgb(236, 240, 248)),
                );
            });
        });

    // -------------------------------------------------------------------------
    // Floating Top-Right Glass Actions & Window Controls Pill
    // -------------------------------------------------------------------------
    Area::new(egui::Id::new("viewer_top_right_pill"))
        .anchor(Align2::RIGHT_TOP, Vec2::new(-16.0, 14.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let bar_w = if app.viewer.is_borderless_glass {
                358.0
            } else {
                294.0
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 36.0), Sense::hover());
            paint_glass_panel(ui.painter(), rect, 18);

            let mut inner =
                ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 3.0))));
            inner.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if glass_pill_button(
                    ui,
                    Some(Icon::Library),
                    "Library",
                    false,
                    Some(pal.accent),
                    "Open full U3Picasa Library Organizer",
                )
                .clicked()
                {
                    app.switch_to_decorated_mode(AppMode::Library, ctx);
                }

                if glass_icon_button(
                    ui,
                    Icon::OpenImage,
                    28.0,
                    false,
                    None,
                    "Open another image (Ctrl+O)",
                )
                .clicked()
                {
                    app.prompt_open_image_file(ctx);
                }

                if glass_icon_button(
                    ui,
                    Icon::Filmstrip,
                    28.0,
                    app.viewer.show_filmstrip,
                    None,
                    "Toggle Filmstrip (B)",
                )
                .clicked()
                {
                    app.viewer.show_filmstrip = !app.viewer.show_filmstrip;
                }

                if glass_icon_button(
                    ui,
                    Icon::Info,
                    28.0,
                    app.viewer.show_info_panel,
                    None,
                    "Toggle EXIF & Histogram Inspector (I)",
                )
                .clicked()
                {
                    app.viewer.show_info_panel = !app.viewer.show_info_panel;
                }

                if glass_icon_button(
                    ui,
                    Icon::Fullscreen,
                    28.0,
                    app.viewer.is_fullscreen,
                    None,
                    "Toggle Fullscreen (F11)",
                )
                .clicked()
                {
                    app.toggle_viewer_glass_fullscreen(ctx);
                }

                if app.viewer.is_borderless_glass {
                    if glass_icon_button(ui, Icon::Minimize, 28.0, false, None, "Minimize")
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    if glass_icon_button(
                        ui,
                        Icon::Maximize,
                        28.0,
                        false,
                        None,
                        "Toggle Maximized Window",
                    )
                    .clicked()
                    {
                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                    }
                }
                if glass_icon_button(
                    ui,
                    Icon::Close,
                    28.0,
                    false,
                    Some(Color32::from_rgb(252, 129, 129)),
                    "Close Photo Viewer (Esc)",
                )
                .clicked()
                {
                    app.begin_viewer_close(ctx);
                }
            });
        });

    // -------------------------------------------------------------------------
    // Floating Glass Filmstrip (right above the bottom Picasa dock)
    // -------------------------------------------------------------------------
    if app.viewer.show_filmstrip && total_photos > 1 {
        let strip_w = (screen.width() - 120.0).clamp(320.0, 880.0);
        Area::new(egui::Id::new("viewer_floating_filmstrip"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -74.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(strip_w, 64.0), Sense::hover());
                paint_glass_panel(ui.painter(), rect, 14);

                let mut inner = ui
                    .new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 5.0))));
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
                                let (t_rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(66.0, 48.0), Sense::click());
                                let draw_r = if resp.hovered() && !active {
                                    t_rect.expand(1.5)
                                } else {
                                    t_rect
                                };

                                ui.painter().rect_filled(
                                    draw_r,
                                    CornerRadius::same(6),
                                    Color32::from_rgba_unmultiplied(30, 35, 48, 220),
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
                                        Color32::WHITE,
                                    );
                                }

                                ui.painter().rect_stroke(
                                    draw_r,
                                    CornerRadius::same(6),
                                    if active {
                                        Stroke::new(2.2_f32, pal.accent)
                                    } else if resp.hovered() {
                                        Stroke::new(
                                            1.2_f32,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                                        )
                                    } else {
                                        Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                                        )
                                    },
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

    // -------------------------------------------------------------------------
    // Signature Picasa Floating Bottom Smoked-Glass Control Dock
    // -------------------------------------------------------------------------
    Area::new(egui::Id::new("viewer_picasa_glass_dock"))
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -16.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let dock_w = 548.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(dock_w, 48.0), Sense::hover());
            paint_glass_panel(ui.painter(), rect, 24);

            let mut inner =
                ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(14.0, 6.0))));
            inner.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if glass_icon_button(ui, Icon::ChevronLeft, 34.0, false, None, "Previous (←)")
                    .clicked()
                {
                    step_delta = -1;
                }

                let play_icon = if is_animated {
                    if app.viewer.anim_paused {
                        Icon::Play
                    } else {
                        Icon::Pause
                    }
                } else if app.viewer.slideshow_active {
                    Icon::Pause
                } else {
                    Icon::Play
                };
                let play_tip = if is_animated {
                    "Play / Pause Animation (Space)"
                } else {
                    "Play / Pause Slideshow (Space)"
                };
                let play_active = if is_animated {
                    !app.viewer.anim_paused
                } else {
                    app.viewer.slideshow_active
                };
                if glass_icon_button(ui, play_icon, 36.0, play_active, None, play_tip).clicked() {
                    if is_animated {
                        app.viewer.anim_paused = !app.viewer.anim_paused;
                        app.viewer.anim_last_tick = Instant::now();
                    } else {
                        app.viewer.slideshow_active = !app.viewer.slideshow_active;
                        app.viewer.slideshow_last_step = Instant::now();
                    }
                }

                if glass_icon_button(ui, Icon::ChevronRight, 34.0, false, None, "Next (→)")
                    .clicked()
                {
                    step_delta = 1;
                }

                dock_divider(ui);

                if glass_icon_button(ui, Icon::ZoomOut, 32.0, false, None, "Zoom Out").clicked() {
                    app.viewer.fit_to_window = false;
                    app.viewer.zoom = (app.viewer.zoom / 1.28).clamp(0.08, 12.0);
                    app.viewer.zoom_hud_until = Some(Instant::now() + Duration::from_millis(900));
                }

                let zoom_label = if app.viewer.fit_to_window {
                    "Fit"
                } else {
                    "1:1"
                };
                if glass_pill_button(
                    ui,
                    Some(Icon::Fit),
                    zoom_label,
                    !app.viewer.fit_to_window,
                    None,
                    "Toggle Fit to Window / 100% (F)",
                )
                .clicked()
                {
                    app.viewer.fit_to_window = !app.viewer.fit_to_window;
                    app.viewer.zoom = 1.0;
                    app.viewer.display_zoom = 1.0;
                    app.viewer.pan = Vec2::ZERO;
                    app.viewer.zoom_hud_until = Some(Instant::now() + Duration::from_millis(900));
                }

                if glass_icon_button(ui, Icon::ZoomIn, 32.0, false, None, "Zoom In").clicked() {
                    app.viewer.fit_to_window = false;
                    app.viewer.zoom = (app.viewer.zoom * 1.28).clamp(0.08, 12.0);
                    app.viewer.zoom_hud_until = Some(Instant::now() + Duration::from_millis(900));
                }

                dock_divider(ui);

                if glass_icon_button(
                    ui,
                    Icon::RotateCcw,
                    32.0,
                    false,
                    None,
                    "Rotate 90° Left (Shift+R)",
                )
                .clicked()
                {
                    app.viewer_quick_rotate(false, ctx);
                }
                if glass_icon_button(
                    ui,
                    Icon::RotateCw,
                    32.0,
                    false,
                    None,
                    "Rotate 90° Right (R)",
                )
                .clicked()
                {
                    app.viewer_quick_rotate(true, ctx);
                }

                dock_divider(ui);

                let (star_ic, star_tint) = if current_photo.starred {
                    (Icon::StarFilled, Some(pal.star_gold))
                } else {
                    (Icon::StarOutline, None)
                };
                if glass_icon_button(
                    ui,
                    star_ic,
                    32.0,
                    current_photo.starred,
                    star_tint,
                    "Toggle Star (S)",
                )
                .clicked()
                {
                    app.set_starred(&[current_photo.id], !current_photo.starred);
                }

                if glass_pill_button(
                    ui,
                    Some(Icon::Edit),
                    "Edit",
                    false,
                    Some(pal.edited_green),
                    "Edit Non-Destructively (E)",
                )
                .clicked()
                {
                    app.open_editor(current_photo.clone(), ctx);
                }

                if glass_icon_button(ui, Icon::Export, 32.0, false, None, "Export Photo...")
                    .clicked()
                {
                    app.dialogs.export_targets = vec![current_photo.id];
                    app.dialogs.batch_export_open = true;
                }

                if glass_icon_button(
                    ui,
                    Icon::Trash,
                    32.0,
                    false,
                    Some(Color32::from_rgb(248, 113, 113)),
                    "Move to Recycle Bin (Del)",
                )
                .clicked()
                {
                    app.viewer_trash_current(ctx);
                }
            });
        });

    // -------------------------------------------------------------------------
    // Floating Glass EXIF & RGB Histogram Inspector Card
    // -------------------------------------------------------------------------
    if app.viewer.show_info_panel {
        let card_h = (screen.height() - 140.0).clamp(280.0, 620.0);
        Area::new(egui::Id::new("viewer_floating_exif_card"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-16.0, 62.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(292.0, card_h), Sense::hover());
                paint_glass_panel(ui.painter(), rect, 14);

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
                            Color32::from_rgba_unmultiplied(8, 10, 14, 190),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 32),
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
                    if glass_pill_button(
                        ui,
                        None,
                        "Reveal in File Manager",
                        false,
                        None,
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
    } else if step_delta != 0 && total_photos > 0 {
        if step_delta > 0 {
            app.viewer.photo_index = (app.viewer.photo_index + 1) % total_photos;
        } else {
            app.viewer.photo_index = if app.viewer.photo_index == 0 {
                total_photos - 1
            } else {
                app.viewer.photo_index - 1
            };
        }
        app.viewer.fit_to_window = true;
        app.viewer.zoom = 1.0;
        app.viewer.display_zoom = 1.0;
        app.viewer.pan = Vec2::ZERO;
        app.request_viewer_photo(ctx);
    }
}

/// Computes cubic ease-out pop-in and ease-in pop-out `(scale, alpha)` factors.
fn compute_viewer_animation(open_start: Instant, closing_start: Option<Instant>) -> (f32, f32) {
    if let Some(close_at) = closing_start {
        let t = (close_at.elapsed().as_secs_f32() / 0.15).clamp(0.0, 1.0);
        let ease = 1.0 - t * t;
        let scale = 0.86 + 0.14 * ease;
        return (scale, ease);
    }
    let t = (open_start.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let ease_out = 1.0 - inv * inv * inv;
    let scale = 0.85 + 0.15 * ease_out;
    (scale, ease_out)
}

fn dock_divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 22.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(r.center().x, r.min.y + 2.0),
            Pos2::new(r.center().x, r.max.y - 2.0),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
    );
}

/// Renders Picasa Photo Viewer's iconic corner picture-in-picture zoom navigator.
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
            (screen.max.x - right_offset - 148.0).max(screen.min.x + 20.0),
            (screen.max.y - bottom_pad - 104.0).max(screen.min.y + 72.0),
        ),
        Vec2::new(144.0, 96.0),
    );

    let painter = ui.painter();
    paint_glass_panel(painter, nav_outer, 10);

    let img_box = fit_rect_preserving_aspect(nav_outer.shrink(7.0), tex.size_vec2());
    painter.image(
        tex.id(),
        img_box,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    // Compute visible normalized viewport rectangle over the zoomed image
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

    // Click/drag inside mini-map to pan instantly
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
