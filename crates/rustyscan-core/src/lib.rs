//! Process a single photo or combine several views of the same print locally.
mod alignment;
mod detection;
mod glare;
mod perspective;
pub mod tracking;

pub use image::RgbaImage;
use image::{imageops, GrayImage};
type Point = nalgebra::Vector2<f32>;
type Quad = [Point; 4];

pub struct Scan {
    pub image: RgbaImage,
    pub aligned: usize,
    pub cropped: bool,
    pub uncropped: Option<RgbaImage>,
    pub corners: Corners,
}

fn thumbnail(img: &RgbaImage) -> GrayImage {
    let (w, h) = img.dimensions();
    let ratio = (512. / w.max(h) as f32).min(1.);
    imageops::grayscale(&imageops::thumbnail(
        img,
        ((w as f32 * ratio) as u32).max(1),
        ((h as f32 * ratio) as u32).max(1),
    ))
}

pub fn scan(first: &RgbaImage, others: &[RgbaImage]) -> Scan {
    let mut sequence = Sequence::new(first.clone());
    for frame in others.iter().take(4) {
        sequence.add(frame.clone());
    }
    sequence.finish()
}

pub fn scan_frames(frames: Vec<RgbaImage>) -> Option<Scan> {
    let mut frames = frames.into_iter();
    let mut sequence = Sequence::new(frames.next()?);
    for frame in frames.take(4) {
        sequence.add(frame);
    }
    Some(sequence.finish())
}

// Align each corner while the user moves to the next one. Blending still
// sees every accepted view together, in the original capture order.
pub struct Sequence {
    first: RgbaImage,
    gray: GrayImage,
    features: Option<Vec<alignment::Feature>>,
    views: Vec<glare::View>,
}

impl Sequence {
    pub fn new(first: RgbaImage) -> Self {
        Self {
            gray: thumbnail(&first),
            first,
            features: None,
            views: Vec::new(),
        }
    }

    pub fn add(&mut self, frame: RgbaImage) {
        let gray = &self.gray;
        let ratio = frame.width() as f32 * self.first.height() as f32
            / (frame.height() as f32 * self.first.width() as f32);
        if self.views.len() >= 4
            || !(0.98..=1.02).contains(&ratio)
            || frame.width() < gray.width()
            || frame.height() < gray.height()
        {
            return;
        }
        let size = Point::new(gray.width() as f32, gray.height() as f32);
        let features = self
            .features
            .get_or_insert_with(|| alignment::features(gray));
        let next = imageops::grayscale(&imageops::thumbnail(&frame, gray.width(), gray.height()));
        if let Some(map) = alignment::estimate(features, &alignment::features(&next), size) {
            self.views.push(glare::View::new(
                frame,
                alignment::flow::Flow::new(map, gray, &next),
                gray,
                &next,
            ));
        }
    }

    pub fn finish(self) -> Scan {
        let Self {
            mut first,
            mut gray,
            views,
            ..
        } = self;
        let aligned = views.len();
        if aligned > 0 {
            let size = Point::new(gray.width() as f32, gray.height() as f32);
            let scale =
                size.component_div(&Point::new(first.width() as f32, first.height() as f32));
            glare::blend(&mut first, &views, scale);
            drop(views);
            gray = thumbnail(&first);
        }
        finish((first, aligned, gray))
    }
}

fn finish((combined, aligned, outline): (RgbaImage, usize, GrayImage)) -> Scan {
    let size = Point::new(outline.width() as f32, outline.height() as f32);
    let corners = detection::detect(&outline)
        .map(|q| q.map(|p| [(p.x / size.x) as f64, (p.y / size.y) as f64]))
        .unwrap_or(FULL);
    if corners != FULL {
        if let Some(image) = adjust(&combined, corners) {
            return Scan {
                aligned,
                cropped: true,
                image,
                uncropped: Some(combined),
                corners,
            };
        }
    }
    Scan {
        aligned,
        cropped: false,
        image: combined,
        uncropped: None,
        corners: FULL,
    }
}

// Clockwise from the top left. Fractions stay valid as the screen resizes.
pub type Corners = [[f64; 2]; 4];
pub const FULL: Corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];

pub fn adjust(image: &RgbaImage, corners: Corners) -> Option<RgbaImage> {
    if corners == FULL {
        return Some(image.clone());
    }
    if !corners.iter().flatten().all(|v| (0.0..=1.0).contains(v)) {
        return None;
    }
    let q = corners.map(|[x, y]| {
        Point::new(
            x as f32 * image.width() as f32,
            y as f32 * image.height() as f32,
        )
    });
    // Crossed or nearly flat sides cannot define a stable perspective correction.
    for i in 0..4 {
        let u = q[(i + 1) % 4] - q[i];
        let v = q[(i + 2) % 4] - q[(i + 1) % 4];
        if u.norm() < 4. || u.perp(&v) < 0.08 * u.norm() * v.norm() {
            return None;
        }
    }
    perspective::straighten(image, q)
}

pub fn rotate(image: &RgbaImage, corners: Corners) -> (RgbaImage, Corners) {
    (imageops::rotate90(image), rotate_corners(corners))
}

// Reopen an edited scan directly in its saved orientation.
pub fn orient(image: RgbaImage, turns: u8) -> RgbaImage {
    match turns % 4 {
        1 => imageops::rotate90(&image),
        2 => imageops::rotate180(&image),
        3 => imageops::rotate270(&image),
        _ => image,
    }
}

pub fn rotate_corners(corners: Corners) -> Corners {
    let mut next = corners.map(|[x, y]| [1. - y, x]);
    next.rotate_right(1);
    next
}

// Return fractions so the browser can draw the outline at any display size.
pub fn outline(image: &RgbaImage) -> Option<[(f32, f32); 4]> {
    let gray = thumbnail(image);
    detection::detect(&gray)
        .map(|q| q.map(|p| (p.x / gray.width() as f32, p.y / gray.height() as f32)))
}

// Keep gallery previews small without allocating another full-size browser canvas.
pub fn gallery_thumbnail(image: &RgbaImage) -> RgbaImage {
    let scale = 108. / image.width().max(image.height()) as f32;
    imageops::thumbnail(
        image,
        (image.width() as f32 * scale).max(1.) as u32,
        (image.height() as f32 * scale).max(1.) as u32,
    )
}
