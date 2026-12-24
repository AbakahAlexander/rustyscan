# Contributing to RustyScan

You can help by testing a scan on your phone, reporting a bug, improving the documentation or submitting a code change.

## Report a problem

[Search existing issues](https://github.com/AbakahAlexander/rustyscan/issues) before opening a new one. Include your device, browser version, capture mode and the steps that led to the problem. Describe what you expected and what happened instead.

**Issues and pull requests are public.** Use a sample print you can share publicly. Check screenshots for names, addresses and other personal details before attaching them.

## Find the relevant code

| Area | Where to start |
| --- | --- |
| Alignment, glare reduction, edge detection and perspective correction | [Scanner core](crates/rustyscan-core/src/) |
| Camera, interface, workers, local storage and sharing | [Web app](crates/rustyscan-web/src/) |
| Image quality and geometry tests | [Scanner tests](crates/rustyscan-core/tests/scanner.rs) |
| Planned features | [Roadmap](ROADMAP.md) |
| Processing pipeline | [Low-level design](LOW_LEVEL_DESIGN.md) |

## Test a change

Follow the [local setup instructions](README.md#run-locally). If you plan to submit a pull request from a fork, clone your fork instead. Create a branch for your change.

From the repository root, check formatting and run the tests.

```sh
cargo fmt --all --check
cargo test --workspace --locked --release
```

For web changes, also build the browser app.

```sh
cd crates/rustyscan-web
trunk build --release --locked
```

For camera or processing changes, try the same print with glare removal off and on. Check the crop, rotate the result, reopen it from the gallery and inspect the exported PNG at full size. Mention which devices and browsers you tested.

## Open a pull request

Keep the change focused on one problem. Explain what changed, link any related issue and include the checks you ran. For visual changes, include a screenshot. For changes to the scanner, add a regression test with a synthetic image when possible.
