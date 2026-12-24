//! Find a printed picture inside a pale paper margin even when the sheet meets the frame.
use crate::{Point, Quad};
use image::GrayImage;
use nalgebra::{Matrix3, Vector3};

struct Side {
    coefficients: Vector3<f32>,
    length: f32,
}

impl Side {
    fn at(&self, x: f32) -> f32 {
        let t = x / self.length - 0.5;
        self.coefficients.dot(&Vector3::new(1., t, t * t))
    }
}

// Sample across a quiet strip of paper and keep the first darker edge.
// This skips the transition from a dark table to the outside of the sheet.
fn fit(gray: &GrayImage, vertical: bool, reverse: bool) -> Option<Side> {
    let (w, h) = gray.dimensions();
    let (length, depth) = if vertical { (h, w) } else { (w, h) };
    let mut points = Vec::new();
    for i in length / 8..length - length / 8 {
        let pixel = |j| {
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
        let diff = |j: u32| pixel(j - 2) - pixel(j + 2);
        let gap = (depth / 50).max(4);
        if let Some(j) = (gap..depth / 3).find(|&j| {
            diff(j) > 15. && pixel(j - 2) > 145. && (pixel(j - gap) - pixel(j - 2)).abs() < 14.
        }) {
            let peak = (j..=j + 3).max_by_key(|&k| diff(k) as i32)?;
            let d = if reverse { depth - 1 - peak } else { peak };
            points.push((i as f32 / length as f32 - 0.5, d as f32));
        }
    }
    let count = points.len();
    if count < length as usize / 3 {
        return None;
    }
    // A gentle quadratic lets the edge bow. Require agreement across the
    // whole side so a short line inside the artwork cannot set the crop.
    let mut best = 0;
    let mut curve = Vector3::zeros();
    let basis = |t: f32| Vector3::new(1., t, t * t);
    for a in (0..count / 3).step_by(count / 24 + 1) {
        for b in (count / 3..2 * count / 3).step_by(count / 24 + 1) {
            for c in (2 * count / 3..count).step_by(count / 24 + 1) {
                let [(x, u), (y, v), (z, w)] = [points[a], points[b], points[c]];
                if z - x < 0.4 || y - x < 0.1 || z - y < 0.1 {
                    continue;
                }
                let matrix = Matrix3::from_columns(&[basis(x), basis(y), basis(z)]).transpose();
                let Some(k) = matrix.lu().solve(&Vector3::new(u, v, w)) else {
                    continue;
                };
                if k.y.abs() > 0.42 * length as f32 || k.z.abs() > 0.28 * depth as f32 {
                    continue;
                }
                let votes = points
                    .iter()
                    .filter(|&&(t, d)| (basis(t).dot(&k) - d).abs() < 2.5)
                    .count();
                if votes > best {
                    best = votes;
                    curve = k;
                }
            }
        }
    }
    if best * 100 < length as usize * 34 {
        return None;
    }
    let mut lhs = Matrix3::zeros();
    let mut rhs = Vector3::zeros();
    for (t, d) in points {
        let r = basis(t);
        if (r.dot(&curve) - d).abs() < 2.5 {
            lhs += r * r.transpose();
            rhs += r * d;
        }
    }
    Some(Side {
        coefficients: lhs.lu().solve(&rhs)?,
        length: length as f32,
    })
}

pub(super) fn inside_margin(gray: &GrayImage) -> Option<Quad> {
    let l = fit(gray, true, false)?;
    let r = fit(gray, true, true)?;
    let t = fit(gray, false, false)?;
    let b = fit(gray, false, true)?;
    let cross = |x: &Side, y: &Side| {
        let mut p = Point::new(x.coefficients.x, y.coefficients.x);
        for _ in 0..8 {
            p = Point::new(x.at(p.y), y.at(p.x));
        }
        p
    };
    let q = [cross(&l, &t), cross(&r, &t), cross(&r, &b), cross(&l, &b)];
    let w = gray.width() as f32;
    let h = gray.height() as f32;
    let area = (q[2] - q[0]).perp(&(q[3] - q[1])) / 2.;
    (area > 0.27 * w * h
        && q.iter()
            .all(|p| p.x >= 0. && p.y >= 0. && p.x < w && p.y < h))
    .then_some(q)
}
