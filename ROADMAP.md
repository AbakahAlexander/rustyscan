# RustyScan roadmap

RustyScan aims to provide a free, open-source alternative to Google PhotoScan using classical computer vision. The first goal is to digitize individual prints with a smartphone camera. The next is to scan entire albums in one continuous pass.

## Phase 1 — Individual photos

The [web app](https://abakahalexander.github.io/rustyscan/) supports the core scanning workflow.

- Capture a single photo or follow four corner guides after the first shot.
- Align the shots and reduce glare by combining views of the print.
- Detect edges, crop the print and correct perspective.
- Rotate scans, adjust corners and export PNG images.

Follow ongoing improvements in the [issue tracker](https://github.com/AbakahAlexander/rustyscan/issues).

## Phase 2 — Continuous scanning

The web beta detects flat items in a live camera feed, selects a sharp view, checks for duplicates and exports the reviewed batch as a PDF. See the [scanning guide](README.md#continuous-scanning-beta).

Further work includes testing longer sessions on phones, distinguishing similar pages and handling curved or overlapping prints. Follow [the Phase 2 discussion](https://github.com/AbakahAlexander/rustyscan/issues/16).

## Architecture and privacy

The web app is a static site. WebAssembly runs the Rust scanner in the browser. Capture, processing and session storage happen on the user's device. The user chooses where to save or share each photo.

| Technology | Role |
| --- | --- |
| Rust | Scanning algorithms and application logic |
| Leptos | Browser interface |
| WebAssembly | Runs compiled Rust in the browser |
| web-sys | Camera access and browser APIs |
| image and imageproc | Image processing and computer vision |
| nalgebra | Geometric transformations and linear algebra |

See the [low-level design](LOW_LEVEL_DESIGN.md) for more detail.
