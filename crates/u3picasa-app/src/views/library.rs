//! Ultra-fast viewport-virtualized Photo Library Grid and Picasa-style Selection Tray.
//!
//! ## Virtualization Strategy
//!
//! Instead of submitting egui widgets for every photo in a library (which stalls above ~2,000 items),
//! this module flattens the current view into a compact list of [`VirtualRow`] descriptors with
//! prefix-sum Y offsets and uses `ScrollArea::show_viewport` + binary search (`partition_point`)
//! to render **only the rows intersecting the visible viewport** (plus a 1-row prefetch margin).
//! Frame cost stays O(visible_tiles) even for 100,000+ photos.

use crate::app::U3PicasaApp;
use crate::icons::{Icon, paint_icon, paint_soft_shadow};
use chrono::{DateTime, Datelike};
use egui::{
    Align2, CentralPanel, Color32, Context, CornerRadius, FontId, Pos2, ProgressBar, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TopBottomPanel, Vec2,
};
use std::collections::HashMap;
use std::path::PathBuf;
use u3picasa_core::model::{LibraryLayoutMode, PhotoId, PhotoRecord};
use u3picasa_index::scanner::ScanProgress;

enum VirtualRow {
    FolderHeader {
        folder: PathBuf,
        title: String,
        subtitle: String,
        count: usize,
        photo_indices: Vec<usize>,
        collapsed: bool,
    },
    PhotoRow {
        indices: Vec<usize>,
    },
}

/// Renders the main virtualized photo grid canvas.
pub fn show_library_grid(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    CentralPanel::default()
        .frame(egui::Frame::NONE.fill(pal.canvas_bg).inner_margin(8.0))
        .show(ctx, |ui| {
            // Empty onboarding state
            if app.watched_folders.is_empty() && app.photos.is_empty() {
                show_welcome_empty_state(app, ui, ctx);
                return;
            }

            if app.photos.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.label(
                            RichText::new("No matching photos")
                                .size(20.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(6.0);
                        if app.scan_active {
                            ui.label(
                                RichText::new("Indexing your folders at full speed...")
                                    .color(pal.muted_text),
                            );
                        } else {
                            ui.label(
                                RichText::new("Try clearing your search query or active filters.")
                                    .color(pal.muted_text),
                            );
                        }
                    });
                });
                return;
            }

            let avail_w = (ui.available_width() - 14.0).max(200.0);
            let gap = 10.0f32;
            let cell_w = app.thumb_size.clamp(105.0, 300.0);
            let show_footer = cell_w >= 135.0;
            let footer_h = if show_footer { 24.0 } else { 0.0 };
            let cell_h = cell_w * 0.80 + footer_h;
            let cols = (((avail_w + gap) / (cell_w + gap)).floor() as usize).max(1);
            let actual_cell_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
            let header_h = 36.0f32;

            // Build virtual row index in O(N) microseconds
            let rows = build_virtual_rows(app, cols);
            let mut row_tops = Vec::with_capacity(rows.len() + 1);
            let mut cursor_y = 0.0f32;
            for row in &rows {
                row_tops.push(cursor_y);
                match row {
                    VirtualRow::FolderHeader { .. } => cursor_y += header_h + 6.0,
                    VirtualRow::PhotoRow { .. } => cursor_y += cell_h + gap,
                }
            }
            let total_height = cursor_y.max(1.0);
            row_tops.push(total_height);

            // Actions collected during viewport draw to avoid borrow conflicts
            let mut open_viewer_idx: Option<usize> = None;
            let mut open_editor_photo: Option<PhotoRecord> = None;
            let mut toggle_collapse_folder: Option<PathBuf> = None;
            let mut select_folder_indices: Option<Vec<usize>> = None;
            let mut toggle_star_id: Option<(PhotoId, bool)> = None;
            let mut click_select: Option<(usize, bool, bool)> = None;
            let mut reveal_path: Option<PathBuf> = None;
            let mut add_to_album_req: Option<(i64, Vec<PhotoId>)> = None;
            let mut open_tag_modal_ids: Option<Vec<PhotoId>> = None;
            let mut open_export_modal_ids: Option<Vec<PhotoId>> = None;
            let mut open_rename_modal = false;

            let albums_snapshot = app.albums.clone();

            ScrollArea::vertical()
                .id_salt("library_virtual_scroll")
                .auto_shrink([false, false])
                .show_viewport(ui, |ui, viewport| {
                    let (canvas_rect, _) =
                        ui.allocate_exact_size(Vec2::new(avail_w, total_height), Sense::hover());

                    let vis_min = (viewport.min.y - (cell_h + gap) * 1.5).max(0.0);
                    let vis_max = viewport.max.y + (cell_h + gap) * 1.5;

                    let first_row = row_tops.partition_point(|&y| y < vis_min).saturating_sub(1);
                    let last_row = row_tops.partition_point(|&y| y <= vis_max).min(rows.len());

                    let painter = ui.painter().clone();

                    for row_idx in first_row..last_row {
                        let y = canvas_rect.min.y + row_tops[row_idx];
                        match &rows[row_idx] {
                            VirtualRow::FolderHeader {
                                folder,
                                title,
                                subtitle,
                                count,
                                photo_indices,
                                collapsed,
                            } => {
                                let header_rect = Rect::from_min_size(
                                    Pos2::new(canvas_rect.min.x, y),
                                    Vec2::new(avail_w, header_h),
                                );
                                painter.rect_filled(
                                    header_rect,
                                    CornerRadius::same(6),
                                    pal.header_bg,
                                );

                                let resp = ui.interact(
                                    header_rect,
                                    ui.id().with(("folder_hdr", row_idx)),
                                    Sense::click(),
                                );
                                if resp.clicked() {
                                    toggle_collapse_folder = Some(folder.clone());
                                }

                                let arrow = if *collapsed { "▸" } else { "▾" };
                                painter.text(
                                    Pos2::new(header_rect.min.x + 12.0, header_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("{arrow}  {title}"),
                                    FontId::proportional(14.5),
                                    pal.text,
                                );

                                let meta_str = format!("{count} photos   •   {subtitle}");
                                painter.text(
                                    Pos2::new(header_rect.max.x - 108.0, header_rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    meta_str,
                                    FontId::proportional(11.5),
                                    pal.muted_text,
                                );

                                // Quick "Select All" button on folder header
                                let sel_rect = Rect::from_min_size(
                                    Pos2::new(header_rect.max.x - 94.0, header_rect.min.y + 6.0),
                                    Vec2::new(84.0, header_h - 12.0),
                                );
                                let sel_resp = ui.interact(
                                    sel_rect,
                                    ui.id().with(("folder_sel", row_idx)),
                                    Sense::click(),
                                );
                                painter.rect_filled(
                                    sel_rect,
                                    CornerRadius::same(4),
                                    if sel_resp.hovered() {
                                        pal.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    },
                                );
                                painter.text(
                                    sel_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "Select All",
                                    FontId::proportional(11.5),
                                    pal.accent,
                                );
                                if sel_resp.clicked() {
                                    select_folder_indices = Some(photo_indices.clone());
                                }
                            }
                            VirtualRow::PhotoRow { indices } => {
                                for (col, &photo_idx) in indices.iter().enumerate() {
                                    let photo = &app.photos[photo_idx];
                                    let x = canvas_rect.min.x + col as f32 * (actual_cell_w + gap);
                                    let tile_rect = Rect::from_min_size(
                                        Pos2::new(x, y),
                                        Vec2::new(actual_cell_w, cell_h),
                                    );
                                    let is_selected = app.selected_ids.contains(&photo.id);

                                    let tile_resp = ui.interact(
                                        tile_rect,
                                        ui.id().with(("tile", photo.id)),
                                        Sense::click(),
                                    );

                                    // Tile background with soft elevation shadow on hover/selection
                                    if is_selected || tile_resp.hovered() {
                                        paint_soft_shadow(&painter, tile_rect, 9, 8.0, 36);
                                    }
                                    painter.rect_filled(
                                        tile_rect,
                                        CornerRadius::same(9),
                                        pal.tile_bg,
                                    );

                                    // Image area inside tile
                                    let img_rect = Rect::from_min_max(
                                        tile_rect.min + Vec2::new(4.0, 4.0),
                                        Pos2::new(
                                            tile_rect.max.x - 4.0,
                                            tile_rect.max.y - footer_h - 4.0,
                                        ),
                                    );

                                    if let Some(tex) = app.thumbs.get_or_request(photo) {
                                        let fitted =
                                            fit_rect_preserving_aspect(img_rect, tex.size_vec2());
                                        painter.image(
                                            tex.id(),
                                            fitted,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        painter.rect_filled(
                                            img_rect,
                                            CornerRadius::same(4),
                                            pal.header_bg,
                                        );
                                        if app.thumbs.is_failed(photo.id) {
                                            painter.text(
                                                img_rect.center(),
                                                Align2::CENTER_CENTER,
                                                "Unreadable",
                                                FontId::proportional(11.0),
                                                pal.muted_text,
                                            );
                                        }
                                    }

                                    // Footer filename + subtle dimensions
                                    if show_footer {
                                        let label_pos = Pos2::new(
                                            tile_rect.min.x + 8.0,
                                            tile_rect.max.y - footer_h * 0.5,
                                        );
                                        let short_name = truncate_label(
                                            &photo.file_name,
                                            ((actual_cell_w / 7.5) as usize).max(10),
                                        );
                                        painter.text(
                                            label_pos,
                                            Align2::LEFT_CENTER,
                                            short_name,
                                            FontId::proportional(11.5),
                                            if is_selected {
                                                pal.text
                                            } else {
                                                pal.muted_text
                                            },
                                        );
                                    }

                                    // GIF / Edited badges (top-left)
                                    let is_gif = photo
                                        .path
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
                                    let mut badge_x = tile_rect.min.x + 8.0;
                                    if is_gif {
                                        let gif_badge = Rect::from_min_size(
                                            Pos2::new(badge_x, tile_rect.min.y + 8.0),
                                            Vec2::new(32.0, 19.0),
                                        );
                                        painter.rect_filled(
                                            gif_badge,
                                            CornerRadius::same(6),
                                            Color32::from_rgba_unmultiplied(15, 23, 42, 210),
                                        );
                                        painter.text(
                                            gif_badge.center(),
                                            Align2::CENTER_CENTER,
                                            "GIF",
                                            FontId::proportional(10.5),
                                            pal.accent,
                                        );
                                        badge_x += 36.0;
                                    }
                                    if photo.has_edits {
                                        let badge = Rect::from_min_size(
                                            Pos2::new(badge_x, tile_rect.min.y + 8.0),
                                            Vec2::new(22.0, 19.0),
                                        );
                                        painter.rect_filled(
                                            badge,
                                            CornerRadius::same(6),
                                            Color32::from_rgba_unmultiplied(15, 23, 42, 210),
                                        );
                                        paint_icon(
                                            &painter,
                                            Icon::Edit,
                                            badge.center(),
                                            11.0,
                                            pal.edited_green,
                                        );
                                    }

                                    // Interactive Vector Star button (top-right)
                                    let star_rect = Rect::from_min_size(
                                        Pos2::new(tile_rect.max.x - 30.0, tile_rect.min.y + 7.0),
                                        Vec2::new(23.0, 23.0),
                                    );
                                    let star_resp = ui.interact(
                                        star_rect,
                                        ui.id().with(("star", photo.id)),
                                        Sense::click(),
                                    );
                                    if photo.starred || tile_resp.hovered() || star_resp.hovered() {
                                        painter.rect_filled(
                                            star_rect,
                                            CornerRadius::same(12),
                                            Color32::from_rgba_unmultiplied(15, 23, 42, 195),
                                        );
                                        paint_icon(
                                            &painter,
                                            if photo.starred {
                                                Icon::StarFilled
                                            } else {
                                                Icon::StarOutline
                                            },
                                            star_rect.center(),
                                            13.0,
                                            if photo.starred {
                                                pal.star_gold
                                            } else {
                                                Color32::from_rgb(215, 222, 234)
                                            },
                                        );
                                    }
                                    if star_resp.clicked() {
                                        toggle_star_id = Some((photo.id, !photo.starred));
                                    }

                                    // Selection or hover outline
                                    let border_stroke = if is_selected {
                                        Stroke::new(2.5_f32, pal.accent)
                                    } else if tile_resp.hovered() {
                                        Stroke::new(1.5_f32, pal.accent.linear_multiply(0.8))
                                    } else {
                                        Stroke::new(1.0_f32, pal.tile_border)
                                    };
                                    painter.rect_stroke(
                                        tile_rect,
                                        CornerRadius::same(9),
                                        border_stroke,
                                        StrokeKind::Inside,
                                    );

                                    // Click & Double-Click behavior
                                    if tile_resp.double_clicked() {
                                        open_viewer_idx = Some(photo_idx);
                                    } else if tile_resp.clicked() && !star_resp.clicked() {
                                        let mods = ctx.input(|i| i.modifiers);
                                        click_select = Some((
                                            photo_idx,
                                            mods.command || mods.ctrl,
                                            mods.shift,
                                        ));
                                    }

                                    // Rich right-click context menu
                                    let target_ids: Vec<PhotoId> = if is_selected {
                                        app.selected_ids.iter().copied().collect()
                                    } else {
                                        vec![photo.id]
                                    };
                                    let photo_clone = photo.clone();
                                    tile_resp.context_menu(|ui| {
                                        if ui.button("Open in Photo Viewer").clicked() {
                                            open_viewer_idx = Some(photo_idx);
                                            ui.close_menu();
                                        }
                                        if ui.button("Edit Non-Destructively...").clicked() {
                                            open_editor_photo = Some(photo_clone.clone());
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        let star_txt = if photo_clone.starred {
                                            "Remove Star"
                                        } else {
                                            "★ Star Photo"
                                        };
                                        if ui.button(star_txt).clicked() {
                                            toggle_star_id =
                                                Some((photo_clone.id, !photo_clone.starred));
                                            ui.close_menu();
                                        }
                                        if !albums_snapshot.is_empty() {
                                            ui.menu_button("Add to Album", |ui| {
                                                for alb in &albums_snapshot {
                                                    if ui.button(&alb.name).clicked() {
                                                        add_to_album_req =
                                                            Some((alb.id, target_ids.clone()));
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                        }
                                        if ui.button("Add Tag...").clicked() {
                                            open_tag_modal_ids = Some(target_ids.clone());
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("Export...").clicked() {
                                            open_export_modal_ids = Some(target_ids.clone());
                                            ui.close_menu();
                                        }
                                        if ui.button("Batch Rename Selected...").clicked() {
                                            if !is_selected {
                                                click_select = Some((photo_idx, false, false));
                                            }
                                            open_rename_modal = true;
                                            ui.close_menu();
                                        }
                                        if ui.button("Reveal in File Manager").clicked() {
                                            reveal_path = Some(photo_clone.path.clone());
                                            ui.close_menu();
                                        }
                                    });
                                }
                            }
                        }
                    }
                });

            // Apply deferred user actions cleanly
            if let Some(folder) = toggle_collapse_folder {
                if !app.collapsed_folders.remove(&folder) {
                    app.collapsed_folders.insert(folder);
                }
            }
            if let Some(indices) = select_folder_indices {
                for idx in indices {
                    if let Some(p) = app.photos.get(idx) {
                        app.selected_ids.insert(p.id);
                    }
                }
            }
            if let Some((pid, starred)) = toggle_star_id {
                app.set_starred(&[pid], starred);
            }
            if let Some((idx, ctrl, shift)) = click_select {
                if let Some(photo) = app.photos.get(idx) {
                    if shift {
                        if let Some(anchor) = app.last_selected_index {
                            let (lo, hi) = if anchor <= idx {
                                (anchor, idx)
                            } else {
                                (idx, anchor)
                            };
                            for i in lo..=hi {
                                if let Some(p) = app.photos.get(i) {
                                    app.selected_ids.insert(p.id);
                                }
                            }
                        } else {
                            app.selected_ids.insert(photo.id);
                        }
                    } else if ctrl {
                        if !app.selected_ids.remove(&photo.id) {
                            app.selected_ids.insert(photo.id);
                        }
                    } else {
                        app.selected_ids.clear();
                        app.selected_ids.insert(photo.id);
                    }
                    app.last_selected_index = Some(idx);
                }
            }
            if let Some(idx) = open_viewer_idx {
                app.open_viewer_at(idx, ctx);
            }
            if let Some(photo) = open_editor_photo {
                app.open_editor(photo, ctx);
            }
            if let Some(path) = reveal_path {
                app.reveal_in_file_manager(&path);
            }
            if let Some((album_id, ids)) = add_to_album_req {
                app.add_photos_to_album(album_id, &ids);
            }
            if let Some(ids) = open_tag_modal_ids {
                app.dialogs.add_tag_targets = ids;
                app.dialogs.add_tag_input.clear();
                app.dialogs.add_tag_open = true;
            }
            if let Some(ids) = open_export_modal_ids {
                app.dialogs.export_targets = ids;
                app.dialogs.batch_export_open = true;
            }
            if open_rename_modal {
                app.dialogs.batch_rename_open = true;
            }
        });
}

/// Renders the classic Picasa-inspired bottom Selection Tray and Scan Telemetry Bar.
pub fn show_bottom_tray(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    TopBottomPanel::bottom("u3picasa_bottom_tray")
        .exact_height(40.0)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                // Live scan or export progress
                if let Some(ref prog) = app.scan_progress {
                    match prog {
                        ScanProgress::Discovering { discovered } => {
                            ui.spinner();
                            ui.label(format!("Discovering photos... ({discovered} found)"));
                        }
                        ScanProgress::Indexing {
                            processed,
                            total,
                            indexed,
                            skipped,
                        } => {
                            let frac = if *total > 0 {
                                *processed as f32 / *total as f32
                            } else {
                                0.0
                            };
                            ui.add(
                                ProgressBar::new(frac)
                                    .desired_width(170.0)
                                    .text(format!("{processed}/{total}")),
                            );
                            ui.label(
                                RichText::new(format!("{indexed} indexed • {skipped} unchanged"))
                                    .size(12.0)
                                    .color(pal.muted_text),
                            );
                        }
                        _ => {}
                    }
                } else if let Some((done, total)) = app.export_progress {
                    let frac = if total > 0 {
                        done as f32 / total as f32
                    } else {
                        0.0
                    };
                    ui.add(
                        ProgressBar::new(frac)
                            .desired_width(160.0)
                            .text(format!("Exporting {done}/{total}")),
                    );
                } else if let Some((ref msg, _)) = app.status_toast {
                    ui.label(RichText::new(msg).color(pal.accent).size(12.5));
                } else {
                    let speed_info = app
                        .last_scan_summary
                        .as_ref()
                        .map(|s| format!("  •  Last scan: {:.0} photos/sec", s.photos_per_sec()))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!(
                            "Showing {} of {} photos  •  {} GPU thumbs cached{}",
                            app.photos.len(),
                            app.total_library_count,
                            app.thumbs.resident_count(),
                            speed_info
                        ))
                        .size(12.0)
                        .color(pal.muted_text),
                    );
                }

                // Right-aligned Picasa Selection Tray
                let sel_count = app.selected_ids.len();
                if sel_count > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            app.selected_ids.clear();
                        }
                        if ui.button("Export").clicked() {
                            app.dialogs.export_targets = app.selected_ids.iter().copied().collect();
                            app.dialogs.batch_export_open = true;
                        }
                        if ui.button("Batch Rename").clicked() {
                            app.dialogs.batch_rename_open = true;
                        }
                        if ui.button("Tag").clicked() {
                            app.dialogs.add_tag_targets =
                                app.selected_ids.iter().copied().collect();
                            app.dialogs.add_tag_input.clear();
                            app.dialogs.add_tag_open = true;
                        }
                        if !app.albums.is_empty() {
                            let albums_copy = app.albums.clone();
                            let sel_vec: Vec<PhotoId> = app.selected_ids.iter().copied().collect();
                            ui.menu_button("Add to Album", |ui| {
                                for alb in &albums_copy {
                                    if ui.button(&alb.name).clicked() {
                                        app.add_photos_to_album(alb.id, &sel_vec);
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                        if ui
                            .button(RichText::new("★ Star").color(pal.star_gold))
                            .clicked()
                        {
                            let ids: Vec<PhotoId> = app.selected_ids.iter().copied().collect();
                            app.set_starred(&ids, true);
                        }
                        ui.label(
                            RichText::new(format!("{sel_count} selected"))
                                .strong()
                                .color(pal.accent),
                        );
                    });
                }
            });
        });
}

fn show_welcome_empty_state(app: &mut U3PicasaApp, ui: &mut egui::Ui, ctx: &Context) {
    let pal = app.palette();
    ui.vertical_centered(|ui| {
        ui.add_space(95.0);
        ui.label(
            RichText::new("Welcome to U3Picasa")
                .size(28.0)
                .strong()
                .color(pal.text),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "Ultra-fast native Rust photo organizer, instant Photo Viewer & non-destructive editor.",
            )
            .size(15.0)
            .color(pal.muted_text),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "• Original files on disk are never modified   • Legacy .picasa.ini stars & captions imported automatically",
            )
            .size(13.0)
            .color(pal.muted_text),
        );
        ui.add_space(26.0);

        if let Some(pic_dir) = U3PicasaApp::system_pictures_dir() {
            if ui
                .add_sized(
                    Vec2::new(280.0, 42.0),
                    egui::Button::new(
                        RichText::new("Scan My Pictures Folder")
                            .strong()
                            .size(15.0)
                            .color(Color32::WHITE),
                    )
                    .fill(pal.accent),
                )
                .on_hover_text(pic_dir.to_string_lossy())
                .clicked()
            {
                app.add_system_pictures_folder(ctx);
            }
            ui.add_space(10.0);
        }

        ui.horizontal(|ui| {
            let total_w = 210.0 + 12.0 + 210.0;
            let pad = ((ui.available_width() - total_w) * 0.5).max(0.0);
            ui.add_space(pad);
            if ui
                .add_sized(
                    Vec2::new(210.0, 38.0),
                    egui::Button::new(RichText::new("+ Choose Photo Folder...").strong()),
                )
                .clicked()
            {
                app.prompt_add_watched_folder(ctx);
            }
            ui.add_space(12.0);
            if ui
                .add_sized(
                    Vec2::new(210.0, 38.0),
                    egui::Button::new(RichText::new("Open Single Image (Ctrl+O)").strong()),
                )
                .clicked()
            {
                app.prompt_open_image_file(ctx);
            }
        });

        ui.add_space(20.0);
        ui.label(
            RichText::new(
                "Tip: Drag & drop any image or folder onto this window, or use Windows 'Open with -> u3picasa.exe' to view images instantly.",
            )
            .size(12.5)
            .color(pal.muted_text),
        );
    });
}

/// Flattens `app.photos` into virtual rows for O(visible) scrolling.
fn build_virtual_rows(app: &U3PicasaApp, cols: usize) -> Vec<VirtualRow> {
    let mut rows = Vec::new();
    match app.layout_mode {
        LibraryLayoutMode::FlatTimeline => {
            let mut idx = 0;
            while idx < app.photos.len() {
                let end = (idx + cols).min(app.photos.len());
                rows.push(VirtualRow::PhotoRow {
                    indices: (idx..end).collect(),
                });
                idx = end;
            }
        }
        LibraryLayoutMode::GroupedByFolder => {
            // Preserve first-appearance folder order according to active sort
            let mut folder_order: Vec<PathBuf> = Vec::new();
            let mut groups: HashMap<PathBuf, Vec<usize>> = HashMap::new();
            for (idx, photo) in app.photos.iter().enumerate() {
                let entry = groups.entry(photo.folder.clone()).or_insert_with(|| {
                    folder_order.push(photo.folder.clone());
                    Vec::new()
                });
                entry.push(idx);
            }

            for folder in folder_order {
                let Some(indices) = groups.remove(&folder) else {
                    continue;
                };
                let collapsed = app.collapsed_folders.contains(&folder);
                let title = folder
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| folder.to_string_lossy().to_string());

                let (min_ts, max_ts) = indices.iter().fold((i64::MAX, i64::MIN), |(lo, hi), &i| {
                    let t = app.photos[i].effective_timestamp();
                    (lo.min(t), hi.max(t))
                });
                let subtitle = format_date_span(min_ts, max_ts);

                rows.push(VirtualRow::FolderHeader {
                    folder,
                    title,
                    subtitle,
                    count: indices.len(),
                    photo_indices: indices.clone(),
                    collapsed,
                });

                if !collapsed {
                    for chunk in indices.chunks(cols) {
                        rows.push(VirtualRow::PhotoRow {
                            indices: chunk.to_vec(),
                        });
                    }
                }
            }
        }
    }
    rows
}

/// Computes an aspect-ratio-preserving centered rectangle inside `container`.
pub fn fit_rect_preserving_aspect(container: Rect, img_size: Vec2) -> Rect {
    if img_size.x <= 0.0 || img_size.y <= 0.0 {
        return container;
    }
    let scale = (container.width() / img_size.x).min(container.height() / img_size.y);
    let size = img_size * scale;
    Rect::from_center_size(container.center(), size)
}

fn format_date_span(min_ts: i64, max_ts: i64) -> String {
    let fmt = |ts: i64| -> String {
        let dt = DateTime::from_timestamp(ts, 0).unwrap_or(DateTime::UNIX_EPOCH);
        format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day())
    };
    let a = fmt(min_ts);
    let b = fmt(max_ts);
    if a == b { a } else { format!("{a} – {b}") }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
