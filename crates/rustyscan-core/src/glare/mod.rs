//! Favor darker readings where reflections move, fading out near frame edges.
use crate::{alignment::flow::Flow, Point};
use image::{Rgba, RgbaImage};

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

pub fn blend(reference: &RgbaImage, views: &[(&RgbaImage, Flow)], scale: Point) -> RgbaImage {
    RgbaImage::from_fn(reference.width(), reference.height(), |x, y| {
        let p = Point::new(x as f32, y as f32).component_mul(&scale);
        let base = reference[(x, y)].0;
        let mut sum = [0.; 3];
        let mut total = 0.;
        let mut add = |rgb: [f32; 3], confidence: f32| {
            let light = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
            let weight = confidence * (-light / 15.).exp();
            for i in 0..3 {
                sum[i] += rgb[i] * weight;
            }
            total += weight;
        };
        add([base[0] as f32, base[1] as f32, base[2] as f32], 1.);
        for (img, flow) in views {
            if let Some((color, confidence)) = sample(img, flow.at(p).component_div(&scale)) {
                add(color, confidence);
            }
        }
        let [r, g, b] = sum.map(|v| (v / total).round() as u8);
        Rgba([r, g, b, 255])
    })
}
