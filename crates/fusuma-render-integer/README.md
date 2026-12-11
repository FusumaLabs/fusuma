# fusuma-render-integer

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/FusumaLabs/fusuma/blob/main/LICENSE)

The Fusuma renderer backend for small displays: integer drawing in `no_std` without an allocator, on any
[`embedded-graphics`](https://crates.io/crates/embedded-graphics) `DrawTarget` with `Rgb565` pixels.

The code now lives in [`sumie`](https://crates.io/crates/sumie), Fusuma's renderer, whose base this is; this crate
re-exports it unchanged, so code written for it keeps building. New code depends on `sumie`.
