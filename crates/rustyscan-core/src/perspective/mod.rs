//! Straighten the print and compensate for gentle bends along its edges.
use crate::{Point, Quad};
use image::{Rgba, RgbaImage};
use imageproc::geometric_transformations::{warp_into_with, Interpolation, Projection};

fn read(img: &RgbaImage, p: Point) -> Option<[u8; 3]> {
    if p.x < 0. || p.y < 0. {
        return None;
    }
    let [r, g, b, _] = img
        .get_pixel_checked(p.x.round() as u32, p.y.round() as u32)?
        .0;
    Some([r, g, b])
}

fn brightness([r, g, b]: [u8; 3]) -> f32 {
    (r as f32 + 2. * g as f32 + b as f32) * 0.25
}

// Measure the displacement from a straight chord at several points. Only
// accept a bow when most samples agree, so internal patterns cannot pull it.
fn bend(img: &RgbaImage, a: Point, b: Point) -> Point {
    let side = b - a;
    let normal = Point::new(-side.y, side.x).normalize();
    let step = (side.norm() / 800.).max(0.5);
    let mut heights = Vec::new();
    for i in 5..36 {
        let t = i as f32 / 40.;
        let p = a + side * t;
        let sample = |j: i32| read(img, p + normal * (step * j as f32)).map(brightness);
        let mut best = 18.;
        let mut offset = None;
        for j in -26..=26 {
            if let (Some(outside), Some(inside)) = (sample(j - 2), sample(j + 2)) {
                let contrast = (outside - inside).abs() / (1. + 0.02 * j.abs() as f32);
                if contrast > best {
                    best = contrast;
                    offset = Some(j as f32 * step / (4. * t * (1. - t)));
                }
            }
        }
        if let Some(h) = offset {
            heights.push(h);
        }
    }
    if heights.len() < 19 {
        return Point::zeros();
    }
    heights.sort_by(f32::total_cmp);
    let h = heights[heights.len() / 2];
    let agreement = heights
        .iter()
        .filter(|&&x| (x - h).abs() < 4. * step)
        .count();
    if agreement < 18 || h.abs() < 2. * step || h.abs() > side.norm() * 0.035 {
        return Point::zeros();
    }
    normal * h
}

// Estimate the color of the surrounding paper only when a consistent,
// nearly neutral margin exists on at least three sides.
fn paper_white(img: &RgbaImage, q: Quad, bows: Quad) -> Option<[f32; 3]> {
    let mut samples = Vec::new();
    let mut sides = 0;
    for i in 0..4 {
        let side = q[(i + 1) % 4] - q[i];
        let outward = Point::new(side.y, -side.x) * 0.02;
        let start = samples.len();
        for j in 1..20 {
            let t = j as f32 / 20.;
            let p = q[i] + side * t + bows[i] * (4. * t * (1. - t)) + outward;
            if let Some(rgb) = read(img, p) {
                let lo = *rgb.iter().min()?;
                let hi = *rgb.iter().max()?;
                if lo >= 160 && hi - lo <= 36 {
                    samples.push(rgb);
                }
            }
        }
        if samples.len() - start >= 14 {
            sides += 1;
        }
    }
    if sides < 3 {
        return None;
    }
    samples.sort_by_key(|v| v[1]);
    if samples[samples.len() * 3 / 4][1] - samples[samples.len() / 4][1] > 30 {
        return None;
    }
    Some(samples[samples.len() / 2].map(f32::from))
}

fn balance(img: &mut RgbaImage, white: [f32; 3]) {
    // Lift midtones gently while keeping black and saturated highlights fixed.
    let tables: [[u8; 256]; 3] = white.map(|channel| {
        let gain = (238. / channel - 1.).clamp(-0.04, 0.24);
        std::array::from_fn(|i| {
            let v = i as f32;
            (v + gain * v * (1. - v / 255.) * 2.).round() as u8
        })
    });
    for px in img.pixels_mut() {
        for i in 0..3 {
            px[i] = tables[i][px[i] as usize];
        }
    }
}

pub fn straighten(img: &RgbaImage, q: Quad) -> Option<RgbaImage> {
    if img.width() < 4 || img.height() < 4 {
        return None;
    }
    let side = |i: usize| (q[i] - q[(i + 1) % 4]).norm();
    let w = side(0).max(side(2)).round();
    let h = side(1).max(side(3)).round();
    let map = Projection::from_control_points(
        [(0., 0.), (w, 0.), (w, h), (0., h)],
        q.map(|p| (p.x, p.y)),
    )?;
    let bows: Quad = std::array::from_fn(|i| bend(img, q[i], q[(i + 1) % 4]));
    let mut out = RgbaImage::new(w as u32, h as u32);
    // Combine the two corrections in one sampling pass to preserve fine text.
    let mapping = |x: f32, y: f32| {
        let (u, v) = (x / w, y / h);
        let (sx, sy) = map * (x, y);
        let shift = bows[0].lerp(&bows[2], v) * (4. * u * (1. - u))
            + bows[3].lerp(&bows[1], u) * (4. * v * (1. - v));
        (
            (sx + shift.x).clamp(1., img.width() as f32 - 3.),
            (sy + shift.y).clamp(1., img.height() as f32 - 3.),
        )
    };
    warp_into_with(
        img,
        mapping,
        Interpolation::Bicubic,
        Rgba([0, 0, 0, 255]),
        &mut out,
    );
    if let Some(white) = paper_white(img, q, bows) {
        balance(&mut out, white);
    }
    Some(out)
}
