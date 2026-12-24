//! Keep editable scans in this page's memory and retire the oldest ones first.
use crate::capture;
use rustyscan_core::{adjust, Corners, RgbaImage};
use std::sync::Arc;
use wasm_bindgen::JsValue;

const LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct Photo {
    pub id: usize,
    pub source: Arc<RgbaImage>,
    pub corners: Corners,
    pub thumb: String,
    pub status: String,
}

impl Photo {
    pub fn render(&self) -> Result<RgbaImage, JsValue> {
        adjust(&self.source, self.corners).ok_or(JsValue::NULL)
    }

    fn bytes(&self) -> usize {
        self.source.as_raw().len() + self.thumb.len()
    }
}

#[derive(Default)]
pub struct Gallery {
    pub items: Vec<Photo>,
    pub evicted: usize,
}

impl Gallery {
    pub fn store(&mut self, mut photo: Photo, image: &RgbaImage) -> Result<(), JsValue> {
        photo.thumb = capture::thumbnail(image)?;
        if photo.bytes() > LIMIT {
            return Err(JsValue::from_str("Scan exceeds session capacity"));
        }
        self.insert(photo, LIMIT);
        Ok(())
    }

    fn insert(&mut self, photo: Photo, limit: usize) {
        let id = photo.id;
        self.items.retain(|p| p.id != id);
        self.items.push(photo);
        self.items.sort_by_key(|p| p.id);
        // Edits keep their capture date. Never evict the scan being edited.
        let mut bytes: usize = self.items.iter().map(Photo::bytes).sum();
        self.evicted = 0;
        while bytes > limit && self.items.len() > 1 {
            let i = usize::from(self.items[0].id == id);
            bytes -= self.items.remove(i).bytes();
            self.evicted += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_replace_the_scan_and_oldest_expires_first() {
        let mut gallery = Gallery::default();
        let photo = |id| Photo {
            id,
            source: RgbaImage::new(4, 4).into(),
            corners: rustyscan_core::FULL,
            thumb: String::new(),
            status: String::new(),
        };
        for id in [1, 2, 1, 3] {
            gallery.insert(photo(id), 128);
        }
        assert_eq!(
            gallery.items.iter().map(|p| p.id).collect::<Vec<_>>(),
            [2, 3]
        );
        assert_eq!(gallery.evicted, 1);
    }
}
