//! Run the same Rust scanner in a browser worker and pass back lossless images.
use js_sys::{Array, Float64Array, Promise};
use rustyscan_core::{adjust, Corners, RgbaImage, Sequence};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use web_sys::{Blob, ImageData};

#[wasm_bindgen(module = "/src/processor.js")]
extern "C" {
    pub fn warm();
    #[wasm_bindgen(js_name=sampleUrl)]
    pub fn sample_url(index: usize) -> String;
    #[wasm_bindgen(js_name=sampleFrame)]
    pub fn sample_frame(index: usize) -> Promise;
    #[wasm_bindgen(js_name=inspectSample)]
    pub fn inspect_sample();
    pub fn discard();
    #[wasm_bindgen(js_name=cropPreview)]
    pub fn crop_preview(corners: &[f64]) -> String;
    pub fn submit(frame: JsValue, first: bool, last: bool) -> Promise;
    #[wasm_bindgen(js_name=pdfPage)]
    pub fn pdf_page(source: &Blob, corners: &[f64], turns: u8) -> Promise;
    pub fn render(source: &Blob, corners: &[f64], turns: u8) -> Promise;
}

thread_local! {
    static SHOTS: RefCell<Option<Sequence>> = const { RefCell::new(None) };
}

fn pixels(data: ImageData) -> Result<RgbaImage, JsValue> {
    RgbaImage::from_raw(data.width(), data.height(), data.data().0).ok_or(JsValue::NULL)
}

fn data(image: &RgbaImage) -> Result<ImageData, JsValue> {
    ImageData::new_with_u8_clamped_array_and_sh(
        wasm_bindgen::Clamped(image.as_raw().as_slice()),
        image.width(),
        image.height(),
    )
}

#[wasm_bindgen]
pub fn clear_sequence() {
    SHOTS.with(|s| s.replace(None));
}

#[wasm_bindgen]
pub fn add_frame(frame: ImageData, first: bool, last: bool) -> Result<Array, JsValue> {
    let image = pixels(frame)?;
    SHOTS.with(|state| {
        let mut shots = state.borrow_mut();
        if first {
            *shots = Some(Sequence::new(image));
        } else {
            shots.as_mut().ok_or(JsValue::NULL)?.add(image);
        }
        let output = Array::new();
        if last {
            let scan = shots.take().ok_or(JsValue::NULL)?.finish();
            output.push(&data(&scan.image)?.into());
            output.push(&match scan.uncropped {
                Some(original) => data(&original)?.into(),
                None => JsValue::NULL,
            });
            output.push(&Float64Array::from(scan.corners.as_flattened()).into());
            output.push(&JsValue::from(scan.aligned));
        }
        Ok(output)
    })
}

fn corners(values: &[f64]) -> Result<Corners, JsValue> {
    if values.len() != 8 {
        return Err(JsValue::NULL);
    }
    Ok(std::array::from_fn(|i| [values[2 * i], values[2 * i + 1]]))
}

#[wasm_bindgen]
pub fn render_edit(frame: ImageData, values: &[f64], turns: u8) -> Result<ImageData, JsValue> {
    let image = rustyscan_core::orient(pixels(frame)?, turns);
    let points = corners(values)?;
    if points == rustyscan_core::FULL {
        return data(&image);
    }
    data(&adjust(&image, points).ok_or(JsValue::NULL)?)
}

#[derive(Clone)]
pub struct Output {
    pub png: Blob,
    pub source: Blob,
    pub corners: Corners,
    pub aligned: usize,
    pub dimensions: (u32, u32),
    pub thumb: String,
    pub editor: Blob,
}

pub async fn result(job: Promise) -> Result<Output, JsValue> {
    let a = wasm_bindgen_futures::JsFuture::from(job)
        .await?
        .dyn_into::<Array>()?;
    Ok(Output {
        png: a.get(0).dyn_into()?,
        source: a.get(1).dyn_into()?,
        corners: corners(&a.get(2).dyn_into::<Float64Array>()?.to_vec())?,
        aligned: a.get(3).as_f64().ok_or(JsValue::NULL)? as usize,
        dimensions: (
            a.get(4).as_f64().ok_or(JsValue::NULL)? as u32,
            a.get(5).as_f64().ok_or(JsValue::NULL)? as u32,
        ),
        thumb: a.get(6).as_string().ok_or(JsValue::NULL)?,
        editor: a.get(7).dyn_into()?,
    })
}
