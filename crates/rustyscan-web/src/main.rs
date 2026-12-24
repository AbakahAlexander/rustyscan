//! Save a single scan or try the five-shot glare removal guide.
mod capture;
use capture::FULL;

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
    let count = RwSignal::new(0usize);
    let preview = RwSignal::new(String::new());
    let original = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let bounds = RwSignal::new(FULL);
    let applied = RwSignal::new(FULL);
    let reviewing = move || !preview.with(String::is_empty);
    let reset = move || {
        frames.update_value(|v| v.clear());
        count.set(0);
        original.set(String::new());
        preview.set(String::new());
        editing.set(false);
        applied.set(FULL);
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

    let prepare = move |crop| {
        busy.set(true);
        error.set("");
        // Give the browser a chance to paint the busy state before encoding.
        request_animation_frame(move || {
            request_animation_frame(move || {
                // Until alignment and glare removal exist, export only the reference.
                let result = frames.with_value(|v| capture::png(&v[0], crop));
                match result {
                    Ok(url) => {
                        if !reviewing() {
                            original.set(url.clone());
                            close();
                            frames.update_value(|v| v.truncate(1));
                        }
                        preview.set(url);
                        applied.set(crop);
                        editing.set(false);
                    }
                    Err(_) => {
                        error.set("Couldn’t prepare the image. Try again.");
                        if live.get() {
                            frames.update_value(|v| v.truncate(count.get()));
                        }
                    }
                }
                busy.set(false);
            })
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
        match capture::snapshot(&player) {
            Ok(frame) => {
                error.set("");
                frames.update_value(|v| v.push(frame));
                if !guided.get() || count.get() == 4 {
                    prepare(FULL);
                } else {
                    count.update(|n| *n += 1);
                }
            }
            Err(_) => error.set("Couldn’t capture this shot. Try again."),
        }
    };

    let area = NodeRef::<leptos::html::Div>::new();
    let drag = RwSignal::new(None::<(i32, usize, usize)>);
    let move_corner = move |event: web_sys::PointerEvent| {
        let Some((id, x, y)) = drag.get() else { return };
        if id != event.pointer_id() {
            return;
        }
        let rect = area.get().unwrap().get_bounding_client_rect();
        let px = (event.client_x() as f64 - rect.left()) / rect.width();
        let py = (event.client_y() as f64 - rect.top()) / rect.height();
        bounds.update(|b| {
            b[x] = if x == 0 {
                px.clamp(0., b[2] - 0.15)
            } else {
                px.clamp(b[0] + 0.15, 1.)
            };
            b[y] = if y == 1 {
                py.clamp(0., b[3] - 0.15)
            } else {
                py.clamp(b[1] + 0.15, 1.)
            };
        });
    };
    let hint = move || match count.get() {
        0 if guided.get() => "Five-shot demo. Only the first shot is saved.".to_string(),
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
                    <video node_ref=video muted playsinline aria-label="Live camera"></video>
                    <div class="guides"></div>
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
                        <img src=move || if editing.get() {original.get()} else {preview.get()} alt="Reference photo"/>
                        <Show when=move || editing.get()>
                            <div class="crop" style=move || {
                                let [l,t,r,b]=bounds.get();
                                format!("inset:{}% {}% {}% {}%",100.*t,100.*(1.-r),100.*(1.-b),100.*l)
                            }>
                                {[(0,1),(2,1),(2,3),(0,3)].into_iter().enumerate().map(|(i,(x,y))| view! {
                                    <button class=format!("handle t{}",i+1) aria-label=format!("Adjust {} corner",POSITIONS[i])
                                        on:pointerdown=move |ev| {
                                            let id=ev.pointer_id();
                                            if area.get().unwrap().set_pointer_capture(id).is_ok(){ drag.set(Some((id,x,y))); }
                                        }
                                        on:keydown=move |ev| {
                                            let (axis,d)=match ev.key().as_str(){
                                                "ArrowLeft"=>(x,-0.01),"ArrowRight"=>(x,0.01),
                                                "ArrowUp"=>(y,-0.01),"ArrowDown"=>(y,0.01),_=>return
                                            };
                                            ev.prevent_default();
                                            bounds.update(|b| b[axis]=if axis<2 {(b[axis]+d).clamp(0.,b[axis+2]-0.15)} else {(b[axis]+d).clamp(b[axis-2]+0.15,1.)});
                                        }></button>
                                }).collect_view()}
                            </div>
                        </Show>
                    </div>
                </Show>
                <Show when=move || busy.get()>
                    <div class="busy" role="status">"Preparing preview…"</div>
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
                <button on:click=toggle disabled=move || pending.get()>
                    {move || if pending.get() {"Opening…"} else if error.get().is_empty() {"Enable camera"} else {"Try again"}}
                </button>
            </Show>
            <Show when=move || live.get()>
                <div class="mode">
                    <span>"Glare removal" <small>"Demo only"</small></span>
                    <button class="switch" role="switch" aria-label="Glare removal demo"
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
                <div class="hint">{move || if editing.get() {"Drag the corners to crop."} else if guided.get() {"First shot · Glare removal not applied"} else {"Scan preview"}}</div>
                <Show when=move || !editing.get()>
                    <div class="actions review-tools">
                        <button class="quiet" on:click=move |e| {reset(); toggle(e);}>"Retake"</button>
                        <button class="quiet" on:click=move |_| {bounds.set(applied.get());editing.set(true);}>"Crop"</button>
                    </div>
                    <a class="save" download="RustyScan.png" href=move || preview.get()>"Save scan"</a>
                </Show>
                <Show when=move || editing.get()>
                    <div class="actions">
                        <button class="quiet" disabled=move || busy.get() on:click=move |_| {editing.set(false);error.set("");}>"Cancel"</button>
                        <button class="quiet" disabled=move || busy.get() on:click=move |_| bounds.set(FULL)>"Reset"</button>
                        <button disabled=move || busy.get() on:click=move |_| prepare(bounds.get())>"Apply"</button>
                    </div>
                </Show>
            </Show>
            <Show when=move || live.get() || reviewing()>
                <div role="alert">{error}</div>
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
