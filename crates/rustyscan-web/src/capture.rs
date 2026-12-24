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

pub fn png(image: &rustyscan_core::RgbaImage) -> Result<String, JsValue> {
    let canvas = to_canvas(image)?;
    let url = canvas.to_data_url();
    canvas.set_width(0);
    let url = url?;
    if url == "data:," {
        return Err(JsValue::NULL);
    }
    Ok(url)
}

pub fn thumbnail(image: &rustyscan_core::RgbaImage) -> Result<String, JsValue> {
    png(&rustyscan_core::gallery_thumbnail(image))
}

pub fn to_canvas(image: &rustyscan_core::RgbaImage) -> Result<HtmlCanvasElement, JsValue> {
    let (w, h) = image.dimensions();
    let ctx = surface(w, h)?;
    let pixels = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
        wasm_bindgen::Clamped(image.as_raw().as_slice()),
        w,
        h,
    )?;
    ctx.put_image_data(&pixels, 0., 0.)?;
    ctx.canvas().ok_or(JsValue::NULL)
}

// Use a small copy for framing so the live view doesn't read full frames repeatedly.
pub fn outline(video: &HtmlVideoElement) -> Option<String> {
    let scale = 240. / video.video_width().max(video.video_height()) as f64;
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
    let image = rustyscan_core::RgbaImage::from_raw(w, h, bytes)?;
    Some(
        rustyscan_core::outline(&image)?
            .map(|(x, y)| format!("{},{}", 100. * x, 100. * y))
            .join(" "),
    )
}
