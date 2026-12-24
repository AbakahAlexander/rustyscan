//! Copy camera frames locally and turn a selected rectangle into a PNG.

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

pub fn snapshot(video: &HtmlVideoElement) -> Result<HtmlCanvasElement, JsValue> {
    let ctx = surface(video.video_width(), video.video_height())?;
    ctx.draw_image_with_html_video_element(video, 0., 0.)?;
    ctx.canvas().ok_or(JsValue::NULL)
}

// Fractions keep the crop independent of the phone's screen size and rotation.
pub type Bounds = [f64; 4];
pub const FULL: Bounds = [0., 0., 1., 1.];

pub fn png(
    frame: &HtmlCanvasElement,
    [left, top, right, bottom]: Bounds,
) -> Result<String, JsValue> {
    let w = frame.width() as f64;
    let h = frame.height() as f64;
    let ctx = surface(
        ((right - left) * w).round() as u32,
        ((bottom - top) * h).round() as u32,
    )?;
    ctx.draw_image_with_html_canvas_element(frame, -(left * w).round(), -(top * h).round())?;
    let url = ctx.canvas().ok_or(JsValue::NULL)?.to_data_url()?;
    if url == "data:," {
        return Err(JsValue::NULL);
    }
    Ok(url)
}
