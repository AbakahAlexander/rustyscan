//! Keep thumbnails and editing details in memory. Load pixels only for the active scan.
use crate::{camera, capture};
use rustyscan_core::{adjust, Corners, RgbaImage};
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const LIMIT: usize = 256 * 1024 * 1024;

#[wasm_bindgen(module = "/src/storage.js")]
extern "C" {
    fn encode(canvas: web_sys::HtmlCanvasElement) -> js_sys::Promise;
    fn save(id: usize, blob: JsValue, removed: &[u32]) -> js_sys::Promise;
    fn load(id: usize) -> js_sys::Promise;
}

#[derive(Clone)]
pub struct Photo {
    pub id: usize,
    pub source: Arc<RgbaImage>,
    pub corners: Corners,
    pub status: String,
}

impl Photo {
    pub fn render(&self) -> Result<RgbaImage, JsValue> {
        adjust(&self.source, self.corners).ok_or(JsValue::NULL)
    }
}

#[derive(Clone)]
pub struct Entry {
    pub id: usize,
    pub thumb: Arc<String>,
    corners: Corners,
    status: String,
    bytes: usize,
}

impl Entry {
    pub async fn open(self) -> Result<Photo, JsValue> {
        Ok(Photo {
            id: self.id,
            source: camera::pixels(load(self.id)).await?.into(),
            corners: self.corners,
            status: self.status,
        })
    }
}

#[derive(Clone, Default)]
pub struct Gallery {
    pub items: Vec<Entry>,
    pub evicted: usize,
}

impl Gallery {
    pub async fn store(&mut self, photo: &Photo, thumb: String) -> Result<(), JsValue> {
        let blob = JsFuture::from(encode(capture::to_canvas(&photo.source)?))
            .await?
            .dyn_into::<web_sys::Blob>()?;
        let bytes = blob.size() as usize + thumb.len();
        if bytes > LIMIT {
            return Err(JsValue::NULL);
        }
        let removed = self.insert(
            Entry {
                id: photo.id,
                thumb: thumb.into(),
                status: photo.status.clone(),
                corners: photo.corners,
                bytes,
            },
            LIMIT,
        );
        JsFuture::from(save(photo.id, blob.into(), &removed)).await?;
        Ok(())
    }

    pub async fn delete(id: usize) -> Result<(), JsValue> {
        JsFuture::from(save(id, JsValue::NULL, &[id as u32])).await?;
        Ok(())
    }

    fn insert(&mut self, entry: Entry, limit: usize) -> Vec<u32> {
        let id = entry.id;
        self.items.retain(|p| p.id != id);
        self.items.push(entry);
        self.items.sort_by_key(|p| p.id);
        let mut bytes: usize = self.items.iter().map(|p| p.bytes).sum();
        let mut removed = Vec::new();
        while bytes > limit && self.items.len() > 1 {
            // Preserve the current edit even when it is the oldest scan.
            let i = usize::from(self.items[0].id == id);
            let old = self.items.remove(i);
            bytes -= old.bytes;
            removed.push(old.id as u32);
        }
        self.evicted = removed.len();
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_replace_the_scan_and_oldest_expires_first() {
        let mut gallery = Gallery::default();
        let entry = |id, bytes| Entry {
            id,
            bytes,
            corners: rustyscan_core::FULL,
            thumb: Default::default(),
            status: String::new(),
        };
        for id in [1, 2, 1] {
            assert!(gallery.insert(entry(id, 20), 40).is_empty());
        }
        assert_eq!(gallery.insert(entry(3, 20), 40), [1]);
        assert_eq!(gallery.insert(entry(2, 30), 40), [3]);
        assert_eq!(gallery.items[0].id, 2);
    }
}
