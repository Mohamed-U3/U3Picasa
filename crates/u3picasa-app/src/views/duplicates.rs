//! Duplicate & Near-Duplicate Photo Finder (Exact BLAKE3 + Perceptual 64-bit dHash).
//!
//! Displays duplicate groups side-by-side with resolution and file size comparison,
//! one-click smart selection of lower-quality copies, and safe OS Recycle Bin / Trash removal.

use crate::app::{DuplicateScanMode, U3PicasaApp};
use crate::views::library::fit_rect_preserving_aspect;
use egui::{
    CentralPanel, Color32, Context, CornerRadius, Pos2, ProgressBar, Rect, RichText, ScrollArea,
    Sense, Slider, Stroke, StrokeKind, Vec2,
};
use u3picasa_core::model::{PhotoId, format_bytes};

/// Renders the Duplicate Finder workspace.
pub fn show_duplicates(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    CentralPanel::default()
        .frame(egui::Frame::NONE.fill(pal.canvas_bg).inner_margin(14.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Duplicate Photo Finder")
                        .size(20.0)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(12.0);

                let prev_mode = app.duplicates.mode;
                ui.selectable_value(
                    &mut app.duplicates.mode,
                    DuplicateScanMode::Exact,
                    "Exact (BLAKE3)",
                );
                ui.selectable_value(
                    &mut app.duplicates.mode,
                    DuplicateScanMode::Visual,
                    "Visual Similar (dHash)",
                );
                if app.duplicates.mode != prev_mode {
                    app.refresh_duplicate_groups();
                }

                if app.duplicates.mode == DuplicateScanMode::Visual {
                    let prev_thresh = app.duplicates.visual_threshold;
                    ui.add(
                        Slider::new(&mut app.duplicates.visual_threshold, 0..=14)
                            .text("Max Bit Diff"),
                    );
                    if app.duplicates.visual_threshold != prev_thresh {
                        app.refresh_duplicate_groups();
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if app.duplicates.hashing_active {
                        if let Some((done, total)) = app.duplicates.hash_progress {
                            let frac = if total > 0 {
                                done as f32 / total as f32
                            } else {
                                0.0
                            };
                            ui.add(
                                ProgressBar::new(frac)
                                    .desired_width(180.0)
                                    .text(format!("Hashing {done}/{total}")),
                            );
                        } else {
                            ui.spinner();
                        }
                    } else if ui
                        .button(
                            RichText::new("Scan & Fingerprint Library")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .clicked()
                    {
                        app.start_duplicate_scan(ctx);
                    }
                });
            });

            ui.add_space(8.0);

            // Summary & Bulk Actions bar
            let total_reclaimable: u64 = app
                .duplicates
                .groups
                .iter()
                .map(|g| g.reclaimable_bytes())
                .sum();

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} duplicate group(s)  •  Up to {} reclaimable",
                        app.duplicates.groups.len(),
                        format_bytes(total_reclaimable)
                    ))
                    .color(pal.muted_text),
                );

                if !app.duplicates.groups.is_empty() {
                    ui.separator();
                    if ui.button("Auto-Select Lower Quality Copies").clicked() {
                        app.duplicates.selected_for_trash.clear();
                        for g in &app.duplicates.groups {
                            // Photos are pre-sorted highest resolution & largest first -> keep index 0
                            for dup in g.photos.iter().skip(1) {
                                app.duplicates.selected_for_trash.insert(dup.id);
                            }
                        }
                    }

                    let trash_cnt = app.duplicates.selected_for_trash.len();
                    if ui
                        .add_enabled(
                            trash_cnt > 0,
                            egui::Button::new(
                                RichText::new(format!("Move {trash_cnt} Selected to Recycle Bin"))
                                    .color(if trash_cnt > 0 {
                                        Color32::WHITE
                                    } else {
                                        pal.muted_text
                                    }),
                            )
                            .fill(if trash_cnt > 0 {
                                pal.danger
                            } else {
                                pal.tile_bg
                            }),
                        )
                        .clicked()
                    {
                        trash_selected_duplicates(app);
                    }
                }
            });

            ui.add_space(8.0);
            ui.separator();

            if app.duplicates.groups.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(70.0);
                        ui.label(
                            RichText::new("No duplicates found for this mode")
                                .size(17.0)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Click 'Scan & Fingerprint Library' to compute fast parallel BLAKE3 + dHash signatures.",
                            )
                            .color(pal.muted_text),
                        );
                    });
                });
                return;
            }

            let groups_clone = app.duplicates.groups.clone();
            let mut reveal_path = None;

            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for group in &groups_clone {
                        egui::Frame::NONE
                            .fill(pal.panel_bg)
                            .corner_radius(CornerRadius::same(8))
                            .stroke(Stroke::new(1.0_f32, pal.tile_border))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Group #{}  ({} copies  •  {} reclaimable)",
                                            group.group_id,
                                            group.photos.len(),
                                            format_bytes(group.reclaimable_bytes())
                                        ))
                                        .strong(),
                                    );
                                });
                                ui.add_space(6.0);

                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                    for (idx, photo) in group.photos.iter().enumerate() {
                                        let is_marked =
                                            app.duplicates.selected_for_trash.contains(&photo.id);
                                        egui::Frame::NONE
                                            .fill(pal.tile_bg)
                                            .corner_radius(CornerRadius::same(6))
                                            .stroke(Stroke::new(
                                                if is_marked { 2.0_f32 } else { 1.0_f32 },
                                                if is_marked {
                                                    pal.danger
                                                } else if idx == 0 {
                                                    pal.edited_green
                                                } else {
                                                    pal.tile_border
                                                },
                                            ))
                                            .inner_margin(8.0)
                                            .show(ui, |ui| {
                                                ui.set_width(210.0);
                                                let (rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(194.0, 130.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    rect,
                                                    CornerRadius::same(4),
                                                    pal.canvas_bg,
                                                );
                                                if let Some(tex) = app.thumbs.get_or_request(photo)
                                                {
                                                    let fitted = fit_rect_preserving_aspect(
                                                        rect.shrink(2.0),
                                                        tex.size_vec2(),
                                                    );
                                                    ui.painter().image(
                                                        tex.id(),
                                                        fitted,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1.0, 1.0),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                }
                                                ui.painter().rect_stroke(
                                                    rect,
                                                    CornerRadius::same(4),
                                                    Stroke::new(1.0_f32, pal.tile_border),
                                                    StrokeKind::Inside,
                                                );

                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    let mut checked = is_marked;
                                                    if ui.checkbox(&mut checked, "").changed() {
                                                        if checked {
                                                            app.duplicates
                                                                .selected_for_trash
                                                                .insert(photo.id);
                                                        } else {
                                                            app.duplicates
                                                                .selected_for_trash
                                                                .remove(&photo.id);
                                                        }
                                                    }
                                                    if idx == 0 {
                                                        ui.label(
                                                            RichText::new("KEEP (BEST)")
                                                                .size(10.5)
                                                                .strong()
                                                                .color(pal.edited_green),
                                                        );
                                                    } else {
                                                        ui.label(
                                                            RichText::new("DUPLICATE")
                                                                .size(10.5)
                                                                .color(pal.muted_text),
                                                        );
                                                    }
                                                });

                                                ui.label(
                                                    RichText::new(&photo.file_name)
                                                        .strong()
                                                        .size(12.0),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}×{}  •  {}",
                                                        photo.width,
                                                        photo.height,
                                                        photo.formatted_size()
                                                    ))
                                                    .size(11.0)
                                                    .color(pal.muted_text),
                                                );
                                                if ui
                                                    .small_button("Reveal Folder")
                                                    .on_hover_text(photo.path.to_string_lossy())
                                                    .clicked()
                                                {
                                                    reveal_path = Some(photo.path.clone());
                                                }
                                            });
                                    }
                                });
                            });
                        ui.add_space(8.0);
                    }
                });

            if let Some(p) = reveal_path {
                app.reveal_in_file_manager(&p);
            }
        });
}

fn trash_selected_duplicates(app: &mut U3PicasaApp) {
    let target_ids: Vec<PhotoId> = app.duplicates.selected_for_trash.iter().copied().collect();
    let mut trashed_ids = Vec::new();
    let mut failures = 0usize;

    for pid in target_ids {
        if let Ok(Some(photo)) = app.db.get_photo(pid) {
            match trash::delete(&photo.path) {
                Ok(()) => trashed_ids.push(pid),
                Err(_) => failures += 1,
            }
        }
    }

    if !trashed_ids.is_empty() {
        let _ = app.db.delete_photos_by_ids(&trashed_ids);
        app.reload_metadata();
        app.reload_photos();
        app.refresh_duplicate_groups();
    }

    if failures == 0 {
        app.toast(format!(
            "Moved {} duplicate(s) safely to OS Recycle Bin / Trash",
            trashed_ids.len()
        ));
    } else {
        app.toast(format!(
            "Moved {} duplicate(s) to Trash ({failures} could not be removed)",
            trashed_ids.len()
        ));
    }
}
