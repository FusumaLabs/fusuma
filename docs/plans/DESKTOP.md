# Desktop and mobile shells

Status: the shell packages remain planned for 0.4 and later. The Android showcase runs through the desktop host. An unpublished iOS gallery app host is available as a simulator-only CPU baseline; it is not an iOS shell or a device-validated platform. Facts below marked "not verified" were not measured.

Goal: use Fusuma, `sumie` and `fusuma-anim` to build more than apps: a Wayland compositor and shell (Hyprland-like looks and
animation), and the same look on Android as a launcher. Decisions so far:

- Do **not** rewrite smithay. Use it (MIT) in an optional crate. It never goes into the `fusuma` core crate or its default features.
- Keep the 21 published crates as they are (composable). No merges for 0.3.0.
- Linux-only parts stay out of the default build and get their own CI job.

## What each platform allows

| Platform | System compositor | What Fusuma can be |
|---|---|---|
| Linux, Wayland | Replaceable (smithay) | Compositor, shell and apps |
| Linux phone | Replaceable (smithay) | The whole phone shell |
| Android | Fixed (SurfaceFlinger) | Launcher (home, app switcher, panels) and apps |
| iOS | Fixed | Apps only |

## Packages

| | Package | Scope | Needs |
|---|---|---|---|
| [ ] | **D1. Wayland shell client** | A panel and launcher as layer-shell clients on an existing compositor (Sway, Hyprland), through the winit or `smithay-client-toolkit` host. Measure gaps: fractional scaling, IME, clipboard, drag and drop, idle cost. | Linux rig |
| [ ] | **D2. Shared-memory windows** | `fusuma-platform-wayland` (unpublished): a minimal smithay compositor that opens one window and draws a Fusuma panel; client windows as CPU pixels (`wl_shm`) through the existing `Image` path. | D1 |
| [ ] | **D3. External image handle** | A typed `ExternalImage` in `fusuma-render` so a host passes "this texture" instead of pixels. Additive. The CPU engine refuses it with a typed error. | D2 |
| [ ] | **D4. dmabuf import in sumie GPU** | Wrap a client dmabuf as a wgpu texture and sample it in the sprite pass: Vulkan `VK_EXT_external_memory_dma_buf` and `VK_EXT_image_drm_format_modifier` through `wgpu-hal` (`unsafe`, Linux and Vulkan only). Explicit-sync fences, buffer lifetime until the frame used it. | D3, Linux rig |
| [ ] | **D5. Compositor effects** | Window open/close springs, workspace switches, blur and glass behind windows, rounded corners and shadows, from the existing Glass and Material 3 designs. | D2 (D4 for GPU) |
| [ ] | **D6. Android host** | Existing unpublished `examples/showcase-mobile` uses the desktop winit host, not the mobile scaffold. Android 14 arm64 emulator: sumie CPU gallery, touch, keyboard opening and ASCII key input, system-bar insets, Back dismissing a dialog, and Home/return preserving that dialog work. Cancelled touches no longer release. A GPU-enabled build fell back to CPU: its selected GLES surface offered RGBA but the presenter requires BGRA. Keyboard covered content without an observed inset update. IME composition, Vulkan presentation, other lifecycle and focus paths, cross-app clipboard, real hardware, battery and frame times remain open. | Android device |
| [ ] | **D7. Android launcher** | Home screen, app switcher and quick-settings-style panels with Fusuma transitions. Other apps stay Android's. | D6 |
| [ ] | **D8. Desktop pieces** | Settings, session daemons (use existing crates and D-Bus), file manager, terminal. One at a time. | D2 |

Order: D1, then D2 to D5 on Linux; D6 and D7 in parallel on Android. iOS: apps only (D6-style host), no shell.

## iOS gallery host (partial)

`examples/gallery-ios` is an unpublished Rust static library plus UIKit scene/view, built and launched by `nu scripts/gallery-ios.nu run`. On an Apple Silicon iPhone 17 simulator (iOS 27.0), sumie CPU displayed the gallery; the inspected `simctl` screenshot was saved outside the repository at `/tmp/sumie/fusuma-ios.png`. The host maps touch through the existing mobile types, committed text/backspace through `UIKeyInput`, and safe-area/keyboard overlap through `Display` into the app's system insets. Native regressions exercise gallery touch, text, keyboard transitions, resizing and insets; 34 Rust mutants caught, two unviable. Full quality gate passed before the final framebuffer-dimension guard; the final host tests, native and iOS-target clippy, simulator build/launch and design check passed afterward. No interactive simulator touch/keyboard/rotation/lifecycle validation, IME marked text, accessibility, clipboard, Metal/wgpu, real device, power, or hardware frame timings. No before/after benchmark exists because the earlier iOS host was a scaffold. The mobile crate's platform implementation remains a scaffold; this example is not a public release or a completed D6.

## Risks (not verified)

- D4 depends on driver support for format modifiers; Mesa mostly has it, behaviour differs. Needs a real Linux GPU rig; a Mac cannot test it.
- The bit-exact rule (GPU equals CPU) cannot cover a client's own pixels: test the sampling pass, with a fake external texture and a CPU reference.
- Metal and Windows have no dmabuf: D4 and D5-on-GPU are Linux only.
- Blur on a phone GPU, battery cost of continuous animation: not measured.
- Accessibility with a screen reader on a Fusuma shell: not tested.
- smithay has its own renderer layer: decide in D2 whether `sumie` replaces it or sits beside it.

## Done when

D1: a Fusuma panel runs on Sway or Hyprland with the gap list written down. D4: a Linux CI job (lavapipe or a rig) imports a
test dmabuf and the pass matches its CPU reference. D7: a launcher runs on a device and its frame times are recorded.
