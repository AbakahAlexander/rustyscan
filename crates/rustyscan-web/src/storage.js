// Store original scans for this page and clean up after closed tabs.
let session;
let connection;
let current;
let useBuffers = false;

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


// Write and evict together so a quota failure leaves previous scans intact.
export async function save(id, blob, removed) {
    removed = removed.slice();
    const db = await database();
    const write = value => transaction(db, "readwrite", store => {
        for (const old of removed) store.delete([session, old]);
        if (value) store.put(value, [session, id]);
    });
    // Some WebKit sessions accept binary data but reject Blob records.
    if (blob && useBuffers) return write(await blob.arrayBuffer());
    try {
        await write(blob);
    } catch (error) {
        if (!blob || !["UnknownError", "DataCloneError"].includes(error?.name)) throw error;
        await write(await blob.arrayBuffer());
        useBuffers = true;
    }
}

export async function load(id) {
    const db = await database();
    const value = await transaction(db, "readonly", store => store.get([session, id]));
    if (!(value instanceof ArrayBuffer)) return value;
    const type = new Uint8Array(value)[0] === 0xff ? "image/jpeg" : "image/png";
    return new Blob([value], {type});
}

// Retry interrupted cleanup on page load, even before another photo is taken.
if (typeof document !== "undefined" && navigator.locks && crypto.randomUUID) database().catch(() => {});

// Keep at most one neighboring scan decoded. Its URL transfers to the view on selection.
let neighbor;
function decode(blob) {
    const image = new Image();
    const url = URL.createObjectURL(blob);
    image.src = url;
    const ready = image.decode().then(() => url).catch(error => {
        URL.revokeObjectURL(url);
        throw error;
    });
    return {blob, image, url, ready};
}

export function preload(blob) {
    if (neighbor?.blob === blob) return;
    if (neighbor) URL.revokeObjectURL(neighbor.url);
    neighbor = undefined;
    if (!blob) return;
    const pending = decode(blob);
    neighbor = pending;
    pending.ready.catch(() => {
        if (neighbor === pending) neighbor = undefined;
    });
}

export function prepare(blob) {
    if (neighbor?.blob !== blob) return decode(blob).ready;
    const {ready} = neighbor;
    neighbor = undefined;
    return ready;
}
