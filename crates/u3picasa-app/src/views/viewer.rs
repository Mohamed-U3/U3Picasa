//! Classic Picasa-style Instant Photo Viewer with smooth zoom/pan, bottom filmstrip,
//! live EXIF & RGB histogram inspector, and automatic slideshow mode.

use crate::app::{AppMode, U3PicasaApp};
use crate::views::library::fit_rect_preserving_aspect;
use chrono::{DateTime, Datelike, Timelike};
use egui::{
    Align, CentralPanel, Color32, Context, CornerRadius, Layout, Pos2, Rect, RichText, ScrollArea,
    Sense, SidePanel, Stroke, StrokeKind, TopBottomPanel, Vec2,
};
use std::time::Instant;
use u3picasa_core::pipeline::RgbHistogram;

/// Renders the full-canvas Photo Viewer view.
pub fn show_viewer(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    if app.photos.is_empty() {
        app.mode = AppMode::Library;
        return;
    }
    if app.viewer.photo_index >= app.photos.len() {
        app.viewer.photo_index = app.photos.len() - 1;
    }

    let current_photo = app.photos[app.viewer.photo_index].clone();
    let total_photos = app.photos.len();

    // -------------------------------------------------------------------------
    // Viewer Action Strip (under top toolbar)
    // -------------------------------------------------------------------------
    TopBottomPanel::top("viewer_action_bar")
        .exact_height(38.0)
        .show(ctx, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.button("← Back to Library").clicked() {
                    app.viewer.slideshow_active = false;
                    app.mode = AppMode::Library;
                }
                ui.separator();

                if ui.button("◀ Prev").clicked() {
                    app.viewer.photo_index = if app.viewer.photo_index == 0 {
                        total_photos - 1
                    } else {
                        app.viewer.photo_index - 1
                    };
                    app.viewer.fit_to_window = true;
                    app.viewer.zoom = 1.0;
                    app.viewer.pan = Vec2::ZERO;
                    app.request_viewer_photo(ctx);
                }
                ui.label(
                    RichText::new(format!("{} / {}", app.viewer.photo_index + 1, total_photos))
                        .strong(),
                );
                if ui.button("Next ▶").clicked() {
                    app.viewer.photo_index = (app.viewer.photo_index + 1) % total_photos;
                    app.viewer.fit_to_window = true;
                    app.viewer.zoom = 1.0;
                    app.viewer.pan = Vec2::ZERO;
                    app.request_viewer_photo(ctx);
                }

                ui.separator();

                // Zoom controls
                if ui.button("Fit").clicked() {
                    app.viewer.fit_to_window = true;
                    app.viewer.zoom = 1.0;
                    app.viewer.pan = Vec2::ZERO;
                }
                if ui.button("100%").clicked() {
                    app.viewer.fit_to_window = false;
                    app.viewer.zoom = 1.0;
                    app.viewer.pan = Vec2::ZERO;
                }
                if ui.small_button("−").clicked() {
                    app.viewer.fit_to_window = false;
                    app.viewer.zoom = (app.viewer.zoom / 1.25).clamp(0.1, 12.0);
                }
                let zoom_pct = if app.viewer.fit_to_window {
                    "Fit".to_string()
                } else {
                    format!("{:.0}%", app.viewer.zoom * 100.0)
                };
                ui.label(RichText::new(zoom_pct).size(12.0).color(pal.muted_text));
                if ui.small_button("+").clicked() {
                    app.viewer.fit_to_window = false;
                    app.viewer.zoom = (app.viewer.zoom * 1.25).clamp(0.1, 12.0);
                }

                ui.separator();

                // Slideshow controls
                let slide_btn = if app.viewer.slideshow_active {
                    RichText::new("⏸ Pause Slideshow")
                        .color(pal.accent)
                        .strong()
                } else {
                    RichText::new("▶ Slideshow")
                };
                if ui.button(slide_btn).clicked() {
                    app.viewer.slideshow_active = !app.viewer.slideshow_active;
                    app.viewer.slideshow_last_step = Instant::now();
                }
                egui::ComboBox::from_id_salt("slideshow_delay")
                    .width(62.0)
                    .selected_text(format!("{}s", app.viewer.slideshow_interval_secs as u32))
                    .show_ui(ui, |ui| {
                        for secs in [2.0f32, 3.0, 5.0, 10.0] {
                            ui.selectable_value(
                                &mut app.viewer.slideshow_interval_secs,
                                secs,
                                format!("{}s", secs as u32),
                            );
                        }
                    });

                // Right actions: Star, Edit, Export, EXIF Info Toggle
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .selectable_label(app.viewer.show_info_panel, "ⓘ Info")
                        .clicked()
                    {
                        app.viewer.show_info_panel = !app.viewer.show_info_panel;
                    }
                    if ui.button("Export").clicked() {
                        app.dialogs.export_targets = vec![current_photo.id];
                        app.dialogs.batch_export_open = true;
                    }
                    if ui
                        .button(
                            RichText::new("✎ Edit Photo")
                                .strong()
                                .color(pal.edited_green),
                        )
                        .clicked()
                    {
                        app.open_editor(current_photo.clone(), ctx);
                    }
                    let star_label = if current_photo.starred {
                        RichText::new("★ Starred").color(pal.star_gold).strong()
                    } else {
                        RichText::new("☆ Star")
                    };
                    if ui.button(star_label).clicked() {
                        app.set_starred(&[current_photo.id], !current_photo.starred);
                    }
                });
            });
        });

    // -------------------------------------------------------------------------
    // Bottom Filmstrip (Classic Picasa quick-scrub strip)
    // -------------------------------------------------------------------------
    TopBottomPanel::bottom("viewer_filmstrip")
        .exact_height(78.0)
        .show(ctx, |ui| {
            let mut jump_to: Option<usize> = None;
            let current_idx = app.viewer.photo_index;
            let start = current_idx.saturating_sub(24);
            let end = (current_idx + 25).min(app.photos.len());

            ScrollArea::horizontal()
                .id_salt("viewer_filmstrip_scroll")
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for idx in start..end {
                            let photo = &app.photos[idx];
                            let active = idx == current_idx;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(76.0, 58.0), Sense::click());
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(4), pal.tile_bg);

                            if let Some(tex) = app.thumbs.get_or_request(photo) {
                                let fitted =
                                    fit_rect_preserving_aspect(rect.shrink(2.0), tex.size_vec2());
                                ui.painter().image(
                                    tex.id(),
                                    fitted,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }

                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(4),
                                if active {
                                    Stroke::new(2.5_f32, pal.accent)
                                } else {
                                    Stroke::new(1.0_f32, pal.tile_border)
                                },
                                StrokeKind::Inside,
                            );

                            if resp.clicked() {
                                jump_to = Some(idx);
                            }
                        }
                    });
                });

            if let Some(idx) = jump_to {
                app.viewer.photo_index = idx;
                app.viewer.fit_to_window = true;
                app.viewer.zoom = 1.0;
                app.viewer.pan = Vec2::ZERO;
                app.request_viewer_photo(ctx);
            }
        });

    // -------------------------------------------------------------------------
    // Right EXIF & Histogram Inspector Panel
    // -------------------------------------------------------------------------
    if app.viewer.show_info_panel {
        SidePanel::right("viewer_exif_panel")
            .resizable(true)
            .default_width(275.0)
            .min_width(220.0)
            .max_width(380.0)
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(&current_photo.file_name).strong().size(14.5));
                    ui.label(
                        RichText::new(current_photo.folder.to_string_lossy())
                            .size(11.5)
                            .color(pal.muted_text),
                    );
                    ui.add_space(8.0);

                    // Live RGB Histogram
                    if let Some(ref hist) = app.viewer.histogram {
                        paint_rgb_histogram(ui, hist, pal.canvas_bg, pal.tile_border);
                        ui.add_space(10.0);
                    }

                    // File & Resolution Details
                    ui.label(
                        RichText::new("DETAILS")
                            .size(11.0)
                            .strong()
                            .color(pal.muted_text),
                    );
                    egui::Grid::new("exif_details_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            let mp = (current_photo.width as f64 * current_photo.height as f64)
                                / 1_000_000.0;
                            ui.label(RichText::new("Dimensions").color(pal.muted_text));
                            ui.label(format!(
                                "{} × {} ({:.1} MP)",
                                current_photo.width, current_photo.height, mp
                            ));
                            ui.end_row();

                            ui.label(RichText::new("File Size").color(pal.muted_text));
                            ui.label(current_photo.formatted_size());
                            ui.end_row();

                            let dt =
                                DateTime::from_timestamp(current_photo.effective_timestamp(), 0)
                                    .unwrap_or(DateTime::UNIX_EPOCH);
                            ui.label(RichText::new("Date").color(pal.muted_text));
                            ui.label(format!(
                                "{:04}-{:02}-{:02} {:02}:{:02}",
                                dt.year(),
                                dt.month(),
                                dt.day(),
                                dt.hour(),
                                dt.minute()
                            ));
                            ui.end_row();

                            if let Some(cam) = current_photo.exif.camera_display() {
                                ui.label(RichText::new("Camera").color(pal.muted_text));
                                ui.label(cam);
                                ui.end_row();
                            }
                            if let Some(ref lens) = current_photo.exif.lens_model {
                                ui.label(RichText::new("Lens").color(pal.muted_text));
                                ui.label(lens);
                                ui.end_row();
                            }
                            let exp = current_photo.exif.exposure_summary();
                            if !exp.is_empty() {
                                ui.label(RichText::new("Exposure").color(pal.muted_text));
                                ui.label(exp);
                                ui.end_row();
                            }
                        });

                    ui.add_space(10.0);
                    ui.separator();

                    // Editable Caption (saved to SQLite + FTS5)
                    ui.label(
                        RichText::new("CAPTION")
                            .size(11.0)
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
                    ui.separator();

                    // Interactive Tags
                    ui.label(
                        RichText::new("TAGS")
                            .size(11.0)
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
                                .desired_width(145.0),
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
                    if ui.button("Reveal in File Manager").clicked() {
                        app.reveal_in_file_manager(&current_photo.path);
                    }
                });
            });
    }

    // -------------------------------------------------------------------------
    // Main Zoomable / Pannable Image Canvas
    // -------------------------------------------------------------------------
    CentralPanel::default()
        .frame(egui::Frame::NONE.fill(pal.canvas_bg))
        .show(ctx, |ui| {
            let canvas = ui.available_rect_before_wrap();
            let resp = ui.allocate_rect(canvas, Sense::click_and_drag());

            // Show full-res decoded texture, falling back instantaneously to cached GPU thumbnail
            let tex_opt = if app.viewer.loaded_photo_id == Some(current_photo.id) {
                app.viewer.full_texture.clone()
            } else {
                app.thumbs.get_or_request(&current_photo)
            };

            if let Some(tex) = tex_opt {
                let img_size = tex.size_vec2();
                let fit_scale = ((canvas.width() - 24.0) / img_size.x.max(1.0))
                    .min((canvas.height() - 24.0) / img_size.y.max(1.0))
                    .min(1.0);

                // Smooth mouse-wheel zoom centered on canvas
                if resp.hovered() {
                    let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                    if scroll_y.abs() > 0.1 {
                        if app.viewer.fit_to_window {
                            app.viewer.fit_to_window = false;
                            app.viewer.zoom = fit_scale;
                        }
                        let factor = (1.0 + scroll_y * 0.0022).clamp(0.7, 1.45);
                        app.viewer.zoom = (app.viewer.zoom * factor).clamp(0.08, 12.0);
                    }
                }

                // Double-click toggles Fit vs 100% 1:1
                if resp.double_clicked() {
                    app.viewer.fit_to_window = !app.viewer.fit_to_window;
                    app.viewer.zoom = 1.0;
                    app.viewer.pan = Vec2::ZERO;
                }

                // Drag to pan when zoomed
                if resp.dragged() && !app.viewer.fit_to_window {
                    app.viewer.pan += resp.drag_delta();
                }

                let eff_scale = if app.viewer.fit_to_window {
                    fit_scale
                } else {
                    app.viewer.zoom
                };
                let draw_size = img_size * eff_scale;
                let center = canvas.center()
                    + if app.viewer.fit_to_window {
                        Vec2::ZERO
                    } else {
                        app.viewer.pan
                    };
                let draw_rect = Rect::from_center_size(center, draw_size);

                ui.painter().with_clip_rect(canvas).image(
                    tex.id(),
                    draw_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
            }
        });
}

/// Reusable custom-painted RGB + Luminance histogram widget used in Viewer & Editor.
pub fn paint_rgb_histogram(ui: &mut egui::Ui, hist: &RgbHistogram, bg: Color32, border: Color32) {
    let width = ui.available_width().max(180.0);
    let height = 74.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(6), bg);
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

        draw_bar(hist.r[i], Color32::from_rgba_unmultiplied(239, 68, 68, 100));
        draw_bar(hist.g[i], Color32::from_rgba_unmultiplied(34, 197, 94, 100));
        draw_bar(
            hist.b[i],
            Color32::from_rgba_unmultiplied(59, 130, 246, 110),
        );
        draw_bar(
            hist.luma[i],
            Color32::from_rgba_unmultiplied(220, 226, 236, 55),
        );
    }

    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
}
