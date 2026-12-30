# Fusuma gallery: iOS host

This **unpublished example** presents the shared Fusuma gallery through sumie's CPU RGBA8 renderer in a UIKit view. Rust supplies a static library; Objective-C owns the view, scene, framebuffer presentation and `UIKeyInput`. The shared mobile crate translates iOS touch phases, display geometry and keyboard visibility. The Rust host is also testable on macOS.

On an Apple Silicon Mac with Xcode, the `aarch64-apple-ios-sim` Rust target and a booted iOS simulator:

```nu
nu scripts/gallery-ios.nu run
nu scripts/gallery-ios.nu shot /tmp/sumie/fusuma-ios.png
cargo test -p fusuma-gallery-ios
```

`build` constructs an ad-hoc-signed simulator `.app` under `$CARGO_TARGET_DIR/ios-gallery` (or `target/ios-gallery`). `run` requires exactly one booted simulator; it installs and launches that app. `shot` captures the booted simulator, not necessarily this app if another app is in front. The script does not create simulators or modify signing configuration.

## Physical iPhone and iPad build

The separate `build-device` command builds the same UIKit gallery for `aarch64-apple-ios` and signs a new `.app`; it does **not** create an Apple account, register a device or identifier, download a profile, install, launch, or publish anything. It needs Xcode with the iPhoneOS SDK, the already installed Rust target and offline dependency cache, plus all of these supplied by the operator:

- A signing identity available in the user's keychain, for example the full `Apple Development: ...` identity or its SHA-1 fingerprint. Ad-hoc signing is refused.
- An unexpired iOS provisioning profile with an **explicit** App ID, matching the exact bundle identifier and team, and authorizing the intended device. Wildcard App IDs are intentionally refused. Obtain these through the normal Apple/Xcode workflow; this script does not modify that workflow.
- A new output path ending in `.app`. Existing output paths are refused. A failed build after output creation may leave an incomplete app; inspect and remove it yourself before retrying.

From the repository root, for example (replace every placeholder):

```nu
nu scripts/gallery-ios.nu build-device --identity '<signing identity>' --profile '/absolute/path/Gallery.mobileprovision' --bundle-id 'org.example.gallery' --output '/absolute/path/FusumaGallery.app'
```

The build is `--locked --offline --jobs 2`, uses the iPhoneOS SDK and embeds the supplied profile. After linking, Apple `lipo -archs` and `vtool -show-build` must report only arm64 and exactly one `LC_BUILD_VERSION` with platform `IOS`; legacy or ambiguous platform commands fail closed. These checks inspect tool output for the linked file, not its signature, complete Mach-O validity, or execution. Run `nu scripts/ios/macho_platform_fixture.nu` on a Mac with Apple clang, lipo and vtool to build independent, SDK-free object fixtures: iOS is accepted and simulator/macOS are rejected. The fixture is not a linked app or hardware test. The build reads the profile's team, iOS platform, expiry and explicit application identifier; the extracted platform must be an array of strings with an exact `iOS` entry, not a string or substring. The signed entitlements contain only that identifier, the team and the profile's `get-task-allow`. The entitlement defaults to false only when absent from a successfully extracted entitlements dictionary; failed extraction and non-boolean values are rejected. A local `codesign --verify --strict` checks the resulting signature. These checks do **not** prove that the profile came from Apple, that the identity is authorized by it, or that a particular device will accept the app; the platform performs the authoritative checks. No simulator app or provisioning settings are modified.

Once an operator explicitly authorizes installing on a paired device included in the profile, use Xcode's Devices and Simulators window or the matching `xcrun devicectl` commands, for example:

```text
xcrun devicectl device install app --device <DEVICE-UDID> /absolute/path/FusumaGallery.app
xcrun devicectl device process launch --device <DEVICE-UDID> org.example.gallery
```

A device may require normal developer-mode and trust setup. Do not bypass these protections. This physical-device build path has not yet been compiled, signed, installed, or tested on hardware; it is not device acceptance evidence. The signing input checks have synthetic tests in `scripts/tests/test_gallery_ios_device.nu`.

The host renders in physical pixels, applies safe-area and full-width docked-keyboard overlap as system insets and forwards the first touch. It recomputes overlap when bounds change; a floating or partial-width keyboard is not representable by the scalar bottom inset, so this host does not yet avoid those occlusion rectangles. An owned UIKit `UITextInput` responder now routes single-line marked text, commits, selections and supported geometry through guarded UTF-16 snapshots. Rejected edits resynchronize the input view, and unavailable caret/range geometry is not replaced with guessed coordinates. Backspace within marked text updates the marked string without deleting its underlying committed selection; at the marked start it does not delete the committed prefix. The adapter rejects surrogate splits, embedded NUL, and unsupported partial/cross-marked replacements. Multiline composition, arbitrary cross-marked edits, visual bidi navigation and some ambiguous geometry remain unsupported. The shared tree generation rejects same-value ABA within one tree lifetime; replacing or cloning a tree requires a separate host session identity. This integration has passed Objective-C syntax checking only: it has not been compiled with Rust or exercised with UIKit, an IME or VoiceOver.

A UIKit accessibility bridge exposes semantic labels, roles, values and frames clipped to the screen and ancestor scroll viewports, and forwards focus, activation and slider steps with live generation-checked node handles. Its source fixtures and native VoiceOver behavior are not yet verified; other clip types, semantic roles and adjustment actions remain open. Native clipboard, external keyboard commands, multi-touch and a Metal surface are not implemented. Touch, keyboard, scrolling, rotation, background/resume and screen-reader behavior have **not** been validated interactively in the simulator or on a device. CPU drawing is a baseline, not a performance claim; the host polls at up to 30 Hz and copies the framebuffer when it changes.
