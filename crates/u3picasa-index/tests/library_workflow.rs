//! End-to-end integration test verifying scanning throughput, incremental skipping,
//! FTS5 search, non-destructive editing & export safety, and exact/visual duplicate detection.

use image::{Rgb, RgbImage};
use std::fs;
use std::sync::atomic::AtomicBool;
use tempfile::TempDir;
use u3picasa_core::edit::{ColorEffect, EditParams};
use u3picasa_core::hash::compute_blake3;
use u3picasa_core::model::SearchFilter;
use u3picasa_core::pipeline::{ExportFormat, ExportOptions, export_photo};
use u3picasa_index::AppPaths;
use u3picasa_index::db::CatalogDb;
use u3picasa_index::scanner::{compute_missing_hashes, load_folder_for_quick_view, scan_roots};
use u3picasa_index::thumb_cache::ThumbnailCache;

#[test]
fn end_to_end_scan_search_edit_export_and_duplicates() {
    let tmp = TempDir::new().unwrap();
    let app_paths = AppPaths::from_root(&tmp.path().join("appdata")).unwrap();
    let lib_root = tmp.path().join("MyPhotos");

    // Generate 60 real images across 4 folders (including an exact duplicate pair)
    for folder_idx in 0..4 {
        let dir = lib_root.join(format!("Trip_2026_{folder_idx}"));
        fs::create_dir_all(&dir).unwrap();
        for img_idx in 0..15 {
            let mut img = RgbImage::new(160, 120);
            for y in 0..120 {
                for x in 0..160 {
                    let r = ((x + img_idx * 17 + folder_idx * 40) % 256) as u8;
                    let g = ((y * 2 + img_idx * 9) % 256) as u8;
                    let b = ((folder_idx * 60 + 80) % 256) as u8;
                    img.put_pixel(x, y, Rgb([r, g, b]));
                }
            }
            img.save(dir.join(format!("photo_{img_idx:03}.png")))
                .unwrap();
        }
    }

    // Create an exact byte-for-byte duplicate across two folders
    let orig_src = lib_root.join("Trip_2026_0").join("photo_000.png");
    let dup_dst = lib_root.join("Trip_2026_3").join("photo_000_copy.png");
    fs::copy(&orig_src, &dup_dst).unwrap();

    let db_path = app_paths.catalog_db_path();
    let cancel = AtomicBool::new(false);

    // 1. First parallel scan discovers & indexes all 61 photos
    let summary1 = scan_roots(&db_path, std::slice::from_ref(&lib_root), None, &cancel).unwrap();
    assert_eq!(summary1.total_discovered, 61);
    assert_eq!(summary1.newly_indexed, 61);
    assert_eq!(summary1.skipped, 0);

    // 2. Second incremental scan skips all 61 unchanged photos
    let summary2 = scan_roots(&db_path, std::slice::from_ref(&lib_root), None, &cancel).unwrap();
    assert_eq!(summary2.total_discovered, 61);
    assert_eq!(summary2.newly_indexed, 0);
    assert_eq!(summary2.skipped, 61);

    // 3. FTS5 search finds folder + filename matches instantaneously
    let db = CatalogDb::open(&db_path).unwrap();
    let matches = db
        .query_photos(&SearchFilter {
            query: "Trip_2026_2 photo_005".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(matches.len(), 1);
    let hero = &matches[0];

    // 4. Non-destructive edit & export MUST NOT modify the original file on disk
    let orig_hash_before = compute_blake3(&hero.path).unwrap();
    let edits = EditParams {
        exposure: 0.3,
        shadows: 0.25,
        effect: ColorEffect::Warmify,
        rotation_quarters: 1,
        ..Default::default()
    };
    db.save_edit_params(hero.id, &edits).unwrap();
    assert_eq!(db.get_edit_params(hero.id).unwrap(), edits);

    let export_out = tmp.path().join("exports").join("hero_edited.jpg");
    export_photo(
        &hero.path,
        &export_out,
        hero.exif.orientation,
        &edits,
        ExportOptions {
            format: ExportFormat::Jpeg { quality: 90 },
            max_edge: Some(100),
        },
    )
    .unwrap();
    assert!(export_out.exists());
    // Original file hash is strictly identical
    assert_eq!(compute_blake3(&hero.path).unwrap(), orig_hash_before);

    // Refuses overwriting source directly
    assert!(
        export_photo(
            &hero.path,
            &hero.path,
            hero.exif.orientation,
            &edits,
            ExportOptions::default(),
        )
        .is_err()
    );

    // 5. SIMD disk thumbnail cache reflects edited orientation (rotated 90deg -> portrait!)
    let thumb_cache = ThumbnailCache::new(app_paths.thumbnails_dir(), 120).unwrap();
    let thumb = thumb_cache
        .get_or_generate(
            &hero.path,
            hero.file_size,
            hero.modified_ts,
            hero.exif.orientation,
            Some(&edits),
        )
        .unwrap();
    assert!(thumb.height > thumb.width);

    // 6. Parallel BLAKE3 + dHash fingerprinting detects our exact duplicate pair
    let hashed = compute_missing_hashes(&db_path, None, &cancel).unwrap();
    assert_eq!(hashed, 61);

    let exact_dups = db.find_exact_duplicates().unwrap();
    assert_eq!(exact_dups.len(), 1);
    assert_eq!(exact_dups[0].photos.len(), 2);

    let visual_dups = db.find_visual_duplicates(2).unwrap();
    assert!(!visual_dups.is_empty());
}

#[test]
fn quick_view_opens_misnamed_extensions_and_loads_siblings() {
    let tmp = TempDir::new().unwrap();
    let app_paths = AppPaths::from_root(&tmp.path().join("appdata")).unwrap();
    let folder = tmp.path().join("Downloads");
    fs::create_dir_all(&folder).unwrap();

    // Save real PNG bytes with a misnamed `.jpg` extension (common web download!)
    let misnamed_jpg = folder.join("b_misnamed.jpg");
    let img = RgbImage::from_pixel(120, 80, Rgb([20, 180, 90]));
    img.save_with_format(&misnamed_jpg, image::ImageFormat::Png)
        .unwrap();

    // Save two normal sibling images
    RgbImage::from_pixel(100, 100, Rgb([200, 40, 40]))
        .save(folder.join("a_first.png"))
        .unwrap();
    RgbImage::from_pixel(90, 60, Rgb([40, 80, 220]))
        .save_with_format(folder.join("c_third.jfif"), image::ImageFormat::Jpeg)
        .unwrap();

    let mut db = CatalogDb::open(&app_paths.catalog_db_path()).unwrap();
    let (photos, target_idx) = load_folder_for_quick_view(&mut db, &misnamed_jpg).unwrap();
    assert_eq!(photos.len(), 3);
    assert_eq!(photos[target_idx].file_name, "b_misnamed.jpg");
    assert_eq!(photos[target_idx].width, 120);
    assert_eq!(photos[target_idx].height, 80);

    // Verify full-res viewer load decodes the misnamed PNG-in-JPG cleanly via magic bytes
    let rgb = ThumbnailCache::load_oriented_rgb(&photos[target_idx].path, 1, Some(3200)).unwrap();
    assert_eq!(rgb.dimensions(), (120, 80));

    // Verify .jfif sibling also decodes cleanly
    let jfif_photo = photos
        .iter()
        .find(|p| p.file_name == "c_third.jfif")
        .unwrap();
    let rgb_jfif = ThumbnailCache::load_oriented_rgb(&jfif_photo.path, 1, Some(3200)).unwrap();
    assert_eq!(rgb_jfif.dimensions(), (90, 60));
}
