# A rendering engine of our own: plan (2026-12-11)

> **Superseded by [SUMI.md](SUMI.md).** This is the first draft, kept until deleted. Do not follow it.

Working name: **sumi** (ink). Check crates.io before it is used.

## Decisions (2026-12-11)

These were settled after the first draft. Where a later section says otherwise, this section holds.

1. **One crate, `sumi`.** The integer renderer is its base, not a feature and not a sibling crate.
2. **It picks for itself.** What is compiled follows the target; what runs is probed at start (`Sumi::auto`), and the
   choice is logged with its reason. Features are overrides, not the normal way in.
3. **One path filler, in fixed point, with SIMD** (the integer filler grown), same bits on every machine. The gate of
   phase 2 decides whether it is enough; only if it fails does a second, Vello-derived `f32` filler come in.
4. **Vello's good parts are taken as code, with the notice kept** (MIT or Apache-2.0), where ours has nothing or less:
   the blend and compose modes, the layer filters, the closed form of a blurred rounded box, image sampling and extend
   modes, glyph handling (COLR, hinting, the cache), and the strip layout for the GPU. Its feature set is the floor.
5. **Nothing in it knows a platform.** No `winit`, no Wayland, no OS crate. It draws into a `wgpu` texture or a pixel
   buffer the host hands it. "Hyprland-like" names a look, not a target.
6. **Kept open for a compositor**: a texture from outside is an image with no copy (dmabuf, video, another surface),
   and damage is per output. Neither is built now; neither may be designed out.
7. **Motion is not the engine's.** `fusuma-anim` has the drivers (springs, decay, bounce, curves, keyframes). The
   engine owes it three things: affine transforms, layers kept as textures so a move costs only compositing, and paint
   values (angle, cast, uniforms) that change without recording again. A motion plan is its own file, to write.

### What is compiled, and what a user writes

```toml
[features]
default = ["gpu", "simd", "threads", "text", "shaders"]
alloc   = []                       # on by itself on every target with an OS; a chip with a heap asks for it
gpu     = ["dep:wgpu"]
simd    = []
threads = []
text    = ["dep:skrifa"]
shaders = []

[target.'cfg(not(any(target_os = "none", target_os = "espidf")))'.dependencies]
wgpu   = { version = "30", optional = true }
skrifa = { version = "..", optional = true }
```

Every module that needs an OS is behind `cfg(all(feature = "..", not(any(target_os = "none", target_os = "espidf"))))`,
so a default feature does nothing on a chip. The result:

| Who | Writes | Gets |
|---|---|---|
| Desktop, phone, web | `sumi = "1"` | GPU with the CPU behind it, chosen at start |
| Microcontroller, no heap | `sumi = "1"` | the integer core, nothing else compiled or downloaded |
| Chip with a heap (PSRAM) | `features = ["alloc"]` | layers, recording, small blur |
| A small web build, a server | `default-features = false, features = ["simd", "text"]` | no `wgpu` |

Rules: features only add; no feature changes what a command means, only how well it is drawn; `#[cfg]` stands on
modules, not inside functions; CI builds `thumbv6m` (none), `riscv32imc` (`alloc`), `wasm32`, and desktop with
`cargo hack --each-feature`.

## The aim

One crate that draws Fusuma on a CPU and on a GPU, from a microcontroller to a desktop, a phone and the web, with:

- **elevation done properly** (two soft shadows, any rounded shape, no bands);
- **effects as on Hyprland**: blur of what is behind a surface, rounded and squircle corners, gradient borders that turn,
  glow, group opacity, dimming, a shader over the whole screen, motion on everything;
- **shaders written once in Rust** (pixshade) that run on the CPU and on the GPU;
- **geometry**: paths, strokes, dashes, clips by any shape, masks, affine transforms;
- **speed like Vello's or better on a user interface**.

## An honest start

Vello's sparse-strip renderers are about 52 000 lines (`~/Projects/vello`: `vello_common` 17 000, `vello_cpu` 14 000,
`vello_gpu` 21 000 with shaders), written by a funded team over years. We will not beat it at what it is built for: any
vector picture, at any complexity, with SIMD on every target.

We can beat it **for a user interface**, for four reasons:

1. **A UI is boxes, glyphs and images.** Vello turns a rounded rectangle into a path, flattens it, makes strips on the
   CPU and uploads them. A renderer made for UI draws it as one instanced quad with a signed-distance function in the
   fragment shader (as GPUI, Iced's quad pipeline and Hyprland do). For a page of 1 000 boxes this is the whole
   difference.
2. **We know what changed.** Fusuma has damage out of the diff. Vello has no notion of a frame before this one: the
   adapter records the scene again each frame, and on the GPU draws all of it (ROADMAP, "Renderers: what to make
   better").
3. **We already have a second renderer.** `fusuma-render-integer` (7 400 lines) fills paths with sparse strips in
   integers, draws smooth rounded boxes, soft shadows, gradients, text from atlases and backdrop blur, with no
   allocation. On the S3 watch it draws a first frame in 92 ms where `vello_cpu` needs 558 ms.
4. **The effects wanted are not Vello's strength.** Backdrop blur on Vello GPU today is: render, read back, blur on the
   CPU, draw again (`blur_backdrop` in `fusuma-render-vello-common`). A shader over a region needs a wrapper
   (`draw_wgsl`, 4 integers). These are first-class in a compositor-style renderer.

So the plan is **not** "Vello again". It is: **a compositor-style UI renderer** (quads, atlases, layers, effects) with
**a strip rasteriser for paths** taken from our integer code, and Vello kept as the oracle, as Taffy is for `tsubo`.

## What Fusuma has today

| Crate | Lines | Role |
|---|---|---|
| `fusuma-render` | 5 600 | the `Renderer` trait, effects, the conformance suite |
| `fusuma-render-integer` | 7 400 | chips; RGB565; integer; no allocation |
| `fusuma-render-vello-common` | 1 700 | adapter |
| `fusuma-render-vello-cpu` | 1 700 | adapter over `vello_cpu` 0.4 |
| `fusuma-render-vello` | 1 900 | adapter over `vello_gpu` 0.4 and `wgpu` 30 |

Pain, from the roadmap and the code:

- three renderers held to one look by tests; an effect is written two or three times;
- GPU: whole scene each frame, an image copied at each draw, a texture made for it each frame;
- no scale, no rotation in `Renderer`;
- shadows on Vello are 12 stacked boxes;
- integer: no path clip, no mask, blur layers fall back; a stroke holds 160 edges (`TooComplex`);
- the web build is 6.5 MB of wasm.

## Three ways, and the one proposed

| | What | Cost | Gain |
|---|---|---|---|
| **A** | Stay on Vello, fix the adapter: real shadows, images kept, squircle by path | days | small, soon |
| **B** | Our own GPU compositor (quads, glyphs, images, layers, blur, shaders). Paths still go to Vello, drawn to a texture and composed | 2 to 3 months | most of the effects and most of the speed |
| **C** | B, and our own CPU engine and path strips on both, so Vello is only an oracle | 5 to 7 months in all | one engine everywhere, small binary, chips to desktop |

**Proposed: A now, then C built in the order that makes B fall out on the way**, with a gate after each phase where the
work can stop and what exists is still useful. Phase 0 decides with numbers.

## Design

### One crate, tiers by feature

```
sumi
├── core      no_std, no alloc     geometry (fixed point), colour, paint, the display list, the Target trait
├── raster    no_std, no alloc     strips: flatten, fill (non-zero, even-odd), stroke, dash; SDF coverage of boxes
├── cpu       no_std (+alloc)      spans into a Target: RGB565, RGBA8, gray 4, mono; blends; gradients; shadows
│   ├── simd  feature              `core::arch` for NEON, SSE4/AVX2, wasm simd128; the scalar code is the reference
│   └── threads feature (std)      bands
├── atlas     alloc                glyphs and images: one allocator for a CPU pixmap and a GPU texture
├── gpu       feature `wgpu`       pipelines: quad, sprite, strip, layer, blur, shader; WebGPU, later WebGL 2
└── shader    feature              pixshade: one Rust function, CPU per pixel or WGSL
```

- It builds for `thumbv6m` with no allocator, as `tsubo` does. That is the engine on a chip.
- The core has no dependencies: geometry is ours (integers and 24.8 fixed point in the rasteriser, `f32` only at the
  API edge and in the GPU). `kurbo` and `peniko` may come in with the code taken from Vello, on the `alloc` side only
  and not in the public API.
- `fusuma_render::Renderer` stays the toolkit's contract. `sumi` implements it; the toolkit does not change. The
  conformance suite (1 800 lines) is the first gate for free.

### The display list

A frame is a list of commands, each with its bounds, grouped in **chunks**. A chunk belongs to a node or a layer of the
tree and has a generation number. A chunk that did not change is kept: on the CPU it is not drawn (damage), on the GPU
its instances stay in the buffer.

```rust
pub enum Cmd<'a> {
    Box { rect, shape: Shape, fill: Paint, border: Option<Border> },   // one quad on the GPU
    Shadow { rect, shape: Shape, cast: Cast, cut: bool },              // one quad
    Glyphs { run: &'a [Glyph], font: FontId, size, paint: Paint },     // sprites from the atlas
    Image { id: ImageId, src: Rect, dst: Rect, fit, tint },
    Path { path: PathId, fill: Fill, paint: Paint },                   // strips
    Stroke { path: PathId, style: StrokeStyle, paint: Paint },
    Backdrop { rect, shape: Shape, effect: BackdropFx },               // blur, tint, noise, vibrancy
    Shader { rect, shape: Shape, id: ShaderId, uniforms: Uniforms },
    PushLayer { rect, clip: Clip, opacity, blend, filter: Filter, transform: Affine },
    PopLayer,
}

pub enum Shape { Rect, Rounded([u16; 4]), Squircle { radius: u16, power: u8 }, Circle, Pill }

pub enum Paint {
    Solid(Color),
    Linear { stops, angle },     // the angle can be animated: Hyprland's turning border
    Radial { .. }, Sweep { .. },
    Image(ImageId),
    Shader(ShaderId, Uniforms),  // any box, border, glyph run or path can be filled by a shader
}

pub struct Border { width: [u16; 4], paint: Paint, dash: Option<Dash> }
```

On a chip the list is not stored: commands are drawn as they come (the `Renderer` trait as it is today). Recording is
the `alloc` tier.

### GPU: a compositor, not a path renderer

Five pipelines, all instanced, drawn in order with batches broken only when the pipeline or texture changes:

1. **quad**: box, border, shadow. The fragment shader evaluates the shape's signed distance (rounded per corner,
   squircle with a power as Hyprland's `rounding_power`, circle), the border ring, and the paint (solid, gradient,
   shader). A shadow is the closed form of a blurred rounded box (the error-function method), one quad, no bands, exact
   at any blur. Key and ambient are two instances.
2. **sprite**: glyphs and images from atlas pages. Glyphs as coverage (R8), colour emoji as RGBA.
3. **strip**: paths. The CPU makes sparse strips (our `raster`), uploads the alpha as a texture row, and the GPU draws
   one quad a strip. This is Vello's hybrid idea; the strips come from our code.
4. **layer**: an offscreen texture composed with opacity, blend, a clip shape, a transform and a filter.
5. **backdrop**: blur of what is behind. A dual-Kawase pyramid (down and up passes, as Hyprland), made **once per frame
   per damaged area** and shared by every frosted surface, then sampled with tint, noise, contrast, brightness and
   vibrancy. Never read back.

And: a **screen shader** pass at the end (Hyprland's `screen_shader`), and **user shaders** on any quad with one uniform
block (time, size, pointer, 5 theme colours, 8 free floats), which closes the `draw_wgsl` item of the roadmap.

**Damage on the GPU.** The picture is kept in a texture (`GpuScene` does this already). A frame sets the scissor to the
damage and draws only the chunks that meet it. Instance buffers are written only for changed chunks.

### CPU: the integer renderer grown up

Start from `fusuma-render-integer`, not from zero:

- a `Target` trait over the pixel format (RGB565 today; add premultiplied RGBA8, gray 4, mono), so the same span code
  fills a watch panel and a desktop window;
- the path filler to exact area coverage (today: four samples a row), non-zero and even-odd, no edge limit (a long
  stroke is cut in pieces; the `TooComplex` item);
- what it lacks: path clips, masks, blur layers, affine transforms, radial and sweep gradients by span, not by pixel;
- `simd` spans: fill, blend, gradient, coverage to alpha. The scalar code stays the reference and a test holds each
  SIMD routine to it, bit for bit;
- `threads`: the frame cut in bands.

**Tiers.** The same command means the same thing everywhere, at the best the target can do:

| | Chip, no allocator | Chip with PSRAM, phone CPU | Desktop CPU | GPU |
|---|---|---|---|---|
| Boxes, borders, squircles, gradients | yes | yes | yes | yes |
| Two soft shadows | yes (`soft.rs`) | yes | yes | yes |
| Paths, strokes, clips | yes | yes | yes | yes |
| Layers with opacity | no (drawn at once) | yes | yes | yes |
| Backdrop blur | no (a tint) | small areas (box blur, exists) | yes | yes |
| Shaders | per pixel, small areas | per pixel | per pixel, threads | WGSL |
| Transforms | translate | affine | affine | affine |
| Screen shader | no | no | yes | yes |

`Capabilities` already tells the toolkit; it gains `transforms`, `backdrop`, `shaders`, `screen_shader`.

### Text

- Shaping and line layout stay Parley's (desktop, phone, web). Not ours to write.
- Glyph outlines from `skrifa`; **our** filler rasterises them into the atlas (4 sub-pixel positions across). This
  removes `vello_cpu`'s glyph path and `glifo`.
- Chips keep atlases made at build time, as now. Same atlas format, so one sprite path.

### Shaders

pixshade is the shader language: a Rust function that runs per pixel on the CPU and, through rust-gpu, as WGSL. `sumi`
gives it: one uniform block, a `Paint::Shader` on any shape, a post effect on a layer (`Filter::Shader`, which needs the
layer as an input texture: the "post effects" item the skill file lists as not done), and the screen shader. On a chip
a shader is a function pointer called per pixel over a small box, as `PixShader` is today.

### What "Hyprland-like" maps to

| Hyprland | sumi | Toolkit |
|---|---|---|
| `decoration:blur` (size, passes, noise, contrast, brightness, vibrancy, xray) | `Cmd::Backdrop` with `BackdropFx` | `Surface::Frost`, tokens in the design file |
| `rounding`, `rounding_power` | `Shape::Rounded`, `Shape::Squircle` | `Round`, a `squircle` token |
| `shadow` (range, render_power, colour, offset) | `Cmd::Shadow`, two a box | [ELEVATION.md](ELEVATION.md) |
| gradient border with an angle, animated | `Border { paint: Linear { angle } }` | a border paint token, `fusuma-anim` on the angle |
| `active_opacity`, `dim_inactive` | `PushLayer { opacity }`, a tint | fades, scrim |
| `animations` with bezier curves, slide, popin, fade | `PushLayer { transform }` | `fusuma-anim`, `Tree::slide_in`, new: scale and rotate |
| `screen_shader` | the screen shader pass | `App::screen_shader` |
| layer rules (blur for bars, popups) | per-layer `BackdropFx` | `LayerPlan` |

What the toolkit must add for this is small next to the engine: transforms in `Renderer` (`transform(Affine)`),
`Shape` in place of `radius: u32`, a paint for borders, and the tokens.

## Phases and gates

Each phase ends with numbers written to `bench.json` and a decision. Vello stays the default until phase 7.

### 0. Measure and decide (1 week)

- Frame time of the gallery by part, on Vello GPU and CPU: record, strips, upload, draw (`xctrace`, `wgpu` timestamps).
- wasm size by crate (`twiggy`).
- A spike: the gallery's boxes and text through a bare `wgpu` quad and sprite pipeline (no paths), 500 lines, to see
  the ceiling.
- Option A at the same time: `draw_shadow` through `fill_blurred_rounded_rect`, images kept by id.

**Gate:** the spike is at least 2x Vello GPU on the gallery's box-heavy pages, or it stops here and A is the answer.

### 1. The crate and the CPU core (3 weeks)

`crates/sumi` with `core`, `raster`, `cpu`; the integer renderer's code moved in behind `Target`; RGBA8 target;
`fusuma-render-integer` becomes a thin wrapper (its tests and the watch's speed tests are the proof nothing was lost).
Builds for `thumbv6m` with no allocator; node-size-style budget tests for stack and code size.

**Gate:** conformance passes on RGBA8 and RGB565; the watch's frame times are within 5 % of today.

### 2. CPU quality and speed (5 weeks)

Exact-area filler, even-odd and non-zero, path clip, masks, affine transforms, radial and sweep spans, blur layers,
SIMD, threads. Oracle: every conformance scene and a set of random scenes against `vello_cpu`, mean error under 1/255
and no pixel over 8/255 off an edge. Fuzz target `sumi_cpu` (no panic, no write outside the target, SIMD equals scalar).

**Gate:** on `conformance::complex_scene` (1 024 x 768) within 1.5x of `vello_cpu` single-threaded with SIMD; faster on
the gallery's pages. If not: the CPU engine stays for chips only, desktop CPU stays on `vello_cpu`, and the plan
continues with the GPU (this is option B).

### 3. Text (2 weeks)

`skrifa` outlines through our filler into the atlas; sub-pixel positions; colour bitmaps. Pixel comparison with the
Vello text on the Typography page.

### 4. GPU (7 weeks)

Quad, sprite, strip, layer, in that order; persistent target with scissored damage; images and glyph pages kept; the
conformance suite on a real GPU and on `lavapipe` in CI. WebGPU in the browser. Shadows by closed form; squircles.

**Gate:** every gallery page in every design equals the CPU picture within the tolerance; frame time under Vello GPU on
every page; no read-back anywhere.

### 5. Effects (4 weeks)

Kawase backdrop blur with the full `BackdropFx`; `Paint::Shader` and `Filter::Shader` with the pixshade uniform block;
the screen shader; turning gradient borders; glow (an outer shadow with a colour); transforms on layers. A gallery
section "Compositor" that shows each, and a showcase that looks like a Hyprland desktop: frosted panels over a shader
background, turning borders, pop-in windows.

### 6. Retained chunks (3 weeks)

Chunks by node with generations; instance buffers written in part; the CPU skips unchanged chunks outside damage.
Measure: a frame where one label changed, in instructions (`iai-callgrind`), not time.

### 7. The switch (2 weeks)

`sumi` the default on every target; the Vello crates behind a feature `vello`, then a dev-dependency oracle only;
`fusuma-render-vello-common`'s adapter code removed; WebGL 2 for browsers without WebGPU (today's fallback is the CPU
in wasm; keep that first, WebGL after); size and speed report on the website from `bench.json`.

About 27 weeks. Phases 3 and 5 can run beside 4 with a second agent.

## What "better than Vello" will and will not mean

Will, if the gates pass:

- faster on user interfaces on a GPU (quads against strips), and far faster on a small change (damage, chunks);
- real effects: backdrop blur with no read-back, shaders on anything, shadows in closed form;
- one engine from `thumbv6m` to WebGPU, with integer output that is the same on every machine;
- smaller: no `vello_*`, `kurbo`, `peniko`, `fearless_simd`, `glifo` in the tree.

Will not:

- faster on a large vector picture (a map, a complex SVG, a tiger). Vello's SIMD flattening and strip code have years in
  them. Our aim there is "within 1.5x", and `feature = "vello"` stays for who needs it;
- wider: no compute-shader path, no colour spaces beyond sRGB, no filter graph. Said in the README.

## Risks

- **Anti-aliasing that matches.** Two rasterisers never agree to the bit. The tolerance is set once in phase 2 and not
  widened to make a test pass.
- **GPU drivers.** WebGL 2, old Android GLES, Vulkan on Linux phones. `wgpu` carries most; the CI runs `lavapipe` only.
  Real devices are a manual pass per release.
- **Text.** Hinting and gamma make text look "wrong" long before a test fails. Compare by eye with the Vello picture on
  three screens (1x, 2x, a watch) before phase 3 is called done.
- **The size of it.** 27 weeks is an estimate for work that has gates because estimates fail. After phase 2 and after
  phase 4 the result is useful if the rest never comes.
- **Two agents on `main`.** The crate is new, so it conflicts with little; `Renderer` changes (transforms, `Shape`) are
  the shared part and go in first, alone.

## First steps this week

1. Phase 0 measurements and the spike, in `benches/render-spike` with its own `[workspace]`.
2. Option A: shadows and image cache on the Vello adapter (also phase 1 of [ELEVATION.md](ELEVATION.md)).
3. `Renderer`: `Shape` in place of `radius`, and `transform(Affine)` with a default that refuses anything but a
   translation. The toolkit can then ask for squircles and scale, and each backend says what it can do.
