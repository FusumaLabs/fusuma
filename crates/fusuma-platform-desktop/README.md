# fusuma-platform-desktop

Runs a Fusuma `App` in a window on Linux, macOS and Windows, with mouse, touch and keyboard. At start it asks
`fusuma-platform` which format suits the machine and logs the choice; sumie draws on the CPU or, with `gpu`, on the GPU.

```toml
fusuma-platform-desktop = "0.3"
```

No features are on by default. `gpu` enables sumie's GPU engine; `accessibility` adds the AccessKit window adapter.

```rust,ignore
fusuma_platform_desktop::run(|w, h| MyApp::new(w, h), fusuma_platform_desktop::Options::default())
```

Overrides, strongest first: `Options::build`, the project's `fusuma.toml` (`Options::settings`), then the
automatic rule; see `fusuma-platform` for the keys. The desktop sends Compact density at startup; `[theme] density`
can override it. Touching a desktop window does not switch density.

On Linux the winit host recognizes explicit Phosh, Plasma Mobile, Sxmo and Lomiri session names in
`XDG_CURRENT_DESKTOP`, `XDG_SESSION_DESKTOP` or `DESKTOP_SESSION`; these sessions use Phone form factor,
touch capability and Comfortable density from the first frame. An explicit theme density still wins.
Generic GNOME/KDE and unknown sessions remain Desktop, even if a finger is later seen. The compositor
provides the available window bounds; no status-bar or keyboard inset is guessed from the shell name.
The session name does not prove a keyboard, an IME protocol, packaging, or physical-device support.

For Wayland IME, winit 0.30.13 conditionally binds the compositor's
`zwp_text_input_manager_v3` global at protocol version 1. When a text-input
seat enters or the window scale changes, the host re-sends the focused caret
rectangle, even if its physical coordinates are unchanged. This corrects the
previous stale cache; it does not detect whether an OS keyboard exists or can
show, nor provide keyboard-occlusion insets. A compositor lacking that global
cannot be assumed to provide this input path. Winit does not expose the bound
global through this host, so protocol and real keyboard availability must be
checked on the actual session (for example with an independently installed
Wayland registry inspector), not inferred from Phosh, Plasma Mobile or Sxmo.
No Linux phone, compositor-version, or physical keyboard/IME run has verified
this path yet.

The window is `winit`. The CPU picture is shown through `softbuffer`; the GPU engine copies its texture to the
window's GPU surface without a read-back, falling back to the CPU if it cannot set up the surface.

## A hosted GPU surface

With feature `gpu`, `run_with_gpu_surfaces` and `GpuSurfaces::new` fill a `Tree::surface` with a
producer's GPU drawing on the **same device and queue** as Sumie. See the runnable example:

```sh
cargo run -p fusuma-platform-desktop --features gpu --example gpu_surface
```

Request `PixelFormat::Gpu` in `Options::build`. If the window cannot use the GPU or loses its
GPU device, the GPU-hosted entry point returns an error rather than silently switching to CPU.
The original `Surfaces { pixels: ... }`, `run_with_hosts`, and CPU fallback behavior are unchanged.

For each visible, damaged surface the host supplies the id, its **full** rectangle, and a
host-owned `Rgba8Unorm` texture of that size with `RENDER_ATTACHMENT | TEXTURE_BINDING` usage.
The callback must submit its rendering to the supplied queue before returning; an error stops
the host. Cache a 3D renderer against the supplied device/queue, and discard that renderer if
the device changes. Update camera and target-dependent resources when the rectangle changes.
The app must call `Tree::surface_changed(id)` or otherwise invalidate its surface for a new
producer frame; an idle window does not poll the producer. Do not retain old texture views
across a resize or surface removal. `GpuSurfaces::on_remove` notifies the producer when an id
leaves the layer plan; on complete host shutdown its callback state is dropped normally.

A producer outputting **linear RGB** can opt in with `GpuSurfaces::srgb_render_view()` and
create a `Rgba8UnormSrgb` render view of the lent texture. Hardware encodes its RGB writes to
sRGB; alpha is not encoded. Sumie still samples the underlying raw `Rgba8Unorm` view, so no
second transfer is applied. The default has no sRGB view alias and remains byte-for-byte raw
unorm. This option changes the permitted render view, not texture ownership or device lifetime.
Do not apply a second sRGB transfer or use the sRGB view when the producer already writes
sRGB-encoded RGB. Sumie treats sampled RGBA as **straight** color and alpha; producers of
translucent pixels must supply straight RGB, not premultiplied output from a blended render
pipeline. Sumie composites those encoded values; this option is not a linear-light compositor
or display color-management solution. A change of producer view mode recreates the texture on the next damaged frame,
as a size change does. Rebuild any cached view then and invalidate the surface when changing
producers; switching modes alone does not schedule a redraw.

Sumie samples the produced texture clipped to the visible portion, then repaints the surface's
widgets and any menus/dialogs/toasts above it. This route does not read the texture to the CPU
or copy its pixels from CPU to GPU. It does allocate a transparent CPU placeholder of up to
four bytes per surface pixel, shared among surfaces and never uploaded. The window presentation
still copies the final composed picture **on the GPU** to the swapchain. GPU-host image ids
`0x7fff_ffff_0000_0000..=0x7fff_ffff_ffff_ffff` are reserved while this API is in use.
No external-memory or cross-device interop is provided. A producer may not substitute a texture
from another device; the host creates and validates the target. An oversized surface, failed
producer, or state that cannot draw the texture on the GPU returns an error. Frame tests cover
local GPU drawing, overlay ordering, clipping, target resize/removal and CPU unavailability;
other GPU backends and device loss have not been tested here.

## What it translates

| Window system | Fusuma |
|---|---|
| left mouse button, cursor | `Pointer::Down`, `Up`, `Move`, `Leave` |
| touch | `Pointer::Down`, `Move`, `Up` then `Leave` |
| wheel (lines or pixels, sign flipped) | `Pointer::Wheel` (a line is 40 px) |
| Tab, Shift+Tab, arrows, Enter | `Key::Next`, `Prev`, `Up`, `Down`, `Left`, `Right`, `Activate` |
| printable keys, Space | `Input::Text` (a text field types it; elsewhere a space presses the focused widget) |
| Backspace, Delete, arrows, Home, End (Shift extends), Ctrl or Cmd+A | `Input::Edit` while a text field has the focus |
| Ctrl or Cmd+C, X, V | copy, cut, paste through the system clipboard (arboard) |
| input method (IME) | where the winit backend delivers composition, `Input::Preedit` while composing and `Input::Text` on commit; caret placement depends on the platform backend |
| resize, scale factor | `Input::Resize { width, height, scale_percent }` |

## Application shortcuts

Apps may override `App::shortcut(ShortcutEvent) -> bool`. Desktop offers layout-aware logical
single-character keys, F1–F5, Page Up/Down and navigation keys before ordinary navigation or
text, with independent Shift, Control, Alt/Option and Super/Command flags and an OS repeat flag.
Return `true` to consume the press: neither its text nor its navigation key is delivered. Return
`false` to keep ordinary behavior. Ignore `event.repeat` for one-shot commands. Logical characters
may differ by keyboard layout and Shift; they are not physical key codes or IME text. Multi-scalar
characters and dead keys are not shortcut keys. F11 remains reserved by the desktop host.

The host does not offer shortcuts while an editable text field owns focus or an IME preedit is
active, so typing and editing/clipboard operations keep priority. An app is responsible for modal
policy: for example, return `false` for global shortcuts while its dialog is open. The old `key`,
`text` and `edit` hooks and apps which do not override `shortcut` behave as before. Other platform
hosts do not yet offer this hook.

## Scale and idle

The display scale reaches the app as `Input::Resize { scale_percent }`, and `Theme::scaled(percent)` turns a theme into
one for that scale (lengths multiplied, outlines at least 1 px). The built-in bitmap font is magnified by a whole
number for sizes above 29 px. The loop sleeps (`ControlFlow::Wait`) when the app has nothing to animate or draw and
wakes on an event, so an idle window makes no wake-ups; it runs at about 60 frames a second only while the app
reports an animation.

## Limits

- The default fonts are Inter, Inter Bold and JetBrains Mono (Latin subsets); an app can add fallback fonts.
  Paragraphs wrap, and text fields include selection and undo. Fields use fixed storage (64 bytes by default).
- Typing, edit keys, IME and clipboard are tested through the translation functions and the app, not with real
  keystrokes in a window: I could not drive the window's keyboard here. Try the Text page of the showcase.
- Android NativeActivity content-rectangle changes are checked after each event-loop iteration, including changes without a resize. The host forwards changed insets to the app; actual soft-keyboard behavior and composition still need device verification. Winit 0.30's Android backend ignores caret-area placement and does not forward the NativeActivity content-rectangle notification itself.
- `editor_bridge` is an opt-in, bounded asynchronous request transport for a native editor adapter. Its `android::Document` translates a bounded subset of Android UTF-16 selection, composing, commit and finish operations into guarded requests. It refuses split surrogates, empty composing spans and unsupported cursor placements; the app also validates grapheme boundaries. A submitted request is not an edit acknowledgement. This is **not wired to Android or an `InputConnection`**: native view ownership, keyboard lifecycle, JNI, asynchronous resynchronization, batch edits, unrelated input and duplicate hardware keys remain open. Cancellable tickets can prevent an operation that is still queued; cancellation after execution begins must instead be resolved from its response, and dropping the ticket cannot undo an already-running edit. Never block Android's UI thread or report enqueue as acceptance. The tree's mutation generation detects same-value edits restored within one tree lifetime; a host must separately invalidate its session if the tree is replaced or cloned, and custom apps must uphold the generation contract. No native IME or device validation is claimed.
- On Wayland the clipboard needs a compositor with a data-control protocol or falls back to X11.

## What a chip would draw

With `pixels = "rgb565"` (never chosen automatically) the window shows the picture a chip's screen would show, each of
its pixels a square of whole screen pixels (2 across on a dense laptop screen). The app is told of a screen that much smaller, one pixel to a point. Its text comes from
glyph atlases made at build time, so name the settings file when building (`FUSUMA_SETTINGS=.../fusuma.toml`, its
`[fonts] sizes`), as a firmware build does. In this repository: `just showcase-chip`.

## What this crate does not contain

Components, layout, theme, focus, scrolling, the frame clock and the turning of samples into pointer events are in
`fusuma-ui`, shared by every platform. This crate has only the window, the translation of its events, and showing
pixels. CI fails if a `fusuma-platform-*` crate builds a widget tree or implements a renderer.

## Licence

MIT.
