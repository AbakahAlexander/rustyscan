// Align shots in capture order and encode PNGs without blocking the camera.
const inWorker = typeof document === "undefined";
let engine;
let worker;
let ready;

let serial = 0;
const pending = new Map();

function surface(w, h) {
    if (inWorker) return new OffscreenCanvas(w, h);
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    return canvas;
}

function encode(canvas) {
    if (canvas.convertToBlob) return canvas.convertToBlob({type:"image/png"});
    return new Promise((resolve, reject) =>
        canvas.toBlob(blob => blob ? resolve(blob) : reject(), "image/png"));
}

async function scaled(canvas, limit, turns = 0) {
    const ratio = Math.min(1, limit / Math.max(canvas.width, canvas.height));
    const w = Math.max(1, Math.round(canvas.width * ratio));
    const h = Math.max(1, Math.round(canvas.height * ratio));
    const small = turns % 2 ? surface(h,w) : surface(w,h);
    try {
        const ctx = small.getContext("2d");
        ctx.translate(small.width / 2, small.height / 2);
        ctx.rotate(turns * Math.PI / 2);
        ctx.drawImage(canvas, -w/2, -h/2, w, h);
        return await encode(small);
    } finally {
        small.width = 0;
    }
}

function paint(pixels) {
    const canvas = surface(pixels.width, pixels.height);
    canvas.getContext("2d").putImageData(pixels, 0, 0);
    return canvas;
}

async function edit(source, corners, turns, pdf) {
    const bitmap = await createImageBitmap(source);
    const canvas = surface(bitmap.width, bitmap.height);
    try {
        const ctx = canvas.getContext("2d");
        ctx.drawImage(bitmap, 0, 0);
        bitmap.close();
        const editor = pdf ? null : await scaled(canvas, 1280, turns);
        const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height);
        canvas.width = 0;
        return [engine.render_edit(pixels, corners, turns), editor];
    } finally {
        bitmap.close();
        canvas.width = 0;
    }
}

async function processJob({frame, first, last, source, corners, turns, reset, pdf}) {
    if (reset) return engine.clear_sequence();
    let output, original, editor, aligned = 0;
    if (source) {
        [output, editor] = await edit(source, corners, turns, pdf);
    } else {
        [output, original, corners, aligned] = engine.add_frame(frame, first, last);
        if (!last) return;
    }
    const result = paint(output);
    try {
        if (pdf) {
            const jpeg = result.convertToBlob
                ? await result.convertToBlob({type:"image/jpeg",quality:.95})
                : await new Promise(resolve => result.toBlob(resolve,"image/jpeg",.95));
            if (!jpeg) throw Error("Page encoding failed");
            return [jpeg,output.width,output.height];
        }
        const thumb = await scaled(result, 108);
        if (!source) {
            const raw = original ? paint(original) : result;
            try {
                editor = await scaled(raw, 1280);
                if (original) source = await encode(raw);
            } finally {
                if (original) raw.width = 0;
            }
        }
        const png = await encode(result);
        return [png, source || png, corners, aligned, output.width, output.height, thumb, editor];
    } finally {
        result.width = 0;
    }
}

// WebKit can evaluate this file again when the Wasm bindings import it.
// Keep the original handler and its initialized scanner together.
if (inWorker && !self.onmessage) {
    let queue = Promise.resolve();
    self.onmessage = ({data}) => {
        queue = queue.then(async () => {
            if (data.module) {
                engine = await import(data.module);
                await engine.default({module_or_path:data.wasm});
                return;
            }
            return processJob(data);
        }).then(result => self.postMessage({id:data.id, result}),
                () => self.postMessage({id:data.id, failed:true}));
    };
}

function send(data) {
    return new Promise((resolve, reject) => {
        const id = ++serial;
        pending.set(id, {resolve, reject});
        try {
            worker.postMessage({...data, id}, data.frame ? [data.frame.data.buffer] : []);
        } catch (error) {
            pending.delete(id);
            reject(error);
        }
    });
}

function stop() {
    worker?.terminate();
    worker = null;
    for (const job of pending.values()) job.reject();
    pending.clear();
}

async function start() {
    engine = window.wasmBindings;
    if (!window.Worker || !window.OffscreenCanvas?.prototype.convertToBlob) return;
    try {
        if (!new OffscreenCanvas(1,1).getContext("2d")) return;
        // Trunk emits content-hashed URLs, including the Pages subdirectory.
        const module = document.querySelector('link[rel="modulepreload"][href*="rustyscan-web-"][href$=".js"]:not([href*="/snippets/"])').href;
        const wasm = document.querySelector('link[type="application/wasm"]').href;
        worker = new Worker(import.meta.url, {type:"module"});
        worker.onerror = stop;
        worker.onmessage = ({data}) => {
            const job = pending.get(data.id);
            pending.delete(data.id);
            if (data.failed) job.reject();
            else job.resolve(data.result);
        };
        // Test the complete worker path before handing it a real photo.
        await send({module, wasm});
        const probe = await send({frame:new ImageData(32,32), first:true, last:true});
        if (!probe?.[0]?.size) stop();
    } catch {
        stop();
    }
}

export function warm() {
    ready ??= start();
}

async function run(data) {
    warm();
    await ready;
    return worker ? send(data) : processJob(data);
}

// Use only the small editor image for instant feedback. Export always uses the original.
export function cropPreview(corners) {
    const image = document.querySelector(".photo img");
    if (!image?.naturalWidth || !image.complete) return "";
    const scale = Math.min(1, 480 / Math.max(image.naturalWidth,image.naturalHeight));
    const canvas = surface(Math.round(image.naturalWidth*scale),Math.round(image.naturalHeight*scale));
    let crop;
    try {
        const ctx = canvas.getContext("2d");
        ctx.drawImage(image,0,0,canvas.width,canvas.height);
        crop = paint(window.wasmBindings.render_edit(ctx.getImageData(0,0,canvas.width,canvas.height),corners,0));
        return crop.toDataURL("image/jpeg",0.9);
    } catch {
        return "";
    } finally {
        canvas.width = 0;
        if (crop) crop.width = 0;
    }
}

export function discard() {
    previous = [];
    if (ready) run({reset:true}).catch(() => {});
}

function dataUrl(blob) {
    return new Promise((resolve,reject) => {
        const file = new FileReader();
        file.onload = () => resolve(file.result);
        file.onerror = reject;
        file.readAsDataURL(blob);
    });
}

async function finish(job) {
    const result = await job;
    result[6] = await dataUrl(result[6]);
    return result;
}

let previous = [];
export async function submit(frame, first, last) {
    if (first) previous = [];
    const job = run({frame, first, last});
    if (!last) {
        previous.push(job.then(() => true, () => false));
        return;
    }
    const [result, accepted] = await Promise.all([finish(job),Promise.all(previous)]);
    if (accepted.includes(false)) throw new Error("Incomplete capture");
    return result;
}

export function render(source, corners, turns) {
    // The incoming slice borrows Wasm memory only until this function returns.
    return finish(run({source, corners:corners.slice(), turns}));
}

// The module and sample directory share the same versioned Pages release.
export function sampleUrl(index) {
    const direction = [14, 1, 7, 8, 11][index];
    return new URL(`../../../sample/dir_${direction}_mip2.jpg`, import.meta.url).href;
}

export async function sampleFrame(index) {
    const image = new Image();
    image.src = sampleUrl(index);
    await image.decode();
    const canvas = surface(image.naturalWidth, image.naturalHeight);
    const ctx = canvas.getContext("2d");
    ctx.drawImage(image, 0, 0);
    return ctx.getImageData(0, 0, canvas.width, canvas.height);
}

export function inspectSample() {
    const dialog = document.createElement("dialog");
    dialog.className = "inspect";
    dialog.setAttribute("aria-label", "Original sample photo");
    dialog.innerHTML = `
        <div class="zoom-tools">
            <button aria-label="Zoom out">−</button>
            <output>100%</output>
            <button aria-label="Zoom in">+</button>
            <button>Close</button>
        </div>
        <div class="zoom-area"><img alt="Reflection across the red button and wires"></div>`;
    const area = dialog.querySelector(".zoom-area");
    const image = area.querySelector("img");
    image.src = sampleUrl(0);
    const [minus, plus, close] = dialog.querySelectorAll("button");
    let zoom = 1;
    function resize(next) {
        const x = (area.scrollLeft + area.clientWidth / 2) / zoom;
        const y = (area.scrollTop + area.clientHeight / 2) / zoom;
        zoom = next;
        image.style.width = zoom * 100 + "%";
        area.scrollTo(x * zoom - area.clientWidth / 2, y * zoom - area.clientHeight / 2);
        dialog.querySelector("output").value = zoom * 100 + "%";
        minus.disabled = zoom === 1;
        plus.disabled = zoom === 4;
    }
    minus.disabled = true;
    minus.onclick = () => resize(zoom - 0.5);
    plus.onclick = () => resize(zoom + 0.5);
    close.onclick = () => dialog.close();
    dialog.onclose = () => dialog.remove();
    document.body.append(dialog);
    dialog.showModal();
}


export function pdfPage(source, corners, turns) {
    return run({source, corners:corners.slice(), turns, pdf:true});
}
