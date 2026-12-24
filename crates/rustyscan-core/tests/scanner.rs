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
    assert!(result.image == first);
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
    assert!(result.image == first);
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

#[test]
fn missing_border_segments_do_not_prevent_a_crop() {
    let img = RgbaImage::from_fn(480, 600, |x, y| {
        if (40..440).contains(&x)
            && (38..560).contains(&y)
            && !(205..240).contains(&x)
            && !(280..300).contains(&y)
        {
            Rgba([160, 160, 160, 255])
        } else {
            WHITE
        }
    });
    let result = scan(&img, &[]);
    assert!(result.cropped);
    assert!(result.image.width().abs_diff(400) < 6);
    assert!(result.image.height().abs_diff(522) < 6);
}

#[test]
fn exposure_change_preserves_fine_detail() {
    let mut first = pattern(17);
    for x in (65..225).step_by(4) {
        for y in 80..95 {
            first[(x, y)] = Rgba([25, 25, 25, 255]);
        }
    }
    let darker = RgbaImage::from_fn(400, 300, |x, y| {
        let [r, g, b, _] = first[(x, y)].0;
        Rgba([r - 18, g - 18, b - 18, 255])
    });
    let result = scan(&first, &[darker]);
    assert_eq!(result.aligned, 1);
    assert!(result.image == first);
}

#[test]
fn smaller_supporting_frames_keep_the_reference_resolution() {
    let reference = image::imageops::resize(
        &pattern(5),
        1600,
        1200,
        image::imageops::FilterType::Nearest,
    );
    let extra = image::imageops::resize(&reference, 800, 600, image::imageops::FilterType::Nearest);
    let result = rustyscan_core::scan_frames(vec![reference, extra]).unwrap();
    assert_eq!(result.aligned, 1);
    assert_eq!(result.image.dimensions(), (1600, 1200));
}

#[test]
fn finds_curved_artwork_when_the_paper_runs_out_of_frame() {
    // The sheet extends below the camera view. Its inner print has bowed edges.
    let img = RgbaImage::from_fn(384, 512, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let t = (x - 44.) / 296.;
        let arc = 4. * t * (1. - t);
        if y < 19. + x * 0.04 || x < 14. - y * 0.08 || x > 364. + y * 0.08 {
            Rgba([86, 81, 78, 255])
        } else if (44.0..340.).contains(&x) && y >= 62. - 8. * arc && y < 440. + 8. * arc {
            if (155. - 4. * arc..161. - 4. * arc).contains(&y) {
                Rgba([20, 20, 20, 255])
            } else {
                Rgba([112, 90, 72, 255])
            }
        } else {
            Rgba([220, 210, 196, 255])
        }
    });
    let scan = scan(&img, &[]);
    assert!(scan.cropped);
    let (w, h) = scan.image.dimensions();
    assert!(w.abs_diff(296) < 8 && h.abs_diff(378) < 10, "{w} by {h}");
    let mut rows = Vec::new();
    for x in 10..w - 10 {
        assert!(scan.image[(x, 6)][0] < 180 && scan.image[(x, h - 7)][0] < 180);
        rows.push((70..120).find(|&y| scan.image[(x, y)][0] < 50).unwrap());
    }
    assert!(rows.iter().max().unwrap() - rows.iter().min().unwrap() <= 3);
}

#[test]
fn warm_paper_lifts_midtones_without_clipping_whites() {
    let img = RgbaImage::from_fn(400, 300, |x, y| {
        if !(40..360).contains(&x) || !(30..270).contains(&y) {
            Rgba([220, 210, 196, 255])
        } else if x < 200 {
            Rgba([114, 109, 104, 255])
        } else {
            WHITE
        }
    });
    let out =
        rustyscan_core::adjust(&img, [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]]).unwrap();
    let [r, _, b, _] = out[(75, 100)].0;
    assert!(r > 114 && r.abs_diff(b) < 10);
    assert_eq!(out[(220, 100)], WHITE);
}

#[test]
fn reopening_rotations_preserves_pixels_and_crop_coordinates() {
    let original = pattern(17);
    let mut image = original.clone();
    let mut corners = [[0.125, 0.25], [0.875, 0.125], [0.75, 0.875], [0.25, 0.75]];
    let start = corners;
    for turns in 1..=4 {
        (image, corners) = rustyscan_core::rotate(&image, corners);
        assert!(image == rustyscan_core::orient(original.clone(), turns));
        assert!(rustyscan_core::adjust(&image, corners).is_some());
    }
    assert_eq!(corners, start);
}
