//! Process a single photo or combine several views of the same print locally.
mod alignment;
mod detection;
mod glare;
mod perspective;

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
    finish(combine(first.clone(), others))
}

// The browser can reuse the first frame and release the other shots before warping.
pub fn scan_frames(frames: Vec<RgbaImage>) -> Option<Scan> {
    let mut shots = frames.into_iter();
    let result = combine(shots.next()?, shots.as_slice());
    drop(shots);
    Some(finish(result))
}

fn combine(mut first: RgbaImage, others: &[RgbaImage]) -> (RgbaImage, usize, GrayImage) {
    let gray = thumbnail(&first);
    let size = Point::new(gray.width() as f32, gray.height() as f32);
    let scale = size.component_div(&Point::new(first.width() as f32, first.height() as f32));
    let mut views = Vec::new();
    if !others.is_empty() {
        let features = alignment::features(&gray);
        for frame in others.iter().take(4) {
            // Supporting shots may be smaller to keep five-shot capture within phone memory.
            let ratio = frame.width() as f32 * first.height() as f32
                / (frame.height() as f32 * first.width() as f32);
            if !(0.98..=1.02).contains(&ratio)
                || frame.width() < gray.width()
                || frame.height() < gray.height()
            {
                continue;
            }
            let next =
                imageops::grayscale(&imageops::thumbnail(frame, gray.width(), gray.height()));
            if let Some(map) = alignment::estimate(&features, &alignment::features(&next), size) {
                views.push(glare::View::new(
                    frame,
                    alignment::flow::Flow::new(map, &gray, &next),
                    &gray,
                    &next,
                ));
            }
        }
    }
    let aligned = views.len();
    if aligned == 0 {
        return (first, 0, gray);
    }
    glare::blend(&mut first, &views, scale);
    let outline = thumbnail(&first);
    (first, aligned, outline)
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
    let mut next = corners.map(|[x, y]| [1. - y, x]);
    next.rotate_right(1);
    (imageops::rotate90(image), next)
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
