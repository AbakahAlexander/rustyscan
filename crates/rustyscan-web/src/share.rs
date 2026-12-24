//! Pass the PNG to the device's share sheet while the save tap is still active.
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// Check file support separately because some browsers share only text and links.
export function supportsPng() {
    try {
        const file = new File([new Uint8Array(1)], "scan.png", {type: "image/png"});
        return !!navigator.share && !!navigator.canShare?.({files: [file]});
    } catch {
        return false;
    }
}

export async function shareScan(url, name) {
    const raw = atob(url.slice(url.indexOf(",") + 1));
    const bytes = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
    const file = new File([bytes], name, {type: "image/png"});
    if (!navigator.canShare({files: [file]})) throw new Error("Unsupported file");
    try {
        await navigator.share({files: [file]});
    } catch (error) {
        if (error.name !== "AbortError") throw error;
    }
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = supportsPng)]
    pub fn supported() -> bool;
    #[wasm_bindgen(js_name = shareScan)]
    pub fn open(url: &str, name: &str) -> js_sys::Promise;
}

pub fn filename() -> String {
    let stamp = String::from(js_sys::Date::new_0().to_iso_string()).replace([':', '.'], "-");
    format!("RustyScan-{stamp}.png")
}
