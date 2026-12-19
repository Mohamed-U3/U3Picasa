//! Top navigation, instant FTS5 search, sorting, zoom, and scan controls.

use crate::app::{AppMode, U3PicasaApp};
use egui::{Align, Context, Layout, RichText, Slider, TopBottomPanel};
use u3picasa_core::model::{LibraryLayoutMode, SortField, SortOrder};

/// Renders the top application toolbar.
pub fn show_toolbar(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    TopBottomPanel::top("u3picasa_toolbar")
        .exact_height(46.0)
        .show(ctx, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // Brand / Home button
                if ui
                    .button(
                        RichText::new("U3Picasa")
                            .strong()
                            .size(16.0)
                            .color(pal.accent),
                    )
                    .on_hover_text("Return to Library (All Photos)")
                    .clicked()
                {
                    app.mode = AppMode::Library;
                    app.filter.folder = None;
                    app.filter.album_id = None;
                    app.filter.tag = None;
                    app.filter.starred_only = false;
                    app.filter.edited_only = false;
                    app.reload_photos();
                }

                ui.separator();

                // Primary mode navigation
                let lib_active = app.mode == AppMode::Library;
                if ui.selectable_label(lib_active, "Library").clicked() {
                    app.mode = AppMode::Library;
                }

                let dup_active = app.mode == AppMode::Duplicates;
                if ui.selectable_label(dup_active, "Duplicates").clicked() {
                    app.mode = AppMode::Duplicates;
                    app.refresh_duplicate_groups();
                }

                if app.mode == AppMode::Viewer {
                    ui.label(RichText::new("• Viewer").strong().color(pal.accent));
                } else if app.mode == AppMode::Editor {
                    ui.label(RichText::new("• Editor").strong().color(pal.edited_green));
                }

                if app.mode == AppMode::Library {
                    ui.separator();

                    // Instant FTS5 live search box
                    let search_resp = ui.add(
                        egui::TextEdit::singleline(&mut app.filter.query)
                            .hint_text("Search photos, folders, cameras, tags...")
                            .desired_width(230.0),
                    );
                    if search_resp.changed() {
                        app.reload_photos();
                    }
                    if !app.filter.query.is_empty()
                        && ui.small_button("x").on_hover_text("Clear search").clicked()
                    {
                        app.filter.query.clear();
                        app.reload_photos();
                    }

                    // Quick filter pills
                    let star_label = if app.filter.starred_only {
                        RichText::new("★ Starred").color(pal.star_gold).strong()
                    } else {
                        RichText::new("☆ Starred")
                    };
                    if ui
                        .selectable_label(app.filter.starred_only, star_label)
                        .clicked()
                    {
                        app.filter.starred_only = !app.filter.starred_only;
                        app.reload_photos();
                    }

                    let edit_label = if app.filter.edited_only {
                        RichText::new("✎ Edited").color(pal.edited_green).strong()
                    } else {
                        RichText::new("✎ Edited")
                    };
                    if ui
                        .selectable_label(app.filter.edited_only, edit_label)
                        .clicked()
                    {
                        app.filter.edited_only = !app.filter.edited_only;
                        app.reload_photos();
                    }

                    // Sort field combo + order direction
                    let prev_field = app.filter.sort_field;
                    egui::ComboBox::from_id_salt("sort_field_combo")
                        .width(108.0)
                        .selected_text(app.filter.sort_field.label())
                        .show_ui(ui, |ui| {
                            for field in [
                                SortField::DateTaken,
                                SortField::DateModified,
                                SortField::FileName,
                                SortField::FileSize,
                            ] {
                                ui.selectable_value(
                                    &mut app.filter.sort_field,
                                    field,
                                    field.label(),
                                );
                            }
                        });
                    if app.filter.sort_field != prev_field {
                        app.reload_photos();
                    }

                    let dir_icon = match app.filter.sort_order {
                        SortOrder::Desc => "↓",
                        SortOrder::Asc => "↑",
                    };
                    if ui
                        .button(dir_icon)
                        .on_hover_text("Toggle Ascending / Descending")
                        .clicked()
                    {
                        app.filter.sort_order = match app.filter.sort_order {
                            SortOrder::Desc => SortOrder::Asc,
                            SortOrder::Asc => SortOrder::Desc,
                        };
                        app.reload_photos();
                    }

                    // Grouped Folder View vs Flat Timeline toggle
                    let layout_text = match app.layout_mode {
                        LibraryLayoutMode::GroupedByFolder => "Folders",
                        LibraryLayoutMode::FlatTimeline => "Timeline",
                    };
                    if ui
                        .button(layout_text)
                        .on_hover_text("Switch between Grouped Folder View and Flat Timeline")
                        .clicked()
                    {
                        app.layout_mode = match app.layout_mode {
                            LibraryLayoutMode::GroupedByFolder => LibraryLayoutMode::FlatTimeline,
                            LibraryLayoutMode::FlatTimeline => LibraryLayoutMode::GroupedByFolder,
                        };
                    }

                    // Thumbnail zoom slider
                    ui.add(
                        Slider::new(&mut app.thumb_size, 105.0..=300.0)
                            .show_value(false)
                            .trailing_fill(true),
                    )
                    .on_hover_text("Thumbnail Size");
                }

                // Right-aligned actions
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let theme_label = if app.dark_mode { "Light" } else { "Dark" };
                    if ui
                        .button(theme_label)
                        .on_hover_text("Toggle Dark Studio / Light theme")
                        .clicked()
                    {
                        app.toggle_theme(ctx);
                    }

                    if app.scan_active {
                        if ui
                            .button(RichText::new("Stop Scan").color(pal.danger))
                            .clicked()
                        {
                            app.scan_cancel
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    } else if ui
                        .button("Rescan")
                        .on_hover_text("Run ultra-fast incremental library scan")
                        .clicked()
                    {
                        app.start_library_scan(ctx);
                    }

                    if ui
                        .button(RichText::new("+ Folder").strong())
                        .on_hover_text("Add a folder to watch & index")
                        .clicked()
                    {
                        app.prompt_add_watched_folder(ctx);
                    }

                    if ui
                        .button("Open Image")
                        .on_hover_text("Open any image directly in Photo Viewer (Ctrl+O)")
                        .clicked()
                    {
                        app.prompt_open_image_file(ctx);
                    }
                });
            });
        });
}
