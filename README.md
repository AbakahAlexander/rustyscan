<h1 align="center">RustyScan</h1>

<p align="center">
  Scan printed photos in your browser. Your pictures stay on your device.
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

<p align="center">
  <img src="docs/images/capture.png" width="32%" alt="Guided capture with four numbered targets around a landscape print">
  <img src="docs/images/corners.png" width="32%" alt="Corner editor with four handles around the tilted print">
  <img src="docs/images/review.png" width="32%" alt="Straightened scan with edit controls, PNG download and session gallery">
</p>

<p align="center">
  ⭐ If you find RustyScan useful, consider <a href="https://github.com/AbakahAlexander/rustyscan">giving it a star on GitHub</a>.
</p>

RustyScan is an open-source photo scanner built with Rust and WebAssembly. It detects the edges of a print, straightens the image and exports a PNG. For glossy photos, it can combine five views to reduce reflections.

## Scan a photo

1. [Open RustyScan](https://abakahalexander.github.io/rustyscan/) on your phone, select **Enable camera** and allow camera access.
2. Fit the whole print in the frame. For a matte print, take one shot. For a glossy print, turn on **Glare removal** and take the first shot, then follow the four corner guides. Keep the entire print visible as you move.
3. Review the automatic crop and perspective correction. Use **Rotate** or **Adjust corners** if needed.
4. Choose **Download PNG** or **Save or share** on supported devices.

**Save scans you want to keep before reloading or closing the page.** The session gallery stores editable originals locally in IndexedDB. It removes the oldest scans when the gallery exceeds 256 MiB.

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
