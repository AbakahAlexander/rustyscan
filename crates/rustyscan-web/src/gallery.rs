//! Store originals for the session and keep a small cache of recent scan results.

use crate::processor::Output;
use rustyscan_core::Corners;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const LIMIT: usize = 256 * 1024 * 1024;

#[wasm_bindgen(module = "/src/storage.js")]
extern "C" {

    fn save(id: usize, blob: JsValue, removed: &[u32]) -> js_sys::Promise;
    fn load(id: usize) -> js_sys::Promise;
    fn preload(blob: Option<web_sys::Blob>);
    #[wasm_bindgen(catch)]
    pub async fn prepare(blob: &web_sys::Blob) -> Result<JsValue, JsValue>;
}

// Originals already count toward the session limit. Bound the extra encoded copies
// separately and avoid speculative decoding of large camera images.
#[derive(Default)]
pub struct Recent(Vec<(usize, Output)>);

impl Recent {
    pub fn get(&self, id: usize) -> Option<Output> {
        self.0
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, output)| output.clone())
    }

    pub fn remember(&mut self, id: usize, output: Output, gallery: &Gallery) {
        self.0
            .retain(|(key, _)| *key != id && gallery.items.iter().any(|item| item.id == *key));
        self.0.insert(0, (id, output));
        let mut remaining = 48 * 1024 * 1024;
        self.0.retain(|(_, scan)| {
            let bytes = (scan.png.size() + scan.editor.size()) as usize;
            if bytes > remaining {
                return false;
            }
            remaining -= bytes;
            true
        });
        self.0.truncate(3);
        let neighbor = self
            .0
            .iter()
            .filter(|(key, _)| *key != id)
            .min_by_key(|(key, _)| key.abs_diff(id))
            .filter(|(_, scan)| {
                let (w, h) = scan.dimensions;
                w as u64 * h as u64 <= 4_000_000
            });
        preload(neighbor.map(|(_, scan)| scan.png.clone()));
    }

    pub fn remove(&mut self, id: usize) {
        self.0.retain(|(key, _)| *key != id);
        preload(None);
    }
}

#[derive(Clone)]
pub struct Photo {
    pub id: usize,
    pub source: web_sys::Blob,
    pub turns: u8,
    pub corners: Corners,
    pub status: String,
}

#[derive(Clone)]
pub struct Entry {
    pub id: usize,
    pub thumb: Arc<String>,
    corners: Corners,
    pub turns: u8,
    pub status: String,
    bytes: usize,
}

impl Entry {
    pub async fn open(self) -> Result<Photo, JsValue> {
        Ok(Photo {
            id: self.id,
            source: JsFuture::from(load(self.id)).await?.dyn_into()?,
            turns: self.turns,
            corners: self.corners,
            status: self.status,
        })
    }
}

#[derive(Clone, Default)]
pub struct Gallery {
    pub items: Vec<Entry>,
    pub evicted: usize,
    pub batch: Vec<usize>,
}

impl Gallery {
    // Show the PDF pages in export order and keep other scans newest first.
    pub fn ordered(&self) -> Vec<&Entry> {
        let mut entries: Vec<_> = self.items.iter().rev().collect();
        if !self.batch.is_empty() {
            let positions: std::collections::HashMap<_, _> = self
                .batch
                .iter()
                .enumerate()
                .map(|(i, id)| (*id, i))
                .collect();
            entries.sort_by_key(|item| positions.get(&item.id).copied().unwrap_or(usize::MAX));
        }
        entries
    }

    fn fits(&self, id: usize, bytes: usize, limit: usize) -> bool {
        bytes <= limit
            && (self.batch.is_empty()
                || self
                    .items
                    .iter()
                    .filter(|p| p.id != id)
                    .map(|p| p.bytes)
                    .sum::<usize>()
                    <= limit - bytes)
    }

    pub async fn store(&mut self, photo: &Photo, thumb: String) -> Result<(), JsValue> {
        let blob = photo.source.clone();
        let existing = self.items.iter().any(|entry| entry.id == photo.id);
        let bytes = blob.size() as usize + thumb.len();
        // A batch must stay complete, including when a later manual scan is added.
        if !self.fits(photo.id, bytes, LIMIT) {
            return Err(JsValue::NULL);
        }
        let removed = self.insert(
            Entry {
                id: photo.id,
                thumb: thumb.into(),
                status: photo.status.clone(),
                corners: photo.corners,
                turns: photo.turns,
                bytes,
            },
            LIMIT,
        );
        // Rotation and corner edits change metadata only.
        if !existing || !removed.is_empty() {
            JsFuture::from(save(
                photo.id,
                if existing { JsValue::NULL } else { blob.into() },
                &removed,
            ))
            .await?;
        }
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
            turns: 0,
            thumb: Default::default(),
            status: String::new(),
        };
        for id in [1, 2, 1] {
            assert!(gallery.insert(entry(id, 20), 40).is_empty());
        }
        gallery.batch = vec![2, 1];
        assert!(!gallery.fits(3, 20, 40));
        assert!(gallery.fits(2, 20, 40));
        assert_eq!(
            gallery.ordered().iter().map(|e| e.id).collect::<Vec<_>>(),
            [2, 1]
        );
        gallery.batch.clear();
        assert_eq!(gallery.insert(entry(3, 20), 40), [1]);
        assert_eq!(gallery.insert(entry(2, 30), 40), [3]);
        assert_eq!(gallery.items[0].id, 2);
    }
}
