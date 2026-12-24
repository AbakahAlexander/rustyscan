# RustyScan low-level design

## 1. What RustyScan will do

RustyScan will turn printed photos into digital images using a phone camera.
The first version will run in a web browser.

- **Phase 1** will guide the user through five shots of one print and combine them into one image with less glare.
- **Phase 2** will let the user move the camera over an album and save several photos together.

This document describes the planned implementation. Google published the
main steps of its glare removal method in [How PhotoScan works](https://research.google/blog/photoscan-taking-glare-free-pictures-of-pictures/).
The RustyScan implementation and its performance on phones still need testing.

## 2. How the parts fit together

```text
Phone camera
    ↓
Web app       Shows the live view and guides the user
    ↓         Passes captured images to the core
Rust core     Aligns, combines and straightens the images
    ↓         Returns the finished photo
Web app       Shows a preview and lets the user save it
```

The web app handles the camera and screen. The core works with image data
and has no dependency on the browser. This lets us test it with saved
images and reuse it later in Android and iOS apps.

## 3. Tools

| Tool | Job in RustyScan |
| --- | --- |
| Rust | Run the scanning steps and keep track of each scan. |
| [Leptos](https://book.leptos.dev/deployment/csr.html) | Display the camera view, capture guides and final preview. |
| [WebAssembly (WASM)](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html) | Run the compiled Rust code in the browser. |
| [web-sys](https://docs.rs/web-sys/latest/web_sys/struct.MediaDevices.html) | Let Rust ask the browser for camera access. |
| [image](https://docs.rs/image/latest/image/) | Hold pixel data and turn a finished image into a file. |
| [imageproc](https://docs.rs/imageproc/latest/imageproc/) | Find edges and change the shape of an image. |
| [nalgebra](https://docs.rs/nalgebra/latest/nalgebra/) | Calculate how points in one image map to another. |

These links document the individual tools. We still need to build them
together for WASM and test the result in mobile browsers.

## 4. Where the code belongs

The current repository separates the scanning engine and the web app
under `crates/`. Each row describes the planned job of an existing folder.

| Folder under `crates/rustyscan-core/src/` | Responsibility |
| --- | --- |
| `alignment/` | Match details across shots and line up the images. |
| `glare/` | Combine aligned images to reduce reflections. |
| `detection/` | Find the edges and corners of a print. |
| `perspective/` | Turn the four-sided outline into a straight rectangle. |
| `tracking/` | Follow each print across video frames in Phase 2. |
| `export/` | Prepare the finished images for saving. |

| Folder under `crates/rustyscan-web/src/` | Responsibility |
| --- | --- |
| `camera/` | Open the camera and capture images from the live view. |
| `components/` | Draw the guides, buttons and photo preview. |
| `pages/` | Put the scanning and preview screens together. |
| `state/` | Remember the current step, captured shots and results. |

`tests/fixtures/` will hold saved sets of shots so we can repeat the same
scan after a code change without moving the camera again.

## 5. Phase 1 — Capture one print

1. The user opens the scanner. The web app asks for camera access and requests the rear camera.
2. The user frames the entire print and takes the first shot. This is the **reference image**. It sets the view that the other shots must match.
3. The app shows four guide positions, one at a time. The user moves the phone to each position and the app captures another shot.
4. Once the app has all five shots, it passes them to the core in capture order.
5. The app displays the finished image. The user can check it and save it.

The four guides tell the user where to move the phone. The scanner finds
the four corners of the print separately during processing.

## 6. Phase 1 — Turn five shots into one photo

The following steps follow [Google's published method](https://research.google/blog/photoscan-taking-glare-free-pictures-of-pictures/).
Moving the phone changes where reflections appear. Once the print lines
up across shots, a clear view in one shot can replace glare in another.

### 6.1 Find matching details

For each additional shot, find distinctive details that also appear in
the reference image. For example, the corner of a window in the printed
scene may be visible in all five shots.

A **Harris corner detector** finds points where brightness changes in
several directions. An **ORB descriptor** records a short pattern of
brightness comparisons around each point. Comparing these patterns gives
us pairs of points that may show the same detail.

### 6.2 Line up each shot with the reference

Use the matching pairs to calculate a **homography** for each extra shot.
This is a set of nine numbers arranged in a 3 × 3 grid that maps positions
on a flat surface from one view to another.

Apply that mapping to each shot so the print appears in the same position
as in the reference. This gives us four adjusted images and the original
reference. The [imageproc projection type](https://docs.rs/imageproc/latest/imageproc/geometric_transformations/struct.Projection.html)
can represent this mapping.

### 6.3 Correct small shifts

A curled print can line up at the edges while details in the middle
still appear twice. **Optical flow** estimates how far those details
need to move to line up.

Google divides the image into a grid and estimates a shift at each grid
corner. Each pixel gets a mix of the four nearby shifts, with closer
corners counting more. This is called **bilinear interpolation**.
It reduces the number of shifts the scanner has to solve for.

### 6.4 Reduce glare

Compare the same spot across the aligned shots. Glare tends to make
that spot brighter. For example, if the brightness values are 255, 128,
131, 248 and 129, the three values near 130 are more likely to show
the print clearly.

Google uses a **soft minimum**. It favors darker observations while
allowing several shots to contribute. It also gives less weight to pixels
near the edges of each adjusted shot. This helps avoid visible seams
where shots with slightly different brightness overlap.

If glare hides a detail in every shot, the scanner has no clear view
from which to recover it.

### 6.5 Crop and straighten the print

Use changes in color and visible edges to locate the print's outline
in the combined image. An angled view can make a rectangle look wider
at one end. Map its four corners to the corners of a rectangle and
keep the area inside it.

This step changes the viewpoint to face the print directly. The earlier
alignment step only made the five shots agree with the first shot.

## 7. Phase 2 — Scan an album

This is RustyScan's proposed extension. A **frame** is one image from
the live video. A **track** is the set of observations that the scanner
believes belong to one physical print.

1. **Detect prints.** Find the outline of each visible photo in a frame.
2. **Follow each print.** Match each outline and its image details to the prints seen in earlier frames. Keep a separate track for each print.
3. **Select sharp views.** Compare the views in each track and keep the clearest ones.
4. **Extract the photo.** Use the sharpest complete view as the reference. If other views line up and show different reflections, use the Phase 1 glare removal steps. Crop and straighten the result.
5. **Check for duplicates.** Compare the result with photos already collected during the scan. This covers cases where the camera leaves a print and later returns to it.
6. **Export together.** Let the user save the collected photos as a batch.

For example, if two prints appear side by side, each needs its own track.
As the camera moves past the first print, the second can stay in view.
The goal is one saved image per print, even if both appeared in many frames.

## 8. Privacy and camera access

The site will serve the app files over HTTPS. The browser requires a
[secure context and camera permission](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia)
for live capture. If the user denies access, the app cannot start scanning.

Camera frames, captured shots and results stay on the user's device.
The app will process them locally and let the user decide where to save
or share the finished images. No photo upload is needed.

## 9. What we still need to verify

Google's article does not give the exact rules for accepting a match,
the grid settings, the full blending formula or the capture timing.
We will need to test those choices against real photos.

| Test | What to check |
| --- | --- |
| Build the web app for WASM and open it on a phone | The app loads, requests camera access and captures all five shots. |
| Repeat a scan with five saved shots of a flat print | Fine details line up and appear only once in the result. |
| Compare a curled print before and after the grid correction | The correction reduces doubled edges without distorting the photo. |
| Scan a glossy print with reflections in different places | Clear details replace glare without visible seams or loss of bright areas in the print. |
| Scan a print from an angle | The result is rectangular, keeps the whole print and preserves its proportions. |
| Process full-resolution shots on a phone | Measure processing time and memory use. Check that the preview stays responsive. |
| Move across an album and return to an earlier page | Check for missed prints, blurry selections, duplicate exports and different photos incorrectly merged. |

## 10. References

- [Google Research — PhotoScan](https://research.google/blog/photoscan-taking-glare-free-pictures-of-pictures/) explains the five-shot method and shows the effect of each processing step.
- [Leptos — Deploying client-side apps](https://book.leptos.dev/deployment/csr.html) describes static hosting for a browser app.
- [MDN — Camera access](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia) explains camera permission and camera selection.
- [imageproc — Canny edge detection](https://docs.rs/imageproc/latest/imageproc/edges/fn.canny.html) documents one available tool for finding edges. Choosing which edges belong to the print is a separate step.
