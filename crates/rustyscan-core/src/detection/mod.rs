//! Find the largest print whose four sides follow visible edges.

use crate::{Point, Quad};
use image::GrayImage;
use imageproc::{
    contours::find_contours, distance_transform::Norm, edges::canny, morphology::close,
};

fn support(edges: &GrayImage, a: Point, b: Point) -> f32 {
    let hits = (0..64)
        .filter(|i| {
            let p = a + (b - a) * (*i as f32 / 64.);
            (-3..=3).any(|dy| {
                (-3..=3).any(|dx| {
                    edges
                        .get_pixel_checked((p.x as i32 + dx) as u32, (p.y as i32 + dy) as u32)
                        .is_some_and(|v| v[0] != 0)
                })
            })
        })
        .count();
    hits as f32 / 64.
}

pub fn detect(gray: &GrayImage) -> Option<Quad> {
    if gray.width().min(gray.height()) < 48 {
        return None;
    }
    candidates(gray, 0.22)
        .into_iter()
        .next()
        .or_else(|| paper::inside_margin(gray))
        .or_else(|| border_lines(gray))
}

pub(crate) fn candidates(gray: &GrayImage, min_area: f32) -> Vec<Quad> {
    let (w, h) = gray.dimensions();

    let edges = canny(gray, 28., 72.);
    let joined = close(&edges, Norm::LInf, 2);
    let mut found = Vec::new();
    for contour in find_contours::<i32>(&joined) {
        if contour.points.len() < w.min(h) as usize {
            continue;
        }
        // The user frames the print upright. Search along the four diagonals.
        let q = [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(dx, dy)| {
            let p = contour
                .points
                .iter()
                .max_by_key(|p| p.x * dx + p.y * dy)
                .unwrap();
            Point::new(p.x as f32, p.y as f32)
        });
        let area = (q[2] - q[0]).perp(&(q[3] - q[1])).abs() / 2.;
        if area < min_area * (w * h) as f32 {
            continue;
        }
        let mut confidence = 1f32;
        for i in 0..4 {
            let a = q[i];
            let b = q[(i + 1) % 4];
            let c = q[(i + 2) % 4];
            if (b - a).norm() < 0.2 * w.min(h) as f32
                || (b - a).normalize().dot(&(c - b).normalize()).abs() > 0.65
            {
                confidence = 0.;
                break;
            }
            confidence = confidence.min(support(&edges, a, b));
        }

        if confidence >= 0.72 {
            found.push((area * confidence, q));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|(_, q)| q).collect()
}

// A pale or patterned print can have gaps in its outline. Fit the four sides
// separately using the first sustained brightness change from each margin.
fn border_lines(gray: &GrayImage) -> Option<Quad> {
    let (w, h) = gray.dimensions();
    let side = |vertical: bool, reverse: bool| -> Option<(f32, f32)> {
        let (length, depth) = if vertical { (h, w) } else { (w, h) };
        let mut points = Vec::new();
        for i in length / 10..length - length / 10 {
            let pixel = |j: u32| {
                let d = if reverse { depth - 1 - j } else { j };
                let value = |k| {
                    if vertical {
                        gray[(d, k)][0]
                    } else {
                        gray[(k, d)][0]
                    }
                };
                (value(i - 1) as f32 + value(i) as f32 + value(i + 1) as f32) / 3.
            };
            let gradient = |j| (pixel(j + 2) - pixel(j - 2)).abs();
            if let Some(j) = (2..depth / 3).find(|&j| gradient(j) > 18.) {
                let peak = (j..=j + 3).max_by_key(|&k| gradient(k) as u16).unwrap();
                points.push((
                    i as f32,
                    if reverse { depth - 1 - peak } else { peak } as f32,
                ));
            }
        }
        let mut line = (0., 0.);
        let mut votes = 0;
        for &(x, y) in points.iter().step_by(9) {
            for &(u, v) in points.iter().step_by(11) {
                if u - x < (length as f32) * 0.3 {
                    continue;
                }
                let m = (v - y) / (u - x);
                if m.abs() > 0.42 {
                    continue;
                }
                let b = y - m * x;
                let n = points
                    .iter()
                    .filter(|&&(i, j)| (i * m + b - j).abs() < 3.)
                    .count();
                if n > votes {
                    votes = n;
                    line = (m, b);
                }
            }
        }
        if votes * 100 < length as usize * 40 {
            return None;
        }
        let (mut sx, mut sy, mut xx, mut xy) = (0., 0., 0., 0.);
        for (x, y) in points {
            if (x * line.0 + line.1 - y).abs() < 3. {
                sx += x;
                sy += y;
                xx += x * x;
                xy += x * y;
            }
        }
        let n = votes as f32;
        let m = (n * xy - sx * sy) / (n * xx - sx * sx);
        Some((m, (sy - m * sx) / n))
    };
    let (l, r, t, b) = (
        side(true, false)?,
        side(true, true)?,
        side(false, false)?,
        side(false, true)?,
    );
    let cross = |(a, b): (f32, f32), (c, d): (f32, f32)| {
        let x = (a * d + b) / (1. - a * c);
        Point::new(x, c * x + d)
    };
    let q = [cross(l, t), cross(r, t), cross(r, b), cross(l, b)];
    q.iter()
        .all(|p| p.x >= 0. && p.y >= 0. && p.x < w as f32 && p.y < h as f32)
        .then_some(q)
}
mod paper;
