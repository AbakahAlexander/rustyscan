//! Save a single scan or try the five-shot glare removal guide.
mod camera;
mod capture;
mod gallery;
mod share;
use gallery::{Gallery, Photo};
use rustyscan_core::FULL;

const POSITIONS: [&str; 4] = ["top left", "top right", "bottom right", "bottom left"];

use leptos::{html::Video, prelude::*};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    DomException, MediaStream, MediaStreamConstraints, MediaStreamTrack, MediaTrackConstraints,
};

fn main() {
    leptos::mount::mount_to_body(Camera);
}

async fn open_camera() -> Result<MediaStream, JsValue> {
    let devices = window().navigator().media_devices()?;
    let video = MediaTrackConstraints::new();
    // A preference lets laptops fall back to their only camera.
    video.set_facing_mode_str("environment");
    // Plain values express preferences so cameras with lower limits still work.
    video.set_width_i32(3840);
    video.set_height_i32(2880);
    let request = MediaStreamConstraints::new();
    request.set_video(&video);
    JsFuture::from(devices.get_user_media_with_constraints(&request)?)
        .await?
        .dyn_into()
}

fn stop(stream: &MediaStream) {
    for track in stream.get_tracks() {
        track.unchecked_into::<MediaStreamTrack>().stop();
    }
}

fn message(error: JsValue) -> &'static str {
    match error.dyn_ref::<DomException>().map(|e| e.name()).as_deref() {
        Some("NotAllowedError") => {
            "Allow camera access in your browser’s site settings, then try again."
        }
        Some("NotFoundError") => "No camera found. Connect a camera and try again.",
        Some("NotReadableError") => "Camera unavailable. Close other apps using it and try again.",
        _ => "Couldn’t open the camera. Try a supported browser over HTTPS.",
    }
}

#[component]
fn Camera() -> impl IntoView {
    let video = NodeRef::<Video>::new();
    let pending = RwSignal::new(false);
    let live = RwSignal::new(false);
    let error = RwSignal::new("");

    let guided = RwSignal::new(false);
    let frames = StoredValue::new_local(Vec::new());
    let gallery = RwSignal::new(Gallery::default());
    let sequence = StoredValue::new(0usize);
    let selected = RwSignal::new(None::<Photo>);
    let confirming = RwSignal::new(false);
    let count = RwSignal::new(0usize);
    let preview = RwSignal::new(String::new());
    let original = RwSignal::new(String::new());
    let capturing = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let bounds = RwSignal::new(FULL);

    let reviewing = move || !preview.with(String::is_empty);
    let outline = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if !live.get() {
            outline.set(None);
            return;
        }
        if let Ok(timer) = set_interval_with_handle(
            move || {
                if !busy.get_untracked() {
                    outline.set(video.get_untracked().and_then(|v| capture::outline(&v)));
                }
            },
            std::time::Duration::from_millis(450),
        ) {
            on_cleanup(move || timer.clear());
        }
    });
    let reset = move || {
        frames.update_value(|v| v.clear());
        selected.set(None);
        confirming.set(false);
        count.set(0);
        original.set(String::new());
        preview.set(String::new());
        editing.set(false);

        bounds.set(FULL);
        error.set("");
    };

    let close = move || {
        if let Some(player) = video.get() {
            if let Some(stream) = player.src_object() {
                stop(&stream);
            }
            player.set_src_object(None);
        }
        live.set(false);
    };

    let toggle = move |_| {
        if live.get() {
            close();
            reset();
            return;
        }
        if pending.get() {
            return;
        }
        pending.set(true);
        error.set("");
        leptos::task::spawn_local(async move {
            match open_camera().await {
                Ok(stream) => {
                    let player = video.get().unwrap();
                    player.set_src_object(Some(&stream));
                    match player.play() {
                        Ok(promise) if JsFuture::from(promise.clone()).await.is_ok() => {
                            live.set(true)
                        }
                        _ => {
                            close();
                            error.set("Couldn’t play the camera preview. Try again.");
                        }
                    }
                }
                Err(reason) => error.set(message(reason)),
            }
            pending.set(false);
        });
    };

    let can_share = share::supported();
    let share_scan = move |_| {
        error.set("");
        let promise = preview.with_untracked(|url| share::open(url, &share::filename()));
        leptos::task::spawn_local(async move {
            if JsFuture::from(promise).await.is_err() {
                error.set("Couldn’t share this image. Try Download PNG instead.");
            }
        });
    };
    let dimensions = RwSignal::new((0, 0));
    let display = move |photo: Photo, url: String| {
        selected.set(Some(photo));
        preview.set(url);
        original.set(String::new());
        editing.set(false);
        confirming.set(false);
        error.set("");
    };
    let commit = move |photo: Photo, image: &rustyscan_core::RgbaImage| -> Result<(), JsValue> {
        let url = capture::png(image)?;
        dimensions.set(image.dimensions());
        let thumb = capture::thumbnail(image)?;
        busy.set(true);
        leptos::task::spawn_local(async move {
            let mut next = gallery.get_untracked();
            let stored = next.store(&photo, thumb).await.is_ok();
            if stored {
                gallery.set(next);
            }
            display(photo, url);
            if !stored {
                error.set("Gallery unavailable or full. Export this scan before leaving it. Earlier scans are unchanged.");
            }
            busy.set(false);
        });
        Ok(())
    };
    let prepare = move || {
        busy.set(true);
        error.set("");
        request_animation_frame(move || {
            request_animation_frame(move || {
                let shots = frames.try_update_value(std::mem::take).unwrap_or_default();
                let result = rustyscan_core::scan_frames(shots)
                    .ok_or(JsValue::NULL)
                    .and_then(|scan| {
                        let status = if scan.aligned > 0 {
                            format!("Glare reduction · {} shots combined", scan.aligned + 1)
                        } else if guided.get() {
                            "Shots didn’t line up. Using the first photo.".into()
                        } else if scan.cropped {
                            "Auto-cropped".into()
                        } else {
                            "Scan preview".into()
                        };
                        let id = sequence
                            .try_update_value(|n| {
                                *n += 1;
                                *n
                            })
                            .unwrap();
                        let output = std::sync::Arc::new(scan.image);
                        let source = scan
                            .uncropped
                            .map(std::sync::Arc::new)
                            .unwrap_or_else(|| output.clone());
                        commit(
                            Photo {
                                id,
                                source,
                                corners: scan.corners,

                                status,
                            },
                            &output,
                        )
                    });
                if result.is_err() {
                    error.set("Couldn’t prepare the image. Try again.");
                    busy.set(false);
                } else {
                    close();
                }
                count.set(0);
            })
        });
    };
    let edit = move |_| {
        let Some(photo) = selected.get() else { return };
        match capture::png(&photo.source) {
            Ok(url) => {
                bounds.set(photo.corners);
                original.set(url);
                editing.set(true);
                error.set("");
            }
            Err(_) => error.set("Couldn’t open the full image."),
        }
    };
    let update = move |rotate: bool| {
        let Some(mut photo) = selected.get() else {
            return;
        };
        if rotate {
            let (source, corners) = rustyscan_core::rotate(&photo.source, photo.corners);
            photo.source = source.into();
            photo.corners = corners;
        } else {
            photo.corners = bounds.get();
            photo.status = "Scan preview".into();
        }
        match photo.render() {
            Ok(image) => {
                if commit(photo, &image).is_err() {
                    error.set("Couldn’t save that edit.");
                }
            }
            _ => error.set("Keep all four corners apart and avoid crossing the edges."),
        }
    };
    let open = move |id| {
        let Some(entry) = gallery.with(|g| g.items.iter().find(|p| p.id == id).cloned()) else {
            return;
        };
        busy.set(true);
        leptos::task::spawn_local(async move {
            let result = entry.open().await.and_then(|photo| {
                let image = photo.render()?;
                let url = capture::png(&image)?;
                dimensions.set(image.dimensions());
                Ok((photo, url))
            });
            match result {
                Ok((photo, url)) => {
                    close();
                    reset();
                    display(photo, url);
                }
                Err(_) => error.set("Couldn’t open this scan."),
            }
            busy.set(false);
        });
    };
    let delete = move |_| {
        let Some(photo) = selected.get() else { return };
        busy.set(true);
        leptos::task::spawn_local(async move {
            if !gallery.with_untracked(|g| g.items.iter().any(|p| p.id == photo.id))
                || Gallery::delete(photo.id).await.is_ok()
            {
                gallery.update(|g| {
                    g.items.retain(|p| p.id != photo.id);
                    g.evicted = 0;
                });
                reset();
            } else {
                error.set("Couldn’t delete this scan. Try again.");
            }
            busy.set(false);
        });
    };
    let summary = move || {
        if editing.get() {
            "Drag each corner to the edge of the print.".to_string()
        } else {
            let (w, h) = dimensions.get();
            let status =
                selected.with(|p| p.as_ref().map(|p| p.status.clone()).unwrap_or_default());
            format!("{status} · {w} × {h}")
        }
    };

    let receive = move |promise| {
        busy.set(true);
        capturing.set(true);
        error.set("");
        leptos::task::spawn_local(async move {
            let result = camera::pixels(promise).await;
            capturing.set(false);
            match result {
                Ok(frame) => {
                    frames.update_value(|v| v.push(frame));
                    if !guided.get() || count.get() == 4 {
                        prepare();
                    } else {
                        count.update(|n| *n += 1);
                        busy.set(false);
                    }
                }
                Err(_) => {
                    busy.set(false);
                    error.set("Couldn’t capture this shot. Try again.");
                }
            }
        });
    };
    let shoot = move |_| {
        if busy.get() {
            return;
        }
        let player = video.get().unwrap();
        if player.ready_state() < 2 {
            error.set("Camera paused. Turn it off and try again.");
            return;
        }
        receive(camera::snapshot(&player, count.get() == 0));
    };

    let area = NodeRef::<leptos::html::Div>::new();
    let drag = RwSignal::new(None::<(i32, usize)>);
    let move_corner = move |event: web_sys::PointerEvent| {
        let Some((id, i)) = drag.get() else { return };
        if id != event.pointer_id() {
            return;
        }
        let rect = area.get().unwrap().get_bounding_client_rect();
        let px = (event.client_x() as f64 - rect.left()) / rect.width();
        let py = (event.client_y() as f64 - rect.top()) / rect.height();
        bounds.update(|b| b[i] = [px.clamp(0., 1.), py.clamp(0., 1.)]);
    };
    let hint = move || match count.get() {
        0 if guided.get() => "Keep the whole print in view for all five shots.".to_string(),
        0 => "Fit the whole photo inside the frame.".to_string(),
        n => format!("Move toward the {} and tap the shutter.", POSITIONS[n - 1]),
    };

    view! {
        <main>
            <h1>
                <svg viewBox="0 0 36 36" aria-hidden="true">
                    <path d="M12 3H7Q3 3 3 7V12M24 3H29Q33 3 33 7V12M3 24V29Q3 33 7 33H12M33 24V29Q33 33 29 33H24"/>
                    <rect x="9" y="10" width="18" height="16" rx="3"/>
                    <path d="M10 23L16 17L21 22L24 19L27 22"/>
                </svg>
                "RustyScan"
            </h1>
            <section class:review=reviewing class:live=move || live.get() aria-label="Camera preview">
                <div class="feed">
                    <video node_ref=video muted prop:muted=true playsinline aria-label="Live camera"></video>
                    <Show when=move || outline.with(Option::is_none)>
                        <div class="guides"></div>
                    </Show>
                    <svg class="outline" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        <polygon points=move || outline.get().unwrap_or_default() vector-effect="non-scaling-stroke"/>
                    </svg>
                    <Show when=move || count.get()!=0>
                        { (1..=4).map(|n| view! {
                            <span class=format!("target t{n}") class:active=move || count.get()==n class:done=move || count.get().gt(&n)>
                                {move || if count.get()>n {"✓".into()} else {n.to_string()}}
                            </span>
                        }).collect_view() }
                    </Show>
                </div>
                <Show when=reviewing>
                    <div class="photo" node_ref=area on:pointermove=move_corner
                        on:lostpointercapture=move |_| drag.set(None)>
                        <img src=move || if editing.get() {original.get()} else {preview.get()} alt="Scanned photo"/>
                        <Show when=move || editing.get()>
                            <div class="corners">
                                <svg class="outline" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                                    <polygon points=move || bounds.get().map(|[x,y]|format!("{},{}",x*100.,y*100.)).join(" ") vector-effect="non-scaling-stroke"/>
                                </svg>
                                {(0..4).map(|i| view! {
                                    <button class="handle" style=move || {let [x,y]=bounds.get()[i];format!("left:{}%;top:{}%",100.*x,100.*y)} aria-label=format!("Adjust {} corner",POSITIONS[i])
                                        on:pointerdown=move |ev| {
                                            let id=ev.pointer_id();
                                            if area.get().unwrap().set_pointer_capture(id).is_ok(){ drag.set(Some((id,i))); }
                                        }
                                        on:keydown=move |ev| {
                                            let (axis,d)=match ev.key().as_str(){
                                                "ArrowLeft"=>(0,-0.01),"ArrowRight"=>(0,0.01),
                                                "ArrowUp"=>(1,-0.01),"ArrowDown"=>(1,0.01),_=>return
                                            };
                                            ev.prevent_default();
                                            bounds.update(|b| b[i][axis]=(b[i][axis]+d).clamp(0.,1.));
                                        }></button>
                                }).collect_view()}
                            </div>
                        </Show>
                    </div>
                </Show>
                <Show when=move || busy.get()>
                    <div class="busy" role="status">{move ||if capturing.get() {"Hold still…"} else {"Processing scan…"}}</div>
                </Show>
                <div class="guides" aria-hidden="true"></div>
                <div class="prompt" role="status">
                    <svg viewBox="0 0 48 48" aria-hidden="true">
                        <path d="M5 18Q5 14 9 14H15L18 9H30L33 14H39Q43 14 43 18V35Q43 39 39 39H9Q5 39 5 35Z"/>
                        <circle cx="24" cy="26" r="7"/>
                    </svg>
                    <h2>{move || if pending.get() {"Opening camera…"} else if error.get().is_empty() {"Scan a photo"} else {"Camera unavailable"}}</h2>
                    <p>{move || if pending.get() {"Allow access in your browser when prompted."} else if error.get().is_empty() {"Enable your camera to get started."} else {error.get()}}</p>
                </div>
            </section>
            <Show when=move || !live.get() && !reviewing()>
                <button on:click=toggle disabled=move || pending.get() || busy.get()>
                    {move || if pending.get() {"Opening…"} else if error.get().is_empty() {"Enable camera"} else {"Try again"}}
                </button>
            </Show>
            <Show when=move || live.get()>
                <div class="mode">
                    <span>"Glare removal" <small>"5 shots"</small></span>
                    <button class="switch" role="switch" aria-label="Glare removal"
                        aria-checked=move || guided.get().to_string()
                        disabled=move || busy.get() || count.get()!=0
                        on:click=move |_| guided.update(|v| *v = !*v)>
                        {move || if guided.get() {"On"} else {"Off"}}
                    </button>
                </div>
                <div class="hint" role="status">{hint}</div>
                <div class="controls">
                    <button class="quiet" on:click=toggle disabled=move || busy.get()>"Turn off"</button>
                    <button class="shutter" aria-label="Capture photo" on:click=shoot disabled=move || busy.get()></button>
                    <span>{move || if guided.get() {format!("{} / 5", count.get()+1)} else {"Single".into()}}</span>
                </div>
            </Show>
            <Show when=reviewing>
                <div class="hint" role="status">{summary}</div>
                <Show when=move || !editing.get() && !busy.get()>
                    <Show when=move || confirming.get()>
                        <div class="actions confirm">
                            <button class="quiet" on:click=move |_|confirming.set(false)>"Cancel"</button>
                            <button class="delete" on:click=delete>"Delete scan?"</button>
                        </div>
                    </Show>
                    <Show when=move || !confirming.get()>
                    <div class="actions review-tools">
                        <button class="quiet rotate" on:click=move |_|update(true)>"Rotate"</button>
                        <button class="quiet adjust" on:click=edit>"Adjust corners"</button>
                        <button class="quiet remove" on:click=move |_|confirming.set(true)>"Delete"</button>
                    </div>
                    <div class="exports">
                    <button class="quiet next" on:click=move |e| {reset();toggle(e);}>"New scan"</button>
                    {can_share.then(||view!{
                        <button class="save share" on:click=share_scan>"Save or share"</button>
                    })}
                    <a class=if can_share {"download"} else {"save"} on:click=move |event| {
                            if let Some(link)=event.target().and_then(|e|e.dyn_into::<web_sys::Element>().ok()){
                                let _=link.set_attribute("download",&share::filename());
                            }
                        } download="RustyScan.png" href=move || preview.get()>"Download PNG"</a>
                    </div>
                    </Show>
                </Show>
                <Show when=move || editing.get()>
                    <div class="actions">
                        <button class="quiet" disabled=move || busy.get() on:click=move |_| {editing.set(false);original.set(String::new());error.set("");}>"Cancel"</button>
                        <button class="quiet" disabled=move || busy.get() on:click=move |_| bounds.set(FULL)>"Reset"</button>
                        <button disabled=move || busy.get() on:click=move |_| update(false)>"Apply"</button>
                    </div>
                </Show>
            </Show>
            <Show when=move || live.get() || reviewing()>
                <div role="alert">{error}</div>
            </Show>
            <Show when=move || !editing.get() && !busy.get() && !pending.get() && count.get()==0 && gallery.with(|g|!g.items.is_empty())>
                <aside aria-label="Session scans">
                    <strong>{move ||gallery.with(|g|format!("This session · {}",g.items.len()))}</strong>
                    <div class="strip">
                        {move || gallery.with(|g|g.items.iter().rev().map(|photo|{
                            let id=photo.id;
                            view!{
                                <button class="thumb" aria-pressed=move ||selected.with(|p|p.as_ref().is_some_and(|p|p.id==id)).to_string()
                                    on:click=move |_|open(id)>
                                    <img src=photo.thumb.as_ref().clone() alt=format!("Scan {id}")/>
                                </button>
                            }
                        }).collect_view())}
                    </div>
                    <small>"Local to this page. Reloading ends the session. Oldest scans expire at 256 MiB."</small>
                    <div role="status">{move ||gallery.with(|g|if g.evicted>0 {format!("Removed {} older {} to free space.",g.evicted,if g.evicted==1 {"scan"}else{"scans"})}else{String::new()})}</div>
                </aside>
            </Show>
            <footer>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                    <rect x="5" y="10" width="14" height="11" rx="3"/>
                    <path d="M8 10V7a4 4 0 0 1 8 0V10"/>
                </svg>
                "Your photos stay on this device"
            </footer>
        </main>
    }
}
