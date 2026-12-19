//! Non-Destructive Photo Editor inspired by Google Picasa 3.
//!
//! Features Picasa's iconic 3-tab workflow (**Basic Fixes**, **Tuning**, **Effects**),
//! one-click **"I'm Feeling Lucky"** auto-enhance, instant Before/After toggle,
//! full Undo/Redo stack, live RGB histogram, and non-destructive SQLite persistence
//! (original files on disk are **never** overwritten).

use crate::app::{AppMode, EditorTab, U3PicasaApp};
use crate::views::library::fit_rect_preserving_aspect;
use crate::views::viewer::paint_rgb_histogram;
use egui::{
    Align, CentralPanel, Color32, Context, Layout, Pos2, Rect, RichText, ScrollArea, SidePanel,
    Slider, Stroke, TopBottomPanel, Vec2,
};
use u3picasa_core::edit::{ColorEffect, CropRect};

/// Renders the Non-Destructive Photo Editor workspace.
pub fn show_editor(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    // -------------------------------------------------------------------------
    // Top Editor Action Bar
    // -------------------------------------------------------------------------
    TopBottomPanel::top("editor_top_bar")
        .exact_height(40.0)
        .show(ctx, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.button("← Done (Library)").clicked() {
                    app.mode = AppMode::Library;
                    app.reload_photos();
                }

                ui.separator();

                if let Some(ref rec) = app.editor.photo_record {
                    ui.label(RichText::new(&rec.file_name).strong());
                    ui.label(
                        RichText::new("• Non-destructive (original untouched)")
                            .size(11.5)
                            .color(pal.muted_text),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(pid) = app.editor.photo_id {
                        if ui
                            .button(RichText::new("Export Edited...").strong())
                            .clicked()
                        {
                            app.dialogs.export_targets = vec![pid];
                            app.dialogs.batch_export_open = true;
                        }
                    }

                    if ui
                        .add_enabled(
                            !app.editor.params.is_identity(),
                            egui::Button::new("Reset All"),
                        )
                        .clicked()
                    {
                        app.editor.params.reset();
                        app.commit_editor_params(ctx);
                        app.toast("Reset all edits to original");
                    }

                    if ui
                        .add_enabled(app.editor.history.can_redo(), egui::Button::new("↪ Redo"))
                        .clicked()
                    {
                        if let Some(next) = app.editor.history.redo() {
                            app.editor.params = next;
                            if let Some(pid) = app.editor.photo_id {
                                let _ = app.db.save_edit_params(pid, &app.editor.params);
                                app.thumbs.invalidate_photo(pid);
                            }
                            app.schedule_editor_render(ctx);
                        }
                    }

                    if ui
                        .add_enabled(app.editor.history.can_undo(), egui::Button::new("↩ Undo"))
                        .clicked()
                    {
                        if let Some(prev) = app.editor.history.undo() {
                            app.editor.params = prev;
                            if let Some(pid) = app.editor.photo_id {
                                let _ = app.db.save_edit_params(pid, &app.editor.params);
                                app.thumbs.invalidate_photo(pid);
                            }
                            app.schedule_editor_render(ctx);
                        }
                    }

                    ui.toggle_value(&mut app.editor.show_before, "Compare Original");
                });
            });
        });

    // -------------------------------------------------------------------------
    // Left Picasa-Style 3-Tab Editing Controls
    // -------------------------------------------------------------------------
    SidePanel::left("editor_controls_panel")
        .resizable(true)
        .default_width(300.0)
        .min_width(250.0)
        .max_width(390.0)
        .show(ctx, |ui| {
            ui.add_space(4.0);

            // Classic Picasa 3 tabs
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.editor.tab, EditorTab::BasicFixes, "Basic Fixes");
                ui.selectable_value(&mut app.editor.tab, EditorTab::Tuning, "Tuning");
                ui.selectable_value(&mut app.editor.tab, EditorTab::Effects, "Effects");
            });
            ui.separator();

            let mut live_changed = false;
            let mut committed = false;

            ScrollArea::vertical().show(ui, |ui| {
                // Live RGB Histogram at top of editor panel
                if let Some(ref hist) = app.editor.histogram {
                    paint_rgb_histogram(ui, hist, pal.canvas_bg, pal.tile_border);
                    ui.add_space(10.0);
                }

                match app.editor.tab {
                    EditorTab::BasicFixes => {
                        // Iconic Picasa "I'm Feeling Lucky" button
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width(), 34.0),
                                egui::Button::new(
                                    RichText::new("✦ I'm Feeling Lucky (Auto Enhance)")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.accent),
                            )
                            .clicked()
                        {
                            app.run_auto_enhance(ctx);
                        }

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("ORIENTATION & STRAIGHTEN")
                                .size(11.0)
                                .strong()
                                .color(pal.muted_text),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("⟲ 90° CCW").clicked() {
                                app.editor.params.rotate_ccw();
                                committed = true;
                            }
                            if ui.button("⟳ 90° CW").clicked() {
                                app.editor.params.rotate_cw();
                                committed = true;
                            }
                            if ui.button("⇄ Flip H").clicked() {
                                app.editor.params.flip_horizontal =
                                    !app.editor.params.flip_horizontal;
                                committed = true;
                            }
                            if ui.button("⇅ Flip V").clicked() {
                                app.editor.params.flip_vertical = !app.editor.params.flip_vertical;
                                committed = true;
                            }
                        });

                        ui.add_space(6.0);
                        let (ch, rel) = edit_slider(
                            ui,
                            "Straighten (°)",
                            &mut app.editor.params.straighten_deg,
                            -15.0..=15.0,
                            0.0,
                        );
                        live_changed |= ch;
                        committed |= rel;

                        ui.add_space(12.0);
                        ui.separator();
                        ui.label(
                            RichText::new("CROP PRESETS")
                                .size(11.0)
                                .strong()
                                .color(pal.muted_text),
                        );

                        let base_aspect = app
                            .editor
                            .proxy_rgb
                            .as_ref()
                            .map(|img| {
                                let (w, h) = img.dimensions();
                                if app.editor.params.rotation_quarters % 2 == 1 {
                                    h as f32 / w.max(1) as f32
                                } else {
                                    w as f32 / h.max(1) as f32
                                }
                            })
                            .unwrap_or(1.5);

                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Original").clicked() {
                                app.editor.params.crop = None;
                                committed = true;
                            }
                            for (label, ratio) in [
                                ("1:1 Square", 1.0f32),
                                ("4:3", 4.0 / 3.0),
                                ("3:2", 3.0 / 2.0),
                                ("16:9", 16.0 / 9.0),
                                ("9:16", 9.0 / 16.0),
                            ] {
                                if ui.button(label).clicked() {
                                    app.editor.params.crop =
                                        Some(CropRect::centered_aspect(base_aspect, ratio));
                                    committed = true;
                                }
                            }
                        });

                        ui.add_space(6.0);
                        let mut crop = app.editor.params.crop.unwrap_or(CropRect::FULL);
                        let mut crop_edited = false;
                        let mut crop_committed = false;

                        for (lbl, val, range) in [
                            ("Left (X)", &mut crop.x, 0.0..=0.8f32),
                            ("Top (Y)", &mut crop.y, 0.0..=0.8f32),
                            ("Width", &mut crop.w, 0.1..=1.0f32),
                            ("Height", &mut crop.h, 0.1..=1.0f32),
                        ] {
                            let r = ui.add(Slider::new(val, range).text(lbl));
                            if r.changed() {
                                crop_edited = true;
                            }
                            if r.drag_stopped() {
                                crop_committed = true;
                            }
                        }

                        if crop_edited || crop_committed {
                            let clamped = CropRect::clamped(crop.x, crop.y, crop.w, crop.h);
                            app.editor.params.crop = if clamped.is_full() {
                                None
                            } else {
                                Some(clamped)
                            };
                            live_changed |= crop_edited;
                            committed |= crop_committed;
                        }
                    }

                    EditorTab::Tuning => {
                        ui.label(
                            RichText::new("LIGHT & TONE  (double-click slider to reset)")
                                .size(11.0)
                                .strong()
                                .color(pal.muted_text),
                        );
                        ui.add_space(4.0);

                        let sliders: [(&str, f32, std::ops::RangeInclusive<f32>, usize); 9] = [
                            ("Exposure", 0.0, -2.0..=2.0, 0),
                            ("Contrast", 0.0, -1.0..=1.0, 1),
                            ("Fill Light (Shadows)", 0.0, -1.0..=1.0, 2),
                            ("Highlights", 0.0, -1.0..=1.0, 3),
                            ("Saturation", 0.0, -1.0..=1.0, 4),
                            ("Temperature", 0.0, -1.0..=1.0, 5),
                            ("Tint", 0.0, -1.0..=1.0, 6),
                            ("Sharpen", 0.0, 0.0..=1.0, 7),
                            ("Vignette", 0.0, 0.0..=1.0, 8),
                        ];

                        for (label, default_val, range, idx) in sliders {
                            let field = match idx {
                                0 => &mut app.editor.params.exposure,
                                1 => &mut app.editor.params.contrast,
                                2 => &mut app.editor.params.shadows,
                                3 => &mut app.editor.params.highlights,
                                4 => &mut app.editor.params.saturation,
                                5 => &mut app.editor.params.temperature,
                                6 => &mut app.editor.params.tint,
                                7 => &mut app.editor.params.sharpen,
                                _ => &mut app.editor.params.vignette,
                            };
                            let (ch, rel) = edit_slider(ui, label, field, range, default_val);
                            live_changed |= ch;
                            committed |= rel;
                        }
                    }

                    EditorTab::Effects => {
                        ui.label(
                            RichText::new("CLASSIC PICASA COLOR EFFECTS")
                                .size(11.0)
                                .strong()
                                .color(pal.muted_text),
                        );
                        ui.add_space(6.0);

                        for &effect in ColorEffect::ALL {
                            let active = app.editor.params.effect == effect;
                            let btn = egui::Button::new(RichText::new(effect.label()).strong())
                                .fill(if active { pal.accent_soft } else { pal.tile_bg })
                                .stroke(Stroke::new(
                                    if active { 1.8_f32 } else { 1.0_f32 },
                                    if active { pal.accent } else { pal.tile_border },
                                ));

                            if ui
                                .add_sized(Vec2::new(ui.available_width(), 32.0), btn)
                                .clicked()
                            {
                                app.editor.params.effect = effect;
                                committed = true;
                            }
                            ui.add_space(3.0);
                        }
                    }
                }
            });

            if committed {
                app.commit_editor_params(ctx);
            } else if live_changed {
                app.schedule_editor_render(ctx);
            }
        });

    // -------------------------------------------------------------------------
    // Main Live Editor Preview Canvas
    // -------------------------------------------------------------------------
    CentralPanel::default()
        .frame(egui::Frame::NONE.fill(pal.canvas_bg).inner_margin(12.0))
        .show(ctx, |ui| {
            if app.editor.is_loading {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.label("Loading high-resolution proxy...");
                    });
                });
                return;
            }

            if let Some(ref err) = app.editor.load_error {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Could not open image for editing")
                                .size(18.0)
                                .strong()
                                .color(pal.danger),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).color(pal.muted_text));
                    });
                });
                return;
            }

            let canvas = ui.available_rect_before_wrap();
            let tex_opt = if app.editor.show_before {
                app.editor.original_texture.as_ref()
            } else {
                app.editor
                    .preview_texture
                    .as_ref()
                    .or(app.editor.original_texture.as_ref())
            };

            if let Some(tex) = tex_opt {
                let fitted = fit_rect_preserving_aspect(canvas.shrink(8.0), tex.size_vec2());
                ui.painter().image(
                    tex.id(),
                    fitted,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );

                // Subtle rule-of-thirds overlay when straightening or cropping on Basic Fixes tab
                if app.editor.tab == EditorTab::BasicFixes
                    && app.editor.show_crop_guides
                    && !app.editor.show_before
                    && (app.editor.params.straighten_deg.abs() > 0.05
                        || app.editor.params.crop.is_some())
                {
                    let guide_stroke =
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 110));
                    for frac in [1.0 / 3.0, 2.0 / 3.0] {
                        let x = fitted.min.x + fitted.width() * frac;
                        let y = fitted.min.y + fitted.height() * frac;
                        ui.painter().line_segment(
                            [Pos2::new(x, fitted.min.y), Pos2::new(x, fitted.max.y)],
                            guide_stroke,
                        );
                        ui.painter().line_segment(
                            [Pos2::new(fitted.min.x, y), Pos2::new(fitted.max.x, y)],
                            guide_stroke,
                        );
                    }
                }

                // Floating badge when comparing original
                if app.editor.show_before {
                    let badge = Rect::from_min_size(
                        canvas.min + Vec2::new(10.0, 10.0),
                        Vec2::new(138.0, 26.0),
                    );
                    ui.painter().rect_filled(
                        badge,
                        egui::CornerRadius::same(6),
                        Color32::from_rgba_unmultiplied(15, 23, 42, 215),
                    );
                    ui.painter().text(
                        badge.center(),
                        egui::Align2::CENTER_CENTER,
                        "ORIGINAL (BEFORE)",
                        egui::FontId::proportional(12.0),
                        pal.star_gold,
                    );
                }
            }
        });
}

fn edit_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_val: f32,
) -> (bool, bool) {
    let mut changed = false;
    let mut committed = false;

    ui.horizontal(|ui| {
        let lbl_resp = ui
            .label(label)
            .on_hover_text("Double-click to reset to default");
        if lbl_resp.double_clicked() && (*value - default_val).abs() > 1e-4 {
            *value = default_val;
            changed = true;
            committed = true;
        }
    });

    let resp = ui.add(
        Slider::new(value, range)
            .fixed_decimals(2)
            .trailing_fill(true),
    );
    if resp.double_clicked() && (*value - default_val).abs() > 1e-4 {
        *value = default_val;
        changed = true;
        committed = true;
    } else {
        changed |= resp.changed();
        committed |= resp.drag_stopped();
    }

    ui.add_space(4.0);
    (changed, committed)
}
