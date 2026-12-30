# showcase-mobile

The Fusuma gallery on a phone: the same `fusuma-gallery` app as the desktop window, the web page and the ESP32 firmware, hosted by
`fusuma-platform-desktop` (winit runs on Android and iOS).

```sh
nu scripts/android.nu run     # build for arm64 and x86_64, pack and sign the APK, install and start it
nu scripts/android.nu shot    # /tmp/fusuma-android.png
nu scripts/android.nu log     # the app's log

nu scripts/ios.nu run         # build the simulator app, install and start it
```

Android needs the SDK, NDK, `cargo-ndk`, `zip`, `unzip`, an existing `~/.android/debug.keystore`, and the Rust targets `aarch64-linux-android` and `x86_64-linux-android`. The showcase build selects the first existing SDK path among `ANDROID_HOME`, `ANDROID_SDK_ROOT`, and the documented macOS/Linux home defaults; an empty or nonexistent `ANDROID_HOME` does not hide `ANDROID_SDK_ROOT`. Selection does not verify SDK contents or compatibility. Populate the locked Cargo cache before building: the script uses `--locked --offline --jobs 2`. It stages each build in a fresh directory, checks both native ELF architectures and packaged bytes, then aligns and verifies the debug-signed APK. The retained staging path is printed. The APK is for local development; it is **not** release-signed. For iOS the script needs `aarch64-apple-ios-sim` and an iOS simulator runtime. The renderer is chosen as on the desktop: sumie.

### Experimental Android editor host

The `android-editor-bridge` feature and separate input-activity manifest wire the
focused editor to a Java-owned `InputConnection`, without changing the default
NativeActivity APK. Focus sessions are registered on the app thread before the
UI request and invalidated before a new focus or suspension. Raw hardware keys
are currently withheld while an editor is focused to avoid duplicate insertion;
software keyboard deletion and complete composition behavior remain incomplete.
This path has not been linked, installed, or tested on an emulator or device.
A build or Java fixture is not IME acceptance.

## Android device acceptance

The NativeActivity uses the desktop winit host. Its source routes winit touch events through a single pointer owner, forwards IME commit/preedit, updates the window-derived content insets, and parks the application while the surface is suspended. Source routing does not prove that an Android keyboard or device supplies the expected events. Before marking a version supported, record the exact revision and APK hash, Android version, device/ABI, density and renderer, and exercise on a physical phone:

- Launch the gallery, compare the actual foreground screenshot with the running app and test touch, dragging, scrolling, cancel and two fingers.
- Focus text, open and dismiss the OS keyboard, type and delete, and verify real composed-text preedit, commit and cancellation with a non-Latin IME. The opt-in Android connection translates UTF-16 and code-point surrounding deletion only at a collapsed selection, without crossing a composing boundary or splitting a grapheme. Deleting the final composing character over a nonempty committed selection is refused. Batch edits and hardware-key forwarding remain unsupported; no native IME result is claimed.
- Verify status/navigation bars, display cutout, keyboard resize/insets, rotation and density changes without obscured controls or double-insetting.
- Background/resume and screen lock with text focused; verify content, touch and rendering recover without losing state or painting on a destroyed surface.
- Exercise system Back, accessibility services and TalkBack focus/activation, and record any unsupported behavior explicitly.

These are required physical acceptance checks, not results from the packaging tests. `shot` captures the device screen, which may be showing a different foreground app.

## Linux phones and tablets

The same gallery runs in the winit desktop host on a Linux Wayland or X11 session. The Linux phone settings use Comfortable density and a 390×844 logical-pixel initial window; the compositor controls the real size. The native Wayland application ID and desktop entry ID are both `org.fusuma.Showcase`. The launcher includes `X-Purism-FormFactor=Workstation;Mobile;` for shells that read that key. No shell is selected or altered by the app.

On an actual Linux phone or compatible Linux desktop, with Nushell, Rust 1.90, a complete Cargo offline cache and the normal C compiler/linker and Wayland/X11 development packages already installed:

```nu
nu scripts/linux-mobile.nu build
# Use the host target printed by build; for example on aarch64 GNU/Linux:
nu scripts/linux-mobile.nu install target/aarch64-unknown-linux-gnu/release/fusuma-showcase-mobile
nu scripts/linux-mobile.nu run
```

The build is locked and offline, with two jobs; it enables the existing AccessKit accessibility adapter. The helper queries `rustc -vV` (or the executable in `RUSTC`) and passes its reported Linux host explicitly as Cargo `--target`, so a cross-target configured through Cargo environment or config does not silently select the build target. The output is under `<target-dir>/<host-triple>/release/fusuma-showcase-mobile`, not `target/release`; the example's host triple is only for aarch64 GNU/Linux. Cargo's target directory can be changed through environment or config: give `install` the actual binary. This uses a compiler-reported target, not a check of the kernel, produced executable ABI, or device acceptance; Cargo config, wrappers and the selected toolchain must still be trusted. The helper does not install compilers, dependencies, NDKs or Rust targets. `install` writes under `~/.local/bin` and `~/.local/share/applications`, refusing existing destinations. `--prefix /absolute/owned/path` chooses another prefix for `install` and `run`; use the same prefix for both. Prefixes containing spaces or desktop-file escape characters are intentionally rejected. The helper is for an owned prefix, not concurrent or privileged package installation; filesystem path checks do not protect against a hostile process racing an install. Remove the two files manually when they are no longer wanted. It never uses sudo or changes the system session.

**Packaging:** a distro package should build the same locked package `fusuma-showcase-mobile` for the *device's native architecture*, install the binary as `/usr/bin/fusuma-showcase-mobile`, and install `linux/org.fusuma.Showcase.desktop` as `/usr/share/applications/org.fusuma.Showcase.desktop`. The template's `Exec` relies on the system `PATH`; the per-user helper writes an absolute Exec instead. The generic themed icon avoids shipping an unlicensed icon. Package dependencies, build inputs, Rust target, display libraries, sandbox permissions and distribution review must be determined for the actual release; the script is not a package recipe and does not create one.

- **postmarketOS:** build for the installed device/architecture and run under its selected Wayland shell (commonly Phosh or Plasma Mobile); APK packaging and device-specific requirements remain to be verified against that release.
- **PureOS / Librem 5:** build a Debian-format package for the installed PureOS version and architecture; the desktop entry advertises the mobile form factor to Phosh. Do not copy a host x86_64 executable to an ARM phone.
- **Plasma Mobile distributions:** install the same binary and desktop entry through the distribution's package system; the shell and distribution are distinct, so dependencies and packaging must match the installed system.
- **Ubuntu Touch / Lomiri:** a Wayland-capable host is not itself a Click package or proof of Lomiri compatibility. That integration and confinement need their own validated package.

**Acceptance is still required on actual devices:** installed launcher/app-ID matching, physical touch/scroll, keyboard and composition, rotation, scaling and insets, suspend/resume, accessibility, and CPU/GPU behavior. A desktop window, synthetic input, a successful build, or these scripts alone do not prove any of those results. No target is considered verified from this source change alone.
