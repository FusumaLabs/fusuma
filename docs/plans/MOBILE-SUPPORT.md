# Mobile support: implementation and real-device gates

The goal is a supported native gallery and applications on Android, iOS and Linux
phones. A translation module or a simulator screenshot is not device support.
The integrated mobile host and showcase are present in the release candidate.
No mobile SDK builds, screenshots, devices or screen readers were exercised by
this documentation or its CI definitions. Compilation, simulator packaging,
signed device installation and physical acceptance are distinct gates.

## Target matrix and entry points

| Target | Current starting point | Required real-device coverage | Status |
| --- | --- | --- | --- |
| Android | `examples/showcase-mobile`, winit NativeActivity; `nu scripts/android.nu run` builds and installs | ARM64 physical phone; deployed APK and renderer, API level and device model recorded | Not verified |
| iOS | `examples/gallery-ios` UIKit CPU gallery and `examples/showcase-mobile` winit simulator project | Signed ARM64 build on a physical iPhone, with safe area, IME and VoiceOver | Not verified; device signing requires operator-provided profile and identity |
| postmarketOS + Phosh | Linux desktop/winit Wayland host + mobile value translation | Real supported phone, actual distro, Phosh/compositor and ARM architecture | Not verified |
| PureOS + Phosh / Purism Librem 5 | Same common Linux host; do not assume all PureOS hardware is Librem 5 | Actual Librem 5, PureOS image and Phosh/compositor | Not verified |
| postmarketOS + Plasma Mobile | Same common Linux host | Real phone, Plasma Mobile/Wayland versions and input method | Not verified |
| postmarketOS + Sxmo | Same common Linux host where supported by that Sxmo setup | Actual compositor/session, keyboard provider and relevant physical controls | Not verified |
| Ubuntu Touch + Lomiri | Investigate actual available display protocol and deployment contract; do not assume generic Wayland support | Real Ubuntu Touch device and Lomiri version; native app lifecycle and OSK | Not verified; integration and packaging unknown |

Desktop Linux can offer a smoke run with `just showcase rgba8` in an existing
session; it is **not** a Linux-phone device run. The current mobile crate
(`crates/fusuma-platform-mobile`) provides value-level lifecycle, display and
input translations. The Linux shell enum recognizes Lomiri, but recognition
alone does not establish a working confined application or native events. The Android showcase is a native
activity candidate, not proof of working IME/accessibility. The separate
UIKit gallery's README explicitly excludes marked-text IME and accessibility;
it cannot satisfy those gates unchanged. The iOS simulator script can boot a
simulator and builds/ad-hoc-signs; do not run it without an approved slot. The
Android `run` script installs an APK; it modifies a connected device and is not
a read-only probe. Neither is authorized by this document.

## Hosted compile and package qualification

The manually dispatched GitHub `mobile-qualification.yml` accepts only `main`
or `mobile-native-integration`, plus an independently supplied full 40-character
SHA matching the checked-out commit. It uses GitHub-hosted runners, not an
organization-owned machine and not pull-request refs. Once the workflow exists
on the default branch, an authorized operator can dispatch:

```nu
gh workflow run mobile-qualification.yml --ref mobile-native-integration -f expected_sha=<full-commit>
```

The candidate workflow must itself be at the selected SHA. An owner should
inspect the run's actual commit, all three job conclusions and retained artifacts;
a missing, queued, cancelled, zero-work or failed job is not a pass. These jobs
are deliberately independent of the physical-device inventory:

- Android: installs SDK platform 35, build-tools 35.0.0, NDK 27.2.12479018 and
  `cargo-ndk` 4.1.2 on the ephemeral runner, compiles ARM64 and x86_64, and
  uploads the validated **debug-signed** APK. It neither tests an emulator nor
  uses a distribution key. Cargo fetch is online; the actual showcase build is
  locked/offline with two jobs. The public Cargo sparse index lists cargo-ndk
  4.1.2; SDK installation and the build have not been verified on a runner.
- iOS: builds/ad-hoc-signs the UIKit simulator gallery and cross-compiles the
  ARM64 device static library on the Xcode runner. It does not sign a device
  application, launch a simulator or prove runtime behavior. The exported
  simulator archive and static library are compile artifacts, not device packages.
- Linux: builds the common showcase **natively on Linux ARM64** with accessibility
  support and uploads its executable. The lane requires the compiler-reported
  `aarch64-unknown-linux-gnu` host, rejects an existing dedicated
  `target/mobile-qualification-linux-arm64` directory, and sets that directory
  explicitly for the build and uploaded artifact. Synthetic fake-tool controls
  cover inherited target overrides and stale artifacts; the compiler and Cargo
  configuration are still trusted, and this is not an executable ABI inspection.
  This does not package or execute it under Phosh, Plasma Mobile, Sxmo or Lomiri
  and proves no distro compatibility.
  The Doctor's `librem5-phosh-session` check additionally requires an aarch64
  Doctor executable alongside its host-reported OS, model and session facts.
  That process ABI is not evidence of kernel/hardware architecture or the
  showcase package ABI, nor is it physical-device acceptance.

The Ubuntu Touch Click inspection also rejects extra fields within the reviewed
showcase hook or AppArmor policy; synthetic archives exercise these rejection
paths. This is not JSON duplicate-key detection, an authentication mechanism,
or an actual Clickable build, sandbox, device or accessibility qualification.

The identically named Gitea workflow deliberately fails on invocation: no
qualified hosted matrix for that forge has been established. A runner label is
not evidence of an eligible platform. No workflow uses secrets or automatically
installs to devices. These newly defined lanes have not yet been dispatched;
source checks of their definitions are not successful hosted builds.

## Operator device verification

Use the same candidate commit and its separately verified artifacts. On an
approved Android phone, follow `examples/showcase-mobile/README.md` to install
and run the debug APK; a deploy modifies the device. On an approved iOS Mac,
`nu scripts/gallery-ios.nu build` builds the simulator app; launch and interact
with it only in an authorized simulator. For a physical iPhone use
`nu scripts/gallery-ios.nu build-device --identity <identity> --profile <path> --bundle-id <id> --output <new.app>`
checks synthetic entitlement fixtures fail closed on extraction errors or non-boolean `get-task-allow`;
this is not profile authentication or signed-device qualification.
with the owner's existing matching signing setup, then install only with explicit
device authorization. No automated provisioning is performed.

On an approved ARM64 Linux phone build, install and launch using
`nu scripts/linux-mobile.nu build`, `install` and `run` as documented in the
showcase README. The build selects the compiler-reported Linux host explicitly,
so a Cargo cross-target setting cannot silently select a different output target;
the compiler, wrappers and artifact remain unverified. Synthetic argument and
host-output controls do not establish device or shell readiness. Test actual postmarketOS/Phosh, PureOS/Librem 5, Plasma Mobile,
and Sxmo sessions separately; the same binary is not proof of equivalent
compositor, OSK or accessibility protocols. Ubuntu Touch requires a validated
confined Click package and verified display/IME interface: `scripts/ubuntu_touch.nu`
is only a fail-closed diagnostic and cannot launch the app. Do not bypass
confinement to manufacture a pass. Run every physical scenario below; an absent
platform, missing device or unsupported feature remains open.

## Implement before calling a profile supported

1. **One shared Linux phone host** where compositor capabilities permit: Wayland
   display and event lifecycle, touch/pointer ownership and cancellation,
   output scale/rotation, input method and text-input protocol, keyboard
   visibility/insets, clipboard and AT-SPI. Detect and negotiate real protocol
   capabilities; do not infer availability from a distribution or shell name.
   Add narrow shell-specific adapters only when protocol or lifecycle semantics
   actually differ. Sxmo's session may not offer the same Wayland protocols.
   Determine Lomiri's actual supported interface on the chosen Ubuntu Touch
   version; provide an appropriate backend rather than silently accepting a
   broken Wayland assumption. No compositor fallback counts as a pass.
2. **Android**: integrate the activity, surface creation/destruction and resumed
   lifetime with the shared lifecycle model; real text composition and selection,
   soft-keyboard insets, TalkBack accessibility, clipboard, back gesture, and
   touch cancellation. Recreate graphics resources when required, not just redraw
   into a destroyed surface.
3. **iOS**: build a signed device target using an owner's existing, explicitly
   authorized signing setup; implement `UITextInput` marked text and selection,
   VoiceOver semantics and focus, clipboard, safe areas, orientation and keyboard
   notifications, lifecycle/surface restoration, and native touch cancellation.
   Simulator evidence and ad-hoc simulator signing do not prove device behavior.
4. **Runnable gallery for each**: build one source revision with a visible page
   containing scroll, text entry, dialogs, toggles, keyboard focus, theme/text
   scale, and an accessible label. Provide reproducible platform packaging and
   launch commands in each host's README. Do not hard-code SDK versions or install
   tools as a side effect of a check. Record GPU versus CPU fallback explicitly.
5. **Application and release**: test a downstream consumer outside the workspace
   against the actual candidate package and features. No host gets called supported
   merely because another shell runs the same shared code. Package signing,
   distribution permissions and platform store submission are separate approvals.

## Physical-device scenario inventory

For each profile and exact build, document the model and architecture; OS image,
version and shell/compositor; display pixels, native scale and rotation; backend
and physical adapter (or CPU); app binary, package and Cargo.lock SHA-256; full
commit; Rust/toolchain versions; build command and feature set; input method and
screen reader; and operator/time. Avoid storing personal data or device IDs.
Record raw, unmodified evidence plus descriptive operator observations for all:

1. Launch from the platform launcher, verify the expected live app and first
   visible frame. Exercise every showcase page at narrow phone width.
2. Physical touch tap, drag, scroll, pointer capture/cancel and controls under
   the finger; ensure a real scroll offset changes.
3. Focus an editable field, show/hide the native soft keyboard, type and delete.
4. Real native IME preedit, selection, commit and cancel (not synthesized events).
5. Safe areas, cutouts, gesture regions and keyboard insets; show a caret above
   the keyboard without hiding actionable controls.
6. Rotate/resize and restore; hit testing follows the displayed pixels and scale.
7. Background/foreground and suspend/resume without lost state or stale pixels.
8. Destroy/recreate the surface (or a documented real system event that does so),
   verify a successful present on the recreated surface and honest backend choice.
9. Platform back navigation, modal dismissal and focus return.
10. Native clipboard copy/paste including selection and Unicode.
11. Actual screen-reader names, actions, text editing, focus order and modal
    return with TalkBack, VoiceOver or the Linux screen reader in use. Accessibility
    tree enumeration alone is not screen-reader acceptance.
12. Reduced-motion setting and focus-visible contrast; capture human review.
13. Backend diagnostics: physical device/driver, GPU or CPU fallback, errors,
    and honest features. A software GPU is not physical GPU evidence.
14. Clean exit and relaunch with no retained invalid process/surface state.

A feature unavailable on a specific device is **open**, not passed or skipped.
Keep the matrix row open until the agreed target coverage and the exact device
scenarios are completed or the owner explicitly approves a tracked deferral.

## Offline inventory validator

`scripts/mobile/device_evidence.nu` validates one *self-reported* JSON inventory
and the SHA-256 of local files. It does not drive, install, record, sign, or
modify anything. It rejects duplicate JSON keys, a nonphysical device, an
unexpected profile/commit or Linux shell, missing/extra/duplicate cases, any
result other than `pass`, empty observation/evidence, invalid or changed file
hashes, a physical iOS receipt whose claimed Rust target is not
`aarch64-apple-ios` (including simulator targets), and a scenario evidence file whose bytes match the listed binary or
lockfile, even if supplied under a different name. A single capture may cover
multiple scenarios. This check does not verify the capture's contents, origin,
or relation to the claimed session. It intentionally returns `complete-self-reported-inventory-unverified`,
never `pass` or `accepted`. Each target profile, distribution and device still
needs independent operator review and actual hardware evidence. Hashes alone do
not establish executable provenance or that a screenshot depicts this process.
The iOS target check compares only the operator-supplied string; it does not inspect
the binary, prove the actual build target, or establish that a device was used.

Create a UTF-8 JSON receipt with this shape (the example values are placeholders;
not a valid receipt):

```json
{
  "schema": 1,
  "commit": "<full 40-character lowercase commit>",
  "profile": "linux-phosh",
  "device": {"kind": "physical"},
  "model": "device model", "architecture": "aarch64",
  "os_version": "version", "distribution": "PureOS",
  "shell": "phosh", "compositor": "version", "operator": "reviewer",
  "executed_at": "timestamp", "build_command": "exact command and features",
  "rustc": "rustc -Vv", "target": "target triple", "renderer": "CPU or GPU plus adapter",
  "binary": {"path": "/absolute/path/to/binary", "sha256": "<64 lowercase hex>"},
  "lockfile": {"path": "/absolute/path/to/Cargo.lock", "sha256": "<64 lowercase hex>"},
  "scenarios": [{"name": "launch-present", "result": "pass",
    "observation": "what was observed", "evidence": {"path": "/absolute/path/to/evidence", "sha256": "<64 lowercase hex>"}}]
}
```

The array must have exactly the scenario names exported as `REQUIRED` by the
script. Allowed profiles are `android`, `ios`, `linux-phosh`, `linux-plasma`,
`linux-sxmo`, and `linux-lomiri`; for Linux `shell` must be the profile suffix.
Use separate receipts for postmarketOS/Phosh and PureOS/Phosh, because the
validator checks the profile but does not authenticate distribution identity.
Absolute regular files must be nonempty; final-component symlinks are refused.
Use an owned, non-mutating evidence directory: ancestor symlinks and concurrent
filesystem changes are not a security boundary. Do not put credentials in the
receipt. To inventory a completed run:

```nu
nu scripts/mobile/device_evidence.nu /absolute/receipt.json <full-commit> linux-phosh
nu --no-config-file scripts/tests/test_mobile_device_evidence.nu
```

For the five named Linux combinations there is also a matrix inventory gate,
`scripts/mobile/linux_device_matrix.nu`. It requires separate receipts for
postmarketOS/Phosh, PureOS/Phosh on Librem 5, postmarketOS/Plasma Mobile,
postmarketOS/Sxmo, and Ubuntu Touch/Lomiri. Supply a separate independently
prepared JSON expectations file (not generated from the receipts):

```json
{"schema":1,"targets":[
  {"id":"postmarketos-phosh","model":"named phone","architecture":"aarch64",
   "binary_sha256":"<64 lowercase hex>","receipt":"/absolute/path/phosh.json"}
]}
```

The example is intentionally incomplete: include **exactly one** such row for
each of `postmarketos-phosh`, `pureos-librem5-phosh`, `postmarketos-plasma`,
`postmarketos-sxmo`, and `ubuntu-touch-lomiri`. The PureOS row must name
`Librem 5`; the distribution and shell must match each named target. The operator
must independently supply each expected model, architecture and deployed binary
hash. The expected lockfile hash and full commit are separate arguments:

```nu
nu scripts/mobile/linux_device_matrix.nu /absolute/expected.json <full-commit> <lockfile-sha256>
nu --no-config-file scripts/tests/test_linux_device_matrix.nu
```

The matrix validates the existing per-device receipts and local artifact hashes,
not execution on those devices. Its only success is
`complete-self-reported-linux-matrix-unverified`; it cannot authenticate the
operator, source-to-binary relationship, target device or scenario observations.
Use trusted private, non-concurrently-mutated files; ancestor symlinks are not a
security boundary. Headless Sway is not an allowed substitute for any named shell.
The GitHub headless Sway lane builds into a fresh, dedicated Cargo target directory,
requires the compiler-reported `x86_64-unknown-linux-gnu` host, and runs and hashes
that same expected executable. Existing target entries are rejected without removal;
inherited `CARGO_TARGET_DIR` cannot select another build output. Synthetic tests
exercise this binding; a successful lane is still only headless window/geometry
integration, not binary ABI attestation or physical shell acceptance. The compiler,
Cargo and workspace are trusted inputs.
The matrix is an additional inventory gate, not a change to the acceptance bar.

The tests use synthetic files only; a synthetic complete inventory is not mobile
acceptance. The receipt's commit is an operator claim compared to the independently
provided expected commit, not a proof linking the binary to the commit. Retain the
independent build log, compare binary/package hashes to deployed bytes, and ask a
second reviewer to examine actual evidence. This inventory does not replace exact
final CI, device testing, dependency/license checks, or release approval.
