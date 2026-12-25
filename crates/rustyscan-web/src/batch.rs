//! Capture stable prints from the live camera and export their latest edits in order.
use crate::{
    capture,
    gallery::{Gallery, Photo},
    processor,
};
use js_sys::{Array, Float64Array};
use leptos::prelude::*;
use rustyscan_core::tracking::{Step, Tracker};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::HtmlVideoElement;

#[wasm_bindgen(module = "/src/batch.js")]
extern "C" {
    #[wasm_bindgen(catch,js_name=keepView)]
    fn keep(video: &HtmlVideoElement, points: &[f64]) -> Result<(), JsValue>;
    #[wasm_bindgen(js_name=discardView)]
    pub fn discard();
    #[wasm_bindgen(catch,js_name=compressView)]
    async fn compress() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    fn pdf(pages: &Array) -> Result<String, JsValue>;
}

pub async fn export(gallery: Gallery, progress: RwSignal<usize>) -> Result<String, JsValue> {
    let pages = Array::new();
    for id in gallery.batch {
        let page = gallery
            .items
            .iter()
            .find(|p| p.id == id)
            .ok_or(JsValue::NULL)?
            .clone()
            .open()
            .await?;
        let image = JsFuture::from(processor::pdf_page(
            &page.source,
            page.corners.as_flattened(),
            page.turns,
        ))
        .await?;
        pages.push(&image);
        progress.set(pages.length() as usize);
    }
    pdf(&pages)
}

async fn save(id: usize, mut gallery: Gallery) -> Result<Gallery, JsValue> {
    let output = compress().await?.dyn_into::<Array>()?;
    let points = output.get(2).dyn_into::<Float64Array>()?.to_vec();
    let photo = Photo {
        id,
        source: output.get(0).dyn_into()?,
        turns: 0,
        corners: std::array::from_fn(|i| [points[2 * i], points[2 * i + 1]]),
        status: "Continuous scan".into(),
    };
    gallery.batch.push(id);
    gallery
        .store(&photo, output.get(1).as_string().ok_or(JsValue::NULL)?)
        .await?;
    Ok(gallery)
}

#[derive(Clone, Copy)]
pub struct Session {
    pub active: RwSignal<bool>,
    pub writing: RwSignal<bool>,
    pub captured: RwSignal<Option<usize>>,
    pub hint: RwSignal<&'static str>,
    tracker: StoredValue<Tracker>,
}

impl Session {
    pub fn new() -> Self {
        Self {
            active: RwSignal::new(false),
            writing: RwSignal::new(false),
            captured: RwSignal::new(None),
            hint: RwSignal::new(""),
            tracker: StoredValue::new(Tracker::default()),
        }
    }

    pub fn start(self) {
        self.captured.set(None);
        self.tracker.update_value(Tracker::restart_view);
        self.hint.set("Frame all four edges. Pause until saved.");
        self.active.set(true);
    }

    pub fn forget(self, id: usize) {
        self.tracker.update_value(|t| t.forget(id));
    }

    pub fn tick(
        self,
        video: &HtmlVideoElement,
        outline: RwSignal<Option<String>>,
        sequence: StoredValue<usize>,
        gallery: RwSignal<Gallery>,
        error: RwSignal<&'static str>,
    ) {
        if self.writing.get_untracked() || !self.active.get_untracked() {
            return;
        }
        let Some(frame) = capture::frame(video, 320.) else {
            self.tracker.update_value(Tracker::restart_view);
            self.hint.set("Waiting for the camera.");
            return;
        };
        let step = self
            .tracker
            .try_update_value(|t| t.observe(&frame))
            .unwrap();
        match step {
            Step::Tracking {
                corners,
                replace,
                capture,
            } => {
                let full = corners == rustyscan_core::FULL;
                outline.set((!full).then(|| {
                    corners
                        .map(|[x, y]| format!("{},{}", x * 100., y * 100.))
                        .join(" ")
                }));
                if replace && keep(video, corners.as_flattened()).is_err() {
                    error.set("Couldn’t read the camera. Stop and try again.");
                    self.active.set(false);
                    return;
                }
                self.hint.set(if full {
                    "Pause for a second to capture the full view."
                } else {
                    "Keep the item in view."
                });
                if !capture {
                    return;
                }
                self.writing.set(true);
                let id = sequence
                    .try_update_value(|n| {
                        *n += 1;
                        *n
                    })
                    .unwrap();
                leptos::task::spawn_local(async move {
                    match save(id, gallery.get_untracked()).await {
                        Ok(next) => {
                            gallery.set(next);
                            self.tracker.update_value(|t| t.commit(id));
                            // A later capture must keep its confirmation for the full interval.
                            self.captured.set(Some(id));
                            set_timeout(
                                move || {
                                    if self.captured.get_untracked() == Some(id) {
                                        self.captured.set(None);
                                    }
                                },
                                std::time::Duration::from_millis(1600),
                            );
                        }
                        Err(_) => {
                            self.active.set(false);
                            error.set("Couldn’t store this scan. Export your saved pages and check available storage.");
                        }
                    }
                    self.writing.set(false);
                });
            }
            _ => {
                discard();
                outline.set(None);
                self.hint.set(if matches!(step, Step::AlreadyScanned) {
                    "Already scanned. Move to the next item."
                } else {
                    "Center the item and check focus and lighting."
                });
            }
        }
    }
}
