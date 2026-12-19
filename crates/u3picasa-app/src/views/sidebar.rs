//! Left sidebar with Smart Filters, Watched Folders, Folder Tree, Virtual Albums, and Tags.

use crate::app::{AppMode, U3PicasaApp};
use egui::{CollapsingHeader, Context, RichText, ScrollArea, SidePanel};

/// Renders the Picasa-inspired left navigation sidebar.
pub fn show_sidebar(app: &mut U3PicasaApp, ctx: &Context) {
    let pal = app.palette();

    SidePanel::left("u3picasa_sidebar")
        .resizable(true)
        .default_width(245.0)
        .min_width(185.0)
        .max_width(380.0)
        .show(ctx, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(4.0);

                    // ---------------------------------------------------------
                    // Smart Collections
                    // ---------------------------------------------------------
                    ui.label(
                        RichText::new("LIBRARY")
                            .size(11.0)
                            .strong()
                            .color(pal.muted_text),
                    );
                    ui.add_space(2.0);

                    let is_all = app.mode == AppMode::Library
                        && app.filter.folder.is_none()
                        && app.filter.album_id.is_none()
                        && app.filter.tag.is_none()
                        && !app.filter.starred_only
                        && !app.filter.edited_only;

                    if ui
                        .selectable_label(is_all, format!("All Photos ({})", app.total_library_count))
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

                    let is_starred = app.mode == AppMode::Library
                        && app.filter.starred_only
                        && app.filter.folder.is_none()
                        && app.filter.album_id.is_none();
                    if ui
                        .selectable_label(
                            is_starred,
                            RichText::new("★ Starred Photos").color(if is_starred {
                                pal.star_gold
                            } else {
                                pal.text
                            }),
                        )
                        .clicked()
                    {
                        app.mode = AppMode::Library;
                        app.filter.folder = None;
                        app.filter.album_id = None;
                        app.filter.tag = None;
                        app.filter.starred_only = true;
                        app.filter.edited_only = false;
                        app.reload_photos();
                    }

                    let is_edited = app.mode == AppMode::Library
                        && app.filter.edited_only
                        && app.filter.folder.is_none()
                        && app.filter.album_id.is_none();
                    if ui
                        .selectable_label(is_edited, "✎ Edited Photos")
                        .clicked()
                    {
                        app.mode = AppMode::Library;
                        app.filter.folder = None;
                        app.filter.album_id = None;
                        app.filter.tag = None;
                        app.filter.starred_only = false;
                        app.filter.edited_only = true;
                        app.reload_photos();
                    }

                    if ui
                        .selectable_label(app.mode == AppMode::Duplicates, "⧉ Duplicate Finder")
                        .clicked()
                    {
                        app.mode = AppMode::Duplicates;
                        app.refresh_duplicate_groups();
                    }

                    ui.add_space(10.0);
                    ui.separator();

                    // ---------------------------------------------------------
                    // Watched Root Folders
                    // ---------------------------------------------------------
                    CollapsingHeader::new(
                        RichText::new(format!("WATCHED ROOTS ({})", app.watched_folders.len()))
                            .size(11.0)
                            .strong()
                            .color(pal.muted_text),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        let watched_clone = app.watched_folders.clone();
                        let mut remove_id: Option<i64> = None;

                        if watched_clone.is_empty() {
                            ui.label(
                                RichText::new("No folders added yet")
                                    .italics()
                                    .size(12.0)
                                    .color(pal.muted_text),
                            );
                        }

                        for wf in &watched_clone {
                            ui.horizontal(|ui| {
                                let name = wf
                                    .path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("Folder");
                                let active = app.mode == AppMode::Library
                                    && app.filter.folder.as_ref() == Some(&wf.path)
                                    && app.filter.include_subfolders;

                                if ui
                                    .selectable_label(active, format!("📁 {name}"))
                                    .on_hover_text(wf.path.to_string_lossy())
                                    .clicked()
                                {
                                    app.mode = AppMode::Library;
                                    app.filter.folder = Some(wf.path.clone());
                                    app.filter.include_subfolders = true;
                                    app.filter.album_id = None;
                                    app.filter.tag = None;
                                    app.reload_photos();
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button("x")
                                            .on_hover_text(
                                                "Stop watching & remove from catalog (files on disk are untouched)",
                                            )
                                            .clicked()
                                        {
                                            remove_id = Some(wf.id);
                                        }
                                    },
                                );
                            });
                        }

                        if let Some(id) = remove_id {
                            if app.db.remove_watched_folder(id, true).is_ok() {
                                app.filter.folder = None;
                                app.thumbs.clear();
                                app.reload_metadata();
                                app.reload_photos();
                                app.sync_watcher_roots();
                                app.toast("Removed watched folder from catalog");
                            }
                        }

                        if ui.small_button("+ Add Watched Folder...").clicked() {
                            app.prompt_add_watched_folder(ctx);
                        }
                    });

                    ui.add_space(8.0);

                    // ---------------------------------------------------------
                    // Virtual Albums
                    // ---------------------------------------------------------
                    CollapsingHeader::new(
                        RichText::new(format!("ALBUMS ({})", app.albums.len()))
                            .size(11.0)
                            .strong()
                            .color(pal.muted_text),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        let albums_clone = app.albums.clone();
                        let mut delete_album_id = None;

                        for album in &albums_clone {
                            ui.horizontal(|ui| {
                                let active = app.mode == AppMode::Library
                                    && app.filter.album_id == Some(album.id);
                                if ui
                                    .selectable_label(
                                        active,
                                        format!("▣ {} ({})", album.name, album.photo_count),
                                    )
                                    .clicked()
                                {
                                    app.mode = AppMode::Library;
                                    app.filter.album_id = Some(album.id);
                                    app.filter.folder = None;
                                    app.filter.tag = None;
                                    app.reload_photos();
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button("x")
                                            .on_hover_text("Delete virtual album")
                                            .clicked()
                                        {
                                            delete_album_id = Some(album.id);
                                        }
                                    },
                                );
                            });
                        }

                        if let Some(aid) = delete_album_id {
                            if app.db.delete_album(aid).is_ok() {
                                if app.filter.album_id == Some(aid) {
                                    app.filter.album_id = None;
                                }
                                app.reload_metadata();
                                app.reload_photos();
                                app.toast("Deleted album");
                            }
                        }

                        if ui.small_button("+ New Album...").clicked() {
                            app.dialogs.new_album_name.clear();
                            app.dialogs.new_album_desc.clear();
                            app.dialogs.new_album_open = true;
                        }
                    });

                    ui.add_space(8.0);

                    // ---------------------------------------------------------
                    // Indexed Leaf Folders (Classic Picasa Folder List)
                    // ---------------------------------------------------------
                    CollapsingHeader::new(
                        RichText::new(format!("FOLDERS ({})", app.folders.len()))
                            .size(11.0)
                            .strong()
                            .color(pal.muted_text),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        let folders_clone = app.folders.clone();
                        for f in &folders_clone {
                            let active = app.mode == AppMode::Library
                                && app.filter.folder.as_ref() == Some(&f.folder)
                                && !app.filter.include_subfolders;
                            let resp = ui
                                .selectable_label(
                                    active,
                                    format!("▸ {} ({})", f.display_name, f.photo_count),
                                )
                                .on_hover_text(f.folder.to_string_lossy());
                            if resp.clicked() {
                                app.mode = AppMode::Library;
                                app.filter.folder = Some(f.folder.clone());
                                app.filter.include_subfolders = false;
                                app.filter.album_id = None;
                                app.filter.tag = None;
                                app.reload_photos();
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Reveal in File Manager").clicked() {
                                    let _ = open::that(&f.folder);
                                    ui.close_menu();
                                }
                            });
                        }
                    });

                    ui.add_space(8.0);

                    // ---------------------------------------------------------
                    // Tags
                    // ---------------------------------------------------------
                    CollapsingHeader::new(
                        RichText::new(format!("TAGS ({})", app.tags.len()))
                            .size(11.0)
                            .strong()
                            .color(pal.muted_text),
                    )
                    .default_open(!app.tags.is_empty())
                    .show(ui, |ui| {
                        let tags_clone = app.tags.clone();
                        if tags_clone.is_empty() {
                            ui.label(
                                RichText::new("No tags yet")
                                    .italics()
                                    .size(12.0)
                                    .color(pal.muted_text),
                            );
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                for tag in &tags_clone {
                                    let active = app.mode == AppMode::Library
                                        && app.filter.tag.as_deref() == Some(tag.name.as_str());
                                    if ui
                                        .selectable_label(
                                            active,
                                            format!("#{} ({})", tag.name, tag.photo_count),
                                        )
                                        .clicked()
                                    {
                                        app.mode = AppMode::Library;
                                        if active {
                                            app.filter.tag = None;
                                        } else {
                                            app.filter.tag = Some(tag.name.clone());
                                            app.filter.folder = None;
                                            app.filter.album_id = None;
                                        }
                                        app.reload_photos();
                                    }
                                }
                            });
                        }
                    });
                });
        });
}
