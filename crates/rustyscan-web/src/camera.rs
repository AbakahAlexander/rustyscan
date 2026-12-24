//! Prefer a camera still and fall back to the sharpest of three live frames.
use wasm_bindgen::prelude::*;
use web_sys::HtmlVideoElement;

#[wasm_bindgen(inline_js = r#"
// Release temporary surfaces promptly on phones with limited canvas memory.
function surface(w,h) {
    const canvas = document.createElement("canvas");
    canvas.width=w;
    canvas.height=h;
    return canvas.getContext("2d", {willReadFrequently:true});
}

function quality(ctx, video) {
    const {width:w,height:h}=ctx.canvas;
    ctx.drawImage(video,0,0,w,h);
    const pixels=ctx.getImageData(0,0,w,h).data;
    let score=0;
    for(let y=1;y<h-1;y+=2) {
        for(let x=1;x<w-1;x+=2) {
            const i=(y*w+x)*4+1;
            const contrast=4*pixels[i]-pixels[i-4]-pixels[i+4]-pixels[i-w*4]-pixels[i+w*4];
            score+=contrast*contrast;
        }
    }
    return score;
}

function size(width,height,first) {
    // Avoid keeping five full sensor images in memory at once.
    const scale=first ? Math.min(1, Math.sqrt(12500000/(width*height)),4096/Math.max(width,height))
                      : Math.min(1, 1920/Math.max(width,height));
    return [Math.round(width*scale),Math.round(height*scale)];
}

async function still(blob,first,video) {
    const bitmap=await createImageBitmap(blob);
    let ctx;
    try {
        const {width,height}=bitmap;
        if(video && (width*height<video.videoWidth*video.videoHeight ||
          (width>height)!==(video.videoWidth>video.videoHeight))) return null;
        const [w,h]=size(width,height,first);
        ctx=surface(w,h);
        ctx.imageSmoothingQuality="high";
        ctx.drawImage(bitmap,0,0,w,h);
        return ctx.getImageData(0,0,w,h);
    } finally {
        bitmap.close();
        if(ctx) ctx.canvas.width=0;
    }
}

export async function cameraPhoto(input) {
    const file=input.files[0];
    input.value="";
    return still(file,true,null);
}

export async function captureFrame(video,first) {
    const track=video.srcObject.getVideoTracks()[0];
    if(window.ImageCapture && ImageCapture.prototype.takePhoto) {
        try {
            const camera=new ImageCapture(track);
            const photo=await still(await camera.takePhoto(),first,video);
            if(photo) return photo;
        } catch {
            // Some cameras provide video but reject still capture.
        }
    }
    const vw=video.videoWidth, vh=video.videoHeight;
    const [w,h]=size(vw,vh,first);
    const scale=Math.min(1,640/Math.max(vw,vh));
    const small=surface(Math.round(vw*scale),Math.round(vh*scale));
    const best=surface(w,h);
    try {
        let highest=-1;
        for(let i=0;i<3;i++) {
            if(i) await new Promise(resolve=>setTimeout(resolve,60));
            if(video.readyState<2 || video.videoWidth!==vw || video.videoHeight!==vh) continue;
            const score=quality(small,video);
            if(score>highest) {
                best.drawImage(video,0,0,w,h);
                highest=score;
            }
        }
        if(highest<0) throw new Error("No complete frame");
        return best.getImageData(0,0,w,h);
    } finally {
        small.canvas.width=0;
        best.canvas.width=0;
    }
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name=captureFrame)]
    pub fn snapshot(video: &HtmlVideoElement, first: bool) -> js_sys::Promise;
    #[wasm_bindgen(js_name=cameraPhoto)]
    pub fn photo(input: &web_sys::HtmlInputElement) -> js_sys::Promise;
}

pub async fn pixels(promise: js_sys::Promise) -> Result<rustyscan_core::RgbaImage, JsValue> {
    let data = wasm_bindgen_futures::JsFuture::from(promise)
        .await?
        .dyn_into::<web_sys::ImageData>()?;
    rustyscan_core::RgbaImage::from_raw(data.width(), data.height(), data.data().0)
        .ok_or(JsValue::NULL)
}
