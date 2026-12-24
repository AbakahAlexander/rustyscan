// Store original PNGs for this page and clean up after closed tabs.
let session;
let connection;
let current;

function transaction(db, mode, work) {
    return new Promise((resolve, reject) => {
        const tx = db.transaction("photos", mode);
        tx.onabort = () => reject(tx.error);
        try {
            const request = work(tx.objectStore("photos"));
            tx.oncomplete = () => resolve(request?.result);
        } catch (error) {
            tx.abort();
            reject(error);
        }
    });
}

function clear(db, owner) {
    return transaction(db, "readwrite", store =>
        store.delete(IDBKeyRange.bound([owner, 0], [owner, Infinity])));
}

async function connect() {
    const db = await new Promise((resolve, reject) => {
        const request = indexedDB.open("rustyscan-session", 1);
        request.onupgradeneeded = () => request.result.createObjectStore("photos");
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
    if (!session) {
        const ownerId = "rustyscan-" + crypto.randomUUID();
        // A live tab holds its lock. A crashed tab cannot run pagehide.
        await new Promise((resolve, reject) => {
            navigator.locks.request(ownerId, () => new Promise(release => {
                addEventListener("pagehide", event => {
                    if (!event.persisted) {
                        if (current) clear(current, ownerId).catch(() => {});
                        release();
                    }
                });
                session = ownerId;
                resolve();
            })).catch(reject);
        });
        const keys = await transaction(db, "readonly", store => store.getAllKeys());
        for (const owner of new Set(keys.map(key => key[0]))) {
            if (owner !== session) {
                await navigator.locks.request(owner, {ifAvailable: true}, lock =>
                    lock && clear(db, owner));
            }
        }
    }
    current = db;
    db.onclose = () => { connection = undefined; current = undefined; };
    return db;
}

function database() {
    return connection ??= connect().catch(error => {
        connection = undefined;
        throw error;
    });
}

export async function encode(canvas) {
    try {
        return await new Promise((resolve, reject) =>
            canvas.toBlob(blob => blob ? resolve(blob) : reject(), "image/png"));
    } finally {
        canvas.width = 0;
    }
}

// Write and evict together so a quota failure leaves previous scans intact.
export async function save(id, blob, removed) {
    removed = removed.slice();
    const db = await database();
    await transaction(db, "readwrite", store => {
        for (const old of removed) store.delete([session, old]);
        if (blob) store.put(blob, [session, id]);
    });
}

export async function load(id) {
    const db = await database();
    const blob = await transaction(db, "readonly", store => store.get([session, id]));
    const bitmap = await createImageBitmap(blob);
    const canvas = document.createElement("canvas");
    try {
        canvas.width = bitmap.width;
        canvas.height = bitmap.height;
        const ctx = canvas.getContext("2d");
        ctx.drawImage(bitmap, 0, 0);
        return ctx.getImageData(0, 0, canvas.width, canvas.height);
    } finally {
        bitmap.close();
        canvas.width = 0;
    }
}


// Retry interrupted cleanup on page load, even before another photo is taken.
if (navigator.locks && crypto.randomUUID) database().catch(() => {});
