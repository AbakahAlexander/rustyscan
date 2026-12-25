//! Follow complete, stable prints in small video frames and skip previously saved views.
use crate::{detection, Corners, Quad, RgbaImage};
use image::imageops;

const GRID: usize = 64;
const STABLE_FRAMES: usize = 4;

struct Signature {
    values: Vec<i16>,
    color: [f32; 3],
    norm: f32,
}

struct View {
    corners: Corners,
    signature: Signature,
    sharpness: f32,
}

impl Signature {
    // Compare the print in its own coordinates so camera translation and changes
    // in the area outside its edges don't turn one print into several scans.
    fn matches(&self, other: &Self) -> bool {
        if self
            .color
            .iter()
            .zip(other.color)
            .any(|(a, b)| (a - b).abs() > 32.)
        {
            return false;
        }
        let dot = self
            .values
            .iter()
            .zip(&other.values)
            .map(|(&a, &b)| i32::from(a) * i32::from(b))
            .sum::<i32>();
        dot as f32 > 0.60 * self.norm * other.norm
    }
}

fn measure(image: &RgbaImage, q: Quad) -> Option<View> {
    let (w, h) = (image.width() as f32, image.height() as f32);
    if q.iter()
        .any(|p| p.x < 2. || p.y < 2. || p.x >= w - 2. || p.y >= h - 2.)
    {
        return None;
    }
    let mut rgb = [0f32; 3];
    let mut values = Vec::with_capacity(GRID * GRID);
    let mut sharpness = 0.;
    for row in 0..GRID {
        let v = 0.04 + 0.92 * (row as f32 + 0.5) / GRID as f32;
        let left = q[0].lerp(&q[3], v);
        let right = q[1].lerp(&q[2], v);
        for col in 0..GRID {
            let u = 0.04 + 0.92 * (col as f32 + 0.5) / GRID as f32;
            let p = left.lerp(&right, u);
            let (x, y) = (p.x as u32, p.y as u32);
            let at = |x, y| image.get_pixel(x, y)[1] as f32;
            let lap = 4. * at(x, y) - at(x - 1, y) - at(x + 1, y) - at(x, y - 1) - at(x, y + 1);
            sharpness += lap * lap;
            let mut sum = 0;
            for dy in 0..2 {
                for dx in 0..2 {
                    let pixel = image.get_pixel(x + dx, y + dy);
                    for i in 0..3 {
                        rgb[i] += pixel[i] as f32;
                    }
                    sum += pixel[0] as i16 + 2 * pixel[1] as i16 + pixel[2] as i16;
                }
            }
            values.push(sum / 16);
        }
    }
    let n = values.len() as f32;
    let color = rgb.map(|c| c / (4. * n));
    let mean = (color[0] + 2. * color[1] + color[2]) / 4.;
    let mut contrast = 0.;
    for value in &mut values {
        *value -= mean as i16;
        contrast += value.abs() as f32 / n;
    }
    if contrast < 2. || sharpness / n < 8. || !(12.0..=252.0).contains(&mean) {
        return None;
    }
    // Suppress shared line spacing on pages of text. Keep some row contrast
    // for prints with horizontal bands and compare the remaining pattern.
    for row in values.chunks_exact_mut(GRID) {
        let average = row.iter().map(|&v| i32::from(v)).sum::<i32>() / GRID as i32;
        for v in row {
            *v -= (average * 4 / 5) as i16;
        }
    }
    let norm = (values.iter().map(|&v| i32::from(v).pow(2)).sum::<i32>() as f32).sqrt();
    Some(View {
        corners: q.map(|p| [(p.x / w) as f64, (p.y / h) as f64]),
        signature: Signature {
            values,
            color,
            norm,
        },
        sharpness,
    })
}

#[derive(Default)]
pub struct Tracker {
    saved: Vec<(usize, Signature)>,
    candidate: Option<View>,
    streak: usize,
}

pub enum Step {
    Searching,
    AlreadyScanned,
    Tracking {
        corners: Corners,
        replace: bool,
        capture: bool,
    },
}

impl Tracker {
    // Process one item at a time, left to right within a row. A saved item
    // stays excluded while the other prints in an album are being scanned.
    pub fn observe(&mut self, image: &RgbaImage) -> Step {
        let gray = imageops::grayscale(image);
        let mut prints: Vec<Quad> = Vec::new();
        for q in detection::candidates(&gray, 0.09) {
            let center = (q[0] + q[2]) * 0.5;
            if prints
                .iter()
                .any(|r| (0..4).all(|i| (r[(i + 1) % 4] - r[i]).perp(&(center - r[i])) >= 0.))
            {
                continue;
            }
            prints.push(q);
        }
        prints.sort_by_key(|q| {
            (
                (q[0].y / (image.height() as f32 * 0.2)) as u32,
                q[0].x as u32,
            )
        });
        let mut seen = false;
        for q in prints {
            let Some(view) = measure(image, q) else {
                continue;
            };
            if self.saved.iter().any(|(_, s)| s.matches(&view.signature)) {
                seen = true;
                continue;
            }
            let same = self.candidate.as_ref().is_some_and(|old| {
                old.corners
                    .iter()
                    .flatten()
                    .zip(view.corners.iter().flatten())
                    .all(|(a, b)| (a - b).abs() < 0.035)
                    && old.signature.matches(&view.signature)
            });
            self.streak = if same { self.streak + 1 } else { 1 };
            let replace = !same
                || self
                    .candidate
                    .as_ref()
                    .is_some_and(|old| view.sharpness > old.sharpness);
            let corners = view.corners;
            if replace {
                self.candidate = Some(view);
            }
            return Step::Tracking {
                corners,
                replace,
                capture: self.streak >= STABLE_FRAMES,
            };
        }
        self.streak = 0;
        self.candidate = None;
        if seen {
            Step::AlreadyScanned
        } else {
            Step::Searching
        }
    }

    pub fn restart_view(&mut self) {
        self.candidate = None;
        self.streak = 0;
    }

    pub fn forget(&mut self, id: usize) {
        self.saved.retain(|(key, _)| *key != id);
    }

    pub fn commit(&mut self, id: usize) {
        if let Some(view) = self.candidate.take() {
            self.saved.push((id, view.signature));
        }
        self.streak = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn desk() -> RgbaImage {
        RgbaImage::from_pixel(320, 240, Rgba([31, 40, 52, 255]))
    }

    fn print(image: &mut RgbaImage, x: u32, number: u32) {
        let mut seed = number;
        for y in 30..210 {
            for col in 0..120 {
                if col % 6 == 0 && y % 10 == 0 {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                }
                let v = if (10..110).contains(&col)
                    && (50..190).contains(&y)
                    && y % 10 < 4
                    && seed >> 31 == 1
                {
                    20
                } else {
                    240
                };
                image.put_pixel(x + col, y, Rgba([v, v, v, 255]));
            }
        }
    }

    fn ready(tracker: &mut Tracker, image: &RgbaImage) -> bool {
        matches!(tracker.observe(image), Step::Tracking { capture: true, .. })
    }

    #[test]
    fn interrupted_or_moving_frames_do_not_trigger_capture() {
        let mut t = Tracker::default();
        for x in [15, 35, 55, 75, 100, 100, 100] {
            let mut image = desk();
            print(&mut image, x, 1);
            assert!(!ready(&mut t, &image));
        }
        assert!(matches!(t.observe(&desk()), Step::Searching));
        let mut image = desk();
        print(&mut image, 100, 1);
        for _ in 1..STABLE_FRAMES {
            assert!(!ready(&mut t, &image));
        }
        assert!(ready(&mut t, &image));
    }

    #[test]
    fn two_cards_and_a_revisit_produce_only_two_scans() {
        let mut t = Tracker::default();
        let mut image = desk();
        print(&mut image, 20, 1);
        print(&mut image, 180, 2);
        for id in 1..=2 {
            for _ in 1..STABLE_FRAMES {
                assert!(!ready(&mut t, &image));
            }
            assert!(ready(&mut t, &image));
            t.commit(id);
        }
        let mut moved = desk();
        print(&mut moved, 112, 1);
        assert!(matches!(t.observe(&moved), Step::AlreadyScanned));
        assert!(matches!(t.observe(&image), Step::AlreadyScanned));
        t.restart_view();
        assert!(matches!(t.observe(&moved), Step::AlreadyScanned));
        t.forget(1);
        assert!(matches!(t.observe(&moved), Step::Tracking { .. }));
    }

    #[test]
    fn changing_content_at_the_same_position_is_a_new_page() {
        let mut t = Tracker::default();
        for n in 1..=5 {
            let mut image = desk();
            print(&mut image, 100, n);
            for _ in 1..STABLE_FRAMES {
                assert!(!ready(&mut t, &image));
            }
            assert!(ready(&mut t, &image));
            t.commit(n as usize);
        }
    }
}
