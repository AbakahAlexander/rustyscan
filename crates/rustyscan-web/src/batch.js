// Keep the sharpest candidate, then build an ordered PDF one image at a time.
let best;

export function discardView() {
    if (best) best.canvas.width = 0;
    best = undefined;
}

export function keepView(video, points) {
    const width = video.videoWidth, height = video.videoHeight;
    const xs = points.filter((_, i) => i % 2 === 0);
    const ys = points.filter((_, i) => i % 2 === 1);
    // Include a margin so the user can still move a corner outwards.
    const x = Math.max(0, Math.floor((Math.min(...xs) - .035) * width));
    const y = Math.max(0, Math.floor((Math.min(...ys) - .035) * height));
    const w = Math.min(width, Math.ceil((Math.max(...xs) + .035) * width)) - x;
    const h = Math.min(height, Math.ceil((Math.max(...ys) + .035) * height)) - y;
    const scale = Math.min(1, 4096 / Math.max(w,h), Math.sqrt(12500000 / (w*h)));
    discardView();
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(w*scale);
    canvas.height = Math.round(h*scale);
    canvas.getContext("2d").drawImage(video,x,y,w,h,0,0,canvas.width,canvas.height);
    best = {canvas, corners:points.map((v,i) => i%2 ? (v*height-y)/h : (v*width-x)/w)};
}

export async function compressView() {
    const {canvas,corners} = best;
    const thumb = document.createElement("canvas");
    try {
        const scale = 108 / Math.max(canvas.width,canvas.height);
        thumb.width = Math.max(1, Math.round(canvas.width*scale));
        thumb.height = Math.max(1, Math.round(canvas.height*scale));
        thumb.getContext("2d").drawImage(canvas,0,0,thumb.width,thumb.height);
        const source = await new Promise(resolve => canvas.toBlob(resolve,"image/jpeg",.96));
        if (!source) throw Error("Capture failed");
        return [source,thumb.toDataURL("image/jpeg",.85),corners];
    } finally {
        thumb.width = 0;
        discardView();
    }
}

// PDF objects contain ASCII and binary JPEG streams. Blob sizes give exact
// byte offsets without assembling a second copy of every page in memory.
export function pdf(pages) {
    const parts = [], offsets = [0];
    let size = 0;
    function write(...chunks) {
        const part = new Blob(chunks);
        size += part.size;
        parts.push(part);
    }
    function object(...chunks) {
        const id = offsets.length;
        offsets.push(size);
        write(id+" 0 obj\n", ...chunks, "\nendobj\n");
    }
    write("%PDF-1.4\n");
    object("<< /Type /Catalog /Pages 2 0 R >>");
    const kids = pages.map((_,i) => (3+3*i)+" 0 R").join(" ");
    object(`<< /Type /Pages /Count ${pages.length} /Kids [${kids}] >>`);
    for (const [jpeg,w,h] of pages) {
        if (jpeg.type !== "image/jpeg") throw Error("JPEG unavailable");
        const id = offsets.length;
        const scale = 792 / Math.max(w,h);
        const a = (w*scale).toFixed(3), b = (h*scale).toFixed(3);
        object(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${a} ${b}] /Resources << /XObject << /Photo ${id+1} 0 R >> >> /Contents ${id+2} 0 R >>`);
        object(`<< /Type /XObject /Subtype /Image /Width ${w} /Height ${h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${jpeg.size} >>\nstream\n`,jpeg,"\nendstream");
        const commands = `q ${a} 0 0 ${b} 0 0 cm /Photo Do Q\n`;
        object(`<< /Length ${commands.length} >>\nstream\n`,commands,"endstream");
    }
    const start = size;
    write(`xref\n0 ${offsets.length}\n0000000000 65535 f \n`);
    for (const offset of offsets.slice(1)) write(String(offset).padStart(10,"0")+" 00000 n \n");
    write(`trailer\n<< /Size ${offsets.length} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`);
    return URL.createObjectURL(new Blob(parts,{type:"application/pdf"}));
}
