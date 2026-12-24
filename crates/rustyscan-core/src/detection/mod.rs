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
    let (w, h) = gray.dimensions();
    if w.min(h) < 48 {
        return None;
    }
    let edges = canny(gray, 28., 72.);
    let joined = close(&edges, Norm::LInf, 2);
    let mut best = None;
    let mut score = 0.;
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
        if area < 0.22 * (w * h) as f32 || area < score {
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

        if confidence >= 0.72 && area * confidence > score {
            score = area * confidence;
            best = Some(q);
        }
    }
    best
}
