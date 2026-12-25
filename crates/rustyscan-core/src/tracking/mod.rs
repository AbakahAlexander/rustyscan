//! Follow complete, stable prints in small video frames and skip previously saved views.
use crate::{detection, Corners, Point, Quad, RgbaImage, FULL};
use image::imageops;

// Retain small text strokes so nearby samples can be aligned after camera motion.
const GRID: usize = 96;
const STABLE_FRAMES: usize = 4;
// Give a complete outline priority over a borderless view for about a second.
const FULL_VIEW_FRAMES: usize = 9;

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

    fn same_page(&self, other: &Self) -> bool {
        if self.matches(other) {
            return true;
        }
        if self
            .color
            .iter()
            .zip(other.color)
            .any(|(a, b)| (a - b).abs() > 32.)
        {
            return false;
        }
        // Full-frame captures have no page corners to cancel camera translation.
        // Align only a small displacement and normalize over the shared area.
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (ax, ay) = (dx.max(0) as usize, dy.max(0) as usize);
                let (bx, by) = ((-dx).max(0) as usize, (-dy).max(0) as usize);
                let width = GRID - dx.unsigned_abs() as usize;
                let height = GRID - dy.unsigned_abs() as usize;
                let (mut dot, mut a_norm, mut b_norm) = (0i32, 0i32, 0i32);
                for row in 0..height {
                    let a = &self.values[(row + ay) * GRID + ax..][..width];
                    let b = &other.values[(row + by) * GRID + bx..][..width];
                    for (&a, &b) in a.iter().zip(b) {
                        let (a, b) = (i32::from(a), i32::from(b));
                        dot += a * b;
                        a_norm += a * a;
                        b_norm += b * b;
                    }
                }
                // Searching offsets needs stronger agreement than the fixed
                // comparison, to keep similarly laid-out pages separate.
                if dot as f32 > 0.65 * (a_norm as f32).sqrt() * (b_norm as f32).sqrt() {
                    return true;
                }
            }
        }
        false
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
            for dy in 0..3 {
                for dx in 0..3 {
                    let pixel = image.get_pixel(x + dx, y + dy);
                    for i in 0..3 {
                        rgb[i] += pixel[i] as f32;
                    }
                    sum += pixel[0] as i16 + 2 * pixel[1] as i16 + pixel[2] as i16;
                }
            }
            values.push(sum / 36);
        }
    }
    let n = values.len() as f32;
    let color = rgb.map(|c| c / (9. * n));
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
        if image.width().min(image.height()) < 48 {
            self.restart_view();
            return Step::Searching;
        }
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
            if self.saved.iter().any(|(_, s)| s.same_page(&view.signature)) {
                seen = true;
                continue;
            }
            return self.track(view, STABLE_FRAMES);
        }
        if !seen {
            // Score inside the frame to keep the sharpness filter in bounds,
            // but save the whole image so no content is lost to a guessed crop.
            let w = image.width() as f32 - 3.;
            let h = image.height() as f32 - 3.;
            let frame = [
                Point::new(3., 3.),
                Point::new(w, 3.),
                Point::new(w, h),
                Point::new(3., h),
            ];
            if let Some(mut view) = measure(image, frame) {
                if self.saved.iter().any(|(_, s)| s.same_page(&view.signature)) {
                    seen = true;
                } else {
                    view.corners = FULL;
                    return self.track(view, FULL_VIEW_FRAMES);
                }
            }
        }
        self.streak = 0;
        self.candidate = None;
        if seen {
            Step::AlreadyScanned
        } else {
            Step::Searching
        }
    }

    fn track(&mut self, view: View, required: usize) -> Step {
        let same = self.candidate.as_ref().is_some_and(|old| {
            (old.corners == FULL) == (view.corners == FULL)
                && old
                    .corners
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
        Step::Tracking {
            corners,
            replace,
            capture: self.streak >= required,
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

    fn page(mut seed: u32) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(320, 240, Rgba([240, 240, 240, 255]));
        // Synthetic text: every page shares margins, line spacing and glyph
        // positions, while the individual strokes depend on the page number.
        for y in (24..216).step_by(20) {
            for x in (24..288).step_by(12) {
                for row in 0..5 {
                    for col in 0..3 {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        if seed >> 31 == 1 {
                            for dy in 0..2 {
                                for dx in 0..2 {
                                    image.put_pixel(
                                        x + col * 2 + dx,
                                        y + row * 2 + dy,
                                        Rgba([30, 30, 30, 255]),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        image
    }

    fn shifted(image: &RgbaImage, dx: i64, dy: i64) -> RgbaImage {
        let mut moved = RgbaImage::from_pixel(320, 240, Rgba([240, 240, 240, 255]));
        imageops::overlay(&mut moved, image, dx, dy);
        moved
    }

    #[test]
    fn slightly_shifted_borderless_pages_are_saved_only_once_in_order() {
        let mut tracker = Tracker::default();
        let second = page(2);
        let frames = [
            page(1),
            second.clone(),
            shifted(&second, 5, 3),
            shifted(&second, -4, -3),
        ];
        let mut saved = Vec::new();
        for (view, frame) in frames.iter().enumerate() {
            for _ in 0..FULL_VIEW_FRAMES + 2 {
                if ready(&mut tracker, frame) {
                    saved.push(view);
                    tracker.commit(saved.len());
                }
            }
        }
        assert_eq!(
            saved,
            [0, 1],
            "save the first and second pages, without shifted duplicates"
        );
        for dx in -5..=5 {
            for dy in -5..=5 {
                assert!(
                    matches!(
                        tracker.observe(&shifted(&second, dx, dy)),
                        Step::AlreadyScanned
                    ),
                    "duplicate at offset ({dx}, {dy})"
                );
            }
        }
    }

    #[test]
    fn borderless_pages_with_the_same_layout_and_different_strokes_stay_separate() {
        let mut tracker = Tracker::default();
        for seed in 1..=5 {
            let image = page(seed);
            for _ in 1..FULL_VIEW_FRAMES {
                assert!(!ready(&mut tracker, &image));
            }
            assert!(ready(&mut tracker, &image), "missing page {seed}");
            tracker.commit(seed as usize);
            assert!(matches!(tracker.observe(&image), Step::AlreadyScanned));
        }
    }

    #[test]
    fn borderless_view_requires_a_longer_pause_and_saves_once() {
        let mut tracker = Tracker::default();
        // Diagonal bands reach every edge without forming an internal rectangle.
        let full = RgbaImage::from_fn(240, 320, |x, y| {
            let v = if (x + y) % 32 < 16 { 48 } else { 194 };
            Rgba([v, v, v, 255])
        });
        for _ in 0..FULL_VIEW_FRAMES + 2 {
            assert!(matches!(tracker.observe(&desk()), Step::Searching));
        }
        for _ in 1..FULL_VIEW_FRAMES {
            assert!(!ready(&mut tracker, &full));
        }
        assert!(
            matches!(tracker.observe(&full), Step::Tracking{corners,capture:true,..} if corners==FULL)
        );
        tracker.commit(1);
        assert!(matches!(tracker.observe(&full), Step::AlreadyScanned));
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
