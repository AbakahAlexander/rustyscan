//! Check geometry and glare against artificial photos with a known clean copy.
use image::{Rgba, RgbaImage};
use rustyscan_core::scan;
const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);

#[test]
fn plain_frames_keep_their_original_pixels() {
    let first = RgbaImage::from_pixel(220, 160, WHITE);
    let result = scan(&first, &[first.clone(), RgbaImage::new(100, 100)]);
    assert!(!result.cropped);
    assert_eq!(result.aligned, 0);
    assert_eq!(result.image, first);
}

#[test]
fn angled_print_is_straightened() {
    let mut photo = RgbaImage::from_pixel(400, 300, Rgba([25, 25, 25, 255]));
    let corners = [(48, 35), (350, 55), (330, 258), (65, 242)]
        .map(|(x, y)| imageproc::point::Point::new(x, y));
    imageproc::drawing::draw_polygon_mut(&mut photo, &corners, WHITE);
    let result = scan(&photo, &[]);
    assert!(result.cropped);
    let (w, h) = result.image.dimensions();
    assert!(w.abs_diff(302) < 10 && h.abs_diff(208) < 10, "{w} x {h}");
    for x in [7, w - 8] {
        for y in [7, h - 8] {
            assert_eq!(result.image[(x, y)], WHITE);
        }
    }
}

fn pattern(mut seed: u32) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(400, 300, Rgba([75, 95, 120, 255]));
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed >> 8
    };
    for _ in 0..700 {
        let x = (random() % 400) as i32;
        let y = (random() % 300) as i32;
        let r = (random() % 7 + 2) as i32;
        let v = (random() % 200 + 25) as u8;
        imageproc::drawing::draw_filled_circle_mut(&mut img, (x, y), r, Rgba([v, v, v, 255]));
    }
    img
}

#[test]
fn unrelated_photo_is_rejected() {
    let first = pattern(8);
    let result = scan(&first, &[pattern(762)]);
    assert_eq!(result.aligned, 0);
    assert_eq!(result.image, first);
}

#[test]
fn five_views_recover_the_hidden_area() {
    let clean = pattern(33);
    let frames: Vec<_> = [(0, 0), (16, -20), (-12, 16), (22, 18), (-18, -10)]
        .into_iter()
        .enumerate()
        .map(|(i, (dx, dy))| {
            RgbaImage::from_fn(400, 300, |x, y| {
                if (x as i32 - 140 - i as i32 * 36).pow(2) + (y as i32 - 120).pow(2) < 24 * 24 {
                    return WHITE;
                }
                clean[(
                    ((x as i32 - dx).clamp(0, 399)) as u32,
                    ((y as i32 - dy).clamp(0, 299)) as u32,
                )]
            })
        })
        .collect();
    let result = scan(&frames[0], &frames[1..]);
    assert_eq!(result.aligned, 4);
    assert!(!result.cropped);
    let mut error = 0;
    for y in 110..130 {
        for x in 130..150 {
            error += result.image[(x, y)][0].abs_diff(clean[(x, y)][0]) as u32;
        }
    }
    assert!(error < 400 * 6, "average error {}", error / 400);
}

#[test]
fn matches_an_oblique_view() {
    use imageproc::geometric_transformations::{warp, Interpolation, Projection};
    let first = pattern(42);
    let map = Projection::from_control_points(
        [(0., 0.), (399., 0.), (399., 299.), (0., 299.)],
        [(24., -9.), (406., 7.), (422., 308.), (12., 291.)],
    )
    .unwrap();
    let next = warp(&first, &map, Interpolation::Bilinear, WHITE);
    let result = scan(&first, &[next]);
    assert_eq!(result.aligned, 1);
}

#[test]
fn corner_edits_survive_rotation_and_reject_crossed_edges() {
    use rustyscan_core::{adjust, rotate};
    let source = pattern(9);
    let corners = [[0.1, 0.2], [0.8, 0.1], [0.85, 0.9], [0.12, 0.8]];
    let a = adjust(&source, corners).unwrap();
    let (rotated, mut points) = rotate(&source, corners);
    let b = adjust(&rotated, points).unwrap();
    assert_eq!(a.dimensions(), (b.height(), b.width()));
    points.swap(0, 1);
    assert!(adjust(&source, points).is_none());
}
