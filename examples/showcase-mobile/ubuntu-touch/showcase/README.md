# Confined Qt/Fusuma showcase candidate

This Clickable project contains a **real Fusuma gallery**, not the adjacent QML
probe: a Rust static library creates `fusuma_gallery::Showcase`, renders with
Sumie's CPU RGBA surface, and exports a private C ABI to a Qt Quick window. The
Qt item copies every changed frame before the next Rust call; the basic Qt
render loop keeps rendering, input, and Rust state on one thread. The first
finger or a mouse drives pointer input. Qt committed text and Backspace reach
the gallery; Qt requests the system keyboard when a field wants text.

This is **uncompiled and not device-verified**. Qt input-method preedit,
replacement/selection, accessibility semantics, native cursor geometry,
keyboard occlusion/insets, multi-touch and suspend/resume remain incomplete.
Qt rejects replacement-range commits rather than editing the wrong text. It
does not forward marked text. The timer stops issuing frames while hidden,
but native background lifecycle is not verified. Do not treat this route as
production-ready or an accessibility or IME acceptance.

## Build and install, on an authorized prepared host/device

The Focal `ubuntu-sdk-20.04` Clickable CMake builder needs an SDK with target
Qt 5 Quick/Qml development headers and runtime, Rust 1.90 or later with the
Clickable `ARCH_RUST` target, the target linker, and a complete Cargo cache.
`prebuild` is locked/offline and uses two jobs. The nested `Cargo.lock` pins the
independent bridge's dependencies; it does not change the workspace lock. A
missing target, linker, cached source, or Qt dependency must fail the build; the
recipe does not silently download or substitute a host binary. Whether the
Focal SDK's Qt, linker, and Rust runtime actually work together remains
unverified. In particular, see Clickable's [CMake builder](https://clickable-ut.dev/en/latest/builders.html#cmake)
and [project configuration](https://clickable-ut.dev/en/latest/project-config.html)
for target/container setup; Qt's [QQuickPaintedItem](https://doc.qt.io/qt-5/qquickpainteditem.html)
and [QInputMethodEvent](https://doc.qt.io/qt-5/qinputmethodevent.html) define the
window/committed text adapter used here.

From the repository root on an authorized Linux build host, with Clickable, its
Focal SDK/container and target-architecture Rust cache already provisioned, plus
`dpkg-deb`, `tar`, and the official `click-review` command, run:

```text
nu scripts/mobile/ubuntu_touch_click.nu build --arch arm64 --click <expected-new-click-path>
```

The path must be the *actual* output location for the provisioned Clickable
version and must not already exist. The command invokes Clickable, requires that
path to be created, checks the built archive's identity, AppArmor policy, desktop
entry and ELF architecture, then invokes `click-review` and hashes the package.
The desktop-entry check is intentionally narrower than a general desktop parser:
it accepts only one `[Desktop Entry]` section and exactly the six reviewed
`Name`, `Exec`, `Icon`, `Terminal`, `Type`, and `X-Lomiri-Touch` lines (in any
order, with comments and blank lines allowed). Extra keys, other sections,
duplicates, or changed values fail closed; changing that contract requires
review. This prevents ambiguous launch declarations but does not establish how
Lomiri actually launches or confines a process.

The Rust build is locked/offline; Clickable's container preparation is separate
and is not guaranteed offline. `armhf` may be selected instead of `arm64` when
its SDK, linker and target cache have been prepared. Check an existing trusted
artifact separately with:

```text
nu scripts/mobile/ubuntu_touch_click.nu review <click-path> --arch arm64
```

Do not treat passing review as install, runtime, or device acceptance. Installation
and launch are separate operator actions only after the package is reviewed.

The source manifest uses Clickable's `@CLICK_ARCH@` placeholder. The wrapper
checks the **built Click's** manifest and ELF header, but this does not establish
Qt ABI, loader or runtime compatibility. Clickable's [build documentation](https://clickable-ut.dev/en/latest/commands.html#build)
describes substitution and automatic post-build review; this wrapper also runs
the official reviewer explicitly. The wrapper and Clickable command remain
unverified against a real SDK/Click. Check the
installed Click identity, architecture, expected binary and active AppArmor confinement. Never disable confinement or review. The name
`showcase.fusumalabs`, maintainer and 0.1.0 package version are provisional;
verify ownership and final identity before publication. A successful package
build does not prove display, keyboard, touch, accessibility or performance.
Run `nu --no-config-file examples/showcase-mobile/ubuntu-touch/showcase/checks.nu`
for static packaging/ABI checks; it does **not** build or execute this app.

## Headless CI: prerequisite gate, not a VM test

`nu scripts/mobile/ubuntu_touch_headless.nu run` deliberately fails: there is
currently **no verified supported headless Ubuntu Touch/Lomiri VM image or
reproducible guest-control protocol in this repository**. A Linux desktop
session, Click archive review, or the adjacent QML probe is not a confined
Fusuma run. Do not mark the lane green or substitute `QT_QPA_PLATFORM=offscreen`.

For an owner-authorized private Linux runner, the following performs a
**read-only prerequisite check only** (it does not launch a VM or install an
app):

```text
nu scripts/mobile/ubuntu_touch_headless.nu preflight --arch arm64 --image /absolute/path/to/operator-supplied-image --image-sha256 <64-lowercase-hex> --click /absolute/path/to/showcase.click --click-sha256 <64-lowercase-hex>
```

This first candidate preflight expects an aarch64 Linux host with usable KVM,
`qemu-system-aarch64`, `qemu-img`, `sha256sum`, `dpkg-deb`, `tar`, and the
official `click-review`. The image and Click must be existing nonempty regular
files with explicitly supplied hashes; the Click is inspected and reviewed by
the existing real-package wrapper. The image is **not authenticated or booted**,
and its hash does not establish that it is Ubuntu Touch, compatible with QEMU,
or trustworthy. Provide an image only from an operator-approved source; the
current check does not attest its provenance. Preflight completion is **not**
VM support, app launch, confinement, or test evidence.

To implement a real lane, first establish a legally obtainable, version-pinned
Lomiri-capable Ubuntu Touch image and a documented supported headless boot mode
on the selected runner, with isolated per-run writable storage and bounded
teardown. Then establish a guest-side, noninteractive channel that can install
the **same reviewed Click bytes**, launch its declared desktop entry normally,
inspect the actual running process's AppArmor confinement, and drive and observe
phone-size touch/scroll, keyboard composition and rotation. Record guest OS,
architecture, shell, image/build identity, package digest, process/confinement,
observations and nonzero test counts. All failures and missing outputs must be
fatal; a self-reported receipt alone is not independent proof. Do not modify the
guest to disable confinement. Until that is implemented and exercised on a
trusted runner, the runtime lane remains unavailable and cannot satisfy 0.4.0
Lomiri acceptance.
