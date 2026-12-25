//! Encode scans and build lightweight previews for framing and the gallery.

use leptos::prelude::document;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlVideoElement};

fn surface(width: u32, height: u32) -> Result<CanvasRenderingContext2d, JsValue> {
    let canvas: HtmlCanvasElement = document().create_element("canvas")?.dyn_into()?;
    canvas.set_width(width);
    canvas.set_height(height);
    canvas
        .get_context("2d")?
        .ok_or(JsValue::NULL)?
        .dyn_into()
        .map_err(Into::into)
}

// Use a small copy for framing so the live view doesn't read full frames repeatedly.
pub fn frame(video: &HtmlVideoElement, limit: f64) -> Option<rustyscan_core::RgbaImage> {
    if video.ready_state() < 2 {
        return None;
    }
    let scale = limit / video.video_width().max(video.video_height()) as f64;
    let w = (video.video_width() as f64 * scale) as u32;
    let h = (video.video_height() as f64 * scale) as u32;
    let ctx = surface(w, h).ok()?;
    ctx.draw_image_with_html_video_element_and_dw_and_dh(video, 0., 0., w as f64, h as f64)
        .ok()?;
    let bytes = ctx
        .get_image_data(0., 0., w as f64, h as f64)
        .ok()?
        .data()
        .0;
    ctx.canvas()?.set_width(0);
    rustyscan_core::RgbaImage::from_raw(w, h, bytes)
}

pub fn outline(video: &HtmlVideoElement) -> Option<String> {
    let image = frame(video, 240.)?;
    Some(
        rustyscan_core::outline(&image)?
            .map(|(x, y)| format!("{},{}", 100. * x, 100. * y))
            .join(" "),
    )
}
