//! Pass the PNG to the device's share sheet while the save tap is still active.
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// Check file support separately because some browsers share only text and links.
export function prefersPngShare() {
    // iPadOS can identify itself as a Mac when requesting desktop sites.
    const mobile = navigator.userAgentData?.mobile ||
        /Android|iPhone|iPad|iPod|Mobile/i.test(navigator.userAgent) ||
        (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
    if (!mobile) return false;

    try {
        const file = new File([new Uint8Array(1)], "scan.png", {type: "image/png"});
        return !!navigator.share && !!navigator.canShare?.({files: [file]});
    } catch {
        return false;
    }
}

export async function shareScan(blob, name) {
    const file = new File([blob], name, {type: "image/png"});
    if (!navigator.canShare({files: [file]})) throw new Error("Unsupported file");
    try {
        await navigator.share({files: [file]});
    } catch (error) {
        if (error.name !== "AbortError") throw error;
    }
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = prefersPngShare)]
    pub fn preferred() -> bool;
    #[wasm_bindgen(js_name = shareScan)]
    pub fn open(blob: &web_sys::Blob, name: &str) -> js_sys::Promise;
}

pub fn filename() -> String {
    let stamp = String::from(js_sys::Date::new_0().to_iso_string()).replace([':', '.'], "-");
    format!("RustyScan-{stamp}.png")
}
