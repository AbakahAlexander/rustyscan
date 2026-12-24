//! Favor darker readings where reflections move, fading out near frame edges.
use crate::{alignment::flow::Flow, Point};
use image::RgbaImage;

fn sample(img: &RgbaImage, p: Point) -> Option<([f32; 3], f32)> {
    let edge =
        p.x.min(p.y)
            .min(img.width() as f32 - 1. - p.x)
            .min(img.height() as f32 - 1. - p.y);
    if edge <= 0. || !p.x.is_finite() || !p.y.is_finite() {
        return None;
    }
    let (x, y) = (p.x as u32, p.y as u32);
    let rgb = std::array::from_fn(|i| {
        let row = |j| {
            img[(x, j)][i] as f32 * (1. - p.x.fract()) + img[(x + 1, j)][i] as f32 * p.x.fract()
        };
        row(y) * (1. - p.y.fract()) + row(y + 1) * p.y.fract()
    });
    Some((rgb, (edge / 16.).min(1.)))
}

use image::{GrayImage, Luma};

pub struct View<'a> {
    image: &'a RgbaImage,
    flow: Flow,
    scale: Point,
    mask: GrayImage,
    offset: f32,
}

impl<'a> View<'a> {
    pub fn new(image: &'a RgbaImage, flow: Flow, base: &GrayImage, next: &GrayImage) -> Self {
        let (w, h) = base.dimensions();
        let scale = Point::new(
            image.width() as f32 / w as f32,
            image.height() as f32 / h as f32,
        );
        let aligned = |x: u32, y: u32| {
            let p = flow.at(Point::new(x as f32, y as f32));
            if p.x < 0. || p.y < 0. {
                return None;
            }
            next.get_pixel_checked(p.x.round() as u32, p.y.round() as u32)
                .map(|v| base[(x, y)][0] as i16 - v[0] as i16)
        };
        // A global brightness change from auto-exposure is not a reflection.
        let mut differences = Vec::new();
        for y in (0..h).step_by(5) {
            for x in (0..w).step_by(5) {
                if let Some(d) = aligned(x, y) {
                    differences.push(d);
                }
            }
        }
        differences.sort_unstable();
        let offset = differences
            .get(differences.len() / 2)
            .copied()
            .unwrap_or(0)
            .clamp(-48, 48);
        // Require brightness to change across a patch. A single dark stroke
        // shifted by a pixel should never replace sharp print in the first shot.
        let delta = GrayImage::from_fn(w, h, |x, y| {
            let d = aligned(x, y).unwrap_or(offset) - offset;
            Luma([(128 + d).clamp(0, 255) as u8])
        });
        let mut mask = imageproc::filter::box_filter(&delta, 4, 4);
        for p in mask.pixels_mut() {
            p[0] = p[0].saturating_sub(148).saturating_mul(7);
        }
        Self {
            image,
            flow,
            scale,
            mask,
            offset: offset as f32,
        }
    }
}

pub fn blend(reference: &mut RgbaImage, views: &[View], scale: Point) {
    for (x, y, base) in reference.enumerate_pixels_mut() {
        let p = Point::new(x as f32, y as f32).component_mul(&scale);

        let mut sum = [0.; 3];
        let mut total = 0.;
        let mut opacity = 0f32;
        for view in views {
            let strength = view.mask[(p.x as u32, p.y as u32)][0] as f32 / 255.;
            if strength == 0. {
                continue;
            }
            let position = view.flow.at(p).component_mul(&view.scale);
            if let Some((rgb, edge)) = sample(view.image, position) {
                let color = rgb.map(|v| (v + view.offset).clamp(0., 255.));
                let light = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2];
                let weight = strength * edge * (-light / 15.).exp();
                for i in 0..3 {
                    sum[i] += color[i] * weight;
                }
                total += weight;
                opacity = opacity.max(strength * edge);
            }
        }
        if total == 0. {
            continue;
        }

        for i in 0..3 {
            base[i] = (base[i] as f32 * (1. - opacity) + opacity * sum[i] / total).round() as u8;
        }
    }
}
