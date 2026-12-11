# Shaders: the mechanism here, the shaders in pixshade (plan, 2026-12-11)

**Decision.** Fusuma has a shader mechanism and no shaders. `sumie` owns the mechanism. pixshade
(`~/Projects/fusuma-labs/pixshade`, its own repository) owns the shaders and a small runner of its own. The glue
between them, `fusuma-pixshade`, moves to the pixshade repository. Nothing in this workspace depends on pixshade
when this plan is done.

Analysis only, except H1's first half, which is built (see "State").

## Who owns what

| | Is | Holds | Must not |
|---|---|---|---|
| `sumie` | the mechanism | the `Shader` trait, the uniform block, a shader as paint, layer filter and screen pass, a texture from outside | hold a shader, depend on pixshade |
| `pixshade` | the library | the shaders, chains, palettes, `kernels.wgsl`, the runners `cpu` and `gpu::Gpu` | depend on `sumie` or Fusuma |
| `fusuma-pixshade` | the glue | the widgets `PixBox`, `LightBox`, `ChainBox`, theme colours to palette | live in this workspace |

## The two doors on a GPU

| Door | What comes in | For | Built in |
|---|---|---|---|
| a texture from outside | a `wgpu::Texture` filled by somebody else on `sumie`'s device, drawn as an image, no copy, no read-back | pixshade, video, a compositor's client | SUMIE S3 |
| a fragment shader | a WGSL module, an entry point, the uniform block; the module compiled once | a shader an app writes | SUMIE S5 |

pixshade comes through the first: its kernels are one module of 268 compute entry points on its own buffers
(checked). On a CPU a shader is a `Shader` function per pixel on both sides; nothing changes there.

## State (checked 2026-12-11)

- pixshade `53ee550`: `Gpu::with_device(device, queue, name)`, `Gpu::draw(..) -> &wgpu::Texture` (`Rgba8Unorm`,
  nothing read back), `Gpu::view()`, `device()`, `queue()`, `TEXTURE_FORMAT`. Six GPU tests pass on a Mac; the
  texture equals the read-back picture pixel for pixel. Only `crates/pixshade/src/gpu.rs` was committed.
- Not done there: `just check-all`, CHANGELOG, README, `pixshade-radiance` (its `gpu` has only `new()`).
- pixshade has somebody's uncommitted work in `README.md`, `crates/pixshade/{Cargo.toml,README.md,src/lib.rs,
  src/enums.rs,src/enum_ids.rs}`, `justfile`, `scripts/gen-enums.nu`: leave it alone, stage by path.
- Here: the CPU side is `Shader`, `ShaderCx`, `Uniforms`, `paint_runs` in `crates/fusuma-render/src/shader.rs` and
  `Renderer::draw_shader`. The GPU side is `draw_wgsl` in `fusuma-render-vello` (4 integers): it goes with Vello.
- `fusuma-pixshade`: 1 190 lines (`lib.rs`, `chain.rs`, `light.rs`); used only by `examples/gallery/src/pages.rs`.

## Packages

Each is one or more small commits; the gate of the repository it touches runs before every commit.

### H1. pixshade: the host side, finished (pixshade repository; needs nothing; can start now)

1. `pixshade-radiance`: the same pair for its solver, `with_device` and a texture out, if its result is a picture
   a host would draw. Read `crates/pixshade-radiance/src/gpu*.rs` first; if the result is only read as numbers, write
   that here and skip it.
2. A README section "In a host that draws with wgpu" with the six lines of use; a CHANGELOG entry (`git-cliff`).
3. An example `crates/pixshade/examples/texture.rs`: a device made by the example, `with_device`, `draw`, the
   texture copied to a PNG.
4. `just check-all`. No release: publishing needs the owner's word.

Tests that must exist: the texture equals `render`'s bytes (exists); a shared device (exists); the radiance pair, if
built; `draw` twice at two sizes returns textures of those sizes.

### H2. `sumie`: the first door (this repository; part of SUMIE S3, not before)

- `device()`, `queue()` on the GPU renderer; `set_texture(id, &wgpu::Texture)`; `draw_image` of that id samples it.
- The texture stays the caller's; `sumie` keeps a view and drops it on `remove_texture(id)` or a new one for the id.
- Formats taken: `Rgba8Unorm`, `Rgba8UnormSrgb`, `Bgra8Unorm`; another is an error with the format named, not a panic.
- On the CPU renderer the same id is a picture in bytes (`set_image`); the caller chooses by `Capabilities`.

Tests: a texture filled by another pipeline is drawn and equals the same bytes drawn as an image; the counters show
no upload and no read-back; a texture of a wrong format is an error; replacing the id shows the new picture.

### H3. `sumie`: the second door (this repository; part of SUMIE S5)

- One `Shader` value with both sides: the CPU function and, on a GPU, module source + entry point. A module is
  compiled once and kept by the hash of its source.
- One uniform block for both sides: time, size, pointer, five colours, eight floats (`Uniforms` today, extended).
- Used as `Paint::Shader` on any `Shape`, `Filter::Shader` on a layer (the layer is its input texture), and the
  screen shader.
- A WGSL that does not compile is an error at `set_shader`, with naga's message; the frame draws without it.

Tests: per use, a conformance case where the CPU function and the WGSL draw the same picture within the oracle's
tolerance; two entry points of one module compile it once (counted); a broken module is an error and no panic.

### H4. The glue moves (both repositories; needs H2 and H3, and CRATES: `fusuma-render` in `sumie`)

1. `crates/fusuma-pixshade` goes to the pixshade repository as `crates/fusuma-pixshade`, with its history
   (`git subtree split` here, `git subtree add` there). It depends on `fusuma` by git until `fusuma` is published.
2. There, its GPU path becomes: `Gpu::with_device(sumie's device, queue)`, `draw`, `set_texture`, `draw_image`. Its
   CPU path stays `Shader` functions. It keeps the old picture until `Gpu::is_ready` (a pipeline takes 40 to 180 ms).
3. Here: the crate, its workspace lines (`Cargo.toml` lines 28 and 86) and the gallery's dependency are removed. The
   gallery's pixshade pages are replaced by one "Shaders" page: two or three small shaders written in the gallery
   (a gradient noise as a paint, a scanline as a layer filter, a vignette as the screen pass), each with both sides.
4. The `pixshade` and `fusuma` skills get the new place of the crate.

Gate: `rg -i pixshade` here finds only docs and history; the gallery runs on the CPU and the GPU renderer and the
Shaders page looks the same on both; in pixshade, `just check-all` and a test that draws a `PixBox` through `sumie`
on both.

## Stop and ask

- H1.1 if the radiance solver would need new kernels (`just kernels` and rust-gpu) to give a texture.
- H4.1 if `fusuma` is still unpublished and a git dependency breaks pixshade's `cargo deny` policy.
- Anything that would make `sumie` name pixshade, or pixshade name `sumie`, outside `fusuma-pixshade`.
