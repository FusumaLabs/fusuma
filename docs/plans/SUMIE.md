# sumie: a rendering engine of our own (plan, 2026-12-11)

The name is **sumie** (墨絵, sumi-e: a picture in ink). `sumi` (ink) is taken on crates.io by an unrelated crate;
`sumie` was free on 2026-12-11. Publish a placeholder early to hold it.

Read [README.md](README.md) first: it has the rules of work and the order across all plans.

## The aim

One crate that draws Fusuma on a CPU and on a GPU, from a microcontroller to a desktop, a phone and the web:

- every feature Vello's sparse-strip renderers have (the floor), by taking their code where ours has less;
- **elevation**: two soft shadows on any rounded shape, in closed form;
- **the Hyprland look**: blur of what is behind a surface, squircles, gradient borders that turn, glow, group opacity,
  dimming, a shader over the screen, motion on everything;
- **a shader mechanism**: one interface for a shader on the CPU (a Rust function per pixel) and the GPU (WGSL); no
  shaders of its own;
- **geometry**: paths, strokes, dashes, clips by any shape, masks, affine transforms;
- **speed**: at least Vello's on a user interface, far better on a small change.

**Vello is replaced, then removed** (S4), before effects and retained chunks. All work is on `main`.

## Decisions

1. **One crate.** The integer renderer is its base, always compiled; not a feature, not a sibling crate.
2. **It picks for itself.** The target decides what is compiled; `Sumie::auto` probes at start (GPU adapter, SIMD,
   cores, memory) and logs the choice with its reason. Features are overrides.
3. **One path filler**, in fixed point with SIMD, the same bits on every machine. A second, Vello-derived `f32` filler
   comes in only if the gate of S2 asks for it.
4. **Vello's code is taken, with the notice kept** (MIT or Apache-2.0; add `crates/sumie/NOTICE` and a header in each
   file that holds ported code), from `~/Projects/vello`:
   - blend and compose modes: `vello_cpu/src/fine/{lowp,highp}/{blend,compose}.rs`
   - layer filters: `vello_common/src/filter_effects.rs`, `vello_cpu/src/filter/*`, `vello_gpu/src/filter.rs`
   - the closed form of a blurred rounded box: `vello_cpu/src/fine/common/rounded_blurred_rect.rs`
   - image sampling and extend modes: `vello_cpu/src/fine/common/image.rs`
   - glyphs (COLR, hinting, the cache): `glifo/`
   - strip layout for the GPU and its scheduling: `vello_common/src/{strip,tile}.rs`, `vello_gpu/src/schedule/*`
5. **Nothing in it knows a platform.** No `winit`, no Wayland, no OS crate. It draws into a `wgpu` texture or a pixel
   buffer the host hands it.
6. **Kept open for a compositor**: a texture from outside is an image with no copy, and damage is per output. Neither
   is built now; neither may be designed out.
7. **Motion is `fusuma-anim`'s.** The engine owes it: affine transforms, layers kept as textures, and paint values that
   change without recording again. See [MOTION.md](MOTION.md).
8. **On a GPU, a path is first a picture in the atlas.** Icons and small paths are filled once on the CPU, kept in the
   atlas by (path, size, sub-pixel), and drawn as sprites. This is what lets Vello GPU go before the strip pipeline
   exists. Strips on the GPU (S6) are for paths that are large or change each frame.

## Why this can beat Vello for a user interface

Vello's sparse-strip crates are about 52 000 lines, built for any vector picture. For a UI:

1. **A UI is boxes, glyphs and images.** Vello flattens a rounded rectangle to a path, makes strips on the CPU and
   uploads them. One instanced quad with a signed-distance function in the fragment shader does the same (GPUI, Iced's
   quad pipeline, Hyprland).
2. **We know what changed.** Fusuma has damage out of the diff. The adapter records the whole scene for Vello each
   frame; on the GPU it also draws all of it.
3. **We have a second renderer already.** `fusuma-render-integer`: strips in integers, smooth boxes, one-pass soft
   shadows, gradients, atlas text, backdrop blur, no allocation. First frame on the S3 watch: 92 ms against 558 ms for
   `vello_cpu` (ROADMAP).
4. **The effects wanted are not Vello's.** Backdrop blur on Vello GPU is render, read back, blur on the CPU, draw
   again. A shader needs a wrapper with 4 integers.

Not promised: faster than Vello on a large vector picture (a map, a complex SVG). The aim there is within 1.5x.

## What exists

| Crate | Lines | Becomes |
|---|---|---|
| `fusuma-render` | 5 600 | stays: the `Renderer` trait, effects, the conformance suite |
| `fusuma-render-integer` | 7 400 | moves into `sumie` (S1); a thin re-export until its users are moved, then removed |
| `fusuma-render-vello-common` | 1 700 | removed at S4 |
| `fusuma-render-vello-cpu` | 1 700 | replaced at S2, removed at S4 |
| `fusuma-render-vello` | 1 900 | replaced at S3, removed at S4 |

Versions today: `vello_cpu`, `vello_gpu`, `vello_common` 0.4; `wgpu` 30; `parley` 0.13; `winit` 0.30.

Known pain (ROADMAP, "Renderers: what to make better"): whole scene each frame on the GPU; an image copied at each
draw and its texture made each frame; no scale or rotation in `Renderer`; shadows on Vello are up to 12 stacked boxes;
the integer renderer has no path clip, no mask, a stroke holds 160 edges; `draw_wgsl` carries 4 integers; the web build
is 6.5 MB.

## Design

### Layout of the crate

```
crates/sumie/src
├── lib.rs        Sumie, Sumie::auto, Capabilities, the feature and target gates (the only file with OS cfg)
├── core/         no_std, no alloc: geometry (integers, 24.8 fixed point), Color, Paint, Shape, Cmd, Target
├── raster/       no_std, no alloc: flatten, strips, fill rules, stroke, dash; SDF coverage of boxes; shadow maths
├── cpu/          spans into a Target (RGB565, RGBA8 premultiplied, gray 4, mono); blends; gradients; images
│   ├── simd/     NEON, SSE4.1/AVX2, wasm simd128 through `core::arch`; scalar is the reference
│   └── bands.rs  threads (std)
├── atlas/        alloc: glyphs, images and path pictures; one packer for a CPU pixmap and a GPU texture
├── text/         alloc: skrifa outlines into the atlas; ported glyph cache
├── gpu/          wgpu: quad, sprite, layer, backdrop, shader, strip pipelines; the persistent target
└── shader/       the Shader trait and the uniform block; fn pointer on a CPU, WGSL on a GPU
```

### Features: what a user writes

```toml
[features]
default = ["gpu", "simd", "threads", "text", "shaders"]
alloc   = []            # on by itself where there is an OS; a chip with a heap asks for it
gpu     = ["dep:wgpu"]
simd    = []
threads = []
text    = ["dep:skrifa"]
shaders = []

[target.'cfg(not(any(target_os = "none", target_os = "espidf")))'.dependencies]
wgpu   = { workspace = true, optional = true }
skrifa = { version = "..", optional = true }
```

A module that needs an OS is behind one `cfg` alias (`sumie_os`, set in `build.rs` from the target and the features),
so a default feature does nothing on a chip.

| Who | Writes | Gets |
|---|---|---|
| Desktop, phone, web | `sumie = ".."` | GPU with the CPU behind it, chosen at start |
| Microcontroller, no heap | `sumie = ".."` | the integer core; nothing else compiled or downloaded |
| Chip with a heap | `features = ["alloc"]` | layers, recording, small blur |
| A small web build, a server | `default-features = false, features = ["simd", "text"]` | no `wgpu` |

Rules: a feature only adds; no feature changes what a command means, only how well it is drawn; `#[cfg]` stands on
modules, not inside functions.

### The contract with the toolkit

`fusuma_render::Renderer` stays. `sumie` implements it, so the conformance suite (`fusuma-render/src/conformance.rs`)
is its first test. The trait gains, each with a default so every backend still compiles:

```rust
pub enum Shape { Rect, Rounded([u16; 4]), Squircle { radius: u16, power: u8 }, Circle, Pill }

fn fill_shape(&mut self, rect: Rect, shape: Shape, paint: &Paint) -> Result<(), Self::Error>;      // default: fill_rounded
fn stroke_shape(&mut self, rect: Rect, shape: Shape, border: &Border) -> Result<(), Self::Error>;
fn draw_elevation(&mut self, rect: Rect, shape: Shape, key: Shadow, ambient: Shadow, cut: bool) -> Result<(), Self::Error>;
fn transform(&mut self, to: Affine) -> Result<(), Self::Error>;       // default: refuses all but a translation
fn backdrop(&mut self, rect: Rect, shape: Shape, fx: &BackdropFx) -> Result<(), Self::Error>;     // default: blur_backdrop or a tint
fn draw_shader(&mut self, rect: Rect, shape: Shape, id: ShaderId, u: &Uniforms) -> Result<(), Self::Error>;
```

`Capabilities` gains `transforms`, `backdrop`, `shaders`, `screen_shader`, `squircle`.

### Commands

On a chip a command is drawn as it comes. With `alloc` a frame is a list in **chunks**: a chunk belongs to a node or a
layer of the tree and has a generation number; one that did not change is not drawn again (CPU) and keeps its instances
(GPU).

```rust
pub enum Cmd<'a> {
    Box { rect, shape: Shape, fill: Paint, border: Option<Border> },
    Shadow { rect, shape: Shape, cast: Cast, cut: bool },
    Glyphs { run: &'a [Glyph], font: FontId, size, paint: Paint },
    Image { id: ImageId, src: Rect, dst: Rect, fit, tint },
    Path { path: PathId, fill: Fill, paint: Paint },
    Stroke { path: PathId, style: StrokeStyle, paint: Paint },
    Backdrop { rect, shape: Shape, fx: BackdropFx },
    Shader { rect, shape: Shape, id: ShaderId, uniforms: Uniforms },
    PushLayer { rect, clip: Clip, opacity, blend: Blend, filter: Filter, transform: Affine, keep: bool },
    PopLayer,
}

pub enum Paint { Solid(Color), Linear { stops, angle }, Radial { .. }, Sweep { .. }, Image(ImageId), Shader(ShaderId, Uniforms) }
pub struct Border { width: [u16; 4], paint: Paint, dash: Option<Dash> }
pub struct BackdropFx { blur: u16, passes: u8, tint: Color, noise: u8, contrast: u16, brightness: u16, vibrancy: u16, by_host: bool }
pub struct Uniforms { time_ms: u32, size: [f32; 2], pointer: [f32; 2], colors: [Color; 5], free: [f32; 8] }
```

`keep: true` on a layer: its texture is kept between frames, so a move, a fade, a scale or a blur of it costs only
compositing. `by_host: true` on a backdrop: draw translucent and let the compositor blur (Hyprland, KWin, macOS).

### GPU

Instanced pipelines, drawn in order, a batch broken only when the pipeline or texture changes:

1. **quad**: box, border, shadow. The fragment shader evaluates the shape's distance (corners each, squircle by power,
   circle), the border ring and the paint. A shadow is the closed form of a blurred rounded box, one quad; key and
   ambient are two instances.
2. **sprite**: glyphs (R8 coverage), colour glyphs and images (RGBA), path pictures from the atlas.
3. **layer**: an offscreen texture composed with opacity, blend, a clip shape, a transform and a filter.
4. **backdrop**: a dual-Kawase pyramid of what is behind, made once a frame per damaged area and shared by every
   frosted surface, then sampled with the `BackdropFx`. Never read back.
5. **shader**: a user's WGSL on a quad, with the uniform block; and one pass over the screen at the end.
6. **strip** (S6): sparse strips from the CPU, one quad a strip.

The picture lives in a texture (as `GpuScene` has it now). A frame sets the scissor to the damage and draws the chunks
that meet it; instance buffers are written for changed chunks only. Images and atlas pages are textures kept by id.

### CPU

From `fusuma-render-integer`, behind a `Target` trait over the pixel format:

- the path filler to exact area coverage, non-zero and even-odd, no limit on edges (a long path is cut in pieces);
- added: path clips, masks, layers with opacity and blend, blur of a layer, affine transforms, radial and sweep
  gradients by span;
- SIMD spans (fill, blend, gradient, coverage to alpha), each held to the scalar routine bit for bit by a test;
- bands across threads.

### Tiers

| | Chip, no heap | Chip with a heap, phone CPU | Desktop CPU | GPU |
|---|---|---|---|---|
| Boxes, borders, squircles, gradients | yes | yes | yes | yes |
| Two soft shadows | yes | yes | yes | yes |
| Paths, strokes, clips | yes | yes | yes | yes |
| Layers with opacity, blend modes | drawn at once | yes | yes | yes |
| Backdrop blur | a tint | small areas | yes | yes |
| Shaders | per pixel, small | per pixel | per pixel, threads | WGSL |
| Transforms | translate | affine | affine | affine |
| Kept layers, screen shader | no | no | yes | yes |

### Text

Shaping and lines stay Parley's (`fusuma-text`). Outlines come from `skrifa`; our filler draws them into the atlas at
4 sub-pixel positions across; colour glyphs and hinting come with the code ported from `glifo`. Chips keep atlases
made at build time, in the same atlas format.

### Shaders

`sumie` has the mechanism and no shaders: a `Shader` is a Rust function per pixel on a CPU and a WGSL source on a GPU,
with one uniform block (time, size, pointer, five colours, eight floats). It is used as `Paint::Shader` on any shape,
`Filter::Shader` on a layer (the layer is its input texture) and the screen shader. Where the shaders come from is the
app's business; pixshade is one source (one Rust source for both sides, through rust-gpu) and lives in its own
repository with its Fusuma adapter ([CRATES.md](CRATES.md)). `sumie` does not depend on it.

The mechanism has **two doors on a GPU**, because a shader library does not have to be a fragment shader:

| Door | What comes in | For |
|---|---|---|
| a fragment shader | a WGSL module, an entry point and the uniform block; the module is compiled once, however many entry points are used | a shader an app writes: a paint, a layer filter, the screen pass |
| a texture from outside | a `wgpu::Texture` somebody else filled on the same device, drawn as an image with no copy and no read-back | pixshade, video, a camera, a compositor's client |

For the second, `sumie` lends its device and queue (`device()`, `queue()`), takes a texture by id
(`set_texture(id, &wgpu::Texture)`) and draws it with `draw_image`. The texture is the caller's; `sumie` keeps a view.

Checked 2026-12-11: pixshade's kernels are one WGSL module of 268 **compute** entry points on its own buffers, so they
come through the second door, not the first. pixshade has the other half since `53ee550`: `Gpu::with_device`,
`Gpu::draw` (a `Rgba8Unorm` texture, nothing read back), `Gpu::view`. On a CPU the same shaders are plain `Shader`
functions. The adapter picks the door.

### The Hyprland look, mapped

| Hyprland | sumie | Toolkit |
|---|---|---|
| `decoration:blur` (size, passes, noise, contrast, brightness, vibrancy) | `Cmd::Backdrop` | `Surface::Frost`, tokens |
| `rounding`, `rounding_power` | `Shape::Rounded`, `Shape::Squircle` | `Round`, a `squircle` token |
| `shadow` (range, power, colour, offset) | `Cmd::Shadow`, two a box | [ELEVATION.md](ELEVATION.md) |
| a gradient border with an angle that turns | `Border { paint: Linear { angle } }` | a border paint token, the angle animated |
| `active_opacity`, `dim_inactive` | `PushLayer { opacity }`, a tint | fades, scrim |
| `animations` (bezier, slide, popin, fade) | `PushLayer { transform, keep }` | [MOTION.md](MOTION.md) |
| `screen_shader` | the screen pass | `App::screen_shader` |

### Hosts (outside the crate)

`sumie` runs wherever the host gives it a target. Two host items belong to this look and live in
`fusuma-platform-desktop`, after S5, each its own task:

- **layer-shell** (bars, launchers, lock screens on Hyprland, Sway, niri) through `smithay-client-toolkit`; `winit` has
  none. Not on GNOME.
- the **"blur behind my window" hint** per compositor, used when `BackdropFx::by_host` is set.

A compositor of our own (Smithay for the protocol and the screens, `sumie` for the pixels) is a separate project. It
needs decision 6 and nothing else from this plan.

## Phases

This plan is committed: there is no gate that asks whether to go on. A gate says when the default flips; a gate that
fails means more work on `sumie`, not a return to Vello. Each phase lands on `main` in small commits. `sumie` is a named
backend from the first phase (`Backend::Sumie` in `crates/fusuma-platform/src/lib.rs`, `backend = "sumie"` in
`settings.rs`, `--renderer sumie` in the showcase), so every commit can be looked at; `auto` chooses it when a phase's
gate passes. Each gate writes its numbers to `bench.json`.

**Nothing new goes into the Vello crates**, not even better shadows: real shadows, and everything else below, are
built in `sumie` only.

### S1. The crate, with the integer renderer as its base

1. [x] A dummy crate with the feature and target table above, built for `thumbv6m-none-eabi`, `riscv32imc-unknown-none-elf`,
   `riscv32imc-esp-espidf`, `wasm32-unknown-unknown` and the host; then deleted. (Target-gated optional dependencies
   with default features are unproven on `espidf`. If they do not work: `gpu` and `text` leave `default`, and the
   `fusuma` facade turns them on by target.)
2. [x] `Renderer` gains `Shape`, `fill_shape`, `stroke_shape`, `draw_elevation`, `transform`, each with a default and a
   conformance case for the default.
3. [x] `crates/sumie` with `core`, `raster`, `cpu`: the code of `fusuma-render-integer` moved in (`raster.rs`, `cover.rs`,
   `fill.rs`, `soft.rs`, `frame.rs`, the `Renderer` impl) behind a `Target` trait; targets RGB565 and RGBA8
   premultiplied. `fusuma-render-integer` becomes a re-export so chips and their tests do not change.
4. [x] `Backend::Sumie`: on the desktop it draws RGBA8 at the window's full resolution (the `integer` feature of
   `fusuma-platform-desktop` already puts the chip's renderer in a window as squares of 16-bit pixels:
   `canvas.rs`, `Surface::Integer`; `Surface::Sumie` is the same route without the squares).
5. [x] CI builds the target table.

**Gate:** conformance passes on both targets; every test of `fusuma-render-integer` passes unchanged; the gallery runs
with `--renderer sumie`; the watch's frame times and binary size are within 5 % (`crates/fusuma-platform-esp` speed
tests; say "not run on hardware" if no board is attached and compare in the simulator).

**Done (2026-12-11)**, in `15911bb` (contract), `99411d9` (crate), `681bc8c` (RGBA8), `d963393` (`Backend::Sumie`),
`6ec94b3` (CI). Evidence and corrections to the plan:
- S1.1: a dummy crate with `gpu` and `text` default and their dependencies under
  `cfg(not(any(target_os = "none", target_os = "espidf")))` built for `thumbv6m-none-eabi`, `riscv32imc-unknown-none-elf`,
  `riscv32imc-esp-espidf` (esp toolchain, `-Zbuild-std=core`), `wasm32-unknown-unknown` and the host; on the chips no
  optional dependency was pulled. The features stay default; the known unknown is settled.
- The `Target` trait is two traits that already existed: `Pixel` (new: the stored value, pack, unpack, mix, channels) over
  embedded-graphics' `DrawTarget`, and `Blend<P>` for what reads back. `Frame` (RGB565) and `Frame32` (premultiplied
  RGBA8) are one `Buffer<S, P>`. There is no `core/` yet: `fusuma_render` holds the geometry, `Shape` and `Paint`.
- Conformance passes on RGB565 and RGBA8, with and without layers; every `fusuma-render-integer` test passes unchanged
  (they run through the re-export). The pixels on RGB565 are the same (the `speed` bench's picture hashes).
- Speed on RGB565 (`fusuma-render-integer --test speed`, before and after, same sitting): equal within noise but for a
  backdrop blur, 4 % slower (103 to 108 us; its inner loop is the same instructions, placed elsewhere), and a multiplied
  group, 41 % faster. A shader's row was 30 % slower through `pack(Color)` until `Pixel::pack_rgb` took the channels.
- The watch: not run on hardware (no board attached), and `crates/fusuma-platform-esp` has no speed tests. In their
  place: the ESP-C6 showcase firmware is 448 bytes smaller (2 869 656 to 2 869 208 text), and the whole first frame of
  every gallery page at 410 x 502 on the host is 0.178 against 0.179 ms.
- `--renderer sumie` runs the showcase in a window; every gallery page drawn on sumie and on Vello's CPU renderer was
  looked at side by side (`sumie_pictures_of_every_page`): the same pages, the headings smaller (atlas text has the
  three sizes of the chip; S2's text replaces it).
- Found on the way: the Vello adapter's path clip overflowed for a box at `i32::MIN` (fixed, a conformance case), and
  Vello's path clip fills non-zero where the docs say even-odd (the elevation cut winds both ways).

### S2. The CPU engine complete: `sumie` replaces `vello_cpu`

Everything the toolkit draws through `fusuma-render-vello-cpu` today, and what it could not:

- [x] the filler to exact area coverage, both fill rules, no limit on edges; strokes, joins, caps, dashes. Done: cells
  of winding and area as FreeType and Vello keep them, in 1/256 px, only the touched cells worked out and stretches
  between emitted as lengths; curves to 1/16 px by Wang's formula with the `alloc` feature (the desktop's `sumie` turns
  it on; chips keep fixed storage of 160 edges and fixed curve steps); a stroke is one outline (sides, outer corner,
  inner side straight across, round caps), a curve's start following its true tangent. Evidence:
  `area_tests::each_pixel_is_the_exact_area_the_outline_covers_in_it` (300 polygons against `f64` clipping, within
  1/255), 500 random scenes against Vello (mean 0.57/255, nothing over 8/255 off the edges), curved strokes nearer the
  true stroke than Vello's in all six cases (`curved_strokes_are_nearer_the_truth_than_vellos`), fuzz `sumie_cpu`.
  Faster than the four-sample filler it replaced (blob 40 to 35 us, tick 35 to 20, dashed blob 102 to 85); the C6
  firmware 19 KB larger (0.7 %), its RAM the same. Kurbo's inner join through the point was tried and dropped: it adds
  the triangle where the inner sides cross once more, which overfills every tight bend. A10b (`7d1c57f`) adds
  `StrokeStyle` and an additive `stroke_path_styled` for butt/round/square caps, miter/round/bevel joins and dash arrays
  with phase; the legacy solid path is unchanged. The CPU builds a single outline, including a joined closed-dash seam;
  the GPU mixes that coverage, with a CPU sprite fallback for unsupported clips. Limits, zero-length decisions,
  mutation results and gates are in [AUDIT.md](AUDIT.md).
- [x] clips by any path, masks, layers with opacity, the blend and compose modes (ported). Done: clips by a path
  (even-odd, smoothed) and mask layers with `alloc`, kept as a mask of the clip's size that every span and pixel goes
  through, ended by their restore; blur layers (a Gaussian of three or more box passes over the group drawn alone on a
  clear area, then put over what was under) on RGBA8 with `alloc`; layers with opacity as before. Evidence:
  `vello_oracle::clips_masks_and_groups_are_vellos` (a star clip, a ramp mask, a blur layer, a faded group: mean
  0.51/255, largest 1), `a_path_clip_is_even_odd_nests_and_ends_with_its_restore`, fuzz `sumie_cpu` (which found a
  curve's points overflowing near the ends of `i32`, fixed). Compose modes: `Compose` (the 13 Porter-Duff operators,
  `Compose::apply` on premultiplied pixels) and `Renderer::push_compose_layer` (default: `SrcOver` only); sumie draws
  the group alone and puts it together with what was kept, over the whole box of the layer. A mask layer now masks its
  group as a whole (drawn alone, then each pixel times the mask) where there is room on RGBA8, as CSS and Vello do;
  without room, or on a target that cannot blend, each thing is still masked as it is drawn. Evidence:
  `vello_oracle::compose_layers_are_vellos` (all 13 against `vello_cpu`'s own compose layers: within 1/255
  premultiplied, mean at most 0.06), `porter_duff_is_its_factors`, `a_mask_layer_masks_its_group_as_a_whole_where_there_
  is_room` (the overlap of two translucent boxes against `f64`), `a_compose_layer_under_a_transform_acts_on_the_box_it_
  lands_on`, conformance `compose_layers`, fuzz `draw`
- [x] **shadows: two soft shadows on any `Shape`, by the closed form of a blurred rounded box (ported), with spread, and
  cut under a translucent box, coloured (glow) and inset**: `draw_elevation`, `draw_inner_shadow`, each corner its own
  radius (`vello_oracle::shadows_are_vellos_blurred_rounded_box`, `a_shadow_follows_corners_that_differ`). Costs: the
  300x200 shadow is 57 us (51 before S2, 45 with one radius); the cut under a box whose corners differ still uses its
  largest radius, and an inner shadow one radius
- [x] squircles and boxes whose corners differ: `fill_shape` and `stroke_shape` build the outline in 1/256 px (a round
  corner one cubic, a squircle's two, split at 45 degrees and fitted to `|x|^n + |y|^n = 1` within 0.07 % of the radius
  for powers 2 to 10), `Capabilities::squircle` true. Evidence: `vello_oracle::squircles_are_superellipses` (five
  powers, filled and as a ring, against the true superellipse: mean under 0.35/255; Vello's round box is 0.58 off the
  circle's truth), `a_squircle_is_not_a_round_box`: all of "Where it goes past Material" in
  [ELEVATION.md](ELEVATION.md); `draw_elevation` implemented, not defaulted
- [x] squircles; borders with a paint. Squircles: see the commit of `raster/shape.rs` (`squircles_are_superellipses`).
  Borders: `Border { width, paint }` (`Border::painted`; `Border::new` keeps the colour), a gradient running over the
  whole box. The trait's default fills the gradient inside a clip of the ring, or the ring in `Paint::flat` (the colour
  half way) where no path clips; the ring's hole now runs the other way round, so it is a ring by the non-zero rule too
  (Vello clips by that rule). sumie fills the ring's outline and colours each pixel from a `Field` of the box's
  gradient (`paint_coverage`; a shape filled with a gradient goes the same way, any direction); a target that cannot
  blend gets the default's bands. Evidence: `vello_oracle::painted_borders_are_vellos` (against the true ring through
  Vello's gradient: mean 0.08 to 0.18/255, Vello's own clip 0.55 to 1.16), `a_painted_border_and_a_painted_shape_are_
  the_boxs_gradient_where_they_cover` (four shapes, five directions, moved), `a_big_painted_round_box_is_the_gradient_
  through_its_coverage`, conformance `painted_borders`, `a_ring_is_a_ring_by_either_rule`; fuzz `draw` found an
  overflow in the radial field of a huge box (fixed, `a_painted_border_of_the_largest_box_does_not_overflow`)
- [x] linear, radial and sweep gradients by span; images with the ported sampler and extend modes, kept by id. Done:
  `Direction::Angle` (CSS's `linear-gradient` angle) and `Direction::Sweep` (CSS's `conic-gradient`) in the trait, a
  backend that cannot draw them draws `Gradient::straight` (the nearest straight one, or radial); sumie draws them by a
  per-pixel field (its own `sin_cos` and `atan2`, no `libm`), Vello by its own gradients (a sweep only from 90
  degrees: peniko does not wrap a start angle, so other starts are radial there). Evidence:
  `vello_oracle::angled_and_swept_gradients_are_vellos` (five angles, two sweeps, square and round: within 2/255 of
  Vello inside the box), `a_sweep_starts_where_it_is_told_and_turns_clockwise`, `an_angle_runs_corner_to_corner`,
  fuzz `draw`. Images: `Sampling::{Nearest, Bilinear, Bicubic}` on `Image` (`smooth(true)` is bilinear), `Extend::{Pad,
  Repeat, Reflect}` and `Renderer::fill_image(rect, image, place, extend)` (default: the picture, its edges as strips,
  tiles, mirrored ones pixel by pixel, at most 64 tiles a side); `Image::keep(id)` names a picture a backend may keep
  (the CPU engine reads the pixels and keeps nothing; the GPU engine of S3 keeps textures by it). sumie's sampler
  (`cpu/sample.rs`) is `vello_cpu`'s in whole numbers: Mitchell's cubic (B = C = 1/3) in 65536ths, each run of 256
  columns worked out once for all rows. Evidence: `vello_oracle::images_are_sampled_and_extended_as_vello_does` (three
  samplings × three extends × three placings straight through `vello_cpu`: mean at most 0.50/255, largest 3),
  `the_default_tiles_are_sumies_own` (60 random placings, the trait's default and sumie's equal), conformance
  `image_tiles`, `a_picture_fills_by_its_sampling`, `a_wide_picture_is_the_same_in_runs_of_columns_as_in_pieces`;
  speed: stretched 25 → 23 µs, smoothed 186 → 155 µs. Fuzzing found an overflow for a picture placed at the ends of
  the coordinates (fixed, `a_picture_placed_at_the_ends_of_the_coordinates_fills_without_overflow`). Still open in
  this item: linear and radial gradients through `Field` by span (they are already by span; a sweep and an angle are
  per pixel), which is speed only
- [x] layer filters (ported): blur, drop shadow, the colour ones; `blur_backdrop`. `Filter` in the trait (`Blur`,
  `DropShadow { offset, sigma, color }`, `Brightness`, `Contrast`, `Grayscale`, `HueRotate`, `Invert`, `Opacity`,
  `Saturate`, `Sepia`; amounts in thousandths, CSS's `filter`) and `Renderer::push_filter_layer` (default: a blur by
  `push_blur_layer`, an opacity by `push_layer`, the rest drawn as they are and reported false). sumie (`cpu/filter.rs`,
  RGBA8 with `alloc`): the group drawn alone, then the colour matrices of the Filter Effects specification in
  65536ths on straight colours, or the shadow (the group's alpha moved, tinted, blurred) under it; blurs are now four
  box passes or more whose variances add up to the Gaussian's (`Boxes`, Kovesi's mix of two widths; three passes were
  8/255 off Vello at a small blur). The layer gives the caller's clip back itself instead of ending a saved state.
  `blur_backdrop` under a transform: the turned box clipped by its path, the blur over the box round it (was refused).
  Evidence: `vello_oracle::blur_layers_are_vellos` (within 4/255 inside the layer; Vello cuts the blur to the layer's
  box, sumie spreads it as CSS does), `drop_shadows_are_vellos` (straight through `vello_cpu`'s drop shadow: mean
  0.14 to 0.38/255, largest 5), `every_colour_filter_is_the_specifications_matrix` (15 filters × 400 colours against
  `f64`, within 1/255), `a_colour_filter_layer_is_its_group_through_the_matrix`, `the_boxes_have_the_variance_of_the_
  gaussian`, `a_backdrop_blur_under_a_transform_is_the_blur_of_the_box_it_lands_on`, conformance `filter_layers`.
  Fuzzing found two: a blur of a huge deviation overflowed (blurs stop at 1024, no screen shows more), and the layer
  ended a state the caller had begun (`a_filter_layer_keeps_out_of_the_callers_states_and_gives_the_clip_back`)
- [x] affine transforms (with `alloc`; `Capabilities::transforms`): boxes, circles, shapes, paths, strokes and clips are
  outlines mapped through the transform, so their edges are exact at any scale or turn; text, images, gradients,
  shaders and shadows are drawn into a scratch picture and sampled through the inverse, bilinear, an image's or a square
  gradient's edge cut exactly by its mapped box; groups and blur layers cover the device box round theirs; a transform
  that comes back to a whole-pixel move takes the fast ways again. Evidence: `a_turned_box_is_the_turned_polygon`
  (30 degrees and a fraction of a pixel, against the true polygon: no pixel over 4/255),
  `a_scale_by_two_draws_what_twice_the_size_draws`, `text_and_images_are_drawn_through_the_transform`,
  `a_clip_under_a_turn_is_turned_and_moves_compose`, `transforms_compose_in_user_space_and_pictures_turn_with_them`,
  conformance `transforms`, fuzz `sumie_cpu` and `draw` (which found a group's box overflowing after a far move,
  fixed). A backdrop blur under a transform is drawn too (in device pixels, through the turned clip):
  `backdrop_blurs_are_the_cpu_engines_pixels` asks that it reports true
- [ ] text at run time: `skrifa` outlines through our filler into the atlas, sub-pixel positions, colour glyphs and
  hinting from the ported glyph code. Done (feature `text`, on for the desktop through `fusuma`'s `fonts`): Parley lays
  text out (`fusuma-text`, the same engine Vello's adapter uses, so measures, carets, hit tests and selections are
  equal to the pixel), each glyph's outline comes from `skrifa`, hinted up and down as `glifo` hints it (the
  autohinter where the font has none, advances kept), filled by sumie's filler at a sixteenth of a pixel across (Vello
  places glyphs at their exact `x`: a quarter, `glifo`'s atlas, left some cases 66/255 off) with the baseline on a
  whole pixel, and kept by font, glyph, size and place (`cpu/text.rs`). Plain stroked icons are kept as masks too
  (drawn shape by shape before: 2.5 times slower). It is turned on by `Embedded::set_run_time_text` (the desktop's
  window does): the integer renderer is this crate, and new text asks the allocator, which a chip's program must not;
  a hit in the layout cache no longer copies its text (`fusuma-text`). Evidence: `text_oracle::text_is_vellos_text`
  (3 fonts × 5 sizes × 4 lines with kerning, ligatures, Romanian and typographic marks: worst mean 0.60/255),
  `aligned_and_translucent_text_is_vellos`, `text_aligns_measures_and_answers_carets_as_vello` (exact),
  `a_plain_icon_from_its_mask_is_the_icon_drawn_shape_by_shape` (every seventh icon, three sizes; translucent, an
  overlap counts once as a glyph's does), the allocation tests of `fusuma` and the gallery, fuzz `sumie_cpu`. Speed: 20
  lines of 14 px text 47 µs against Vello's 250 to 320. Colour glyphs (COLR v0 and v1, as Noto Color Emoji's COLRv1
  build): the paint worked out on the device's pixels (`cpu/color.rs`: clips by glyph and box, solid, linear, two-point
  radial and sweep gradients with every extend, transforms, the 28 composite modes; the foreground in the text's
  colour, a colour glyph not faded by translucent text, as CSS), kept with its colours; a font goes behind every role
  with `TextEngine::add_fallback` (`Embedded::add_fallback_font`, the desktop's `Options::fallback_fonts`). Evidence:
  `text_oracle::colour_glyphs_are_vellos` (all 201 glyphs of Google's COLRv1 test font, in two colours, one opaque:
  worst mean 0.76/255 against Vello, which draws them into a picture and samples it), `a_character_the_role_has_not_
  is_found_in_a_fallback_font`, `color::tests`. Open: bitmap colour glyphs (CBDT, sbix: Apple's), and the atlas pages
  shared with the GPU engine (S3)
- SIMD spans held to scalar bit for bit; bands across threads

Oracle (`crates/sumie/tests/against_vello.rs`, `vello-oracle` as a dev-dependency): every conformance scene and 500 seeded
random scenes; mean error under 1/255, no pixel off an edge over 8/255. Shadows are compared with
`fill_blurred_rounded_rect`, not with the adapter's stacked boxes. Fuzz target `sumie_cpu`: no panic, no write outside
the target, SIMD equals scalar.

**Gate:** every gallery page in every design within the tolerance of its Vello picture (shadows excepted: there the
picture is better, checked by the smoothness case of [ELEVATION.md](ELEVATION.md)); faster than `vello_cpu` on the
gallery's pages; within 1.5x on `conformance::complex_scene` (one thread, SIMD). Then `auto` chooses `sumie` wherever it
chose `vello_cpu` (desktop without a GPU, the wasm fallback, headless screenshots, `fusuma-test`).
If the 1.5x is not reached: port Vello's `flatten_simd`, `tile`, `strip` as a second filler (`cpu/strips_f32/`,
`alloc`), keep the integer one for chips, measure again. The flip does not wait for this if the gallery is faster.

Where the S2 gate stands (`crates/vello-oracle/tests/gallery_pages.rs`, ignored, run by hand: every gallery page in
both designs and both themes at 1024x600, sumie against Vello on the CPU):

- pictures: all 126 within a mean of 0.27/255, at most 1/255 away from edges: met;
- speed on the gallery: met. The Fusuma design 17.8 ms against 25.1 over 64 pages; Cyberdeck 24.9 against 24.6 over
  62 pages (2026-12-12, a quiet machine; under load both rise alike). Cyberdeck was 62.7, then 45.6 once the frame
  outside the damage was no longer redrawn. What it took: rows whose edges are all upright sent again from the row
  before, the library's sort for many edges, icon masks, the hatch stroked eight lines a path and only where it shows,
  a path clip that skips its mask where the mask is opaque (an AND over the row, worked 16 at a time) and fills the
  whole runs between as one, and the outline and row room of the filler kept by the renderer (made per path, 44 KB
  were zeroed and copied each time);
- `conformance::complex_scene` within 1.5x: not measured since the flip;
- the flip: done, ahead of the gate, at the user's word (S4).

SIMD (2026-12-13): measured, the span routines are worked many pixels at a time by the compiler already (RGBA8
blend 0.6 ns a pixel, RGB565 0.2, a lane-split rewrite no faster); `core::arch` would need `unsafe`, which the
workspace forbids. Only 16-bit lanes are left, bit for bit with scalar only for valid premultiplied colours, on blends
that are a seventh of a frame: not done. Threaded bands need a frame recorded first (a page is 0.3 to 1 ms, a thread
10 to 20 µs to start); they come with S6's chunks.

What is left of S2: bitmap emoji (CBDT, sbix); the filler's per-row work (Cyberdeck's hatch is 20 µs
for eight lines, the rows' cells worked out one by one where Vello fills whole tiles).

### S3. The GPU engine: `sumie` replaces `vello_gpu`

- quad pipeline: boxes, borders, squircles, gradients, **both shadows of a level as two instances**
- sprite pipeline: glyphs, colour glyphs, images, path pictures from the atlas (decision 8)
- layer pipeline: opacity, blend, clip shape, transform, filter
- the persistent target with scissored damage; images and atlas pages kept as textures by id
- a texture from outside by id, and the device and queue lent to the host (decision 6 and "Shaders"): a conformance
  case draws a texture filled by another pipeline and counts no copy and no read-back
- WebGPU in the browser; `present` with no read-back
- [x] `Sumie::auto`: with `gpu`, asynchronously try the adapter, device and pipelines, then fall back to CPU RGBA8;
  log the choice and any fallback reason at INFO. Tests in `crates/sumie/src/auto.rs` require a working GPU on the
  GPU test machine, force no adapter independently of the machine, and reject invalid sizes.

How it is built (`crates/sumie/src/gpu/`, feature `gpu`, not on a chip), in steps each held to the CPU picture:

1. **The frame and the fallback.** `sumie::gpu::Gpu` implements `Renderer` and `Probe` on a `Rgba8Unorm` texture of
   premultiplied pixels, headless (`Gpu::new`) or on a lent device (`Gpu::with_device`); `pixel` reads back. What a
   pipeline does not draw yet is drawn by the CPU engine into a transparent picture the size of what it covers and put
   on as a sprite (source over a transparent picture, then over the target, is the same picture). Clips by a rectangle
   are the scissor; other clips a coverage texture every pipeline multiplies by. Evidence: the conformance suite.
   Done: `crates/sumie/src/gpu/` (`Gpu`, the sprite pipeline, the CPU engine on a target that keeps the box of what it
   wrote; layers and backdrop blur drawn on a copy read back). Evidence: `tests/gpu.rs` (conformance at two sizes,
   `complex_scene` within a mean of 0.11/255 of the CPU engine, largest 3: rounded twice) and the ignored
   `fusuma-platform-desktop/tests/gpu_pages.rs` (every gallery page in both designs and themes, worst mean 0.051/255,
   largest 3). Commands the CPU draws one after another then shared one transparent picture and went on as one
   sprite (source over is associative; a clear by coverage is a blend towards a colour and composes too): every page
   the same picture as the CPU engine's to the bit, 52 ms against the CPU's 18 over the 64 Fusuma pages (from 151, an
   upload and a draw per command). What is left is the upload of the picture and the wait for the GPU; the pipelines
   of steps 2 to 4 are what makes it fast.
2. **Quads.** Boxes, rounded and squircle corners, linear, radial and sweep gradients, borders, both shadows of a level
   (the closed form of a blurred rounded box) as instances of one pipeline, a batch broken only when the pipeline or
   texture changes.
   Done so far: `gpu/quad.wgsl`, boxes, rounded boxes and discs in one colour or a gradient down or across, and rounded
   borders (the ring less the hole), worked out with the CPU engine's own integer coverage, so the two agree to the
   bit (`tests/gpu.rs` `quads_are_the_cpu_engines_pixels`: 60 random quads, translucent, corners past 181 px, a rim
   pixel whose float root rounds up; all mutants of the shader's sums killed). Drawing beside the CPU engine forced
   one fix: a glyph edge the CPU mixed over a transparent picture and the GPU then put over a quad rounded twice, where
   the CPU engine rounds once. The CPU picture now keeps each pixel mixed once over nothing as its colour and its
   coverage, put on as `colour × coverage` and rounded once by the blending (a translucent pixel written twice goes
   up in 16 bits a channel); every gallery page is again the CPU engine's picture (worst mean 0.000/255, largest 2 on
   one pixel of Icons). It costs: the CPU writes are tracked by 32-pixel tiles and go up through one staging buffer,
   and still 83 ms against 52 over the 64 Fusuma pages, because paths (256k tiles a run), boxes under a rounded clip
   (80k) and text (68k) are still drawn by the CPU, whole pixels at 4 bytes. Step 3 sends their coverage instead, one
   byte, mixed by the quad formula. Left of step 2: squircles, the radial, angled and sweep gradients, shadows.
3. **Glyphs and paths as sprites from an atlas** kept between frames by (glyph or path, size, sub-pixel).
   Done so far: paths (filled and stroked) and grey glyphs go up as their coverage, a byte a pixel, mixed by the quad
   pipeline with the CPU engine's formula (glyphs side by side in strips; colour glyphs the CPU engine still draws),
   instances in kept buffers. `tests/gpu.rs` `paths_and_text_as_coverage_are_the_cpu_engines_pixels` holds a
   self-crossing stroke, paths and text over the picture's edges, text over boxes and after a box the CPU engine drew,
   to the bit; mutants killed (the clamps to the picture went: the clip never reaches past it). The gallery stays the
   CPU engine's picture; 80 ms over the 64 Fusuma pages (79 Cyberdeck, from 136). The atlas is not kept between
   frames yet, so every glyph goes up every frame: that, and the wait for the GPU on each page, is what is left.
   Then clips: up to two rounded clips ride on every quad, and clips by a path (up to four deep) are layers of a
   texture array the quad shader multiplies by, masks first and rounded clips after, each rounded as `clip_cover`
   rounds (tests with crossing arcs, nested masks and a mask put where another was while its drawing still waited;
   mutants killed). A mask goes up as a copy between two render passes, in order with what is drawn, not as a submit.
   Masks lie tightly in a page of the atlas sent as the rows used (a stage pads every row to 256 bytes: ten times a
   small icon). Gallery: still the CPU engine's picture to within 1 on a pixel; 53 ms (Fusuma) and 76 (Cyberdeck)
   over 64 pages, against 18 and 25 for the CPU engine, ±5 from run to run.
   A path's coverage is split (`gpu/split.rs`): what it covers wholly goes as plain quads, rectangles merged down
   the rows, its edges in narrow boxes as masks, so a panel is a few thin strips of bytes, not its box. The gate now
   also times twenty frames in a row, the GPU drawing one while the next is made (what a window gets): Fusuma 19 ms
   against the CPU engine's 17, Cyberdeck 39 against 25; one frame waited for, 37 and 53.
   Coverage then left the atlas: the boxes of paths and glyphs lie one after another in a storage buffer, read by
   their byte's place (a thin tall box made every shelf of the atlas tall, and the rows sent were nearly all of it,
   1.2 MB a frame). In a row: Fusuma 18 ms, the CPU engine's 17; Cyberdeck 30 against 25. (A storage buffer in a
   fragment shader is not in WebGL2: the web host takes WebGPU, step 5, or the CPU engine.)
5. Begun: the desktop host shows the GPU engine's texture with no read-back. `PixelFormat::Gpu` (`pixels = "gpu"`,
   `--pixels gpu`, the desktop host's feature `gpu`; a chip has none and steps down to RGBA8) makes the window's own
   wgpu surface and draws with `Gpu::with_device` on its device; each frame is a GPU copy of the picture into the
   surface's texture (`fusuma-platform-desktop/src/shown.rs`), no softbuffer. Since audit A6 (`819dcf9`) a resize
   reuses the device and pipelines, rebuilding size-dependent resources and resetting the picture and drawing state.
   Device loss and uncaptured errors set a typed status and wake the host: desktop falls back to CPU, web replaces its
   canvas and rebinds its pointer handlers. Metal tests simulate device destruction and uncaptured errors; real
   window/browser recovery is not verified. The automatic rule does not pick it yet. Run (`just showcase gpu`, built with the feature) for 13 s
   at 2360x1520 without an error and in 93 MB; the screen was locked, so what it showed was not looked at.

   Paths kept between frames (`gpu/kept.rs`): since A9 (`a029060`), bounded complete coverage is kept in local space
   by path and stroke (hash then exact comparison), translated and cropped at each draw, and its edge bytes uploaded
   on the first draw. At most 16 MB is kept, all dropped past that. Paths whose conservative box exceeds 1,048,576
   pixels, whose placed coordinates are unsafe, or whose outline exceeds the box use an uncached clipped fallback;
   an atlas eviction requires an upload again. Square borders are four GPU bars; dashes go
   through `stroke_path`. Frames in a row: Fusuma 17 ms, the CPU engine's 17; Cyberdeck 20, under the CPU engine's
   25. Pictures unchanged; mutants killed (a test forces every hash equal to hold the comparison).

   Pictures on the GPU: `draw_image`, `draw_image_in` and `fill_image` (every extend) by nearest and bilinear
   sampling, in the quad pipeline (paint 3). The CPU engine's plan (`ImagePlan`: axes, sampling, the columns and rows
   inside the clip) is shared; the picture's pixels and each column's and row's places (bilinear: two pixels and the
   share in 256ths) go in the masks' buffer, and the shader sums as `cpu/sample.rs` does, in integers. Bicubic (later,
   below) went on the GPU too. Bit-exact (`pictures_are_the_cpu_engines_pixels`); frames in a row Fusuma 14–17 ms, Cyberdeck
   19–20. One mutant alive and equivalent (nothing shown either way).

   Radial, angle and sweep gradients on the GPU (paint 4): the CPU engine works out each pixel's step in the
   gradient's table of 256 colours as `gradient_radial` and `gradient_field` do (`gpu_gradient_steps`), and the
   shader looks the colour up; the table and the steps are staged together. Boxes past 16384 px stay on the CPU
   engine (its rings). Bit-exact; mutants killed.

   Shadows, elevations and inner shadows: the CPU engine works out their alphas as always, but its `blend` and
   `span` hand the runs to a sink (`RunSink`) instead of mixing; the GPU puts the runs at one alpha on as quads
   (rows of the same columns and alpha joined) and the others as masks, a colour at a time in the order drawn, with
   the clips on the GPU. Bit-exact (`shadows_are_the_cpu_engines_pixels`); mutants killed. Frames in a row: Fusuma
   12 ms against the CPU engine's 18, Cyberdeck 18 against 26. The CPU engine still draws shaders, colour glyphs and
   what is inside a layer.

   Bicubic pictures on the GPU (paint 3, bit 4 of `paint.w`): each column and row stages its four pixels and Mitchell's
   four weights (`sample::cubic`, 65536ths, signed), eight words, and the shader sums the premultiplied pixels as
   `sample::sample` does. The CPU sums `wx × wy × p` in 64 bits; WGSL has no 64-bit integers, so each row's
   `Σ wx × p` is split at bit 14 and the two parts times `wy` kept as `hi × 2^14 + lo`: the same whole number, the same
   rounding. Kept and lent textures read the same way. Bit-exact (`bicubic_pictures_are_the_cpu_engines_pixels`: hard
   alpha and colour edges where the cubic overshoots, every extend, clipped, in a faded layer; gallery worst 0.000);
   `a_bicubic_picture_is_drawn_on_the_gpu` holds a kept one to its columns and rows sent (under 5 KB against 21 600
   bytes of pixels); `a_bicubic_picture_past_the_room_is_drawn_by_the_cpu` holds the room check. Mutants killed; the
   shader's alpha-0 return was dead (a pixel of no alpha is not drawn) and is gone.

   Shapes in a gradient on the GPU (`shape_gradient`): a squircle, corners of their own, a pill or a circle filled or
   stroked in a gradient is rasterized by the CPU engine as runs (`gpu_shape_cover`, the outline and rule
   `fill_shape` and `stroke_shape` use), cut into wholly covered quads and edge masks (`cut_runs`), and each piece
   painted with the gradient: down and across from a ramp in the atlas, radial, at an angle and sweep from a table of
   256 colours and each pixel's step, staged together with the edges (`gradient_paint`, shared with `fill_gradient`).
   A mask's start and width moved to `inner`, so a mask quad takes any paint. Bit-exact
   (`gradient_shapes_are_the_cpu_engines_pixels`: every direction, stops, see-through ends, moved, past the edges, in a
   rounded clip, a path clip and a faded layer, five path clips, a gradient past 2^14 whose steps wrap as the CPU
   engine's do); a filled and stroked squircle sends 17 KB against 185 KB
   (`a_gradient_squircle_is_drawn_on_the_gpu`, and nothing for a ring clipped inside its hole);
   `gradient_shapes_past_the_room_spill_nothing` holds the room. Drawn by the CPU engine as a sprite, a translucent
   gradient was a level off where it rounded twice. The old 2^14 limit on tables was dead: the steps are the CPU
   engine's, rings and all.

   Colour glyphs on the GPU (paint 5): the CPU engine works a COLR glyph out as before (its cache, a serial), and the
   GPU engine keeps it in the atlas a word a pixel, `0xAARRGGBB` with the coverage as the alpha and the opaque colour
   the CPU engine mixes with (`text_mask`), so the shader's source is exactly the pixel the CPU engine blends. Bit-exact
   (`colour_glyphs_are_the_cpu_engines_pixels`: every glyph of Google's COLRv1 test font, opaque and translucent text,
   among grey glyphs, cut by the edges, in a rounded clip, a path clip and a faded layer, two frames); drawn again, a
   quad each (`colour_glyphs_drawn_again_send_nothing_more`, also clipped away to the side and above);
   `colour_glyphs_too_large_to_keep_leave_the_kept_ones` holds the quarter-of-the-atlas rule.

   The damage path timed (`gpu_pages::a_small_change_is_drawn_as_the_cpu_and_timed`, M-series Mac, Metal): a click on
   the Buttons page redraws its button and count, 9 789 pixels (Fusuma) and 9 997 (Cyberdeck), the same picture as
   the CPU engine. The GPU engine takes 0.39 to 0.45 ms waited for, of which 0.17 to 0.20 on the CPU's side (the
   commands made and `Queue::write_buffer`), sending 6 KB (Fusuma) and 26 KB (Cyberdeck, whose hatch the CPU engine
   still draws); one pixel drawn and waited for is 0.19 to 0.24 ms, the floor of a submission. The CPU engine takes
   0.11 to 0.16 ms. So a small change costs the GPU engine its submission, not its uploads: 26 KB through
   `write_buffer` is far under the floor, and a window that does not wait for the GPU (it presents) pays only the
   CPU's side. A staging belt would not pay; drawing a small damage on the CPU and putting it on as a sprite would
   save under 0.3 ms a frame, not worth a second path. Whole pages on the same day: Fusuma 16.4 ms in a row against
   the CPU engine's 16.5, Cyberdeck 19.8 against 23.9 (the machine slower than on the day of the 11.7 above; the
   commit before the gradient shapes measures the same).

   Glyphs and paths kept on the GPU (`gpu/atlas.rs`): an 8 MB region after the frame's own in the masks' buffer.
   A glyph mask kept by the CPU engine's cache has a serial; its whole mask goes in the atlas once and each glyph
   reads it with its own row stride, so text is no longer copied up each frame. A path drawn again puts its edge
   bytes there too (with the atlas's generation). The atlas is emptied all at once, only between draws and with
   what waits drawn first, when less than an eighth is free. Bit-exact, also through an atlas made small so it
   empties many times (`glyphs_kept_on_the_gpu_through_a_full_atlas_are_the_cpu_engines_pixels`); mutants killed.
   Frames in a row: Fusuma 11 ms against the CPU engine's 18, Cyberdeck 16 against 26.

   The automatic choice: a desktop built with `gpu` draws with the GPU engine unless a setting says otherwise, and
   with RGBA8 when no adapter opens (logged); the shared rule in `fusuma-platform` is unchanged, since a board may say
   it has a GPU without the engine. Desktop and browser hosts keep their own surface setup and fallback. The
   window was looked at this time (2360x1520, the Fusuma home page): the same picture as the CPU engine's.

   Squircles and shapes with corners of their own, filled or stroked in one colour, go through the same sink as
   shadows: the CPU engine's coverage, mixed on the GPU. Bit-exact (`shapes_are_the_cpu_engines_pixels`); mutants
   killed (a line that made the sink's colours opaque was removed: a packed pixel is opaque already).

   Faded layers (`push_layer` with an alpha, and `push_layer_blend` in the normal mode) are the first of the layer
   pipeline: the picture under the group is copied aside on the GPU when it opens, the group is drawn in place with
   the quad pipeline as anything else, and when it ends one pass (`gpu/fade.rs`, `fade.wgsl`) mixes each pixel of its
   area back as `Embedded::pop_layer` does, rounding and all. Nothing is read back. The CPU engine opens a layer that
   keeps nothing (`gpu_push_layer`), so its clips and depth stay right. A layer opened while the CPU engine draws on
   a copy (a blend mode, a filter) stays there. A frame of eight faded layers of twenty boxes each: 2.0 ms, against
   8.7 ms through the copy. Bit-exact (`layers_are_the_cpu_engines_pixels`, nested, moved, scaled, clipped, with
   blend modes, filters and a blur inside and around; `layers_of_no_area_end_with_the_picture_on_the_gpu`). Mutants
   killed but one, equivalent: a faded layer at alpha 255 mixed anyway gives the same picture, so it is skipped.

   Layers in a blend mode (multiply, screen, overlay, darken, lighten) are mixed back by the same pass: a pixel the
   group left as it was stays, another is the mode's mix channel by channel, faded, put over what the group drew, as
   `mix_back` does. Bit-exact over grounds that give many pairs, a grey-128 strip where overlay turns and a hole made
   see-through by a compose layer (`blend_layers_are_the_cpu_engines_pixels`); every mutant killed (a clamp to 255
   no mode reaches was removed).

   Groups drawn alone are put back by the same pass too: compose layers (every Porter-Duff operator), mask layers
   and the colour filters (brightness, contrast, grayscale, hue, invert, saturate, sepia; opacity is a faded layer).
   When one opens, its area is copied aside and cleared on the GPU and the CPU engine's clip set to it
   (`gpu_push_alone`), so the group is drawn on nothing as `push_alone` draws it; when it ends, the pass puts it
   together with what was kept by the operator, the mask or the matrix (`filter::gpu_matrix`, whose every amount fits
   in `i32`, tested). Bit-exact (`groups_drawn_alone_are_the_cpu_engines_pixels`: every operator and filter, extreme
   amounts, masks moved, turned, at the edge, of no area, nested in each other and in faded layers, over a
   see-through hole); mutants killed (a source-over case no layer reaches, a clamp that was the picture's own, and a
   zero-alpha branch a division by zero already gave were removed).

   Blur layers and drop shadows follow. The group is drawn alone on an area as wide as the filter reaches; when it
   ends, `blur.wgsl` makes the CPU engine's box passes (`filter::gpu_boxes`, from the same `Boxes::of`), along the rows
   then down the columns, each pixel the rounded mean of its window with the ends repeated, between two spare
   textures. A shadow first moves the group's alpha and tints it, then blurs that, and the fade pass puts the group
   over it over what was kept. Bit-exact (`blurs_and_drop_shadows_are_the_cpu_engines_pixels`: blurs of 1 to 40, so
   more passes than four, shadows moved every way and from the picture's edges, nested, turned, clipped, over a
   see-through hole; a full opaque layer first leaves the spare textures holding something past each box, so a read
   outside it shows). Mutants killed; the bounds of the shadow's move are one unsigned comparison, and a zero-sigma
   branch, a clamp `Boxes` already keeps and a clear-alpha branch were removed. Four shadows and four blurs of
   200 px boxes: 6.1 ms a frame, against 20.8 through the copy.

   `blur_backdrop` (frosted glass) closes the layer pipeline: the area inside the rounded clip is kept and cleared, an
   opaque white box drawn through every clip leaves their coverage in its alpha, and the kept picture, blurred by the
   same passes as the CPU engine's (`blur_passes`), is put over itself by that coverage. Bit-exact
   (`backdrop_blurs_are_the_cpu_engines_pixels`: radii of one pass and many, rounded and square, moved, at the edge,
   in a clip by a path, a faded layer and a mask layer, over a see-through hole). A mask layer under a transform or of
   the wrong size, which the CPU engine turns into a plain layer or a clip by the mask, now keeps nothing on the GPU
   either. So no layer reads the picture back any more; the copy is left only for a backdrop blur the GPU cannot clip
   (under a turn, or inside more clips by a path than `MASK_LAYERS`), and the code that kept layers on the copy was
   removed. Mutants killed but one, equivalent (a check that skips a pass over a box of no size).

   Then the copy went too (2026-12-16). The white box a backdrop blur draws for its coverage covers the clip's box in
   device pixels, so it is drawn with the transform dropped (the clips are device pixels already, a turned one a
   mask), and inside more clips by a path than the quads take the CPU engine draws it and it goes on as a sprite: the
   same coverage either way, and the same pass blurs. `Gpu::read_backs` counts the read-backs;
   `backdrop_blurs_are_the_cpu_engines_pixels` draws its turned and six-path backdrops with none, and to the bit
   (Metal and lavapipe). The copy's code (`mirror`, `unmirror`, `upload`, `Tracked::take`, the fine values switched
   off) was removed, and a browser draws these blurs instead of reporting false. Mutants killed but one, equivalent
   (the check that skips the passes for a backdrop clipped to nothing); `rows_outside_the_picture_blend_nothing`
   holds the row guard the fine values kept.

   Pictures with an id (`Image::keep`) are kept in the atlas from frame to frame: their pixels go up once, and each
   draw stages only its columns and rows. A picture larger than a quarter of the atlas is not kept (a few large ones
   would empty it each frame); the same id at another size is another picture; an atlas emptied between draws forgets
   them with the glyphs. fusuma-ui names its static pictures by where their bytes are (the top bit set, so they never
   meet an app's ids). Bit-exact over three frames with ids that move and large pictures that empty the atlas
   (`kept_pictures_are_the_cpu_engines_pixels`, `kept_pictures_are_placed_again_by_size_and_after_the_atlas_empties`);
   mutants killed. Twelve 256 px pictures a frame: 1.19 ms kept against 1.54 uploaded, the read-back included.

   **WebGPU.** `Gpu::request` asks for an adapter and a device and waits on them, so the browser can use it (`Gpu::new`
   is that, blocked on, on a computer). `fusuma-platform-web` with the feature `gpu` (`nu scripts/web.nu build --gpu`)
   draws with the GPU engine on the browser's WebGPU and copies the picture into the canvas's texture on the GPU, so
   nothing is read back. It asks for the adapter before it touches the canvas. Without WebGPU, or with
   `?renderer=cpu`, it draws on the CPU as before. A browser cannot wait for a read-back: `read` is empty there, and a
   backdrop blur is drawn as on the desktop, since none reads back any more (below). In Chrome on Metal,
   the home page, Typography, Effects and Elevation pages are pixel-identical between `?renderer=cpu` and WebGPU
   (`magick compare` AE 0). Scrolling the home page takes 0.68 ms a frame on WebGPU against 1.11 on the CPU. The wasm
   grows from 5.9 to 6.6 MB, so the feature is off by default; CI builds both.

   Checked again, and kept checkable (2026-12-16): `nu scripts/web_shots.nu --gpu` builds with the GPU engine and
   shoots every screenshot page on headless Chromium's WebGPU (`--enable-unsafe-webgpu`, Brave on Metal here) against
   the references sumie draws natively: all 19 pictures 0 pixels apart. The Effects page, not in that list because of
   its animated shader tile, is 0 apart between `?renderer=cpu` and WebGPU with that one tile (120 x 64, its time)
   masked. CI's Linux runner has no WebGPU, so the leg is run by hand; the CPU leg runs nightly.

   **Textures from outside.** `Gpu::set_texture(id, &texture)` lends the engine a texture the app fills on the
   engine's device (video, a camera, a 3D view, another pipeline's picture): a picture drawn with that id
   (`Image::keep(id)`, the texture's size) is read from the texture on the GPU, every way a picture is drawn (at its
   size, scaled nearest and bilinear, `fill_image` padded, repeated and mirrored, moved, clipped by rounded boxes and
   paths, in layers), so the trait needs nothing new. The quad shader's picture paint reads binding 6 when the paint
   says so; each lent texture has its own bind group, the engine's with the texture at 6. Plain 2D `Rgba8Unorm` or
   `Bgra8Unorm` textures that can be bound, of one sample and layer; others are refused. What waits is drawn before
   a texture is lent again or let go. The picture's own pixels are what the CPU engine draws where the GPU cannot.
   `Gpu::sent` counts the bytes sent to the GPU: a 40 px picture drawn at 32 px sends 640 bytes from a texture
   against 7040 without. Tests: every way of drawing against the CPU engine with the pixels (bit-exact), a texture
   redrawn between draws, lent again and let go while draws wait, a picture of another size, every refused kind.
   Mutants killed but three equivalent ones: the engine's bind group set back after a lent one (they differ only at
   binding 6, which no other draw reads, so the line went), nearest sampling through the bilinear sum (its share is
   0), and the rounding of the 8-bit read (whole already on Metal; kept as the atlas's reads are).
4. **Layers** as textures: opacity, blend and compose modes, masks, filters, blur on the GPU.
5. **The hosts**: the desktop presents the texture with no read-back; `PixelFormat` gains `Gpu`, chosen when there is
   an adapter; WebGPU.

**Gate:** conformance on a real GPU and on `lavapipe` in CI; every gallery page equals the CPU picture within the
tolerance; frame time under Vello GPU on every gallery page, the charts included.

**Where the gate stands (2026-12-14).** CI's job `GPU engine (lavapipe)` (`nu scripts/ci/gpu.nu`, on both hosts)
installs Mesa's lavapipe and runs the GPU engine's tests (the shared conformance suite, every scene against the CPU
engine, bit-exact) and every gallery page against the CPU picture; `SUMIE_GPU_REQUIRED` turns a missing adapter from a
skip into a failure there. Every gallery page equals the CPU picture (worst mean 0.000, largest 1, on Metal). Vello on
the GPU is back as `vello-oracle`'s feature `gpu` (the removed `fusuma-render-vello`, without its WGSL hook), and
`vello-oracle/tests/gpu_pages.rs` times both engines on every page, in both designs and themes, at 1024 by 600 on
an M-series Mac, neither reading back (Vello's picture copied into a texture as a window's), and checks both drew the
page (mean apart at most 0.27 of 255). Summed over the pages of a design, frames in a row: fusuma 13–15 ms against
Vello's 32, cyberdeck 20–22 ms against 32; one frame waited for: 28–32 ms against 43–47 and 37–40 against 45–47. A
page is 0.2–0.5 ms in a row for sumie and 0.4–1.0 for Vello; the pages where sumie comes out slower change from run
to run (one Charts page at 0.68 against 0.55 once), within the noise of frames this short, so no page needs the strip
pipeline of S6 now. Not run yet: CI on lavapipe itself (the first push runs it).

Windows CI has an adapter (WARP, through Direct3D 12 and its FXC compiler), so the GPU tests ran there and failed:
FXC gave up on the colour matrix of `fade.wgsl` (signed divisions in a loop writing a vector by index). It is now
unsigned and without the loop, the same pixels. The engine is made inside an error scope: a device that will not make
its pipelines is `GpuError::Shaders`, so a host draws on the CPU instead of failing at the first draw.

Why WARP's and lavapipe's pictures are 1-4 off, measured (`tests/gpu_probe.rs`, the `GPU probe` workflow; run on
lavapipe locally with `brew install mesa vulkan-loader`, wgpu's `vulkan-portability` feature, `VK_DRIVER_FILES` set to
Mesa's `lvp_icd.*.json` and `WGPU_BACKEND=vulkan`, which `Gpu::new` now reads). Turning a float colour into 8 bits is
exact on Metal, lavapipe and WARP, and so is a product over 65025. The fixed blend of a premultiplied colour over the
target is exact on Metal for every alpha and level, whole-level source or not. On WARP 24 of 65 536 whole-level pairs
come out a level low (a tie of 128/255 rounded down). On lavapipe whole-level sources are exact, but a source that is
no whole level (`colour × alpha / 65025`, what every quad sends) is turned into 8 bits before it blends: a level off,
either way, on about half of those pixels. Layers stack those levels, and a colour filter amplifies them: the one 34
at a pixel of CI's first lavapipe run is `Saturate(65535)` over a pixel a level off (its neighbours are exact). No
engine bug (the first reading, out-of-bounds or uninitialised reads, was wrong: it reproduces on no scene without
a see-through quad). `Gpu::blends_exactly` draws that probe once. The tests hold a device with the exact blend to the
bit, and any other to a mean difference under half a level (`MEAN_OFF_DEVICE`; the largest says nothing, filters
amplify it; the worst scene is 0.25), which a wrong shader exceeds by far. Doing the blend in the shader instead (reading the target,
as the layers do) would make WARP exact too, at the cost of a copy of what is under every draw; not done, nothing
ships on WARP. If a page with large paths that
change each frame is slower: build the strip pipeline of S6 now, before the flip. Then `auto` chooses `sumie`
everywhere.

### S4. Vello removed

Done ahead of S3 (2026-12-12), at the user's word "we move fully to sumie, even if it is slower": the three Vello
crates are gone from Fusuma; their code lives on only as `crates/vello-oracle` (never published, used by sumie's tests:
`against_vello`, `text_oracle`, and the ignored `gallery_pages`). `Backend` is `Integer` and `Sumie`; the automatic rule
picks sumie on a computer, a phone and the web, the integer renderer on a chip. The desktop, web, mobile and embedded
hosts draw with sumie (`sumie::new`, `sumie::rgba8`, `sumie::png`); `wgpu` and `vello_gpu` are gone (there is no GPU
drawing until S3). What it took in sumie: a path's edges, a row's live edges and its cells in place up to 1024 (160 on a
chip) before the heap; clips by a path in one arena; the room of a transformed drawing kept; 64 nested saves with
`alloc`; a faded group that drew nothing no longer changes what is under it (a bug the switch found). The allocation
tests of `fusuma` and the gallery pass on sumie. Open from this section: the last release of the 0.2.0 Vello crates
on crates.io. Then `fusuma-render-integer` went too (one renderer, one name): `Backend` is `PixelFormat::{Rgb565,
Rgba8}`, and a chip with a heap may use sumie's heap room and run-time text.


`fusuma-render-vello`, `fusuma-render-vello-cpu`, `fusuma-render-vello-common` deleted; `Backend::VelloCpu` and
`VelloGpu` removed with their settings, `just` recipes and docs; `vello_cpu` stays only as a dev-dependency of the
oracle; `fusuma-render-integer` removed once its users name `sumie`. `cargo deny`, the wasm size and the README's
renderer table redone. The partial 0.2.0 Vello crates on crates.io get a last release that says where to go.

**Gate:** `rg -i vello` finds only the oracle, the NOTICE and history; every example, the web showcase and the ESP
builds run.

### S5. Effects

Kawase backdrop with the full `BackdropFx` and `by_host`; `Paint::Shader`, `Filter::Shader`, the screen shader; borders
with a turning angle; glow; kept layers with transforms. Gallery section "Compositor" with one page an effect; a
showcase that looks like a Hyprland desktop (frosted panels over a shader, turning borders, pop-in panels).

The GPU side of a `Shader` is a WGSL **module and an entry point**, and the module is compiled once: pixshade's
`kernels.wgsl` is one 11 MB module with 268 entry points (checked), so one source per shader would compile it 268 times.
Pipelines are keyed by module and entry point and built on first use; the CPU side stays the Rust function
(`fusuma_render::shader::Shader`, `shade` and `shade_row`).

Done for the GPU engine (2026-12-16): `Shader::wgsl` gives a `Wgsl { module, function }`, a function
`fn(x: u32, y: u32, cx: ShaderCx) -> vec4<u32>` returning the straight colour in 0..255 (more is 255), `ShaderCx`
declared for it. `gpu/shade.rs` wraps it in a compute pass (a pixel a thread, 8 x 8 groups) writing a word a pixel
into a buffer; the jobs of a frame run in its submission before its draws, and a quad (paint 6 in `quad.wgsl`) reads
the colours and mixes them in through the corners, the clips and the layers as any quad. The buffer holds the picture
or a million colours, whichever is less; a larger shader is drawn in bands of rows, and when the jobs waiting fill it
what waits is drawn first. WGSL that does not compile is kept as failed and the CPU engine draws the Rust (on the
desktop; a browser cannot wait for the error). A shader without WGSL, or under a turn, goes through the CPU engine as
before. Tests: `shaders_with_wgsl_are_the_cpu_engines_pixels` (corners, half off the picture, a rounded clip, a path
clip and a faded layer, a turn, broken WGSL, colours past 255: to the bit on Metal and lavapipe),
`a_shader_with_wgsl_sends_no_pixels` (a 300 x 200 shader sends under 1 KB; without WGSL, its pixels),
`shaders_larger_than_their_buffer_are_drawn_in_bands`. Mutants killed, all 15. A shader is the same picture only when
its WGSL computes what its Rust does: integer arithmetic is exact, floating point as far as the two agree.

Kernels (2026-12-16): `Shader::kernel(&ShaderCx)` gives a `Kernel { module, entry, params }` for pixshade's shape
(params at binding 0, colours at 2, a whole box a dispatch, floats 0..1). The module is compiled once however many
entry points are drawn from it (`Gpu::kernel_modules`), each entry's pipeline on first use; params are written once per
draw (128 bytes) and the colours stay on the GPU: a pass of ours rounds the rows a quad shows into words as the Rust
side rounds (`clamp * 255 + 0.5`). A kernel box larger than a storage binding goes to the CPU engine. Tests:
`kernels_are_the_cpu_engines_pixels_and_their_module_is_compiled_once`, `kernels_send_no_pixels_and_are_drawn_in_bands`,
`kernels_frame_after_frame_send_the_same`, `kernels_past_a_binding_are_drawn_by_the_cpu_engine_or_one_at_a_time`; the
mutants are killed except the room check of two kernels in one run, which needs a device whose binding is smaller than
two boxes (this Metal's is not).

Tried with pixshade's real kernels (a throwaway test, 145 generators, 160 x 120): 142 within a level of the Rust, each
draw 128 bytes. Fusuma does not depend on pixshade and has no adapter for it (2026-12-16): an app that wants both
writes the glue, `Shader::kernel` being its door. Open: `TextShader` to WGSL.

**Gate:** each effect has a conformance case on CPU and GPU; a kept layer that only moves redraws nothing inside it
(counted, not timed).

### S6. Retained chunks and GPU strips

**Partial:** GPU instance-buffer snapshots avoid re-uploading byte-identical sprite/quad batches while still drawing them; the capped payload, invalidation, paired repeated/dynamic traces and remaining design are in [ENGINE-COMPARISON](ENGINE-COMPARISON.md). This is not node retention, partial writes or damage tracking.

Chunks by node with generations; instance buffers written in part; the strip pipeline for large or changing paths
(charts, an SVG), if S3 did not need it already. Measured in instructions (`iai-callgrind`) for "one label changed".
WebGL 2 is its own item after this.

S5 can be worked on beside S3 by a second agent once the quad pipeline is in.

### D5 / W9 — premultiplied transform rounding pin (partial)

The `KNOWN` pin is not yet a general rounding fix. Independent integer calculation now checks the existing, deliberately staged 8-bit behavior: opaque red 200 shifted 1/16 pixel right has bilinear premultiplied `(red, alpha)` **(188, 239)** and **(13, 16)**; nearest conversion to straight gives red **201** and **207**. Source-over opaque `(20, 40, 60)` gives **(190, 3, 4)** and **(32, 37, 56)**. This differs from a single final rounding of the unquantized continuous calculation, which gives red **189** and **31**. Over black the existing result **188** and **13** agrees with that continuous reference; the intermediate 201 is not by itself evidence that the final black pixel is too bright. Separately, a translucent premultiplied destination `(10,20,30,128)` yields raw RGBA **(189,1,2,247)** and **(22,19,28,136)**. A 2D 1/16 shift pins all four weighted samples. An independently half-covered diagonal triangle clip scales the two sampled alphas to 120 and 8 and gives RGB (105,21,32) and (26,39,58). These answers follow explicitly rounded RGBA8 scratch sampling, straight conversion, then the existing target's source-over; retaining those steps is a compatibility choice, not a claim that they equal unquantized compositing. No production pixel arithmetic changed and the `KNOWN` remains visible pending a broader policy decision.

New exact CPU tests cover all pixels, both opaque and translucent destinations, vertical/horizontal one-pixel repaint strips, plus bitmap and runtime text. Public transformed-image and text tests compare full and strip-repainted CPU/GPU pictures, and rebuild a genuinely changed image only within a two-column damage rectangle. They pin the independent full CPU reference and compare each GPU's full versus partial picture to the bit; CPU/GPU uses the existing exact-blend-device rule, with no tolerance change. On required Apple Metal all three focused parity tests passed, including the half-covered path clip. The two nearest-rounding stages, clip intersection and clip-coverage multiplication were separately mutated by hand and each focused regression failed. The fixture samples tiny translations and a single rectangular damage pattern, not arbitrary transforms, other shaped clips, all translucent inputs, all devices, or the overlapping-icon issue. `ENG-09` and both `KNOWN` comments remain open; stroke overlap has not been changed or claimed fixed.

### D5 / W9 — translucent icon overlap investigation (partial; not fixed)

**Semantics and independent reference.** `data/svg.txt` has `plus` as two distinct paths, `M5 12h14` and `M12 5v14`, each stroked 2 grid units; the regression checks both generated command streams. Per-path translucent SVG paint is therefore two separate source-over operations where they cross (an SVG *group opacity* applied afterward is a different contract). `Font::Icons`, however, asks to draw one icon **glyph**, not two independently translucent semantic layers. The Lucide font oracle renders that glyph once. For fully covered half-transparent white over black, integer source-over is **128 once** or **round(128 + 128×127/255) = 192 twice**; on opaque `(20,40,60)`, once is `(138,148,158)` and twice `(197,202,207)`. With premultiplied transparent black, once is raw `(128,128,128,128)` and twice `(192,192,192,192)`. Tests also pin a translucent premultiplied destination. No tolerance was added.

At size 24, Sumie's retained runtime icon mask and Vello CPU's **font glyph** both give 128 at the fully covered arm/intersection; the no-runtime-text per-shape fallback gives 192 at the intersection. The oracle's two independently painted stroked-path control gives **191** there, not the independently rounded 192; this is a one-level oracle rendering difference, not evidence that the icon glyph should be painted twice. On the 32×32 black fixture the red-channel whole-frame differences versus the font oracle were: retained mask mean **0.1201**, max **6**, 44 differing pixels; per-shape mean **0.3701**, max **64**, 48 differing pixels. Edge differences include font/shape rasterization and are not an isolated overlap metric. No production pixel or visual delta was introduced. The oracle arm was intentionally sampled at `(9,14)` where it is fully covered; its `(9,13)` edge is 124, not 128.

The runtime mask is selected only at sizes **≤512** and for plain icons (or filled icons with no closed part); at 513 the per-shape fallback returns even with runtime text enabled. Required Metal CPU/GPU regressions pin **128 at 512, 192 at 513**, with the Vello font oracle at 128 for both. They verify the CPU's direct and retained modes on opaque and translucent targets, complete versus vertical/horizontal one-pixel clip strips, rounded clipping, changed opaque-to-translucent partial damage, GPU retained atlas hits and repeat pixels, and a half-covered triangular path clip (reference 64). CPU/GPU uses the existing device-blend rule; each engine's whole/partial pictures are bit-exact. No hardware besides Metal was measured.

**Scope boundary:** A glyph-wide coverage mechanism is justified, but simply reusing the current allocated mask everywhere would violate the chip's no-allocation contract and the existing 512px bound, while changing only the text-enabled branch leaves the no-runtime-text and oversized cases wrong. A safe fix must specify partial-coverage union (the current cached mask combines coverage with source-over, which is not generally exact geometric union), bounded-memory rasterization and its cost, complex-path overflow/partial-error behavior, and filled icons' ordered solids/details/knockout colors before changing pixels. It must compare all affected outputs against the font oracle and preserve clipping, damage, resource bounds and non-blending targets. The old `KNOWN` remains. `regression_icon_glyph_should_composite_once_without_runtime_text` is explicitly ignored in normal runs: running it with `--ignored` fails **192 versus 128** on current HEAD. Two targeted source mutations (dropping a shape and changing the 512 boundary) were caught by the new checks. ENG-09 remains open; this evidence does not settle every icon, edge or transform.

**W9 size-513 partial-coverage characterization (known discrepancy; not a fix).** A fixed 4×4 RGBA frame draws Plus at `(-235,-235)` with size 513; at crop pixel `(0,0)` both stroke edges are at 1/8 pixel, so each covers 7/8 and their **geometric union is 63/64**, independently rounded to coverage **251**. Applying opacity 128 with the existing CPU mask stage would scale that coverage to **125** over opaque black; this is a staged integer reference for the once-composited geometric union, not the current fallback result or a decision on final-only rounding. The current two-paint fallback instead yields **174** there, 183 along the top/left remainder, and 192 elsewhere in the crop. Both one-pixel row and column clip replays reproduce the entire current crop exactly. These characterization assertions pass with `--no-default-features --features icons`, and with `text,icons` for runtime text both disabled and enabled; the 513 cutoff selects the fallback in either case. An initial assertion of the 125 desired value failed **174 versus 125**; the passing regression explicitly pins the observed behavior *and its difference* from the independent reference, rather than counting a known failure as passing. The original ignored W9 regression remains open.

A separate test constructs the same two strokes as one compound outline in the 1/16-pixel icon units and rasterizes them with `NonZero`. Each separate bar has coverage **223** at `(0,0)`, but the compound rasterizer actually reports **255**, not the union reference 251. Whole and one-pixel row/column clips agree. This confirms, rather than only predicts, that concatenating the outlines and clamping their accumulated winding is not an exact coverage union. The tests do not alter production behavior, and do not establish correctness for other glyphs, transforms, targets, clip masks or devices. A targeted mutation expanding runtime-mask eligibility from 512 to 513 made the characterization fail, producing the 125 reference at that pixel instead of the current 174; it was discarded, not shipped.

## Tests that must exist

- Conformance on every target and tier; the tier table above as a test of `Capabilities`.
- The Vello oracle and its tolerance (set once in S2; a failing test is fixed in the engine, the number stays).
- A frame drawn by damage equals a frame drawn whole (CPU exact; GPU within tolerance).
- SIMD equals scalar, bit for bit.
- No allocation on the chip tier (the existing zero-allocation harness); stack and code size budgets for `thumbv6m`.
- Fuzz: `sumie_cpu`, `sumie_cmds` (any command list is safe), with the existing `draw` target moved over.

## Risks

- **Two rasterisers never agree to the bit.** Hence one tolerance, fixed.
- **GPU drivers**: old Android GLES, browsers without WebGPU, Vulkan on Linux phones. The CPU path is the safety net;
  real devices are a manual pass each release.
- **Text looks wrong before a test fails** (hinting, gamma). Compare by eye with the Vello picture at 1x, 2x and on a
  watch before S2's gate.
- **Ported code ages.** Each ported file names the Vello commit it came from (`d4149319` today), so a later diff is
  possible.
