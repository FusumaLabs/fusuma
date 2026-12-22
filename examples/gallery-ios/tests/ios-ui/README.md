# Headless iOS Simulator XCUITest

This opt-in lane runs the **actual UIKit gallery host** compiled from the same
Rust simulator static library as `scripts/gallery-ios.nu`. The test uses
XCUITest's normal accessibility/touch interface, navigates to the Text page,
taps its field, requires the software keyboard, inserts and deletes text while
observing the gallery's echo, rotates to a verified landscape window, and
inserts again. It does not use a private injection hook.

On an authorized Apple Silicon macOS runner with Xcode, a previously installed
simulator runtime and Rust `aarch64-apple-ios-sim` target, plus a prefetched
locked Cargo cache:

```nu
xcrun simctl list devicetypes
xcrun simctl list runtimes
nu scripts/ci/ios_simulator_ui.nu --device-type 'com.apple.CoreSimulator.SimDeviceType.iPhone-17' --runtime '<installed runtime identifier>' --output target/ios-ui-receipt
```

The output path must not already exist. The script creates a new simulator,
boots only that device, performs `xcodebuild test` with parallel simulator
cloning disabled, and deletes only the returned device UUID. It preserves the
Xcode result bundle and logs at the requested output path. A nonzero xcodebuild
status, missing result bundle, zero/duplicate/skipped/failed named test, or a
failed cleanup is an error. A forcibly terminated process can leave its newly
created device behind; the operator can identify it by its `Fusuma-CI-` name.
No physical device or account is touched.

The lane validates neither marked-text composition nor VoiceOver, hardware
keyboard, physical-screen visibility, signing for devices, or behavior on a
real iPhone. The XCUITest harness and the gallery accessibility path have not
yet been run together; building the project or parsing the test is not a pass.
