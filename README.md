<h1 align="center">RustyScan</h1>

<p align="center">
  Scan multiple prints in your browser and export them as one PDF. Your pictures stay on your device.
</p>

<p align="center">
  <a href="https://github.com/AbakahAlexander/rustyscan/actions/workflows/pages.yml"><img src="https://github.com/AbakahAlexander/rustyscan/actions/workflows/pages.yml/badge.svg?branch=main" alt="Build, tests and deployment"></a>
  <img src="https://img.shields.io/badge/Rust-292929?logo=rust&amp;logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/WebAssembly-654FF0?logo=webassembly&amp;logoColor=white" alt="WebAssembly">
  <img src="https://img.shields.io/badge/Leptos-BC4325?logo=leptos&amp;logoColor=white" alt="Leptos">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-167450" alt="MIT License"></a>
  <a href="https://github.com/AbakahAlexander/rustyscan/stargazers"><img src="https://img.shields.io/github/stars/AbakahAlexander/rustyscan?style=social" alt="GitHub stars"></a>
</p>

<p align="center">
  <strong><a href="https://abakahalexander.github.io/rustyscan/">Open RustyScan</a></strong> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="CONTRIBUTING.md">Contribute</a> ·
  <a href="https://github.com/AbakahAlexander/rustyscan/issues">Issues</a>
</p>

**Continuous scanning (beta)** automatically crops and straightens each photo. For glare removal, use [single scan](#single-scan-with-glare-removal).

The simulated camera shows three real photos from an angle, with a slight bend in each print. Compare each camera view with the [PDF exported by RustyScan](docs/media/continuous-scan.pdf). The demo is edited for time. Scanning on a phone may take longer.

[![RustyScan continuous scanning (beta) scans three photos one at a time and exports one PDF](docs/media/continuous-scan.gif)](docs/media/continuous-scan.mp4)

<p align="center">
  <a href="docs/media/continuous-scan.mp4">Continuous scanning (beta) · 20 seconds</a> ·
  <a href="docs/media/rustyscan-demo.mp4">Single scan with glare removal</a> ·
  <a href="#before-and-after">Compare the results</a>
</p>

<sub>Photos from Pexels · [Family at the beach](https://www.pexels.com/photo/a-family-playing-together-by-the-seashore-12341834/) · [Mountain hike](https://www.pexels.com/photo/man-and-woman-sitting-in-mountains-and-smiling-5715171/) · [Playing at sunset](https://www.pexels.com/photo/father-and-child-playing-on-a-sandy-beach-at-sunset-3968119/) · [Pexels license](https://www.pexels.com/license/)</sub>

<details>
<summary>View screenshots of capture, corner adjustment and review</summary>

<p align="center">
  <img src="docs/images/capture.png" width="32%" alt="Guided capture with four numbered targets around a landscape print">
  <img src="docs/images/corners.png" width="32%" alt="Corner editor with four handles around the tilted print">
  <img src="docs/images/review.png" width="32%" alt="Straightened scan with edit controls, PNG download and session gallery">
</p>

</details>

<p align="center">
  ⭐ If you find RustyScan useful, consider giving it a star.
</p>

RustyScan is an open-source photo scanner built with Rust and WebAssembly. It detects the edges of a print, straightens the image and exports a PNG. For glossy photos, it can combine five views to reduce reflections.

## Single scan with glare removal

[![RustyScan combines five views of one glossy print and exports a PNG](docs/media/rustyscan-demo.gif)](docs/media/rustyscan-demo.mp4)

## Before and after

Look at the red button and the wires on the glossy game box. The reflection washes them out in the first photo. RustyScan combines five photos to bring those details back.

| Before · First photo | After · RustyScan export |
| :---: | :---: |
| ![Glare across the center of the Power Grid box](docs/images/before-scan.jpg) | ![The red button and wiring are clearer after glare reduction](docs/images/after-scan.png) |

The guided glare removal demo and comparison use five real photos replayed through the browser app. The camera stayed fixed while the light moved. We edited the timing and added captions and tap markers for the walkthrough. The result is the unedited 1500 × 1000 PNG from RustyScan.

<sub>Photos from [MIT’s Multi-Illumination Dataset](https://projects.csail.mit.edu/illumination/) by Lukas Murmann, Michael Gharbi, Miika Aittala and Fredo Durand · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) · [Scene everett_dining2](https://projects.csail.mit.edu/illumination/databrowser/everett_dining2/index.html), lighting directions 14, 1, 7, 8 and 11.</sub>

## Performance

**Mobile test** — An iPhone 15 Pro Max produced a 2554 × 3242 PNG in a manual scan of a printed invitation. Output size varies with framing and cropping. We haven't measured processing time on this phone yet.

**Desktop benchmark** — We ran the release build in headless Chrome 150 on Linux with an Intel Core i7-13620H using the photos above.

| Mode | Median processing time | Range | PNG resolution |
| --- | ---: | ---: | ---: |
| Single shot | 108 ms | 103–111 ms | 1500 × 1000 |
| Glare removal (5 photos) | 436 ms | 421–459 ms | 1500 × 1000 |

Each mode ran 10 times after one warm-up. We timed processing from the first decoded frame submitted to the finished PNG and previews. This excludes camera capture, image decoding and saving to the device. All five photos aligned in every glare removal run.

## Scan a photo

No camera handy? [Open RustyScan](https://abakahalexander.github.io/rustyscan/) and choose **Try sample scan** to inspect the original photo. Drag it into the scanner or select **Start scanning**. Take one shot, or enable **Glare removal**, take the first shot and move to or tap each numbered target before pressing the shutter again. Each target shows a real photo taken under different lighting.

1. [Open RustyScan](https://abakahalexander.github.io/rustyscan/) on your phone, select **Enable camera** and allow camera access.
2. Fit the whole print in the frame. For a matte print, take one shot. For a glossy print, turn on **Glare removal** and take the first shot, then follow the four corner guides. Keep the entire print visible as you move.
3. Review the automatic crop and perspective correction. Use **Rotate** or **Adjust corners** if needed.
4. On mobile, tap **Save or share**. Choose **Download PNG** on desktop or if mobile sharing is unavailable or fails.

## Continuous scanning (beta)

1. Choose **Enable camera** -> **Start continuous scan**. Keep all four edges of each item visible against a contrasting background.
2. Pause until the saved count increases, then turn the page, replace the item or move to the next print. For multiple items in view, wait for each one to register.
3. Choose **Stop & review**. Check for missing or repeated pages, adjust corners and use **Earlier** or **Later** to change the order.
4. Choose **Create PDF** -> **Download PDF**. You can also save individual scans as PNGs.

If RustyScan can’t find the edges, pause for about a second to capture the full view. Use **Adjust corners** to crop it during review.

Continuous mode keeps a sharp video frame per item as a high-quality JPEG. For glossy prints, use the separate five-shot glare removal mode. Blank pages, near-identical layouts, curved pages and overlapping items can be missed.

**Save your scans before reloading or closing the page.** The session gallery uses IndexedDB on your device. With a continuous batch, RustyScan stops adding scans at 256 MiB or when storage runs out. Without a batch, the oldest scans expire at 256 MiB.

## Run locally

Install [Rust with rustup](https://rustup.rs/), then run the following commands.

```sh
git clone https://github.com/AbakahAlexander/rustyscan.git
cd rustyscan
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.22.3 --locked
cd crates/rustyscan-web
trunk serve --open
```

The development server opens at [localhost:8080](http://localhost:8080). For camera access on a phone, use the [HTTPS demo](https://abakahalexander.github.io/rustyscan/).

## Contributing

Start with an [open issue](https://github.com/AbakahAlexander/rustyscan/issues) or see the [contributor guide](CONTRIBUTING.md) for the project layout, testing instructions and pull request process.

## Acknowledgments

The guided capture workflow draws on [Google Research’s explanation of glare removal in PhotoScan](https://research.google/blog/photoscan-taking-glare-free-pictures-of-pictures/). RustyScan is an independent implementation.

## License

[MIT](LICENSE) © 2026 Alexander Abeiku Abakah
