//! Correct small shifts caused by a curved print using nearby patches.
use super::{Map, Point};
use image::GrayImage;

const STEP: usize = 32;
pub struct Flow {
    map: Map,
    shifts: Vec<Point>,
    cols: usize,
}

fn residual(a: &GrayImage, b: &GrayImage, p: Point, q: Point) -> Point {
    let mut best = (f32::INFINITY, Point::zeros());
    for dy in -3..=3 {
        for dx in -3..=3 {
            // Subtract each patch's mean brightness change before scoring motion.
            let mut diffs = [0f32; 49];
            let mut index = 0;
            for j in -3..=3 {
                for i in -3..=3 {
                    let x = a[((p.x as i32 + i) as u32, (p.y as i32 + j) as u32)][0];
                    let y = b[(
                        (q.x.round() as i32 + i + dx) as u32,
                        (q.y.round() as i32 + j + dy) as u32,
                    )][0];
                    diffs[index] = x as f32 - y as f32;
                    index += 1;
                }
            }
            let mean = (diffs.iter().sum::<f32>() / 49.).clamp(-48., 48.);
            let mut cost = diffs.iter().map(|v| (v - mean).abs().min(40.)).sum::<f32>();
            let shift = Point::new(dx as f32, dy as f32);
            cost += shift.norm_squared() * 18.;
            if cost < best.0 {
                best = (cost, shift);
            }
        }
    }
    if best.0 > 750. {
        Point::zeros()
    } else {
        best.1 + q.map(f32::round) - q
    }
}

impl Flow {
    pub fn new(map: Map, a: &GrayImage, b: &GrayImage) -> Self {
        let cols = a.width() as usize / STEP + 2;
        let rows = a.height() as usize / STEP + 2;
        let mut shifts = vec![Point::zeros(); cols * rows];
        let inside = |p: Point| {
            p.x >= 7. && p.y >= 7. && p.x < a.width() as f32 - 7. && p.y < a.height() as f32 - 7.
        };
        for (i, s) in shifts.iter_mut().enumerate() {
            let p = Point::new((i % cols * STEP) as f32, (i / cols * STEP) as f32);
            let q = map.apply(p);
            if inside(p) && inside(q) {
                *s = residual(a, b, p, q);
            }
        }
        Self { map, shifts, cols }
    }

    pub fn at(&self, p: Point) -> Point {
        let g = p / STEP as f32;
        let i = g.y as usize * self.cols + g.x as usize;
        let row = |k: usize| self.shifts[k].lerp(&self.shifts[k + 1], g.x.fract());
        self.map.apply(p) + row(i).lerp(&row(i + self.cols), g.y.fract())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn local_shift_fades_between_grid_points() {
        let reference = GrayImage::from_fn(128, 128, |x, y| {
            Luma([((x * 73 + y * 41 + x * y) % 251) as u8])
        });
        let mut bent = reference.clone();
        for y in 52..76 {
            for x in 52..76 {
                bent[(x + 2, y - 1)] = reference[(x, y)];
            }
        }
        let identity = Map([1., 0., 0., 0., 1., 0., 0., 0.].into());
        let flow = Flow::new(identity, &reference, &bent);
        assert_eq!(flow.at(Point::new(64., 64.)), Point::new(66., 63.));
        assert_eq!(flow.at(Point::new(80., 64.)), Point::new(81., 63.5));
        assert_eq!(flow.at(Point::new(96., 64.)), Point::new(96., 64.));
    }
}
