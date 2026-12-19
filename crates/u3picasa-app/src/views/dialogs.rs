//! Modal dialogs for Virtual Albums, Tags, Batch Rename, and Parallel Batch Export.

use crate::app::U3PicasaApp;
use egui::{Context, RichText, ScrollArea, Slider, Window};
use u3picasa_core::batch::build_rename_plan;
use u3picasa_core::pipeline::{ExportFormat, ExportOptions};

/// Renders any active modal dialogs on top of the current view.
pub fn show_dialogs(app: &mut U3PicasaApp, ctx: &Context) {
    show_new_album_dialog(app, ctx);
    show_add_tag_dialog(app, ctx);
    show_batch_rename_dialog(app, ctx);
    show_batch_export_dialog(app, ctx);
}

fn show_new_album_dialog(app: &mut U3PicasaApp, ctx: &Context) {
    if !app.dialogs.new_album_open {
        return;
    }
    let mut open = app.dialogs.new_album_open;
    let mut create_clicked = false;

    Window::new("Create Virtual Album")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label("Virtual albums group photos without copying files on disk.");
            ui.add_space(8.0);
            ui.label("Album Name:");
            ui.text_edit_singleline(&mut app.dialogs.new_album_name);
            ui.add_space(6.0);
            ui.label("Description (optional):");
            ui.text_edit_singleline(&mut app.dialogs.new_album_desc);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !app.dialogs.new_album_name.trim().is_empty(),
                        egui::Button::new("Create Album"),
                    )
                    .clicked()
                {
                    create_clicked = true;
                }
                if ui.button("Cancel").clicked() {
                    app.dialogs.new_album_open = false;
                }
            });
        });

    if !open {
        app.dialogs.new_album_open = false;
    }

    if create_clicked {
        match app
            .db
            .create_album(&app.dialogs.new_album_name, &app.dialogs.new_album_desc)
        {
            Ok(album_id) => {
                // If user currently has photos selected, offer convenience by adding them immediately
                if !app.selected_ids.is_empty() {
                    let sel: Vec<_> = app.selected_ids.iter().copied().collect();
                    let _ = app.db.add_photos_to_album(album_id, &sel);
                }
                app.dialogs.new_album_open = false;
                app.reload_metadata();
                app.toast(format!("Created album '{}'", app.dialogs.new_album_name));
            }
            Err(e) => app.toast(format!("Could not create album: {e}")),
        }
    }
}

fn show_add_tag_dialog(app: &mut U3PicasaApp, ctx: &Context) {
    if !app.dialogs.add_tag_open {
        return;
    }
    let mut open = app.dialogs.add_tag_open;
    let mut apply_clicked = false;
    let count = app.dialogs.add_tag_targets.len();

    Window::new(format!("Tag {count} Photo(s)"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label("Enter one or more comma-separated tags:");
            let resp = ui.text_edit_singleline(&mut app.dialogs.add_tag_input);
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply_clicked = true;
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !app.dialogs.add_tag_input.trim().is_empty(),
                        egui::Button::new("Apply Tags"),
                    )
                    .clicked()
                {
                    apply_clicked = true;
                }
                if ui.button("Cancel").clicked() {
                    app.dialogs.add_tag_open = false;
                }
            });
        });

    if !open {
        app.dialogs.add_tag_open = false;
    }

    if apply_clicked {
        let targets = app.dialogs.add_tag_targets.clone();
        let tags_to_add: Vec<String> = app
            .dialogs
            .add_tag_input
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        for tag in &tags_to_add {
            let _ = app.db.add_tag_to_photos(&targets, tag);
        }
        app.dialogs.add_tag_open = false;
        app.reload_metadata();
        app.reload_photos();
        app.toast(format!(
            "Added {} tag(s) to {} photo(s)",
            tags_to_add.len(),
            targets.len()
        ));
    }
}

fn show_batch_rename_dialog(app: &mut U3PicasaApp, ctx: &Context) {
    if !app.dialogs.batch_rename_open {
        return;
    }
    let pal = app.palette();
    let selected = app.selected_photos();
    if selected.is_empty() {
        app.dialogs.batch_rename_open = false;
        return;
    }

    let mut open = app.dialogs.batch_rename_open;
    let mut execute_rename = false;
    let plan = build_rename_plan(
        &selected,
        &app.dialogs.rename_pattern,
        app.dialogs.rename_start_index,
    );
    let has_errors = plan.iter().any(|p| p.error.is_some());

    Window::new(format!("Batch Rename ({} photos)", selected.len()))
        .open(&mut open)
        .collapsible(false)
        .default_width(620.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Pattern:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.rename_pattern)
                        .desired_width(300.0),
                );
                ui.label("Start #:");
                ui.add(egui::DragValue::new(&mut app.dialogs.rename_start_index).range(0..=99999));
            });

            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Insert token:")
                        .size(11.5)
                        .color(pal.muted_text),
                );
                for token in [
                    "{folder}",
                    "{date}",
                    "{year}",
                    "{index:03}",
                    "{name}",
                    "{ext}",
                ] {
                    if ui.small_button(token).clicked() {
                        app.dialogs.rename_pattern.push_str(token);
                    }
                }
            });

            ui.add_space(8.0);
            ui.separator();

            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("rename_preview_grid")
                    .striped(true)
                    .num_columns(3)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Current Name").strong());
                        ui.label(RichText::new("New Name").strong());
                        ui.label(RichText::new("Status").strong());
                        ui.end_row();

                        for item in &plan {
                            ui.label(&item.old_name);
                            ui.label(&item.new_name);
                            if let Some(ref err) = item.error {
                                ui.label(RichText::new(err).color(pal.danger));
                            } else {
                                ui.label(RichText::new("OK").color(pal.edited_green));
                            }
                            ui.end_row();
                        }
                    });
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!has_errors, egui::Button::new("Rename Files"))
                    .clicked()
                {
                    execute_rename = true;
                }
                if ui.button("Cancel").clicked() {
                    app.dialogs.batch_rename_open = false;
                }
            });
        });

    if !open {
        app.dialogs.batch_rename_open = false;
    }

    if execute_rename && !has_errors {
        let mut renamed = 0usize;
        let mut failed = 0usize;
        for item in &plan {
            if item.old_path == item.new_path {
                continue;
            }
            if std::fs::rename(&item.old_path, &item.new_path).is_ok() {
                let _ = app.db.update_photo_path(item.photo_id, &item.new_path);
                renamed += 1;
            } else {
                failed += 1;
            }
        }
        app.dialogs.batch_rename_open = false;
        app.reload_photos();
        if failed == 0 {
            app.toast(format!("Renamed {renamed} photo(s) cleanly"));
        } else {
            app.toast(format!("Renamed {renamed} photo(s) ({failed} failed)"));
        }
    }
}

fn show_batch_export_dialog(app: &mut U3PicasaApp, ctx: &Context) {
    if !app.dialogs.batch_export_open {
        return;
    }
    let count = app.dialogs.export_targets.len();
    if count == 0 {
        app.dialogs.batch_export_open = false;
        return;
    }

    let mut open = app.dialogs.batch_export_open;
    let mut choose_and_export = false;

    Window::new(format!("Export {count} Photo(s)"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.label(
                "Exports apply all non-destructive edits in parallel across CPU cores. Originals are never modified.",
            );
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label("Format:");
                ui.selectable_value(&mut app.dialogs.export_format_idx, 0, "JPEG");
                ui.selectable_value(&mut app.dialogs.export_format_idx, 1, "PNG");
                ui.selectable_value(&mut app.dialogs.export_format_idx, 2, "WebP");
            });

            if app.dialogs.export_format_idx == 0 {
                ui.add(Slider::new(&mut app.dialogs.export_quality, 60..=100).text("JPEG Quality"));
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Resize:");
                egui::ComboBox::from_id_salt("export_resize_combo")
                    .selected_text(match app.dialogs.export_max_edge_idx {
                        1 => "4K (3840 px)",
                        2 => "Full HD (1920 px)",
                        3 => "Web (1280 px)",
                        _ => "Original Resolution",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut app.dialogs.export_max_edge_idx,
                            0,
                            "Original Resolution",
                        );
                        ui.selectable_value(
                            &mut app.dialogs.export_max_edge_idx,
                            1,
                            "4K (3840 px)",
                        );
                        ui.selectable_value(
                            &mut app.dialogs.export_max_edge_idx,
                            2,
                            "Full HD (1920 px)",
                        );
                        ui.selectable_value(
                            &mut app.dialogs.export_max_edge_idx,
                            3,
                            "Web (1280 px)",
                        );
                    });
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui.button("Choose Folder & Export...").clicked() {
                    choose_and_export = true;
                }
                if ui.button("Cancel").clicked() {
                    app.dialogs.batch_export_open = false;
                }
            });
        });

    if !open {
        app.dialogs.batch_export_open = false;
    }

    if choose_and_export {
        if let Some(dest) = rfd::FileDialog::new()
            .set_title("Select Export Destination Folder")
            .pick_folder()
        {
            let format = match app.dialogs.export_format_idx {
                1 => ExportFormat::Png,
                2 => ExportFormat::Webp,
                _ => ExportFormat::Jpeg {
                    quality: app.dialogs.export_quality,
                },
            };
            let max_edge = match app.dialogs.export_max_edge_idx {
                1 => Some(3840),
                2 => Some(1920),
                3 => Some(1280),
                _ => None,
            };
            let targets = app.dialogs.export_targets.clone();
            app.dialogs.batch_export_open = false;
            app.start_batch_export(targets, dest, ExportOptions { format, max_edge }, ctx);
        }
    }
}
