//! Save a single scan or try the five-shot glare removal guide.
mod batch;
mod camera;
mod capture;
mod gallery;
mod processor;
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
    if web_sys::window().is_some() {
        leptos::mount::mount_to_body(Camera);
    }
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
    let sampling = RwSignal::new(false);
    let sample_failed = RwSignal::new(false);
    let inspecting = RwSignal::new(false);
    let aimed = RwSignal::new(false);
    let dragging_sample = RwSignal::new(false);
    let live = RwSignal::new(false);
    let error = RwSignal::new("");

    let guided = RwSignal::new(false);
    let export = StoredValue::new_local(None::<web_sys::Blob>);
    let draft = RwSignal::new(String::new());
    let turning = RwSignal::new(0u8);
    let busy = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let recent = StoredValue::new_local(gallery::Recent::default());
    let switching = RwSignal::new(false);
    let gallery = RwSignal::new(Gallery::default());
    let session = batch::Session::new();
    let pdf_url = RwSignal::new(String::new());
    let exporting = RwSignal::new(false);
    let progress = RwSignal::new(0usize);
    let invalidate_pdf = move || {
        let url = pdf_url.get_untracked();
        if !url.is_empty() {
            let _ = web_sys::Url::revoke_object_url(&url);
            pdf_url.set(String::new());
        }
    };
    Effect::new(move |_| {
        gallery.track();
        invalidate_pdf();
    });
    let make_pdf = move |_| {
        if busy.get() || saving.get() {
            return;
        }
        error.set("");
        busy.set(true);
        exporting.set(true);
        progress.set(0);
        leptos::task::spawn_local(async move {
            match batch::export(gallery.get_untracked(), progress).await {
                Ok(url) => pdf_url.set(url),
                Err(_) => error.set("Couldn’t prepare the PDF. Your scans are still available."),
            }
            exporting.set(false);
            busy.set(false);
        });
    };
    let sequence = StoredValue::new(0usize);
    let selected = RwSignal::new_local(None::<Photo>);
    let confirming = RwSignal::new(false);
    let count = RwSignal::new(0usize);
    let preview = RwSignal::new(String::new());
    let original = RwSignal::new(String::new());
    let editing = RwSignal::new(false);
    let bounds = RwSignal::new(FULL);

    let reviewing = move || !preview.with(String::is_empty);
    let outline = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if !live.get() || sampling.get() {
            outline.set(None);
            return;
        }
        let continuous = session.active.get();
        if let Ok(timer) = set_interval_with_handle(
            move || {
                if continuous {
                    if let Some(player) = video.get_untracked() {
                        session.tick(&player, outline, sequence, gallery, error);
                    }
                } else if !busy.get_untracked() {
                    outline.set(video.get_untracked().and_then(|v| capture::outline(&v)));
                }
            },
            std::time::Duration::from_millis(if continuous { 125 } else { 450 }),
        ) {
            on_cleanup(move || {
                timer.clear();
                if continuous {
                    batch::discard();
                }
            });
        }
    });
    let release = move || {
        for url in [preview.get_untracked(), original.get_untracked()] {
            if !url.is_empty() {
                let _ = web_sys::Url::revoke_object_url(&url);
            }
        }
        export.set_value(None);
    };
    let reset = move || {
        sampling.set(false);
        aimed.set(false);
        inspecting.set(false);
        sample_failed.set(false);
        processor::discard();
        camera::take_preview();
        release();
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
        sample_failed.set(false);
        if live.get() {
            close();
            reset();
            return;
        }
        if pending.get() {
            return;
        }
        processor::warm();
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

    let prefer_share = share::preferred();
    let share_failed = RwSignal::new(false);
    let share_scan = move |_| {
        let Some(blob) = export.get_value() else {
            return;
        };
        error.set("");
        let promise = share::open(&blob, &share::filename());
        leptos::task::spawn_local(async move {
            if JsFuture::from(promise).await.is_err() && export.get_value().as_ref() == Some(&blob)
            {
                share_failed.set(true);
                error.set("Couldn’t share this image. Try Download PNG instead.");
            }
        });
    };
    let dimensions = RwSignal::new((0, 0));
    let display = move |id,
                        turns,
                        status: String,
                        output: processor::Output,
                        prepared: Option<String>|
          -> Result<(), JsValue> {
        let store = prepared.is_none();
        let url = match prepared {
            Some(url) => url,
            None => web_sys::Url::create_object_url_with_blob(&output.png)?,
        };
        let editor =
            web_sys::Url::create_object_url_with_blob(&output.editor).inspect_err(|_| {
                let _ = web_sys::Url::revoke_object_url(&url);
            })?;
        let cached = output.clone();
        let photo = Photo {
            id,
            turns,
            status,
            source: output.source,
            corners: output.corners,
        };
        release();
        selected.set(Some(photo.clone()));
        share_failed.set(false);
        export.set_value(Some(output.png));
        dimensions.set(output.dimensions);
        preview.set(url);
        original.set(editor);
        editing.set(false);
        confirming.set(false);
        error.set("");
        if store {
            saving.set(true);
            leptos::task::spawn_local(async move {
                let mut next = gallery.get_untracked();
                if next.store(&photo, output.thumb).await.is_ok() {
                    recent.update_value(|r| r.remember(id, cached, &next));
                    gallery.set(next);
                } else {
                    error.set("Gallery unavailable or full. Export this scan before leaving it. Earlier scans are unchanged.");
                }
                saving.set(false);
            });
        } else {
            gallery.with_untracked(|g| recent.update_value(|r| r.remember(id, cached, g)));
        }
        Ok(())
    };
    let edit = move |_| {
        let Some(photo) = selected.get() else { return };
        bounds.set(photo.corners);
        editing.set(true);
        error.set("");
    };
    let update = move |rotate: bool| {
        let Some(mut photo) = selected.get() else {
            return;
        };
        if rotate {
            turning.update(|turns| *turns = (*turns % 4) + 1);
            if busy.get() {
                return;
            }
        } else {
            if bounds.get() == photo.corners {
                editing.set(false);
                return;
            }
            photo.corners = bounds.get();
            photo.status = "Scan preview".into();
            draft.set(processor::crop_preview(photo.corners.as_flattened()));
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            // Collapse quick repeated taps into the latest requested orientation.
            loop {
                let turns = turning.get() % 4;
                if rotate && turns == 0 {
                    break;
                }
                let mut points = photo.corners;
                for _ in 0..turns {
                    points = rustyscan_core::rotate_corners(points);
                }
                let orientation = (photo.turns + turns) % 4;
                let job = processor::render(&photo.source, points.as_flattened(), orientation);
                let result = processor::result(job).await;
                if turns != turning.get() % 4 {
                    continue;
                }
                if result
                    .and_then(|output| {
                        display(photo.id, orientation, photo.status.clone(), output, None)
                    })
                    .is_err()
                {
                    error.set(if rotate {
                        "Couldn’t rotate this scan."
                    } else {
                        "Couldn’t apply the crop. Check the corners and try again."
                    });
                }
                break;
            }
            draft.set(String::new());
            turning.set(0);
            busy.set(false);
        });
    };
    let open = move |id| {
        let Some(entry) = gallery.with(|g| g.items.iter().find(|p| p.id == id).cloned()) else {
            return;
        };
        if selected.with(|photo| photo.as_ref().is_some_and(|p| p.id == id)) {
            return;
        }
        switching.set(true);
        busy.set(true);
        leptos::task::spawn_local(async move {
            let result = async {
                let cached = recent.with_value(|r| r.get(id));
                let (turns, status, output) = if let Some(output) = cached {
                    (entry.turns, entry.status, output)
                } else {
                    let photo = entry.open().await?;
                    let output = processor::result(processor::render(
                        &photo.source,
                        photo.corners.as_flattened(),
                        photo.turns,
                    ))
                    .await?;
                    (photo.turns, photo.status, output)
                };
                let url = gallery::prepare(&output.png)
                    .await?
                    .as_string()
                    .ok_or(JsValue::NULL)?;
                display(id, turns, status, output, Some(url))
            }
            .await;
            if result.is_ok() {
                sampling.set(false);
                close();
            } else {
                error.set("Couldn’t open this scan.");
            }
            switching.set(false);
            busy.set(false);
        });
    };
    let stop_batch = move |_| {
        if session.writing.get() {
            return;
        }
        session.active.set(false);
        // Opening a scan closes the camera only after its preview has decoded.
        if let Some(id) = gallery.with(|g| g.batch.last().copied()) {
            open(id);
        } else {
            error.set("No scans captured. Restart continuous scanning and pause with all four edges in view.");
        }
    };
    let position = move || {
        selected.with(|p| {
            p.as_ref()
                .and_then(|p| gallery.with(|g| g.batch.iter().position(|id| *id == p.id)))
        })
    };
    let move_page = move |offset: isize| {
        if let Some(index) = position() {
            gallery.update(|g| {
                let other = index.saturating_add_signed(offset);
                if other < g.batch.len() {
                    g.batch.swap(index, other);
                }
            });
        }
    };
    let delete = move |_| {
        let Some(photo) = selected.get() else { return };
        busy.set(true);
        leptos::task::spawn_local(async move {
            if !gallery.with_untracked(|g| g.items.iter().any(|p| p.id == photo.id))
                || Gallery::delete(photo.id).await.is_ok()
            {
                session.forget(photo.id);
                recent.update_value(|r| r.remove(photo.id));
                gallery.update(|g| {
                    g.batch.retain(|id| *id != photo.id);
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

    let save_scan = move |status, output| {
        let id = sequence
            .try_update_value(|n| {
                *n += 1;
                *n
            })
            .unwrap();
        display(id, 0, status, output, None)
    };
    let start_sample = move || {
        inspecting.set(false);
        sampling.set(true);
        processor::warm();
        live.set(true);
    };
    let feed = NodeRef::<leptos::html::Div>::new();
    let aim = move |ev: web_sys::PointerEvent| {
        if !sampling.get() || busy.get() || count.get() == 0 {
            return;
        }
        let rect = feed.get().unwrap().get_bounding_client_rect();
        let x = (ev.client_x() as f64 - rect.left()) / rect.width();
        let y = (ev.client_y() as f64 - rect.top()) / rect.height();
        let (tx, ty) = [(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)][count.get() - 1];
        if (x - tx).abs() < 0.13 && (y - ty).abs() < 0.16 {
            aimed.set(true);
        }
    };
    let needs_aim = move || sampling.get() && count.get() != 0 && !aimed.get();
    let receive = move |promise| {
        busy.set(true);
        error.set("");
        leptos::task::spawn_local(async move {
            let frame = JsFuture::from(promise).await;
            let Ok(frame) = frame else {
                busy.set(false);
                error.set("Couldn’t capture this shot. Try again.");
                return;
            };
            let last = !guided.get() || count.get() == 4;
            let job = processor::submit(frame, count.get() == 0, last);
            if last {
                draft.set(camera::take_preview());
                let result = processor::result(job).await.and_then(|output| {
                    let status = if output.aligned > 0 {
                        format!("Glare reduction · {} shots combined", output.aligned + 1)
                    } else if guided.get() {
                        "Shots didn’t line up. Using the first photo.".into()
                    } else if output.corners != FULL {
                        "Auto-cropped".into()
                    } else {
                        "Scan preview".into()
                    };
                    let status = if sampling.get() {
                        format!("Sample · {status}")
                    } else {
                        status
                    };
                    save_scan(status, output)
                });
                if result.is_ok() {
                    close();
                } else {
                    error.set("Couldn’t prepare the image. Try again.");
                }
                draft.set(String::new());
                count.set(0);
            } else if JsFuture::from(job).await.is_ok() {
                aimed.set(false);
                count.update(|n| *n += 1);
            } else {
                error.set("Couldn’t capture this shot. Try again.");
            }
            busy.set(false);
        });
    };
    let shoot = move |_| {
        if busy.get() {
            return;
        }
        if sampling.get() {
            if !needs_aim() {
                receive(processor::sample_frame(count.get()));
            }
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
        if busy.get() {
            return;
        }
        let Some((id, i)) = drag.get() else { return };
        if id != event.pointer_id() {
            return;
        }
        let rect = area.get().unwrap().get_bounding_client_rect();
        let px = (event.client_x() as f64 - rect.left()) / rect.width();
        let py = (event.client_y() as f64 - rect.top()) / rect.height();
        bounds.update(|b| b[i] = [px.clamp(0., 1.), py.clamp(0., 1.)]);
    };
    let hint = move || {
        if needs_aim() {
            format!(
                "Move to or tap target {} to change the reflection.",
                count.get()
            )
        } else if sampling.get() && live.get() {
            "Tap the shutter to capture this view.".into()
        } else {
            match count.get() {
                0 if guided.get() => "Keep the whole print in view for all five shots.".to_string(),
                0 => "Fit the whole photo inside the frame.".to_string(),
                n => format!("Move toward the {} and tap the shutter.", POSITIONS[n - 1]),
            }
        }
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
            <section class:inspect-mode=move || inspecting.get() class:simulation=move || sampling.get() && live.get() class:review=reviewing class:live=move || live.get() aria-label="Camera preview">
                <Show when=move || inspecting.get()>
                    <div class="sample-intro">
                        <strong>"Original photo"</strong>
                        <button class="enlarge" aria-label="Enlarge original photo" on:click=move |_|processor::inspect_sample()>
                            <img src=processor::sample_url(0) alt="Glare on the game box" draggable="true"
                                on:dragstart=move |_|dragging_sample.set(true)
                                on:dragend=move |_|dragging_sample.set(false)
                                on:error=move |_|{inspecting.set(false);sample_failed.set(true);}/>
                        </button>
                        <span>"Tap to zoom in on the glare."</span>
                        <div class="drop-zone" class:ready=move ||dragging_sample.get()
                            on:dragover=move |ev|ev.prevent_default()
                            on:drop=move |ev|{ev.prevent_default();if dragging_sample.get(){dragging_sample.set(false);start_sample();}}>
                            "Drag the photo here to scan"
                        </div>
                    </div>
                </Show>
                <div class="feed" node_ref=feed on:pointermove=aim on:pointerdown=aim>
                    <Show when=move || sampling.get() && live.get()>
                        <img class="sample-frame" draggable="false" alt="Sample camera view"
                            src=move || processor::sample_url(if aimed.get(){count.get()}else{count.get().saturating_sub(1)})/>
                    </Show>
                    <video node_ref=video muted prop:muted=true playsinline aria-label="Live camera"></video>
                    <Show when=move || outline.with(Option::is_none)>
                        <div class="guides"></div>
                    </Show>
                    <svg class="outline" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        <polygon points=move || outline.get().unwrap_or_default() vector-effect="non-scaling-stroke"/>
                    </svg>
                    <Show when=move || count.get()!=0>
                        { (1..=4).map(|n| view! {
                            <button disabled=move || !sampling.get() || count.get()!=n || busy.get()
                                aria-label=format!("Aim at target {n}") on:click=move |_|aimed.set(true)
                                class=format!("target t{n}") class:locked=move || aimed.get() && count.get()==n class:active=move || count.get()==n class:done=move || count.get().gt(&n)>
                                {move || if count.get()>n {"✓".into()} else {n.to_string()}}
                            </button>
                        }).collect_view() }
                    </Show>
                </div>
                <Show when=reviewing>
                    <div class="photo" class:turn=move || turning.get()%2==1 style:transform=move ||format!("rotate({}deg)",90*u16::from(turning.get()%4)) node_ref=area on:pointermove=move_corner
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
                <Show when=move || !draft.with(String::is_empty)>
                    <img class="draft" src=draft alt="Scan preview"/>
                </Show>
                <Show when=move || session.active.get() && session.captured.get().is_some()>
                    <div class="capture-notice" role="status">
                        {move ||gallery.with(|g|format!("✓ Captured · {}",g.batch.len()))}
                    </div>
                </Show>
                <Show when=move || busy.get()>
                    <div class="busy" role="progressbar" aria-label="Preparing image"></div>
                </Show>
                <div class="guides" aria-hidden="true"></div>
                <div class="prompt" role="status">
                    <svg viewBox="0 0 48 48" aria-hidden="true">
                        <path d="M5 18Q5 14 9 14H15L18 9H30L33 14H39Q43 14 43 18V35Q43 39 39 39H9Q5 39 5 35Z"/>
                        <circle cx="24" cy="26" r="7"/>
                    </svg>
                    <h2>{move || if pending.get() {"Opening camera…"} else if error.get().is_empty() {"Scan a photo"} else {"Camera unavailable"}}</h2>
                    <p>{move || if sample_failed.get() {"Couldn’t load the sample. Try again."} else if pending.get() {"Allow access in your browser when prompted."} else if error.get().is_empty() {"Enable your camera or try a sample."} else {error.get()}}</p>
                </div>
            </section>
            <Show when=move || inspecting.get()>
                <div class="actions">
                    <button class="quiet" on:click=move |_|reset()>"Back"</button>
                    <button on:click=move |_|start_sample()>"Start scanning"</button>
                </div>
            </Show>
            <Show when=move || !live.get() && !reviewing() && !inspecting.get()>
                <button on:click=toggle disabled=move || pending.get() || busy.get() || saving.get()>
                    {move || if pending.get() {"Opening…"} else if error.get().is_empty() {"Enable camera"} else {"Try again"}}
                </button>
                <button class="quiet sample" on:click=move |_|{reset();inspecting.set(true);} disabled=move || pending.get() || busy.get() || saving.get()>
                    "Try sample scan"
                </button>
            </Show>
            <Show when=move || live.get() && session.active.get()>
                <div class="batch-status">
                    <div class="batch-count">
                        {move ||gallery.with(|g|g.items.iter().rev().find(|item|g.batch.contains(&item.id))
                            .map(|item|view!{<img src=item.thumb.as_ref().clone() alt="Latest capture"/>}))}
                        <div class="batch-summary">
                            <span class="beta">"Beta"</span>
                            <strong>{move ||gallery.with(|g| format!("{} saved", g.batch.len()))}</strong>
                        </div>
                    </div>
                    <button class="stop-batch" on:click=stop_batch disabled=move ||session.writing.get()>
                        {move ||gallery.with(|g|if g.batch.is_empty() {"Stop"} else {"Stop & review"})}
                    </button>
                </div>
                <div class="hint" role="status">{move ||session.hint.get()}</div>
            </Show>
            <Show when=move || live.get() && !session.active.get() && !switching.get()>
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
                    <button class="quiet" on:click=toggle disabled=move || busy.get()>{move || if sampling.get() {"Exit sample"}else{"Turn off"}}</button>
                    <button class="shutter" aria-label="Capture photo" on:click=shoot disabled=move || busy.get() || needs_aim()></button>
                    <span>{move || if guided.get() {format!("{} / 5", count.get()+1)} else {"Single".into()}}</span>
                </div>
                <Show when=move || !sampling.get() && count.get()==0>
                    <button class="quiet continuous" title="Capture flat items automatically, one view each" disabled=move ||busy.get() || saving.get()
                        on:click=move |_|{error.set("");outline.set(None);session.start();}>
                        {move ||gallery.with(|g|if g.batch.is_empty(){"Start continuous scan"}else{"Continue scanning"})}
                        <span class="beta">"Beta"</span>
                    </button>
                </Show>
            </Show>
            <Show when=reviewing>
                <div class="hint" role="status">{summary}</div>
                <Show when=move || !editing.get() && (!busy.get() || switching.get() || turning.get()!=0)>
                    <Show when=move || confirming.get()>
                        <div class="actions confirm">
                            <button class="quiet" on:click=move |_|confirming.set(false)>"Cancel"</button>
                            <button class="delete" disabled=move || busy.get() on:click=delete>"Delete scan?"</button>
                        </div>
                    </Show>
                    <Show when=move || !confirming.get()>
                    <div class="actions review-tools">
                        <button class="quiet rotate" disabled=move || saving.get() || switching.get() on:click=move |_|update(true)>"Rotate"</button>
                        <button class="quiet adjust" disabled=move || saving.get() || busy.get() on:click=edit>"Adjust corners"</button>
                        <button class="quiet remove" disabled=move || saving.get() || busy.get() on:click=move |_|confirming.set(true)>"Delete"</button>
                    </div>
                    <div class="exports">
                    <button class="quiet next" disabled=move || saving.get() || busy.get() on:click=move |e| {let sample=sampling.get();reset();if !sample {toggle(e);}}>"New scan"</button>
                    <Show when=move || prefer_share && !share_failed.get() fallback=move || view! {
                        <a class="save" on:click=move |event| {
                            if let Some(link)=event.target().and_then(|e|e.dyn_into::<web_sys::Element>().ok()){
                                let _=link.set_attribute("download",&share::filename());
                            }
                        } download="RustyScan.png" href=move || (!busy.get()).then(||preview.get())>{move ||if turning.get()!=0 {"Preparing PNG…"} else {"Download PNG"}}</a>
                    }>
                        <button class="save share" disabled=move || busy.get() on:click=share_scan>"Save or share"</button>
                    </Show>
                    </div>
                    </Show>
                </Show>
                <Show when=move || editing.get()>
                    <div class="actions">
                        <button class="quiet" disabled=move || busy.get() on:click=move |_| {editing.set(false);error.set("");}>"Cancel"</button>
                        <button class="quiet" disabled=move || busy.get() on:click=move |_| bounds.set(FULL)>"Reset"</button>
                        <button disabled=move || busy.get() on:click=move |_| update(false)>"Apply"</button>
                    </div>
                </Show>
            </Show>
            <Show when=move || !live.get() && !inspecting.get() && !editing.get() && !pending.get() && gallery.with(|g|!g.batch.is_empty())>
                <div class="batch-tools">
                    <Show when=move ||position().is_some()>
                        <div class="order">
                            <button class="quiet" disabled=move ||busy.get() || saving.get() ||position()==Some(0) on:click=move |_|move_page(-1)>"Earlier"</button>
                            <span>{move ||format!("Page {} of {}",position().unwrap_or(0)+1,gallery.with(|g|g.batch.len()))}</span>
                            <button class="quiet" disabled=move ||busy.get() || saving.get() || (position().unwrap_or(0)+1>=gallery.with(|g|g.batch.len())) on:click=move |_|move_page(1)>"Later"</button>
                        </div>
                    </Show>
                    <Show when=move ||pdf_url.with(String::is_empty) fallback=move ||view!{
                        <a class="save" href=pdf_url download=move ||share::filename().replace(".png",".pdf")>"Download PDF"</a>
                    }>
                        <button class="pdf" disabled=move ||busy.get() ||saving.get() on:click=make_pdf>
                            {move || if exporting.get(){format!("Preparing PDF · {} / {}",progress.get(),gallery.with(|g|g.batch.len()))}else{format!("Create PDF · {} scans",gallery.with(|g|g.batch.len()))}}
                        </button>
                    </Show>
                </div>
            </Show>
            <Show when=move || live.get() || reviewing() || gallery.with(|g|!g.batch.is_empty())>
                <div role="alert">{error}</div>
            </Show>
            <Show when=move || !inspecting.get() && !session.active.get() && !(sampling.get() && live.get()) && !editing.get() && !pending.get() && count.get()==0 && gallery.with(|g|!g.items.is_empty())>
                <aside aria-label="Session scans">
                    <strong>{move ||gallery.with(|g|format!("This session · {}",g.items.len()))}</strong>
                    <div class="strip">
                        {move || gallery.with(|g|g.ordered().into_iter().enumerate().map(|(index,photo)|{
                            let id=photo.id;
                            view!{
                                <button class="thumb" disabled=move || busy.get() || saving.get() aria-pressed=move ||selected.with(|p|p.as_ref().is_some_and(|p|p.id==id)).to_string()
                                    on:click=move |_|open(id)>
                                    <img src=photo.thumb.as_ref().clone() alt=if index.lt(&g.batch.len()){format!("Page {}",index+1)}else{format!("Scan {id}")}/>
                                </button>
                            }
                        }).collect_view())}
                    </div>
                    <small>{move ||gallery.with(|g|if g.batch.is_empty(){"Local to this page. Reloading ends the session. Oldest scans expire at 256 MiB."}else{"Save your PDF before reloading. Continuous scans stop at 256 MiB."})}</small>
                    <div role="status">{move ||gallery.with(|g|if g.evicted>0 {format!("Removed {} older {} to free space.",g.evicted,if g.evicted==1 {"scan"}else{"scans"})}else{String::new()})}</div>
                </aside>
            </Show>
            <footer>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                    <rect x="5" y="10" width="14" height="11" rx="3"/>
                    <path d="M8 10V7a4 4 0 0 1 8 0V10"/>
                </svg>
                "Your photos stay on this device"
                <span>
                    "Like RustyScan? "
                    <a href="https://github.com/AbakahAlexander/rustyscan" target="_blank" rel="noopener noreferrer">"Star it on GitHub"</a>
                </span>
            </footer>
        </main>
    }
}
