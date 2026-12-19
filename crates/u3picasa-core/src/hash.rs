//! Exact content hashing (BLAKE3) and visual perceptual hashing (64-bit dHash)
//! for ultra-fast duplicate and near-duplicate photo detection.

use crate::CoreError;
use crate::model::PhotoId;
use image::{DynamicImage, imageops::FilterType};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Computes the hex-encoded BLAKE3 content hash of a file on disk using streaming I/O.
///
/// BLAKE3 uses SIMD acceleration (AVX2/SSE4.1/NEON) and hashes typical 5 MB JPEGs in < 1 ms.
pub fn compute_blake3(path: &Path) -> Result<String, CoreError> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Computes a 64-bit horizontal difference hash (**dHash**) for visual similarity comparison.
///
/// The image is resized to `9x8` grayscale; each of the 64 bits encodes whether pixel `(x, y)`
/// is brighter than `(x + 1, y)`. Identical or lightly re-compressed / resized copies produce
/// hashes with a very small [`hamming_distance`] (typically `0..=6`).
pub fn compute_dhash(img: &DynamicImage) -> u64 {
    let small = img.resize_exact(9, 8, FilterType::Triangle).to_luma8();
    let mut hash: u64 = 0;
    let mut bit = 0u32;
    for y in 0..8 {
        for x in 0..8 {
            let left = small.get_pixel(x, y).0[0];
            let right = small.get_pixel(x + 1, y).0[0];
            if left > right {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    hash
}

/// Computes the bitwise Hamming distance (`0..=64`) between two 64-bit perceptual hashes.
///
/// ```rust
/// use u3picasa_core::hash::hamming_distance;
/// assert_eq!(hamming_distance(0b1010, 0b1010), 0);
/// assert_eq!(hamming_distance(0b1010, 0b1111), 2);
/// ```
#[inline]
pub const fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Clusters `(PhotoId, dhash)` pairs into connected components where adjacent photos
/// are within `max_distance` Hamming bits of each other.
///
/// Only groups with 2 or more photos are returned.
///
/// ```rust
/// use u3picasa_core::hash::cluster_visual_duplicates;
/// let items = vec![(1, 0xFF00_0000_0000_0000), (2, 0xFF00_0000_0000_0001), (3, 0x0000_FFFF_FFFF_FFFF)];
/// let groups = cluster_visual_duplicates(&items, 4);
/// assert_eq!(groups.len(), 1);
/// assert_eq!(groups[0], vec![1, 2]);
/// ```
pub fn cluster_visual_duplicates(items: &[(PhotoId, u64)], max_distance: u32) -> Vec<Vec<PhotoId>> {
    let n = items.len();
    if n < 2 {
        return Vec::new();
    }

    // Disjoint-set union (Union-Find) with path compression
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            parent[rb] = ra;
        }
    }

    for (i, &(_, hi)) in items.iter().enumerate() {
        for (j, &(_, hj)) in items.iter().enumerate().skip(i + 1) {
            if hamming_distance(hi, hj) <= max_distance {
                union(&mut parent, i, j);
            }
        }
    }

    let mut buckets: HashMap<usize, Vec<PhotoId>> = HashMap::new();
    for (idx, &(photo_id, _)) in items.iter().enumerate() {
        let root = find(&mut parent, idx);
        buckets.entry(root).or_default().push(photo_id);
    }

    let mut groups: Vec<Vec<PhotoId>> = buckets
        .into_values()
        .filter(|group| group.len() >= 2)
        .collect();
    groups.sort_by_key(|g| g[0]);
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn dhash_is_stable_across_resizing() {
        let mut img = RgbImage::new(128, 128);
        for y in 0..128 {
            for x in 0..128 {
                let v = ((x * 2) % 256) as u8;
                img.put_pixel(x, y, Rgb([v, (y * 2) as u8, 128]));
            }
        }
        let dyn1 = DynamicImage::ImageRgb8(img);
        let dyn2 = dyn1.resize_exact(64, 64, FilterType::Lanczos3);

        let h1 = compute_dhash(&dyn1);
        let h2 = compute_dhash(&dyn2);
        assert!(hamming_distance(h1, h2) <= 2);
    }
}
