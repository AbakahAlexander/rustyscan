//! Map the detected print to a rectangle using the longer opposite edges.
use crate::Quad;
use image::{Rgba, RgbaImage};
use imageproc::geometric_transformations::{warp_into, Interpolation, Projection};

pub fn straighten(img: &RgbaImage, q: Quad) -> Option<RgbaImage> {
    let side = |i: usize| (q[i] - q[(i + 1) % 4]).norm();
    let w = side(0).max(side(2)).round();
    let h = side(1).max(side(3)).round();
    let map = Projection::from_control_points(
        q.map(|p| (p.x, p.y)),
        [(0., 0.), (w, 0.), (w, h), (0., h)],
    )?;
    let mut out = RgbaImage::new(w as u32, h as u32);
    warp_into(
        img,
        &map,
        Interpolation::Bilinear,
        Rgba([0, 0, 0, 255]),
        &mut out,
    );
    Some(out)
}
