# RustyScan

RustyScan is an open-source, browser-based photo scanner written in Rust and powered by WebAssembly. It aims to provide a free alternative to Google PhotoScan using classical computer vision.

## Goals

- Digitize printed photographs using a smartphone camera.
- Automatically detect edges, correct perspective and remove glare.
- Digitize entire photo albums through continuous video scanning.

## Privacy

All image capture, processing and storage happen locally on the user's device. Users retain full control over their photographs and decide where to save or share them.

## Tech Stack

- **Rust** — Core application logic
- **Leptos** — Web interface
- **WebAssembly (WASM)** — Browser execution
- **web-sys** — Camera and browser APIs
- **image & imageproc** — Image processing and computer vision
- **nalgebra** — Geometric transformations and linear algebra

## Roadmap

### Phase 1 — Core Photo Scanning

Reimplement Google PhotoScan's core functionality.

- Four-point guided scanning
- Automatic glare removal
- Edge detection
- Perspective correction
- Image export

### Phase 2 — Continuous Scanning

Enable users to digitize entire photo albums by moving their camera over printed photographs.

- Automatic photo detection and extraction
- Frame tracking and sharpness selection
- Duplicate detection
- Batch export

## Architecture

RustyScan uses WebAssembly to execute Rust directly in the browser.
The application is statically hosted, with all image processing
performed locally on the user's device.

## Privacy

All image capture, processing and storage happen on the user's device.
Users retain full control over their photographs and decide where
to save or share them.

## License

RustyScan is licensed under the [MIT License](LICENSE).