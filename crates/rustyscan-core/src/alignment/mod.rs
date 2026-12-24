//! Match distinctive points and reject pairs that disagree about camera movement.
use crate::Point;
use image::GrayImage;
use nalgebra::{SMatrix, SVector};
pub mod flow;

pub struct Feature {
    p: Point,
    bits: [u64; 4],
}

fn random(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed >> 8
}

pub fn features(gray: &GrayImage) -> Vec<Feature> {
    let (w, h) = gray.dimensions();
    if w.min(h) < 40 {
        return Vec::new();
    }
    let img = image::imageops::blur(gray, 1.);
    let at = |x: i32, y: i32| img[(x as u32, y as u32)][0] as f32;
    let mut corners = Vec::new();
    // Harris response distinguishes corners from long edges and flat patches.
    for y in (16..h as i32 - 16).step_by(2) {
        for x in (16..w as i32 - 16).step_by(2) {
            let (mut a, mut b, mut c) = (0., 0., 0.);
            for j in [y - 2, y, y + 2] {
                for i in [x - 2, x, x + 2] {
                    let u = at(i + 1, j) - at(i - 1, j);
                    let v = at(i, j + 1) - at(i, j - 1);
                    a += u * u;
                    b += u * v;
                    c += v * v;
                }
            }
            let score = a * c - b * b - 0.04 * (a + c) * (a + c);
            if score > 50000. {
                corners.push((score, x, y));
            }
        }
    }
    corners.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Feature> = Vec::new();
    let mut seed = 73;
    // Use the same comparison pairs for every shot, rotated to local brightness.
    let pairs: [[f32; 4]; 256] =
        std::array::from_fn(|_| std::array::from_fn(|_| (random(&mut seed) % 21) as f32 - 10.));
    for (_, x, y) in corners {
        let p = Point::new(x as f32, y as f32);
        if out.iter().any(|f| (f.p - p).norm_squared() < 64.) {
            continue;
        }
        let mut moment = Point::zeros();
        for dy in -9..=9 {
            for dx in -9..=9 {
                if dx * dx + dy * dy <= 81 {
                    moment += Point::new(dx as f32, dy as f32) * at(x + dx, y + dy);
                }
            }
        }
        let (sin, cos) = moment.y.atan2(moment.x).sin_cos();
        let sample = |u: f32, v: f32| {
            at(
                x + (cos * u - sin * v).round() as i32,
                y + (sin * u + cos * v).round() as i32,
            )
        };
        let mut bits = [0; 4];
        for (i, &[a, b, c, d]) in pairs.iter().enumerate() {
            if sample(a, b) < sample(c, d) {
                bits[i / 64] |= 1 << (i % 64);
            }
        }
        out.push(Feature { p, bits });
        if out.len() == 400 {
            break;
        }
    }
    out
}

type Pair = (Point, Point);
pub struct Map(SVector<f32, 8>);
impl Map {
    pub fn apply(&self, p: Point) -> Point {
        let m = &self.0;
        let (x, y) = (p.x, p.y);
        Point::new(m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
            / (m[6] * x + m[7] * y + 1.)
    }
}

// Solve for the eight free entries of the projective map in double precision.
fn fit(pairs: &[Pair]) -> Option<Map> {
    let mut lhs = SMatrix::<f64, 8, 8>::zeros();
    let mut rhs = SVector::<f64, 8>::zeros();
    for &(p, q) in pairs {
        let (x, y, u, v) = (p.x as f64, p.y as f64, q.x as f64, q.y as f64);
        for (row, t) in [
            ([x, y, 1., 0., 0., 0., -x * u, -y * u], u),
            ([0., 0., 0., x, y, 1., -x * v, -y * v], v),
        ] {
            let r = SVector::from(row);
            lhs += r * r.transpose();
            rhs += r * t;
        }
    }
    Some(Map(lhs.lu().solve(&rhs)?.cast()))
}

pub fn estimate(a: &[Feature], b: &[Feature], size: Point) -> Option<Map> {
    let mut matches = Vec::new();
    for f in a {
        let mut best = (257, Point::zeros());
        let mut second = 257;
        for g in b {
            let d = (0..4)
                .map(|i| (f.bits[i] ^ g.bits[i]).count_ones())
                .sum::<u32>();
            if d < best.0 {
                second = best.0;
                best = (d, g.p);
            } else {
                second = second.min(d);
            }
        }
        if best.0 < 75 && best.0 * 5 < second * 4 {
            matches.push((f.p, best.1));
        }
    }
    if matches.len() < 10 {
        return None;
    }
    let mut seed = 37;
    let mut best = Vec::new();
    // RANSAC keeps the largest group explained by one camera movement.
    for _ in 0..350 {
        let subset: [Pair; 4] =
            std::array::from_fn(|_| matches[random(&mut seed) as usize % matches.len()]);
        let Some(map) = fit(&subset) else { continue };
        let good: Vec<_> = matches
            .iter()
            .copied()
            .filter(|&(p, q)| (map.apply(p) - q).norm_squared() < 9.)
            .collect();
        if good.len() > best.len() {
            best = good;
        }
        if best.len() * 10 >= matches.len() * 9 {
            break;
        }
    }
    if best.len() < 10 || best.len() * 3 < matches.len() {
        return None;
    }
    let mut low = size;
    let mut high = Point::zeros();
    for &(p, _) in &best {
        low = low.inf(&p);
        high = high.sup(&p);
    }
    if (high - low).component_div(&size).min() < 0.24 {
        return None;
    }
    let map = fit(&best)?;
    for p in [
        Point::zeros(),
        Point::new(size.x, 0.),
        size,
        Point::new(0., size.y),
    ] {
        let q = map.apply(p);
        if !q.iter().all(|v| v.is_finite()) || (p - q).norm() > size.norm() * 0.55 {
            return None;
        }
    }
    Some(map)
}
