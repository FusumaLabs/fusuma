# Fusuma gallery: iOS simulator host

This **unpublished example** presents the shared Fusuma gallery through sumie's CPU RGBA8 renderer in a UIKit view. Rust supplies a static library; Objective-C owns the view, scene, framebuffer presentation and `UIKeyInput`. The shared mobile crate translates iOS touch phases, display geometry and keyboard visibility. The Rust host is also testable on macOS.

On an Apple Silicon Mac with Xcode, the `aarch64-apple-ios-sim` Rust target and a booted iOS simulator:

```nu
nu scripts/gallery-ios.nu run
nu scripts/gallery-ios.nu shot /tmp/sumie/fusuma-ios.png
cargo test -p fusuma-gallery-ios
```

`build` constructs an ad-hoc-signed simulator `.app` under `$CARGO_TARGET_DIR/ios-gallery` (or `target/ios-gallery`). `run` requires exactly one booted simulator; it installs and launches that app. `shot` captures the booted simulator, not necessarily this app if another app is in front. The script does not create simulators, modify signing configuration, build for devices or publish anything.

The host renders in physical pixels, applies safe-area and keyboard overlap as system insets, forwards the first touch, and sends committed text and backspace from `UIKeyInput`. It does not implement `UITextInput` marked-text/IME composition, accessibility semantics, native clipboard, external keyboard commands, multi-touch, or a Metal surface. Touch, keyboard, scrolling, rotation, background/resume and screen-reader behavior have **not** been validated interactively in the simulator or on a device. CPU drawing is a baseline, not a performance claim; the host polls at up to 30 Hz and copies the framebuffer when it changes.
