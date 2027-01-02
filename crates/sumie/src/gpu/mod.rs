//! sumie's GPU engine (feature `gpu`): the picture lives in a texture of premultiplied RGBA8 and is drawn by pipelines
//! on any adapter wgpu reaches (Metal, Vulkan, DirectX 12, GL).
//!
//! What no pipeline draws yet, the CPU engine draws into a transparent picture of its own and the GPU puts on as a
//! sprite: source over a transparent picture, then that over the target, is the picture the CPU engine makes on the
//! target. Commands drawn this way one after another share the picture and go on as one sprite (source over is
//! associative, and a clear by coverage is a blend towards a colour, which composes with it too); the picture keeps
//! the box of what was written, so the sprite is no larger than what was drawn.
//!
//! Layers are the GPU's (`fade`): the picture under a group is copied aside on the GPU, the group drawn in place, and
//! one pass puts it back. A backdrop blur is the same: the picture under it kept, the coverage of its clips drawn in
//! its place, and the picture kept blurred and put back by that coverage. Drawing never reads the picture back.
//!
//! The state (saves, clips, translations, transforms) is the CPU engine's, so both draw in the same place.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::convert::Infallible;

use fusuma_render::{
    Affine, BlendMode, Border, Capabilities, Color, Gradient, Image, Paint, PathCmd, Point, Probe,
    Rect, Renderer, Sampling, Shape, Size, TextStyle,
    effects::{Compose, Filter, Shadow},
    shader::{Shader, ShaderCx, Uniforms},
};

use fusuma_render::Error;

use crate::Embedded;
use crate::cpu::{Alone, GlyphSink, RunSink, Spans, SunkGlyph, gpu_matrix, round_rect, sample};
use crate::raster::cover;

#[cfg(feature = "gpu-admission-trial")]
mod admission;
#[cfg(all(feature = "gpu-admission-trial", feature = "gpu-profile"))]
pub use admission::AdmissionSetTrace;
pub(crate) mod atlas;
mod fade;
mod kept;
#[cfg(not(target_arch = "wasm32"))]
mod probe;
mod shade;
#[cfg(feature = "gpu-shadow-cache-trial")]
mod shadow_cache;
mod split;
#[cfg(not(target_arch = "wasm32"))]
pub mod text_shader;
mod tracked;

use tracked::{Dirty, Tracked};

pub use wgpu;
pub use wgpu::PollType;

/// The CPU engine the GPU leans on: a picture the size of the target, with room for layers as big.
type Cpu = Embedded<Tracked, Vec<u32>>;

/// The engine, unless the device reported an error while it was made (a shader its compiler would not take): then
/// the error, so the host draws on the CPU instead of the device failing at the first draw.
fn checked(gpu: Result<Gpu, GpuError>, error: Option<wgpu::Error>) -> Result<Gpu, GpuError> {
    match error {
        Some(e) => Err(GpuError::Shaders(alloc::string::ToString::to_string(&e))),
        None => gpu,
    }
}

/// The pixel format of the target and of the sprites: premultiplied, stored as `0xAARRGGBB` (`B, G, R, A` in memory),
/// as the CPU engine's RGBA8 and a window's framebuffer hold them.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// Opt-in cumulative diagnostics. Sample only after an explicit frame flush; reading does not flush or wait.
/// Staged pixels are 32-pixel dirty-tile rectangles, not exact changed pixels. Peaks are initialized staging bytes,
/// not allocations or total scratch. Submit counts exclude fade, readback and external device submissions.
#[cfg(feature = "gpu-profile")]
#[derive(Clone, Copy, Debug, Default)]
pub struct GpuTrace {
    /// `draw_sprites` queue submissions.
    pub draw_submits: u64,
    /// Pipeline runs in those submissions (including mask runs).
    pub runs: u64,
    /// Instance buffer writes, by pipeline.
    pub sprite_bytes: u64,
    /// Quad instance buffer writes.
    pub quad_bytes: u64,
    /// Of `quad_bytes`, instances emitted by path coverage (solid and edge boxes).
    pub path_quad_bytes: u64,
    /// Of `quad_bytes`, all other quad instances, including glyphs, shapes and images.
    pub other_quad_bytes: u64,
    /// CPU-drawn staging bytes, including row padding and mask-layer stage data.
    pub staged_bytes: u64,
    /// Per-frame path/glyph masks and image data sent to the masks buffer.
    pub mask_bytes: u64,
    /// Kept atlas buffer uploads.
    pub atlas_bytes: u64,
    /// Shader job and parameter uploads.
    pub shader_bytes: u64,
    /// Gradient ramp texture uploads.
    pub ramp_bytes: u64,
    /// CPU draw callbacks, including callbacks producing GPU coverage runs, not only pixel fallback.
    pub cpu_callbacks: u64,
    /// Shader calls routed to CPU evaluation (including transformed shaders).
    pub shader_cpu_fallbacks: u64,
    /// Fallback calls for which neither WGSL nor a kernel was supplied for this frame.
    pub shader_cpu_no_gpu_implementation: u64,
    /// Fallback calls whose supplied WGSL or kernel could not use the GPU quad path. This includes
    /// transforms, unsupported geometry, clip or layer state, and pipeline or resource rejection;
    /// it does not identify which of those conditions applied.
    pub shader_cpu_gpu_path_unavailable: u64,
    /// Fill and stroke path calls routed to the CPU target.
    pub path_cpu_fallbacks: u64,
    /// Glyph-atlas lookups that found an entry (not the CPU glyph-mask cache).
    pub glyph_atlas_hits: u64,
    /// Glyph-atlas lookups without an entry, including non-cacheable glyphs.
    pub glyph_atlas_misses: u64,
    /// Mask-layer uploads due to a changed clip serial.
    pub clip_uploads: u64,
    /// Sum of uploaded clip rectangle areas, without row padding.
    pub clip_pixels: u64,
    /// Padded bytes of clip masks staged; a subset of `staged_bytes` at a flushed boundary.
    pub clip_stage_bytes: u64,
    /// Calls that drew on the CPU because the open clips by a mask, after the ones whose coverage is opaque
    /// everywhere are left out, are more than the layers the quad pipeline holds. Counted a call at a time, not a
    /// pixel; what a decline costs is the `staged_*` bytes and runs of the call's own picture.
    pub clip_depth_fallbacks: u64,
    /// Dirty tile rectangles transferred from the CPU picture.
    pub staged_runs: u64,
    /// Sum of dirty tile rectangle areas; may overlap and include untouched pixels.
    pub staged_pixels: u64,
    /// Maximum initialized CPU staging buffer bytes at submission.
    pub staged_peak_bytes: u64,
    /// Maximum initialized per-frame masks buffer bytes at submission, including padding.
    pub mask_peak_bytes: u64,
    /// Complete-path coverage cache hits.
    pub path_hits: u64,
    /// Complete-path coverage cache misses.
    pub path_misses: u64,
    /// Paths ineligible for complete-path caching and rasterized with a clip.
    pub path_clipped: u64,
    /// Sum of nonzero flattened outline segments of successful CPU coverage rasterizations,
    /// including expanded strokes and clipped paths. Cache hits and direct fallbacks are excluded;
    /// successful rasterization is counted even when later cut or emission fails and falls back.
    /// Saturates at `u64::MAX`; this is not source command count or GPU work.
    pub path_coverage_segments: u64,
    /// Sum of 16×16 tile counts for each successful rasterization's emitted-coverage bounding box.
    /// Boxes overcount empty/overlapping tiles; cacheable misses use local cache coordinates and
    /// clipped paths use device coordinates. Not unique screen tiles, bytes or actual GPU work.
    /// Saturates at `u64::MAX`.
    pub path_coverage_tiles: u64,
    /// GPU coverage atlas clear-all generations.
    pub atlas_rotations: u64,
    /// Number of atlas buffer write calls.
    pub atlas_uploads: u64,
    /// Instrumented host nanoseconds inside complete-path miss rasterization; zero on wasm.
    pub path_cover_ns: u64,
    /// Instrumented host nanoseconds splitting complete-path miss coverage; zero on wasm.
    pub path_cut_ns: u64,
    /// Instrumented host nanoseconds admitting complete-path coverage to the CPU cache; zero on wasm.
    pub path_keep_ns: u64,
    /// Instrumented host nanoseconds writing atlas bytes to the queue; zero on wasm.
    pub atlas_upload_ns: u64,
}

#[cfg(feature = "gpu-profile")]
impl GpuTrace {
    fn add_path_work(&mut self, segments: u64, tiles: u64) {
        self.path_coverage_segments = self.path_coverage_segments.saturating_add(segments);
        self.path_coverage_tiles = self.path_coverage_tiles.saturating_add(tiles);
    }
}

/// Why there is no GPU engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuError {
    /// A side is zero, or larger than the device's textures (or than `u16`).
    BadSize,
    /// No adapter: no GPU, or no driver wgpu can use.
    NoAdapter,
    /// The adapter would not give a device.
    NoDevice(String),
    /// The device would not make the engine's pipelines: a driver that cannot compile its shaders.
    Shaders(String),
    /// The device was lost and must be replaced.
    Lost(String),
    /// The device reported an error outside an error scope; the host must stop using it.
    Uncaptured(String),
}

impl core::fmt::Display for GpuError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadSize => f.write_str("a side is zero or larger than the GPU's textures"),
            Self::NoAdapter => f.write_str("no GPU adapter"),
            Self::NoDevice(e) => write!(f, "no GPU device: {e}"),
            Self::Shaders(e) => write!(f, "the GPU would not make sumie's pipelines: {e}"),
            Self::Lost(e) => write!(f, "GPU device lost: {e}"),
            Self::Uncaptured(e) => write!(f, "GPU error: {e}"),
        }
    }
}

impl core::error::Error for GpuError {}

/// How a sprite goes on the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Put {
    /// Source over what is there.
    Over,
    /// In place of what is there.
    Replace,
}

/// A sprite: where it goes, where it comes from in the atlas (or a solid colour), its tint, how it goes on.
#[derive(Clone, Copy, Debug)]
struct Sprite {
    dst: [f32; 4],
    /// The atlas's corner, and 1 in the third place for a solid colour.
    src: [f32; 4],
    /// Premultiplied, 0 to 1: what the atlas's pixels are multiplied by, or the solid colour.
    tint: [f32; 4],
    put: Put,
}

impl Sprite {
    const BYTES: u64 = 48;
}

/// A box, or the ring between two, worked out on the GPU (`quad.wgsl`): the part that shows, the outer box and the
/// hole (device pixels), their radii in 1/256 px and what the paint is, and the paint.
#[derive(Clone, Copy, Debug)]
struct Quad {
    area: [i32; 4],
    outer: [i32; 4],
    inner: [i32; 4],
    /// The outer radius, the hole's (below 0 for none), the kind of paint (0 a colour, 1 a gradient down, 2 across, 3
    /// a picture).
    rads: [i32; 4],
    /// A colour, straight `0xAARRGGBB`; or the atlas's corner of a gradient's colours and the first pixel they are for;
    /// or, for a picture, the word its pixels start at in the masks' buffer, where its columns' and rows' places
    /// start, its width, and 1 when it is bilinear.
    paint: [u32; 4],
    /// The rounded clips (device pixels) and their radii (below 0 for none), as [`clips`] gives them.
    clips: [[i32; 4]; 2],
    clip_rads: [i32; 2],
    /// How many clips by a mask apply (`Gpu::clip_masks`, the first that many layers).
    masks: i32,
}

/// How many clips by a mask, one inside the other, that narrow what is drawn, the GPU takes; deeper, the CPU engine
/// draws. A mask opaque everywhere the clip reaches takes nothing and is not one of them.
const MASK_LAYERS: u32 = 4;

impl Quad {
    const BYTES: u64 = 128;

    /// Only compress fields whose omitted values are exactly reconstructed by `vs_path`.
    #[cfg(feature = "gpu-compact-path-trial")]
    fn compact_path(self) -> Option<[u32; 20]> {
        if self.outer != self.area
            || self.inner[2..] != [0, 0]
            || self.rads[..3] != [0, -1, 0]
            || !matches!(self.rads[3], 0 | 1)
            || (self.rads[3] == 0 && self.inner[..2] != [0, 0])
            || self.paint[1..] != [0, 0, 0]
        {
            return None;
        }
        let mut words = [0; 20];
        for (out, value) in words[..4].iter_mut().zip(self.area) {
            *out = value as u32;
        }
        words[4..8].copy_from_slice(&[
            self.paint[0],
            self.inner[0] as u32,
            self.inner[1] as u32,
            self.rads[3] as u32,
        ]);
        for (out, value) in words[8..16]
            .iter_mut()
            .zip(self.clips.into_iter().flatten())
        {
            *out = value as u32;
        }
        words[16..19].copy_from_slice(&[
            self.clip_rads[0] as u32,
            self.clip_rads[1] as u32,
            self.masks as u32,
        ]);
        Some(words)
    }
}

/// The rounded clips near `area` (device pixels): a clip far past the picture brought in to just outside the area,
/// which leaves what shows the same and the shader's sums inside 32 bits. `None` when a corner is too large for them.
fn clips(rounds: [Option<cover::RoundRect>; 2], area: [i64; 4]) -> Option<Clips> {
    let mut out = ([[0; 4]; 2], [-1; 2]);
    for (k, r) in rounds.iter().enumerate() {
        let Some(r) = r else { continue };
        if r.rad > MOST_RAD {
            return None;
        }
        out.0[k] = near(*r, area);
        out.1[k] = r.rad as i32;
    }
    Some(out)
}

/// The bytes of coverage a draw holds: the picture's, at the least 64 KiB.
/// How many bytes of coverage are kept on the GPU from frame to frame (glyphs, paths drawn again).
const ATLAS: u32 = 8 << 20;

const fn mask_room(w: u32, h: u32) -> u32 {
    (w * h).next_multiple_of(4) + (1 << 16)
}

/// Two rounded clips for the quad shader: their boxes and radii (below 0 for none).
type Clips = ([[i32; 4]; 2], [i32; 2]);

/// The visible device rectangle and its offset into a local coverage piece.
fn crop_cut(b: [i32; 4], delta: (i64, i64), clip: Rect) -> Option<([i32; 4], usize, usize)> {
    let original = [
        i64::from(b[0]) + delta.0,
        i64::from(b[1]) + delta.1,
        i64::from(b[2]) + delta.0,
        i64::from(b[3]) + delta.1,
    ];
    let clipped = [
        original[0].max(i64::from(clip.x)),
        original[1].max(i64::from(clip.y)),
        original[2].min(i64::from(clip.x) + i64::from(clip.w)),
        original[3].min(i64::from(clip.y) + i64::from(clip.h)),
    ];
    (clipped[0] < clipped[2] && clipped[1] < clipped[3]).then(|| {
        (
            clipped.map(|v| v as i32),
            (clipped[0] - original[0]) as usize,
            (clipped[1] - original[1]) as usize,
        )
    })
}

/// `r` brought in to just outside `area` where it reaches past it.
fn near(r: cover::RoundRect, [x0, y0, x1, y1]: [i64; 4]) -> [i32; 4] {
    let m = r.rad / 256 + 2;
    [
        r.x0.max(x0 - m) as i32,
        r.y0.max(y0 - m) as i32,
        r.x1.min(x1 + m) as i32,
        r.y1.min(y1 + m) as i32,
    ]
}

/// What a quad is painted with.
#[derive(Clone, Copy, Debug)]
enum Fill<'a> {
    Solid(Color),
    /// A gradient over this box (local pixels).
    Gradient(&'a Gradient, Rect),
    /// A shader's GPU side, with its uniforms.
    Shader(shade::Src<'a>, Uniforms),
}

/// The bytes on their way into the `drawn` texture, and where each box of them goes.
#[derive(Debug, Default)]
struct Staged {
    /// In words of 4 bytes.
    bytes: Vec<u32>,
    boxes: Vec<StagedBox>,
}

impl Staged {
    /// `h` rows of `step` bytes (a multiple of 4) at the end, zeroed: where they start in the stage, and them.
    fn room(&mut self, step: usize, h: usize) -> (u64, &mut [u8]) {
        let from = self.bytes.len();
        self.bytes.resize(from + step / 4 * h, 0);
        (
            from as u64 * 4,
            bytemuck::cast_slice_mut(&mut self.bytes[from..]),
        )
    }
}

/// Where in the stage a box starts, its row stride, which of `drawn` and where in it, and its size.
type StagedBox = (u64, u32, usize, (u32, u32), (u32, u32));

/// The bytes of a row `w` wide of pixels `bytes` big, padded to 256.
fn stride(w: u32, bytes: u32) -> u32 {
    (w * bytes).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

/// The room the stage needs for a picture `w` by `h`, 8 bytes a pixel.
fn stage_size(w: u32, h: u32) -> u64 {
    u64::from(stride(w, 8)) * u64::from(h)
}

/// A pipeline, in the order things are drawn; or a clip by a mask put into its layer between two of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pipe {
    Sprite(Put),
    Quad,
    #[cfg(feature = "gpu-compact-path-trial")]
    CompactPath,
    /// Quads that read the texture from outside lent under this id.
    Outside(u64),
    /// The upload at this place in `Pending::uploads`.
    Mask(u32),
}

/// The bind group of the sprite and quad pipelines, with `outside` at binding 6.
fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    masks: &wgpu::Buffer,
    [atlas, narrow, wide, clip]: &[wgpu::TextureView; 4],
    outside: &wgpu::TextureView,
    shaded: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let view = |binding, v| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(v),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sumie sprite"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            view(1, atlas),
            view(2, narrow),
            view(3, wide),
            wgpu::BindGroupEntry {
                binding: 4,
                resource: masks.as_entire_binding(),
            },
            view(5, clip),
            view(6, outside),
            wgpu::BindGroupEntry {
                binding: 7,
                resource: shaded.as_entire_binding(),
            },
        ],
    })
}

/// The largest corner radius drawn on the GPU (1/256 px): the shader's sums stay inside 32 bits.
const MOST_RAD: i64 = 1 << 22;

/// Shelves in the atlas, filled left to right and top to bottom, emptied when its sprites have been drawn.
#[derive(Debug)]
struct Shelves {
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    tall: u32,
}

impl Shelves {
    const fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            x: 0,
            y: 0,
            tall: 0,
        }
    }

    /// A place for `w` by `h`, or `None` when the atlas is full.
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w > self.w || h > self.h {
            return None;
        }
        if self.x + w > self.w {
            self.y += self.tall;
            self.x = 0;
            self.tall = 0;
        }
        if self.y + h > self.h {
            return None;
        }
        let at = (self.x, self.y);
        self.x += w;
        self.tall = self.tall.max(h);
        Some(at)
    }

    const fn empty(&mut self) {
        (self.x, self.y, self.tall) = (0, 0, 0);
    }
}

/// What is waiting to be drawn.
#[derive(Debug)]
struct Pending {
    /// The instances as the shaders take them.
    sprites: Vec<[f32; 12]>,
    quads: Vec<[u32; 32]>,
    #[cfg(feature = "gpu-compact-path-trial")]
    compact_paths: Vec<[u32; 20]>,
    #[cfg(feature = "gpu-compact-path-trial")]
    compact_path_trial: bool,
    /// Path instances in this pending list, classified at emission, not by their bytes.
    #[cfg(feature = "gpu-profile")]
    path_quads: u64,
    /// Runs of one pipeline, in order: which, and from where to where in its list.
    runs: Vec<(Pipe, u32, u32)>,
    /// Clips by a mask to put into their layers, in the order of the runs: the layer, the box, and where in the stage
    /// its rows (256-byte steps) begin.
    uploads: Vec<(u32, Rect, u64)>,
    shelves: Shelves,
}

impl Pending {
    fn run(&mut self, pipe: Pipe, at: usize) {
        let at = at as u32;
        match self.runs.last_mut() {
            Some((p, _, end)) if *p == pipe && *end == at => *end = at + 1,
            _ => self.runs.push((pipe, at, at + 1)),
        }
    }

    fn sprite(&mut self, s: Sprite) {
        self.run(Pipe::Sprite(s.put), self.sprites.len());
        let [d, f, t] = [s.dst, s.src, s.tint];
        self.sprites.push([
            d[0], d[1], d[2], d[3], f[0], f[1], f[2], f[3], t[0], t[1], t[2], t[3],
        ]);
    }

    fn quad(&mut self, q: Quad) {
        self.quad_in(Pipe::Quad, q);
    }

    /// Called only for path coverage. Failure to encode always uses the unchanged full quad.
    fn path_quad(&mut self, q: Quad) {
        #[cfg(feature = "gpu-compact-path-trial")]
        if self.compact_path_trial
            && let Some(words) = q.compact_path()
        {
            self.run(Pipe::CompactPath, self.compact_paths.len());
            self.compact_paths.push(words);
            return;
        }
        self.quad(q);
        #[cfg(feature = "gpu-profile")]
        {
            self.path_quads += 1;
        }
    }

    fn quad_in(&mut self, pipe: Pipe, q: Quad) {
        self.run(pipe, self.quads.len());
        let mut v = [0u32; 32];
        let ints = q.area.iter().chain(&q.outer).chain(&q.inner).chain(&q.rads);
        for (o, i) in v.iter_mut().zip(ints) {
            *o = *i as u32;
        }
        v[16..20].copy_from_slice(&q.paint);
        let clips = q.clips.iter().flatten().chain(&q.clip_rads);
        for (o, i) in v[20..30].iter_mut().zip(clips) {
            *o = *i as u32;
        }
        v[30] = q.masks as u32;
        self.quads.push(v);
    }
}

/// The pipelines and what they read.
#[derive(Debug)]
struct Pipes {
    over: wgpu::RenderPipeline,
    replace: wgpu::RenderPipeline,
    quad: wgpu::RenderPipeline,
    #[cfg(feature = "gpu-compact-path-trial")]
    compact_path: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    /// What a bind group with another texture from outside is made of: the layout, the size, and the views of
    /// bindings 1, 2, 3 and 5.
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    views: [wgpu::TextureView; 4],
}

/// A texture from outside, lent by id: the bind group that reads it (a view kept in it) and its size.
#[derive(Debug)]
struct Outside {
    bind: wgpu::BindGroup,
    view: wgpu::TextureView,
    size: (u32, u32),
}

const SPRITE_WGSL: &str = include_str!("sprite.wgsl");
const QUAD_WGSL: &str = include_str!("quad.wgsl");

/// One exact root-clip image, in the same device coordinates as the GPU's layer zero.
struct RootClip {
    area: Rect,
    alpha: Vec<u8>,
}

/// The most unpadded coverage bytes retained for the root clip. Oversized clips are never kept.
const ROOT_CLIP_LIMIT: usize = 512 * 1024;

/// sumie on a GPU: a [`Renderer`] whose picture is a texture.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    health: std::sync::Arc<std::sync::Mutex<(Option<GpuError>, Option<std::task::Waker>)>>,
    target: wgpu::Texture,
    atlas: wgpu::Texture,
    /// What the CPU engine drew, 8 bits a channel and 16.
    drawn: [wgpu::Texture; 2],
    /// Room for the coverage of a path, and for its mask.
    spans: RefCell<Spans>,
    /// Room for the glyphs of a text, for a path's coverage split and cut, and the paths kept between frames.
    glyphs: Option<GlyphSink>,
    split: RefCell<split::Split>,
    cut: kept::Cut,
    kept: kept::Kept,
    /// Room for a picture's pixels and where each column and row reads them, and for a gradient's table.
    words: Vec<u32>,
    /// Room for the step each pixel of a gradient takes in its table.
    steps: Vec<u8>,
    /// Room for the runs of a shadow, and for those of one colour of it.
    sunk: Option<RunSink>,
    #[cfg(feature = "gpu-shadow-cache-trial")]
    shadow_cache: Option<shadow_cache::Cache>,
    one: Vec<(i32, i32, u32, u32)>,
    /// Coverage the CPU worked out (of paths and glyphs), each box's bytes one after another, row by row: as it
    /// fills, and on the GPU (read by its byte's place).
    mask_bytes: RefCell<Vec<u8>>,
    masks: wgpu::Buffer,
    /// How much of `masks` each frame's coverage may take; the atlas is after it.
    room: usize,
    /// The clips by a mask, a layer each: which clip each layer holds (its serial, once what waits is drawn), and
    /// how many are open.
    clip_masks: wgpu::Texture,
    mask_layers: [Option<u32>; MASK_LAYERS as usize],
    /// Coverage most recently queued into layer zero; independent of the path/glyph atlas.
    root_clip: Option<RootClip>,
    masks_open: i32,
    /// The buffers of sprites and of quads.
    instances:
        RefCell<[Option<wgpu::Buffer>; 2 + cfg!(feature = "gpu-compact-path-trial") as usize]>,
    /// Exact last-written instance bytes, independently bounded; an empty snapshot means no reusable batch.
    instance_bytes: RefCell<[Vec<u8>; 2 + cfg!(feature = "gpu-compact-path-trial") as usize]>,
    /// What the CPU engine drew, to go into `drawn` at the next draw: the bytes, in rows of 256-byte steps, on their
    /// way through `stage`.
    staged: RefCell<Staged>,
    stage: wgpu::Buffer,
    /// Room for the runs of tiles the CPU engine wrote.
    runs: RefCell<Vec<Dirty>>,
    pipes: Pipes,
    /// In a cell, so that what reads the picture through `&self` can put on what it drew first.
    cpu: RefCell<Cpu>,
    pending: RefCell<Pending>,
    /// The picture read back, kept until something is drawn.
    seen: RefCell<Option<Vec<u32>>>,
    /// The layers open, innermost last, the GPU's putting back of those it puts back itself, and the masks of the mask
    /// layers among them, innermost last.
    open: Vec<Open>,
    fade: fade::Fade,
    /// The shaders drawn on the GPU (their WGSL), and their colours.
    shade: RefCell<shade::Shade>,
    /// Identifies the renderer whose shade layout a checked text pipeline uses.
    #[cfg(not(target_arch = "wasm32"))]
    text_shader_owner: std::sync::Arc<()>,
    group_masks: Vec<Vec<u8>>,
    /// The textures from outside, by id.
    outside: std::collections::HashMap<u64, Outside>,
    /// The bytes sent to the GPU so far.
    sent: core::cell::Cell<u64>,
    #[cfg(feature = "gpu-profile")]
    trace: core::cell::Cell<GpuTrace>,
    /// How many times the picture was read back.
    reads: core::cell::Cell<u64>,
}

/// An open layer, as the GPU engine holds it.
#[derive(Clone, Copy, Debug)]
enum Open {
    /// Nothing to do when it ends (nothing to fade, or the CPU engine drew it as it is).
    Nothing,
    /// Put back on the GPU: its area, the part of it inside the clip (past it what was kept is put back as it was),
    /// and how.
    Put(Rect, Rect, fade::End),
}

impl core::fmt::Debug for Gpu {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Gpu")
            .field("size", &(self.target.width(), self.target.height()))
            .finish_non_exhaustive()
    }
}

impl Gpu {
    /// Enables the experimental, opacity-specific ordinary-shadow run cache, disabled by default.
    /// Toggling resets its single bounded entry and hit counter; no GPU atlas content is retained.
    #[cfg(feature = "gpu-shadow-cache-trial")]
    pub fn set_shadow_cache_trial(&mut self, enabled: bool) {
        self.shadow_cache = enabled.then(shadow_cache::Cache::default);
    }

    /// Successful replays since the shadow trial was enabled or reset.
    #[cfg(feature = "gpu-shadow-cache-trial")]
    #[must_use]
    pub fn shadow_cache_trial_hits(&self) -> u64 {
        self.shadow_cache
            .as_ref()
            .map_or(0, shadow_cache::Cache::hits)
    }

    /// Enables the experimental two-observation policy for newly missed paths.
    ///
    /// Disabled by default, even with `gpu-admission-trial`. Changing the setting resets the bounded
    /// observation filter but does not evict already retained paths. Use a fresh renderer for comparisons.
    /// A fingerprint collision may admit a one-shot path; full path and stroke equality still guards hits.
    #[cfg(feature = "gpu-admission-trial")]
    pub fn set_path_cache_admission_trial(&mut self, enabled: bool) {
        self.kept.set_admission_trial(enabled);
    }

    /// Profiling-only admission filter counters for one of its 256 sets. Returns `None` when
    /// admission is disabled or `set` is out of range. These are fingerprint observations, not
    /// complete-path cache hit counts; ordinary cache hits do not enter the admission filter.
    /// Enabling or disabling the trial resets the filter and these counters. Does not flush or wait.
    #[cfg(all(feature = "gpu-admission-trial", feature = "gpu-profile"))]
    #[must_use]
    pub fn path_cache_admission_set_trace(&self, set: usize) -> Option<AdmissionSetTrace> {
        self.kept.admission_set_trace(set)
    }

    /// Logical bytes the admission filter holds whether or not it is enabled at runtime: complete
    /// fingerprints and the per-set occupancy, rotation and probation bytes, without allocator
    /// overhead or the profiling counters. A constant, not a measurement of the process.
    #[cfg(feature = "gpu-admission-trial")]
    #[must_use]
    pub const fn path_cache_admission_table_bytes() -> usize {
        admission::LOGICAL_BYTES
    }

    /// Enables experimental compact instances for eligible path quads, off by default.
    /// Already-pending draws keep their original representation and order.
    #[cfg(feature = "gpu-compact-path-trial")]
    pub fn set_compact_path_trial(&mut self, enabled: bool) {
        self.pending.get_mut().compact_path_trial = enabled;
    }

    /// The engine on the best adapter there is, without a window. Not on the web, where nothing can wait: use
    /// [`request`](Self::request) there.
    ///
    /// # Errors
    /// [`GpuError`] when the size is bad or there is no GPU.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(width: u32, height: u32) -> Result<Self, GpuError> {
        pollster::block_on(Self::request(
            &wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env()),
            None,
            width,
            height,
        ))
    }

    /// The engine on the best adapter of `instance` there is (one that can show on `surface`, when given), asked for
    /// and waited for: the way on the web, where an adapter and a device come from asynchronous requests.
    ///
    /// # Errors
    /// [`GpuError`] when the size is bad or there is no GPU (in a browser: no WebGPU).
    pub async fn request(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX)
        {
            return Err(GpuError::BadSize);
        }
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .map_err(|_| GpuError::NoAdapter)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("sumie"),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::NoDevice(alloc::string::ToString::to_string(&e)))?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let gpu = Self::build(device, queue, width, height);
        checked(gpu, scope.pop().await)
    }

    /// The engine on a device the host already has, so the picture can go to the host's own pipelines.
    ///
    /// The engine installs the device-lost and uncaptured-error callbacks, replacing any previous handlers on this
    /// device. The host should use [`status`](Self::status) and [`set_error_waker`](Self::set_error_waker) instead of
    /// replacing those handlers; a failed engine must be discarded and the whole picture redrawn.
    ///
    /// # Errors
    /// [`GpuError::BadSize`] when a side is zero or larger than the device's textures; [`GpuError::Shaders`] when
    /// the device cannot make the engine's pipelines (on the web, where that is known only later, it is not
    /// checked: use [`request`](Self::request) there).
    pub fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let gpu = Self::build(device, queue, width, height);
            checked(gpu, pollster::block_on(scope.pop()))
        }
        #[cfg(target_arch = "wasm32")]
        Self::build(device, queue, width, height)
    }

    fn build(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
    ) -> Result<Self, GpuError> {
        let most = device.limits().max_texture_dimension_2d;
        let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
            return Err(GpuError::BadSize);
        };
        if w == 0 || h == 0 || width > most || height > most {
            return Err(GpuError::BadSize);
        }
        let texture = |label, w: u32, h: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let target = texture("sumie target", width, height);
        // Room for a sprite as big as the picture, so one always fits in an empty atlas.
        let (aw, ah) = (width.max(256).min(most), height.max(256).min(most));
        let atlas = texture("sumie atlas", aw, ah);
        // What the CPU engine drew, at the atlas's places: colours straight with their alpha
        // (`Tracked::fine_narrow`), or premultiplied in 1/65025ths (`Tracked::fine_wide`).
        let drawn_texture = |label, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: aw,
                    height: ah,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let narrow = drawn_texture("sumie drawn", FORMAT);
        let wide = drawn_texture("sumie drawn wide", wgpu::TextureFormat::Rgba16Uint);
        // Coverage the CPU worked out, a byte a pixel: as much as the picture and a little for each frame, then
        // what is kept from frame to frame.
        let room = mask_room(width, height);
        let masks = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie masks"),
            size: u64::from(room) + u64::from(ATLAS),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // The clips by a mask, each at its place in a layer as large as the picture.
        let clip_masks = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sumie clip masks"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: MASK_LAYERS,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let fade = fade::Fade::new(&device);
        // A shader's colours, a word a pixel: the picture's, up to 4 MiB (larger, it is drawn in bands).
        let shade = shade::Shade::new(&device, (width * height).min(1 << 20));
        let pipes = Self::pipes(
            &device,
            &queue,
            [&atlas, &narrow, &wide, &clip_masks],
            [&masks, &shade.out],
            width,
            height,
        );
        // Room for the whole picture at once (every row padded to 256 bytes).
        let stage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie stage"),
            size: stage_size(width, height),
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut cpu = Embedded::with_layers(
            Tracked::new(w, h).ok_or(GpuError::BadSize)?,
            alloc::vec![0u32; usize::from(w) * usize::from(h)],
        );
        cpu.set_run_time_text(true);
        let health = std::sync::Arc::new(std::sync::Mutex::new((None, None::<std::task::Waker>)));
        let lost = health.clone();
        device.set_device_lost_callback(move |reason, message| {
            let mut state = lost
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.0 = Some(GpuError::Lost(alloc::format!("{reason:?}: {message}")));
            let wake = state.1.clone();
            drop(state);
            if let Some(wake) = wake {
                wake.wake();
            }
        });
        let errors = health.clone();
        device.on_uncaptured_error(std::sync::Arc::new(move |error: wgpu::Error| {
            let mut state = errors
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if state.0.is_none() {
                state.0 = Some(GpuError::Uncaptured(alloc::string::ToString::to_string(
                    &error,
                )));
            }
            let wake = state.1.clone();
            drop(state);
            if let Some(wake) = wake {
                wake.wake();
            }
        }));
        let gpu = Self {
            device,
            queue,
            health,
            target,
            atlas,
            drawn: [narrow, wide],
            spans: RefCell::new(Spans::default()),
            glyphs: Some(GlyphSink {
                atlas: atlas::Atlas::new(room, ATLAS),
                ..GlyphSink::default()
            }),
            room: room as usize,
            split: RefCell::new(split::Split::default()),
            cut: kept::Cut::default(),
            kept: kept::Kept::default(),
            words: Vec::new(),
            steps: Vec::new(),
            sunk: None,
            #[cfg(feature = "gpu-shadow-cache-trial")]
            shadow_cache: None,
            one: Vec::new(),
            mask_bytes: RefCell::new(Vec::new()),
            masks,
            clip_masks,
            mask_layers: [None; MASK_LAYERS as usize],
            root_clip: None,
            masks_open: 0,
            instances: RefCell::new(core::array::from_fn(|_| None)),
            instance_bytes: RefCell::new(core::array::from_fn(|_| Vec::new())),
            staged: RefCell::new(Staged::default()),
            stage,
            runs: RefCell::new(Vec::new()),
            pipes,
            cpu: RefCell::new(cpu),
            pending: RefCell::new(Pending {
                sprites: Vec::new(),
                quads: Vec::new(),
                #[cfg(feature = "gpu-compact-path-trial")]
                compact_paths: Vec::new(),
                #[cfg(feature = "gpu-compact-path-trial")]
                compact_path_trial: false,
                #[cfg(feature = "gpu-profile")]
                path_quads: 0,
                runs: Vec::new(),
                uploads: Vec::new(),
                shelves: Shelves::new(aw, ah),
            }),
            seen: RefCell::new(None),
            open: Vec::new(),
            fade,
            shade: RefCell::new(shade),
            #[cfg(not(target_arch = "wasm32"))]
            text_shader_owner: std::sync::Arc::new(()),
            group_masks: Vec::new(),
            outside: std::collections::HashMap::new(),
            sent: core::cell::Cell::new(0),
            #[cfg(feature = "gpu-profile")]
            trace: core::cell::Cell::new(GpuTrace::default()),
            reads: core::cell::Cell::new(0),
        };
        Ok(gpu)
    }

    /// Changes the picture size, discarding the old picture and drawing state but keeping the device, pipelines,
    /// configured fonts and lent textures. Call between frames and redraw the whole picture afterwards.
    ///
    /// # Errors
    /// [`GpuError::BadSize`] if either side is zero or exceeds the device's texture limit, or the device's error
    /// if it has failed.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), GpuError> {
        self.status()?;
        let most = self.device.limits().max_texture_dimension_2d;
        let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
            return Err(GpuError::BadSize);
        };
        if w == 0 || h == 0 || width > most || height > most {
            return Err(GpuError::BadSize);
        }
        self.flush();
        let texture = |label, width, height, format, usage, layers| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let all = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST;
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let target = texture("sumie target", width, height, FORMAT, all, 1);
        let (aw, ah) = (width.max(256).min(most), height.max(256).min(most));
        let atlas = texture("sumie atlas", aw, ah, FORMAT, all, 1);
        let narrow = texture("sumie drawn", aw, ah, FORMAT, sampled, 1);
        let wide = texture(
            "sumie drawn wide",
            aw,
            ah,
            wgpu::TextureFormat::Rgba16Uint,
            sampled,
            1,
        );
        let clip_masks = texture(
            "sumie clip masks",
            width,
            height,
            wgpu::TextureFormat::R8Unorm,
            sampled,
            MASK_LAYERS,
        );
        let room = mask_room(width, height);
        let masks = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie masks"),
            size: u64::from(room) + u64::from(ATLAS),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let stage = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie stage"),
            size: stage_size(width, height),
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let views = [
            atlas.create_view(&wgpu::TextureViewDescriptor::default()),
            narrow.create_view(&wgpu::TextureViewDescriptor::default()),
            wide.create_view(&wgpu::TextureViewDescriptor::default()),
            clip_masks.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            }),
        ];
        let none = texture(
            "sumie no texture",
            1,
            1,
            FORMAT,
            wgpu::TextureUsages::TEXTURE_BINDING,
            1,
        )
        .create_view(&wgpu::TextureViewDescriptor::default());
        let shade = self.shade.get_mut();
        shade.resize(&self.device, (width * height).min(1 << 20));
        let p = &mut self.pipes;
        let mut size = [0u8; 16];
        size[0..4].copy_from_slice(&(width as f32).to_le_bytes());
        size[4..8].copy_from_slice(&(height as f32).to_le_bytes());
        self.queue.write_buffer(&p.uniforms, 0, &size);
        p.bind = bind_group(
            &self.device,
            &p.layout,
            &p.uniforms,
            &masks,
            &views,
            &none,
            &shade.out,
        );
        for outside in self.outside.values_mut() {
            outside.bind = bind_group(
                &self.device,
                &p.layout,
                &p.uniforms,
                &masks,
                &views,
                &outside.view,
                &shade.out,
            );
        }
        p.views = views;
        self.target = target;
        self.atlas = atlas;
        self.drawn = [narrow, wide];
        self.clip_masks = clip_masks;
        self.masks = masks;
        self.stage = stage;
        self.room = room as usize;
        self.glyphs = Some(GlyphSink {
            atlas: atlas::Atlas::new(room, ATLAS),
            ..GlyphSink::default()
        });
        self.kept = kept::Kept::default();
        self.mask_layers = [None; MASK_LAYERS as usize];
        self.root_clip = None;
        self.masks_open = 0;
        self.pending.get_mut().shelves = Shelves::new(aw, ah);
        for bytes in self.instance_bytes.get_mut() {
            bytes.clear();
        }
        self.seen.get_mut().take();
        self.open.clear();
        self.group_masks.clear();
        self.cpu.get_mut().gpu_resize(
            Tracked::new(w, h).ok_or(GpuError::BadSize)?,
            alloc::vec![0u32; usize::from(w) * usize::from(h)],
        );
        Ok(())
    }

    fn pipes(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        [atlas, narrow, wide, clip_masks]: [&wgpu::Texture; 4],
        [masks, shaded]: [&wgpu::Buffer; 2],
        w: u32,
        h: u32,
    ) -> Pipes {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sumie sprite"),
            source: wgpu::ShaderSource::Wgsl(SPRITE_WGSL.into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie size"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut size = [0u8; 16];
        size[0..4].copy_from_slice(&(w as f32).to_le_bytes());
        size[4..8].copy_from_slice(&(h as f32).to_le_bytes());
        queue.write_buffer(&uniforms, 0, &size);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sumie sprite"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // A texture from outside (`set_texture`); a pixel of nothing in the bind group of every other draw.
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The colours of the shaders drawn on the GPU (`shade`).
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let narrow_view = narrow.create_view(&wgpu::TextureViewDescriptor::default());
        let wide_view = wide.create_view(&wgpu::TextureViewDescriptor::default());
        let clip_view = clip_masks.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let views = [view, narrow_view, wide_view, clip_view];
        let none = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sumie no texture"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let bind = bind_group(device, &layout, &uniforms, masks, &views, &none, shaded);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sumie sprite"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
        let quad_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sumie quad"),
            source: wgpu::ShaderSource::Wgsl(QUAD_WGSL.into()),
        });
        let quad_attributes = wgpu::vertex_attr_array![
            0 => Sint32x4, 1 => Sint32x4, 2 => Sint32x4, 3 => Sint32x4, 4 => Uint32x4,
            5 => Sint32x4, 6 => Sint32x4, 7 => Sint32x4
        ];
        let pipeline = |module: &wgpu::ShaderModule,
                        layout: wgpu::VertexBufferLayout<'_>,
                        blend: Option<wgpu::BlendState>,
                        entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sumie sprite"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(layout)],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sprites = || wgpu::VertexBufferLayout {
            array_stride: Sprite::BYTES,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        };
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Pipes {
            over: pipeline(&module, sprites(), over, "vs"),
            replace: pipeline(&module, sprites(), None, "vs"),
            quad: pipeline(
                &quad_module,
                wgpu::VertexBufferLayout {
                    array_stride: Quad::BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &quad_attributes,
                },
                over,
                "vs",
            ),
            #[cfg(feature = "gpu-compact-path-trial")]
            compact_path: pipeline(
                &quad_module,
                wgpu::VertexBufferLayout {
                    array_stride: 80,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Sint32x4, 1 => Uint32x4, 2 => Sint32x4, 3 => Sint32x4, 4 => Sint32x4],
                },
                over,
                "vs_path",
            ),
            bind,
            layout,
            uniforms,
            views,
        }
    }

    /// Lends the engine `texture`, filled by the caller on the [`device`](Self::device), under `id`: a picture
    /// drawn with that id (`draw_image`, `draw_image_in`, `fill_image`, `Image::keep(id)`, of the texture's size) is
    /// then read from the texture on the GPU, sampled as any picture, with no copy and nothing read back. What the
    /// caller draws into it before the next draw that reads it shows. The picture's own pixels are what the CPU
    /// engine draws where the GPU cannot (inside a group the CPU engine draws): a still of it, or
    /// nothing. The engine keeps a view, not the texture; [`remove_texture`](Self::remove_texture) lets it go.
    ///
    /// `false`, with nothing lent, unless the texture is a plain 2D `Rgba8Unorm` or `Bgra8Unorm` one (straight
    /// colours, as a picture's) that can be bound (`TEXTURE_BINDING`), of one sample and one layer.
    pub fn set_texture(&mut self, id: u64, texture: &wgpu::Texture) -> bool {
        if !matches!(
            texture.format(),
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
        ) || texture.dimension() != wgpu::TextureDimension::D2
            || texture.sample_count() != 1
            || texture.depth_or_array_layers() != 1
            || !texture
                .usage()
                .contains(wgpu::TextureUsages::TEXTURE_BINDING)
        {
            return false;
        }
        // What waits may read the texture lent under this id before.
        self.flush();
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let p = &self.pipes;
        let bind = bind_group(
            &self.device,
            &p.layout,
            &p.uniforms,
            &self.masks,
            &p.views,
            &view,
            &self.shade.borrow().out,
        );
        self.outside.insert(
            id,
            Outside {
                bind,
                view,
                size: (texture.width(), texture.height()),
            },
        );
        true
    }

    /// Draw a previously lent texture using `image` for its dimensions and identifier.
    ///
    /// Unlike `draw_image_in`, this never falls back to the CPU image. It returns `false`
    /// when the texture is not registered at exactly the image's size, or when the current
    /// renderer state cannot draw it with the GPU. The image's RGBA bytes are not uploaded.
    pub fn draw_lent_image(&mut self, image: &Image<'_>, rect: Rect) -> bool {
        let registered = image.id().is_some_and(|id| {
            self.outside
                .get(&id)
                .is_some_and(|outside| outside.size == (image.width(), image.height()))
        });
        registered && self.put_image(image, rect, None)
    }

    /// Lets go of the texture lent under `id` (what waits to read it is drawn first); `false` when none was.
    pub fn remove_texture(&mut self, id: u64) -> bool {
        self.flush();
        self.outside.remove(&id).is_some()
    }

    /// The bytes sent to the GPU since the engine was made, with what waits drawn: pictures, coverage, colours and
    /// instances (a few uniforms aside). What a frame costs the bus is the difference across it.
    pub fn sent(&self) -> u64 {
        self.flush();
        self.sent.get()
    }

    /// How many times the picture was read back from the GPU since the engine was made (`pixel`, `read`):
    /// each waits for the GPU. Drawing never reads it back.
    pub fn read_backs(&self) -> u64 {
        self.reads.get()
    }

    /// How many WGSL modules of kernels ([`fusuma_render::Kernel`]) are compiled: one however many of their entry
    /// points are drawn.
    pub fn kernel_modules(&self) -> usize {
        self.shade.borrow().modules()
    }

    /// Cumulative profiling counters; does not flush pending drawing. Available only with `gpu-profile`.
    #[cfg(feature = "gpu-profile")]
    #[must_use]
    pub fn trace(&self) -> GpuTrace {
        self.trace.get()
    }

    /// Bytes in the current root-clip snapshot, excluding allocator overhead.
    #[cfg(feature = "gpu-profile")]
    #[must_use]
    pub fn clip_snapshot_bytes(&self) -> usize {
        self.root_clip.as_ref().map_or(0, |s| s.alpha.len())
    }

    #[cfg(feature = "gpu-profile")]
    fn trace_event(&self, f: impl FnOnce(&mut GpuTrace)) {
        let mut trace = self.trace.get();
        f(&mut trace);
        self.trace.set(trace);
    }

    fn send(&self, bytes: usize) {
        self.sent.set(self.sent.get() + bytes as u64);
    }

    /// For tests: keeps no more than `bytes` of coverage on the GPU from frame to frame (at most what it was made
    /// with), what was kept forgotten.
    #[doc(hidden)]
    pub fn keep_at_most(&mut self, bytes: u32) {
        self.draw_sprites();
        self.kept = kept::Kept::default();
        self.glyphs = Some(GlyphSink {
            atlas: atlas::Atlas::new(self.room as u32, bytes.min(ATLAS)),
            ..GlyphSink::default()
        });
    }

    /// Whether the device has been lost or reported an uncaptured error. A failed engine must be replaced.
    ///
    /// # Errors
    /// The first uncaptured error or the device loss reported by wgpu.
    pub fn status(&self) -> Result<(), GpuError> {
        let state = self
            .health
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.0.clone().map_or(Ok(()), Err)
    }

    /// Sets a host waker called when the device reports a loss or an uncaptured error.
    pub fn set_error_waker(&self, waker: std::task::Waker) {
        let mut state = self
            .health
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.1 = Some(waker.clone());
        let failed = state.0.is_some();
        drop(state);
        if failed {
            waker.wake();
        }
    }

    /// The device, lent: a texture the host fills on it can be drawn here, and the picture used there.
    #[must_use]
    pub const fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The queue, lent with the [`device`](Self::device).
    #[must_use]
    pub const fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Whether the device's fixed blend rounds every premultiplied colour over every level as the CPU engine does,
    /// so the pictures are the CPU engine's to the bit; `None` when the probe could not be read back. Metal
    /// does; Direct3D's WARP does not (24 blends of whole levels low) nor lavapipe (it rounds a colour that is no whole
    /// level to 8 bits before it blends), and their pictures are a level or so off. It draws and reads back a 256 × 256 picture: ask once, not every frame. Not on the web, where a read-back
    /// cannot be waited for.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn blends_exactly(&self) -> Option<bool> {
        probe::blended(&self.device, &self.queue).map(|p| probe::wrong(&p) == 0)
    }

    /// The picture, with everything drawn so far on it.
    pub fn texture(&self) -> &wgpu::Texture {
        self.flush();
        &self.target
    }

    /// Draws what is waiting.
    pub fn flush(&self) {
        self.put_drawn();
        self.draw_sprites();
    }

    /// Draws the sprites and quads that are waiting.
    fn draw_sprites(&self) {
        if let Some(g) = self.glyphs.as_ref() {
            self.upload_atlas(&g.atlas);
        }
        let mut pending = self.pending.borrow_mut();
        if pending.runs.is_empty() {
            return;
        }
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| {
            t.draw_submits += 1;
            t.runs += pending.runs.len() as u64;
        });
        // Into buffers kept from draw to draw, made larger when they are too small. (A write to a buffer goes in
        // before the next submission's commands, after the ones submitted already: using one again is safe.)
        const SNAPSHOT_LIMIT: usize = 1 << 20;
        let mut kept = self.instances.borrow_mut();
        let mut snapshots = self.instance_bytes.borrow_mut();
        #[cfg(feature = "gpu-profile")]
        let path_quad_bytes = pending.path_quads * Quad::BYTES;
        let mut fill = |slot: usize, label, bytes: &[u8]| {
            if bytes.is_empty() {
                return false;
            }
            if kept[slot]
                .as_ref()
                .is_none_or(|b| b.size() < bytes.len() as u64)
            {
                snapshots[slot].clear();
                kept[slot] = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: (bytes.len() as u64).next_power_of_two(),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(b) = &kept[slot]
                && snapshots[slot] != bytes
            {
                self.queue.write_buffer(b, 0, bytes);
                self.send(bytes.len());
                #[cfg(feature = "gpu-profile")]
                self.trace_event(|t| {
                    if slot == 0 {
                        t.sprite_bytes += bytes.len() as u64;
                    } else if slot == 1 {
                        t.quad_bytes += bytes.len() as u64;
                        t.path_quad_bytes += path_quad_bytes;
                        t.other_quad_bytes += bytes.len() as u64 - path_quad_bytes;
                    } else {
                        t.quad_bytes += bytes.len() as u64;
                        t.path_quad_bytes += bytes.len() as u64;
                    }
                });
                snapshots[slot].clear();
                if bytes.len() <= SNAPSHOT_LIMIT {
                    snapshots[slot].extend_from_slice(bytes);
                }
            }
            true
        };
        let has = [
            fill(0, "sumie sprites", bytemuck::cast_slice(&pending.sprites)),
            fill(1, "sumie quads", bytemuck::cast_slice(&pending.quads)),
        ];
        #[cfg(feature = "gpu-compact-path-trial")]
        let has_compact = fill(
            2,
            "sumie compact paths",
            bytemuck::cast_slice(&pending.compact_paths),
        );
        let sprites = kept[0].as_ref().filter(|_| has[0]);
        let quads = kept[1].as_ref().filter(|_| has[1]);
        #[cfg(feature = "gpu-compact-path-trial")]
        let compact_paths = kept[2].as_ref().filter(|_| has_compact);
        let view = self
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sumie frame"),
            });
        // The shaders' colours, before the draws that read them.
        let jobs = self
            .shade
            .borrow_mut()
            .run(&self.device, &self.queue, &mut encoder);
        self.send(jobs);
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| t.shader_bytes += jobs as u64);
        // What the CPU engine drew, into `drawn` first.
        let mut staged = self.staged.borrow_mut();
        if !staged.bytes.is_empty() {
            self.queue
                .write_buffer(&self.stage, 0, bytemuck::cast_slice(&staged.bytes));
            self.send(staged.bytes.len() * 4);
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| {
                let n = staged.bytes.len() as u64 * 4;
                t.staged_bytes += n;
                t.staged_peak_bytes = t.staged_peak_bytes.max(n);
            });
            for &(offset, step, which, at, (w, h)) in &staged.boxes {
                encoder.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo {
                        buffer: &self.stage,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset,
                            bytes_per_row: Some(step),
                            rows_per_image: None,
                        },
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.drawn[which],
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: at.0,
                            y: at.1,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
            }
            staged.bytes.clear();
            staged.boxes.clear();
        }
        drop(staged);
        // A pass for each stretch of draws, a clip by a mask put into its layer between two.
        let mut at = 0;
        while at < pending.runs.len() {
            if let (Pipe::Mask(k), ..) = pending.runs[at] {
                let (layer, area, offset) = pending.uploads[k as usize];
                encoder.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo {
                        buffer: &self.stage,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset,
                            bytes_per_row: Some(stride(area.w, 1)),
                            rows_per_image: None,
                        },
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.clip_masks,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: area.x as u32,
                            y: area.y as u32,
                            z: layer,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: area.w,
                        height: area.h,
                        depth_or_array_layers: 1,
                    },
                );
                at += 1;
                continue;
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sumie draw"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.pipes.bind, &[]);
            while let Some(&(pipe, from, to)) = pending.runs.get(at) {
                let (pipeline, instances) = match pipe {
                    Pipe::Sprite(Put::Over) => (&self.pipes.over, sprites),
                    Pipe::Sprite(Put::Replace) => (&self.pipes.replace, sprites),
                    Pipe::Quad | Pipe::Outside(_) => (&self.pipes.quad, quads),
                    #[cfg(feature = "gpu-compact-path-trial")]
                    Pipe::CompactPath => (&self.pipes.compact_path, compact_paths),
                    Pipe::Mask(_) => break,
                };
                at += 1;
                let Some(instances) = instances else { continue };
                // A texture from outside is read through its own bind group. It differs from the engine's only at
                // binding 6, which no other draw reads, so it may stay bound for the draws after.
                if let Pipe::Outside(id) = pipe
                    && let Some(o) = self.outside.get(&id)
                {
                    pass.set_bind_group(0, &o.bind, &[]);
                }
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, instances.slice(..));
                pass.draw(0..4, from..to);
            }
        }
        // The masks, before what this submission draws.
        let mut bytes = self.mask_bytes.borrow_mut();
        if !bytes.is_empty() {
            let n = bytes.len().next_multiple_of(4);
            bytes.resize(n, 0);
            self.queue.write_buffer(&self.masks, 0, &bytes);
            self.send(n);
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| {
                t.mask_bytes += n as u64;
                t.mask_peak_bytes = t.mask_peak_bytes.max(n as u64);
            });
            bytes.clear();
        }
        drop(bytes);
        self.queue.submit([encoder.finish()]);
        pending.sprites.clear();
        pending.quads.clear();
        #[cfg(feature = "gpu-compact-path-trial")]
        pending.compact_paths.clear();
        #[cfg(feature = "gpu-profile")]
        {
            pending.path_quads = 0;
        }
        pending.runs.clear();
        pending.uploads.clear();
        pending.shelves.empty();
        *self.seen.borrow_mut() = None;
    }

    /// The picture, read back from the GPU (premultiplied, `0xAARRGGBB`, row by row). Empty in a browser, which
    /// cannot wait for it (and so is [`Probe::pixel`] there: `None`).
    pub fn read(&self) -> Vec<u32> {
        self.flush();
        self.read_back();
        self.seen.borrow().clone().unwrap_or_default()
    }

    /// Reads the target back into `seen`, unless it is there already. What the CPU engine drew and is not on yet is
    /// not in it.
    fn read_back(&self) {
        if self.seen.borrow().is_some() {
            return;
        }
        self.draw_sprites();
        self.reads.set(self.reads.get() + 1);
        let (w, h) = (self.target.width(), self.target.height());
        let row = (w * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sumie read back"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sumie read back"),
            });
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        // A browser maps the buffer only once this call has returned: nothing to read now.
        #[cfg(target_arch = "wasm32")]
        let mapped = rx.try_recv();
        #[cfg(not(target_arch = "wasm32"))]
        let mapped = rx.recv();
        if cfg!(target_arch = "wasm32") && mapped.is_err() {
            return;
        }
        let mut out = alloc::vec![0u32; w as usize * h as usize];
        if matches!(mapped, Ok(Ok(()))) {
            if let Ok(mapped) = buffer.slice(..).get_mapped_range() {
                for (y, line) in out.chunks_exact_mut(w as usize).enumerate() {
                    let from = y * row as usize;
                    let (px, _) = mapped[from..from + w as usize * 4].as_chunks::<4>();
                    for (p, b) in line.iter_mut().zip(px) {
                        *p = u32::from_le_bytes(*b);
                    }
                }
            }
            buffer.unmap();
        }
        *self.seen.borrow_mut() = Some(out);
    }

    /// Puts on what the CPU engine drew since the last time, a sprite for each run of tiles written, and makes its
    /// picture transparent again.
    fn put_drawn(&self) {
        let mut runs = self.runs.borrow_mut();
        self.cpu.borrow_mut().target_mut().take_runs(&mut runs);
        for &d in runs.iter() {
            self.put_run(d);
        }
    }

    /// Puts on the box `d` of what the CPU engine drew, and makes it transparent again.
    fn put_run(&self, d: Dirty) {
        let (w, h) = ((d.x1 - d.x0) as u32, (d.y1 - d.y0) as u32);
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| {
            t.staged_runs += 1;
            t.staged_pixels += u64::from(w) * u64::from(h);
        });
        // Room for it wide, whichever it is.
        let more = u64::from(stride(w, 8)) * u64::from(h);
        if self.staged.borrow().bytes.len() as u64 * 4 + more > self.stage.size() {
            self.draw_sprites();
        }
        let at = self.pending.borrow_mut().shelves.place(w, h);
        let at = match at {
            Some(at) => at,
            None => {
                self.draw_sprites();
                // An empty atlas holds the whole picture.
                self.pending
                    .borrow_mut()
                    .shelves
                    .place(w, h)
                    .unwrap_or((0, 0))
            }
        };
        // Through the stage (each row padded to 256 bytes: a run of tiles is 128 bytes a row at the least).
        let wide = {
            let cpu = self.cpu.borrow();
            let mut staged = self.staged.borrow_mut();
            let narrow = stride(w, 4);
            let (offset, room) = staged.room(narrow as usize, h as usize);
            if cpu
                .target()
                .fine_narrow(d, bytemuck::cast_slice_mut(room), narrow as usize / 4)
            {
                staged.boxes.push((offset, narrow, 0, at, (w, h)));
                false
            } else {
                staged.bytes.truncate(offset as usize / 4);
                let step = stride(w, 8);
                cpu.target()
                    .fine_wide(d, &mut staged.bytes, step as usize / 4);
                staged.boxes.push((offset, step, 1, at, (w, h)));
                true
            }
        };
        self.pending.borrow_mut().sprite(Sprite {
            dst: [d.x0 as f32, d.y0 as f32, w as f32, h as f32],
            src: [at.0 as f32, at.1 as f32, if wide { 3.0 } else { 2.0 }, 0.0],
            tint: [1.0; 4],
            put: Put::Over,
        });
        self.cpu.borrow_mut().target_mut().wipe(d);
    }

    /// Draws with the CPU engine; what it drew goes on as a sprite.
    fn cpu<R>(&mut self, f: impl FnOnce(&mut Cpu) -> R) -> R {
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| t.cpu_callbacks += 1);
        f(self.cpu.get_mut())
    }

    /// Opens a layer mixed back by `alpha` in `mode`: on the GPU (`fade`) unless the CPU engine draws on a copy
    /// already.
    fn fade_layer(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
    ) -> Result<bool, Error<Infallible>> {
        let area = self.cpu.get_mut().gpu_push_layer(rect, alpha, mode)?;
        let Some(area) = area else {
            self.open.push(Open::Nothing);
            return Ok(false);
        };
        self.flush();
        let depth = self.open.len();
        self.fade.keep(
            &self.device,
            &self.queue,
            &self.target,
            (depth, area, false),
        );
        self.open
            .push(Open::Put(area, area, fade::End::Mix(alpha, mode)));
        Ok(true)
    }

    /// Opens a layer whose group is drawn alone, on a clear area, and put back by `end` on the GPU; with no area, a
    /// layer that does nothing. The CPU engine's clip is the area meanwhile.
    fn alone_layer(
        &mut self,
        rect: Rect,
        alone: Alone,
        end: fade::End,
    ) -> Result<bool, Error<Infallible>> {
        let Some(crate::cpu::AloneArea { area, put, .. }) =
            self.cpu.get_mut().gpu_push_alone(rect, alone)?
        else {
            self.open.push(Open::Nothing);
            return Ok(false);
        };
        self.flush();
        *self.seen.get_mut() = None;
        let depth = self.open.len();
        self.fade
            .keep(&self.device, &self.queue, &self.target, (depth, area, true));
        self.open.push(Open::Put(area, put, end));
        Ok(true)
    }
}

impl Gpu {
    /// Whether the quad pipeline can draw now: no layer open, nothing but a translation and clips, the clips by a
    /// mask no more than the GPU takes and on it.
    fn quads_ok(&mut self) -> bool {
        self.cpu.get_mut().gpu_plain() && self.sync_masks()
    }

    /// Puts the open clips by a mask the GPU does not have yet into their layers, in order with what is drawn (what
    /// waits is drawn with what the layers held); `false` when more of them narrow than it takes.
    fn sync_masks(&mut self) -> bool {
        // A newly wrapped CPU serial can alias any layer still held by the GPU. Forget
        // every tag before comparing; already queued draws and writes remain in order.
        if self.cpu.get_mut().take_mask_serial_wrap() {
            self.mask_layers.fill(None);
        }
        // A layer is read as the fraction of what it covers, so a mask opaque over all its area takes nothing: the
        // clip's own rectangle already bounds what is drawn, and `clip_cover` narrows nothing by it. Such a mask — a
        // clip opened again inside itself — needs no layer, and leaving it out keeps the four for the masks that do
        // narrow. Whether it is opaque was settled where its bytes were written (`ClipMask::opaque`), so this pass,
        // which every draw makes, reads a flag a mask and not a mask's area.
        let mut layers = [None; MASK_LAYERS as usize];
        let mut open = 0;
        {
            let cpu = self.cpu.get_mut();
            let leave_out = cpu.gpu_masks().count() > MASK_LAYERS as usize;
            for (raw, (serial, area, _, opaque)) in cpu.gpu_masks().enumerate() {
                if leave_out && opaque {
                    continue;
                }
                if open == layers.len() {
                    open = layers.len() + 1;
                    break;
                }
                layers[open] = Some((raw, serial, area));
                open += 1;
            }
        }
        if open > layers.len() {
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| t.clip_depth_fallbacks += 1);
            return false;
        }
        self.masks_open = open as i32;
        for (k, layer) in layers.into_iter().enumerate() {
            let Some((raw, serial, area)) = layer else {
                continue;
            };
            if self.mask_layers[k] == Some(serial) || area.is_empty() {
                continue;
            }
            // Layer zero's last queued write remains valid until another write to that
            // layer or resize. Equality is on the complete unpadded coverage and area,
            // not a hash or path identity; all transforms and clipping are already in it.
            if k == 0
                && let Some(saved) = &self.root_clip
                && let Some((serial, _, alpha, _)) = self.cpu.get_mut().gpu_masks().nth(raw)
                && saved.area == area
                && saved.alpha == alpha
            {
                self.mask_layers[k] = Some(serial);
                continue;
            }
            let step = stride(area.w, 1) as usize;
            let more = (step * area.h as usize) as u64;
            if self.staged.get_mut().bytes.len() as u64 * 4 + more > self.stage.size() {
                self.draw_sprites();
            }
            let Some((serial, _, alpha, _)) = self.cpu.get_mut().gpu_masks().nth(raw) else {
                continue;
            };
            if k == 0 {
                // Drop the previous allocation before retaining the new one. An
                // oversized write invalidates it and is still drawn normally.
                self.root_clip = None;
                if alpha.len() <= ROOT_CLIP_LIMIT {
                    self.root_clip = Some(RootClip {
                        area,
                        alpha: alpha.to_vec(),
                    });
                }
            }
            let (offset, room) = self.staged.get_mut().room(step, area.h as usize);
            for (out, row) in room
                .chunks_exact_mut(step)
                .zip(alpha.chunks_exact(area.w as usize))
            {
                out[..row.len()].copy_from_slice(row);
            }
            self.mask_layers[k] = Some(serial);
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| {
                t.clip_uploads += 1;
                t.clip_pixels += u64::from(area.w) * u64::from(area.h);
                t.clip_stage_bytes += more;
            });
            let pending = self.pending.get_mut();
            let u = pending.uploads.len();
            pending.uploads.push((k as u32, area, offset));
            pending.runs.push((Pipe::Mask(u as u32), 0, 0));
        }
        true
    }

    /// Draws `shape` (local pixels) in `fill` on the GPU, as the CPU engine would; `false` when it cannot and the
    /// CPU engine has to.
    fn quad(&mut self, shape: cover::Shape, fill: Fill<'_>) -> bool {
        if !self.quads_ok() {
            return false;
        }
        let Some(placed) = self.cpu.get_mut().gpu_placed(shape) else {
            return false;
        };
        let Some((shape, rows, cols)) = placed else {
            return true;
        };
        let (o, hole) = (shape.outer, shape.inner);
        if o.rad > MOST_RAD || hole.is_some_and(|i| i.rad > MOST_RAD) {
            return false;
        }
        let size = self.cpu.get_mut().size();
        let (x0, x1) = (cols.0.max(0), cols.1.min(i64::from(size.w)));
        let (y0, y1) = (rows.0.max(0), rows.1.min(i64::from(size.h)));
        if x0 >= x1 || y0 >= y1 {
            return true;
        }
        // A box far past the picture is brought in to just outside it: what shows is the same, and the shader's
        // sums stay inside 32 bits.
        let area = [x0, y0, x1, y1];
        let Some((clips, clip_rads)) = clips(self.cpu.get_mut().rounds(), area) else {
            return false;
        };
        let near = |r| near(r, area);
        if let Fill::Shader(w, u) = fill {
            return self.shaded_quads(w, &u, (o, near(o)), area, (clips, clip_rads));
        }
        let (kind, paint) = match fill {
            Fill::Solid(c) => {
                if c.a == 0 {
                    return true;
                }
                (0, [straight(c), 0, 0, 0])
            }
            Fill::Gradient(g, rect) => {
                let Some(paint) = self.gradient_paint(g, (rect, o), (x0, x1), (y0, y1), 0) else {
                    return false;
                };
                paint
            }
            Fill::Shader(..) => return false,
        };
        self.put_drawn();
        let q = Quad {
            area: [x0 as i32, y0 as i32, x1 as i32, y1 as i32],
            outer: near(o),
            inner: hole.map_or([0; 4], near),
            rads: [o.rad as i32, hole.map_or(-1, |i| i.rad as i32), kind, 0],
            paint,
            clips,
            clip_rads,
            masks: self.masks_open,
        };
        self.pending.get_mut().quad(q);
        true
    }

    /// Draws shader `src` with `u` over `o` (placed; `outer`, it brought near the area) on columns `x0..x1` and rows
    /// `y0..y1` of the picture, inside the rounded clips: a job for its colours and a quad reading them, in bands of
    /// rows as many as the colours' buffer holds. `false` when its WGSL does not compile or a kernel's box is larger
    /// than a binding holds (the CPU engine draws it).
    fn shaded_quads(
        &mut self,
        src: shade::Src<'_>,
        u: &Uniforms,
        (o, outer): (cover::RoundRect, [i32; 4]),
        [x0, y0, x1, y1]: [i64; 4],
        (clips, clip_rads): Clips,
    ) -> bool {
        let cx = ShaderCx::new((o.x1 - o.x0) as u32, (o.y1 - o.y0) as u32, u);
        let pixels = u64::from(cx.w) * u64::from(cx.h);
        if !self.shade.get_mut().ready(&self.device, src, pixels) {
            return false;
        }
        // A kernel draws its whole box once: where its colours are. They stay there when the jobs run between bands,
        // for nothing else is queued meanwhile.
        let mut queued = None;
        // The width is no more than the picture's, and the buffer holds the picture or a million colours.
        let width = (x1 - x0) as u32;
        let band = (self.shade.get_mut().words() / width).max(1);
        self.put_drawn();
        let mut y = y0;
        while y < y1 {
            let h = band.min((y1 - y) as u32);
            let from = ((x0 - o.x0) as u32, (y - o.y0) as u32);
            let Some(at) = self.shaded_band(src, &cx, from, (width, h), &mut queued) else {
                return true;
            };
            // Where the quad shader finds the colour of a pixel: from the word of the outer box's corner, which is
            // wrapped so that adding `(y - top) × width + (x - left)` brings it to the band's first.
            let first = at
                .wrapping_sub((y as i32 - outer[1]) as u32 * width)
                .wrapping_sub((x0 as i32 - outer[0]) as u32);
            self.pending.get_mut().quad(Quad {
                area: [x0 as i32, y as i32, x1 as i32, y as i32 + h as i32],
                outer,
                inner: [0; 4],
                rads: [o.rad as i32, -1, 6, 0],
                paint: [0, first, width, 0],
                clips,
                clip_rads,
                masks: self.masks_open,
            });
            y += i64::from(h);
        }
        true
    }

    /// The jobs for a band of a shader: `size` of its box from `from`, the word its colours start at. A kernel's whole
    /// box is queued first unless it was (`queued`). What waits is drawn when there is no room; `None` when there is
    /// none after that either.
    fn shaded_band(
        &mut self,
        src: shade::Src<'_>,
        cx: &ShaderCx,
        from: (u32, u32),
        size: (u32, u32),
        queued: &mut Option<u32>,
    ) -> Option<u32> {
        for _ in 0..2 {
            let s = self.shade.get_mut();
            let at = match src {
                shade::Src::Function(w) => s.job(w, cx, from, size),
                #[cfg(not(target_arch = "wasm32"))]
                shade::Src::Checked(pipeline) => s.checked_job(pipeline, cx, from, size),
                #[cfg(target_arch = "wasm32")]
                shade::Src::Marker(_) => None,
                shade::Src::Kernel(k) => {
                    if queued.is_none() {
                        *queued = s.kernel(&k, cx);
                    }
                    queued.and_then(|base| s.convert(base, cx, from, size))
                }
            };
            if at.is_some() {
                return at;
            }
            self.draw_sprites();
        }
        None
    }

    /// The paint of gradient `g` filling `rect` (the current space; `o`, it placed) over columns `x0..x1` and rows
    /// `y0..y1` (device pixels, inside the picture), as the quad shader reads it: its kind and words. Its colours go up
    /// first: a ramp in the atlas (down, across), or a table of 256 and each pixel's step in it, staged (radial, at an
    /// angle, a sweep), with room after them for `extra` bytes more staged with no draw between. `None` when there is
    /// no room. (Past 2^14 the CPU engine's sums leave 64 bits and it draws rings: the steps are its, rings and all.)
    fn gradient_paint(
        &mut self,
        g: &Gradient,
        (rect, o): (Rect, cover::RoundRect),
        (x0, x1): (i64, i64),
        (y0, y1): (i64, i64),
        extra: usize,
    ) -> Option<(i32, [u32; 4])> {
        use fusuma_render::effects::Direction;
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let tables = !matches!(g.direction, Direction::Vertical | Direction::Horizontal);
        let need = extra + if tables { w * h + 1024 + 4 } else { 0 };
        if need > self.room {
            return None;
        }
        self.put_drawn();
        if self.mask_bytes.get_mut().len().next_multiple_of(4) + need > self.room {
            self.draw_sprites();
        }
        match g.direction {
            Direction::Vertical => {
                let colors: Vec<u32> = (y0..y1)
                    .map(|y| straight(g.at((y - o.y0).clamp(0, i64::from(rect.h)) as u32, rect.h)))
                    .collect();
                let at = self.ramp(&colors, false)?;
                return Some((1, [at.0, at.1, y0 as u32, 0]));
            }
            Direction::Horizontal => {
                let colors: Vec<u32> = (x0..x1)
                    .map(|x| straight(g.at((x - o.x0).clamp(0, i64::from(rect.w)) as u32, rect.w)))
                    .collect();
                let at = self.ramp(&colors, true)?;
                return Some((2, [at.0, at.1, x0 as u32, 0]));
            }
            _ => {}
        }
        let mut table = core::mem::take(&mut self.words);
        table.clear();
        table.extend((0..256).map(|k| straight(g.at(k, 256))));
        let mut steps = core::mem::take(&mut self.steps);
        steps.clear();
        self.cpu
            .get_mut()
            .gpu_gradient_steps(rect, g, o, (x0, x1), (y0, y1), &mut steps);
        // The table and the steps after it, staged together (the room was made above).
        let at = self.stage_words(&table);
        let from = self.stage_bytes(&steps);
        self.words = table;
        self.steps = steps;
        // Wrapping: the shader adds `y × w + x` back.
        let first = (y0 as u32).wrapping_mul(w as u32).wrapping_add(x0 as u32);
        Some((4, [at, from.wrapping_sub(first), w as u32, 0]))
    }

    /// Draws a path's coverage. Bounded complete paths are kept in local space; large or unsafe paths use the
    /// original clipped rasterizer. `false` when the CPU engine has to draw it.
    fn path_mask(&mut self, path: &[PathCmd], stroke: Option<u32>, color: Color) -> bool {
        if !self.cpu.get_mut().gpu_plain() {
            return false;
        }
        let (offset, clip) = self.cpu.get_mut().gpu_where();
        let Some(bounds) = kept::local_box(path, stroke, offset) else {
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| t.path_clipped += 1);
            let mut cut = core::mem::take(&mut self.cut);
            let ok =
                self.cut_path(path, stroke, &mut cut) && self.put_cut(&cut, color, (0, 0), clip);
            self.cut = cut;
            return ok;
        };
        let delta = (bounds[0] + offset.0, bounds[1] + offset.1);
        self.atlas_room();
        // Lent out while the engine draws with what it holds.
        let mut kept = core::mem::take(&mut self.kept);
        let key = kept.path_key(path, stroke);
        let ok =
            match kept.get_key(key) {
                Some(cut) => {
                    #[cfg(feature = "gpu-profile")]
                    self.trace_event(|t| t.path_hits += 1);
                    self.atlas_path(cut);
                    self.put_cut(cut, color, delta, clip)
                }
                None => {
                    #[cfg(feature = "gpu-profile")]
                    self.trace_event(|t| t.path_misses += 1);
                    let mut cut = core::mem::take(&mut self.cut);
                    cut.clear();
                    let spans = self.spans.get_mut();
                    #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
                    let begin = std::time::Instant::now();
                    let rasterized = self
                        .cpu
                        .get_mut()
                        .gpu_path_cover_at(
                            path,
                            stroke,
                            (-bounds[0], -bounds[1]),
                            (0, 0, bounds[2] - bounds[0], bounds[3] - bounds[1]),
                            spans,
                        )
                        .is_some();
                    #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
                    self.trace_event(|t| {
                        t.path_cover_ns = t.path_cover_ns.saturating_add(
                            begin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
                        );
                    });
                    let spans = core::mem::take(self.spans.get_mut());
                    #[cfg(feature = "gpu-profile")]
                    if rasterized {
                        self.trace_event(|t| {
                            t.add_path_work(spans.path_segments, spans.path_tile_pressure());
                        });
                    }
                    #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
                    let begin = std::time::Instant::now();
                    self.cut_runs(&spans.runs, &spans.alpha, &mut cut);
                    #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
                    self.trace_event(|t| {
                        t.path_cut_ns = t.path_cut_ns.saturating_add(
                            begin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
                        );
                    });
                    *self.spans.get_mut() = spans;
                    if rasterized {
                        self.atlas_path(&mut cut);
                    }
                    let ok = rasterized && self.put_cut(&cut, color, delta, clip);
                    if ok {
                        #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
                        let begin = std::time::Instant::now();
                        kept.keep_key(key, &cut);
                        #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
                        self.trace_event(|t| {
                            t.path_keep_ns = t.path_keep_ns.saturating_add(
                                begin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
                            );
                        });
                    }
                    self.cut = cut;
                    ok
                }
            };
        self.kept = kept;
        ok
    }

    /// Stages coverage once per atlas generation, to be uploaded before its first draw.
    fn atlas_path(&mut self, cut: &mut kept::Cut) {
        // Bound deferred bytes. A single larger mask keeps the immediate upload behavior.
        const BATCH_BYTES: usize = 256 * 1024;
        let Some(g) = self.glyphs.as_ref() else {
            return;
        };
        if cut
            .atlas
            .is_some_and(|(generation, _)| generation == g.atlas.generation)
        {
            return;
        }
        if g.atlas.exceeds_batch(cut.bytes.len(), BATCH_BYTES) {
            self.upload_atlas(&g.atlas);
        }
        let Some(g) = self.glyphs.as_mut() else {
            return;
        };
        cut.atlas = g.atlas.put(&cut.bytes).map(|at| (g.atlas.generation, at));
        if cut.bytes.len() > BATCH_BYTES
            && let Some(g) = self.glyphs.as_ref()
        {
            self.upload_atlas(&g.atlas);
        }
    }

    /// Rasterizes `path` into `cut`: its wholly covered rectangles, and its edges box by box. `false` when the CPU
    /// engine has to draw it.
    fn cut_path(&mut self, path: &[PathCmd], stroke: Option<u32>, cut: &mut kept::Cut) -> bool {
        cut.clear();
        let spans = self.spans.get_mut();
        if self
            .cpu
            .get_mut()
            .gpu_path_cover(path, stroke, spans)
            .is_none()
        {
            return false;
        }
        let spans = core::mem::take(self.spans.get_mut());
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| t.add_path_work(spans.path_segments, spans.path_tile_pressure()));
        self.cut_runs(&spans.runs, &spans.alpha, cut);
        *self.spans.get_mut() = spans;
        true
    }

    /// Adds `runs` (row, first column, length, where their alphas start in `alpha`, or `u32::MAX` wholly covered)
    /// to `cut`: rectangles wholly covered, and boxes of the others' bytes.
    fn cut_runs(&mut self, runs: &[(i32, i32, u32, u32)], alpha: &[u8], cut: &mut kept::Cut) {
        let split = self.split.get_mut();
        split.of(runs);
        cut.solids.extend_from_slice(&split.solids);
        for (k, &(b, _)) in split.boxes.iter().enumerate() {
            let w = (b[2] - b[0]) as usize;
            let from = cut.bytes.len();
            cut.bytes.resize(from + w * (b[3] - b[1]) as usize, 0);
            let room = &mut cut.bytes[from..];
            for &i in &split.order[split.first[k] as usize..split.first[k + 1] as usize] {
                let (y, x, n, at) = runs[i as usize];
                let to = (y - b[1]) as usize * w + (x - b[0]) as usize;
                room[to..to + n as usize].copy_from_slice(&alpha[at as usize..][..n as usize]);
            }
            cut.boxes.push(b);
        }
    }

    /// Puts a local cut at `delta`, cropping each piece to the current device clip.
    fn put_cut(&mut self, cut: &kept::Cut, color: Color, delta: (i64, i64), clip: Rect) -> bool {
        let crop = |b| crop_cut(b, delta, clip);
        let Some((area, _, _)) = crop(cut.area()) else {
            return true;
        };
        let Some(clips) = self.clips_near(area) else {
            return false;
        };
        self.put_drawn();
        for &piece in &cut.solids {
            let Some((area, _, _)) = crop(piece) else {
                continue;
            };
            self.pending.get_mut().path_quad(Quad {
                area,
                outer: area,
                inner: [0; 4],
                rads: [0, -1, 0, 0],
                paint: [straight(color), 0, 0, 0],
                clips: clips.0,
                clip_rads: clips.1,
                masks: self.masks_open,
            });
        }
        let kept = cut.atlas.map(|(_, at)| at);
        let mut from = 0;
        for &b in &cut.boxes {
            let (w, h) = ((b[2] - b[0]) as usize, (b[3] - b[1]) as usize);
            let n = w * h;
            if let Some((area, dx, dy)) = crop(b) {
                let cw = (area[2] - area[0]) as usize;
                let ch = (area[3] - area[1]) as usize;
                let (at, stride) = match kept {
                    Some(at) => (at + (from + dy * w + dx) as u32, w as u32),
                    None => {
                        let bytes = &cut.bytes[from..from + n];
                        let at = self.stage_mask(cw as u32, ch as u32, |mask| {
                            for (y, row) in mask.chunks_exact_mut(cw).enumerate() {
                                row.copy_from_slice(&bytes[(dy + y) * w + dx..][..cw]);
                            }
                        });
                        (at, cw as u32)
                    }
                };
                let q = self.make_mask_quad(area, (at, stride), color, clips);
                self.pending.get_mut().path_quad(q);
            }
            from += n;
        }
        true
    }

    /// Fills `shape` in `rect` (or strokes it `stroke` wide) in `g` as the CPU engine paints a coverage in a gradient:
    /// what it covers wholly as quads and its edges as masks, each pixel the colour `fill_gradient` of `rect` gives
    /// it. `false`, with nothing done, when the CPU engine has to draw it (or nothing of it shows).
    ///
    /// # Errors
    /// [`Error::TooComplex`] as the CPU engine gives it.
    fn shape_gradient(
        &mut self,
        rect: Rect,
        shape: Shape,
        stroke: Option<u32>,
        g: &Gradient,
    ) -> Result<bool, Error<Infallible>> {
        if !self.quads_ok() {
            return Ok(false);
        }
        let whole = cover::Shape {
            outer: round_rect(rect, 0),
            inner: None,
        };
        let Some(Some((placed, _, _))) = self.cpu.get_mut().gpu_placed(whole) else {
            return Ok(false);
        };
        let mut spans = core::mem::take(self.spans.get_mut());
        let covered = self
            .cpu
            .get_mut()
            .gpu_shape_cover(rect, shape, stroke, &mut spans);
        let mut cut = core::mem::take(&mut self.cut);
        cut.clear();
        self.cut_runs(&spans.runs, &spans.alpha, &mut cut);
        *self.spans.get_mut() = spans;
        let ok = covered.map(|()| self.put_gradient_cut(&cut, (rect, placed.outer), g));
        self.cut = cut;
        ok
    }

    /// Puts `cut` on in `g` over `rect` (`o`, it placed); `false`, with nothing done, when the GPU cannot.
    fn put_gradient_cut(
        &mut self,
        cut: &kept::Cut,
        (rect, o): (Rect, cover::RoundRect),
        g: &Gradient,
    ) -> bool {
        let area = cut.area();
        if area[0] >= area[2] || area[1] >= area[3] {
            return true;
        }
        let Some(clips) = self.clips_near(area) else {
            return false;
        };
        let (xs, ys) = (
            (i64::from(area[0]), i64::from(area[2])),
            (i64::from(area[1]), i64::from(area[3])),
        );
        let Some((kind, paint)) = self.gradient_paint(g, (rect, o), xs, ys, cut.bytes.len()) else {
            return false;
        };
        let masks = self.masks_open;
        let quad = |area: [i32; 4], inner: [i32; 4], mask: i32| Quad {
            area,
            outer: area,
            inner,
            rads: [0, -1, kind, mask],
            paint,
            clips: clips.0,
            clip_rads: clips.1,
            masks,
        };
        for &a in &cut.solids {
            let q = quad(a, [0; 4], 0);
            self.pending.get_mut().quad(q);
        }
        let mut from = 0;
        for &b in &cut.boxes {
            let (w, h) = ((b[2] - b[0]) as usize, (b[3] - b[1]) as usize);
            // Inside the room `gradient_paint` made: no draw between.
            let at = self.stage_bytes(&cut.bytes[from..from + w * h]);
            from += w * h;
            let q = quad(b, [at as i32, w as i32, 0, 0], 1);
            self.pending.get_mut().quad(q);
        }
        true
    }

    /// Draws `image` as `draw_image_in(image, rect)` (`fill` `None`) or `fill_image(rect, image, place, extend)`
    /// would, each pixel sampled on the GPU as the CPU engine samples it (nearest, bilinear or bicubic); `false`, with
    /// nothing done, when the CPU engine has to draw it.
    fn put_image(
        &mut self,
        image: &Image<'_>,
        rect: Rect,
        fill: Option<(Rect, fusuma_render::Extend)>,
    ) -> bool {
        if !self.quads_ok() {
            return false;
        }
        let plan = match self.cpu.get_mut().gpu_image(image, rect, fill) {
            None => return false,
            Some(None) => return true,
            Some(Some(plan)) => plan,
        };
        let sampling = plan.sampling;
        // Words a column or row takes: nearest and bilinear two, bicubic its four pixels and their four weights.
        let stride = match sampling {
            Sampling::Bicubic => 8,
            _ => 2,
        };
        let (w, h) = (image.width(), image.height());
        // Inside the clip, so inside the picture.
        let area = [plan.x.0, plan.y.0, plan.x.1, plan.y.1].map(|v| v as i32);
        let (cols, rows) = ((area[2] - area[0]) as usize, (area[3] - area[1]) as usize);
        let pixels = w as usize * h as usize;
        // A texture lent under the picture's id is read where it is; a picture with an id is kept in the atlas: its
        // pixels go up once. Either way only its columns and rows go up each draw.
        let outside = image
            .id()
            .filter(|id| self.outside.get(id).is_some_and(|o| o.size == (w, h)));
        let kept = match outside {
            Some(_) => Some(0),
            None => image.id().and_then(|id| self.keep_picture(id, image)),
        };
        let words = kept.map_or(pixels, |_| 0) + stride * (cols + rows);
        // A column's second pixel shares its word with the share, 8 bits above it.
        if w >= 1 << 24 || h >= 1 << 24 || words * 4 + 4 > self.room {
            return false;
        }
        let Some(clips) = self.clips_near(area) else {
            return false;
        };
        self.put_drawn();
        let mut room = core::mem::take(&mut self.words);
        room.clear();
        if kept.is_none() {
            room.extend(
                image
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| u32::from_le_bytes(*p)),
            );
        }
        let entry = |room: &mut Vec<u32>, axis: &sample::Axis, d: i64| match sampling {
            Sampling::Nearest => room.extend([axis.nearest(d), 0]),
            Sampling::Bilinear => {
                let (a, b, f) = axis.linear(d);
                room.extend([a, b | (f << 24)]);
            }
            Sampling::Bicubic => {
                // As `sample::sample`: the pixels before, at, after and two after the place, by Mitchell's weights
                // in 65536ths (signed, as their bits).
                let u = axis.place(d);
                let (i, w) = (u >> 8, sample::cubic((u & 255) as u32));
                room.extend((-1..3).map(|k| axis.index(i + k)));
                room.extend(w.map(|w| w as i32 as u32));
            }
        };
        for x in plan.x.0..plan.x.1 {
            entry(&mut room, &plan.ax, x);
        }
        for y in plan.y.0..plan.y.1 {
            entry(&mut room, &plan.ay, y);
        }
        let at = self.stage_words(&room);
        self.words = room;
        let (from, axes) = kept.map_or((at, at + pixels as u32), |k| (k, at));
        let pipe = outside.map_or(Pipe::Quad, Pipe::Outside);
        self.pending.get_mut().quad_in(
            pipe,
            Quad {
                area,
                outer: area,
                inner: [0; 4],
                rads: [0, -1, 3, 0],
                paint: [
                    from,
                    axes,
                    w,
                    u32::from(sampling == Sampling::Bilinear)
                        | u32::from(outside.is_some()) << 1
                        | u32::from(sampling == Sampling::Bicubic) << 2,
                ],
                clips: clips.0,
                clip_rads: clips.1,
                masks: self.masks_open,
            },
        );
        true
    }

    /// The word in the masks' buffer where the pixels of the picture kept as `id` start, placed in the atlas the first
    /// time; `None` when it is too large to keep or the atlas is lent out. Only between draws (it may empty the atlas).
    fn keep_picture(&mut self, id: u64, image: &Image<'_>) -> Option<u32> {
        let (w, h) = (image.width(), image.height());
        let bytes = image.rgba();
        if !self.glyphs.as_ref()?.atlas.keeps(bytes.len()) {
            return None;
        }
        let g = self.glyphs.as_mut()?;
        // The same id with another size is another picture (a promise broken): placed again.
        if let Some(&(at, kw, kh)) = g.atlas.pictures.get(&id)
            && (kw, kh) == (w, h)
        {
            return Some(at / 4);
        }
        self.atlas_room();
        self.upload_atlas(&self.glyphs.as_ref()?.atlas);
        let g = self.glyphs.as_mut()?;
        let at = g.atlas.put(bytes)?;
        g.atlas.pictures.insert(id, (at, w, h));
        if let Some(g) = self.glyphs.as_ref() {
            self.upload_atlas(&g.atlas);
        }
        Some(at / 4)
    }

    /// Draws with `f` on the CPU engine, its runs of one colour (shadows) caught and mixed on the GPU: those at one
    /// alpha as quads, the others as masks. Drawn by the CPU engine when the quads cannot draw now.
    fn sunk(
        &mut self,
        f: impl FnOnce(&mut Cpu) -> Result<(), Error<Infallible>>,
    ) -> Result<(), Error<Infallible>> {
        let size = self.cpu.get_mut().size();
        if !self.quads_ok()
            || self
                .clips_near([0, 0, size.w as i32, size.h as i32])
                .is_none()
        {
            return self.cpu(f);
        }
        self.put_drawn();
        let mut sink = self.sunk.take().unwrap_or_default();
        sink.clear();
        self.cpu.get_mut().run_sink = Some(sink);
        let r = self.cpu(f);
        let sink = self.cpu.get_mut().run_sink.take().unwrap_or_default();
        self.put_runs(&sink);
        self.sunk = Some(sink);
        r
    }

    /// Returns `None` without drawing if the conservative trial preflight rejects the call.
    #[cfg(feature = "gpu-shadow-cache-trial")]
    fn cached_shadow(
        &mut self,
        rect: Rect,
        radius: u32,
        shadow: Shadow,
    ) -> Option<Result<(), Error<Infallible>>> {
        self.shadow_cache.as_ref()?;
        let cpu = self.cpu.get_mut();
        if !cpu.gpu_plain() {
            return None;
        }
        let clip = cpu.plain_clip()?;
        let (offset, _) = cpu.gpu_where();
        let candidate = shadow_cache::Candidate::new(rect, radius, shadow, offset, clip)?;
        if !self.quads_ok() {
            return None;
        }
        let size = self.cpu.get_mut().size();
        self.clips_near([0, 0, size.w as i32, size.h as i32])?;
        self.put_drawn();
        if let Some(sink) = self.shadow_cache.as_mut()?.get(candidate, shadow.color) {
            self.put_runs(&sink);
            return Some(Ok(()));
        }
        let mut sink = self.sunk.take().unwrap_or_default();
        sink.clear();
        self.cpu.get_mut().run_sink = Some(sink);
        let result = self.cpu(|c| c.draw_shadow(rect, radius, shadow));
        let sink = self.cpu.get_mut().run_sink.take().unwrap_or_default();
        if result.is_ok()
            && let Some(cache) = &mut self.shadow_cache
        {
            cache.insert(candidate, &sink);
        }
        self.put_runs(&sink);
        self.sunk = Some(sink);
        Some(result)
    }

    /// Puts on the runs in `sink`, a colour at a time in the order drawn. They are inside the clip, and so inside the
    /// picture.
    fn put_runs(&mut self, sink: &RunSink) {
        let rounds = self.cpu.get_mut().rounds();
        let mut one = core::mem::take(&mut self.one);
        let mut cut = core::mem::take(&mut self.cut);
        let mut from = 0;
        while from < sink.runs.len() {
            let color = sink.runs[from].color;
            let to = sink.runs[from..]
                .iter()
                .position(|r| r.color != color)
                .map_or(sink.runs.len(), |n| from + n);
            let c = sink.colors[usize::from(color)];
            // At one alpha: rows of the same columns and alpha, one under the other, are one quad.
            let mut flats: Vec<[i32; 5]> = Vec::new();
            for r in sink.runs[from..to].iter().filter(|r| r.at == u32::MAX) {
                let (x1, a) = (r.x + r.n as i32, i32::from(r.flat));
                match flats
                    .iter_mut()
                    .rev()
                    .find(|f| f[0] == r.x && f[2] == x1 && f[3] == r.y)
                {
                    Some(f) if f[4] == a => f[3] += 1,
                    _ => flats.push([r.x, r.y, x1, r.y + 1, a]),
                }
            }
            for f in flats {
                let area = [f[0], f[1], f[2], f[3]];
                let clips = clips(rounds, area.map(i64::from)).unwrap_or(([[0; 4]; 2], [-1; 2]));
                self.pending.get_mut().quad(Quad {
                    area,
                    outer: area,
                    inner: [0; 4],
                    rads: [0, -1, 0, 0],
                    paint: [straight(Color { a: f[4] as u8, ..c }), 0, 0, 0],
                    clips: clips.0,
                    clip_rads: clips.1,
                    masks: self.masks_open,
                });
            }
            one.clear();
            one.extend(
                sink.runs[from..to]
                    .iter()
                    .filter(|r| r.at != u32::MAX)
                    .map(|r| (r.y, r.x, r.n, r.at)),
            );
            cut.clear();
            self.cut_runs(&one, &sink.alpha, &mut cut);
            let mut at = 0;
            for &b in &cut.boxes {
                let (w, h) = ((b[2] - b[0]) as u32, (b[3] - b[1]) as u32);
                let n = w as usize * h as usize;
                let bytes = &cut.bytes[at..at + n];
                at += n;
                let staged = self.stage_mask(w, h, |mask| mask.copy_from_slice(bytes));
                let clips = clips(rounds, b.map(i64::from)).unwrap_or(([[0; 4]; 2], [-1; 2]));
                // The colours are opaque: the alphas are in the runs.
                self.mask_quad(b, staged, c, clips);
            }
            from = to;
        }
        self.one = one;
        self.cut = cut;
    }

    /// Stages `bytes` in the masks' buffer right after what is there, without drawing what waits first; the byte
    /// they start at. The caller has made room.
    fn stage_bytes(&mut self, bytes: &[u8]) -> u32 {
        let room = self.mask_bytes.get_mut();
        let from = room.len();
        room.extend_from_slice(bytes);
        from as u32
    }

    /// Stages `words` (no more than the room for masks) in the masks' buffer; the word they start at.
    fn stage_words(&mut self, words: &[u32]) -> u32 {
        let n = words.len() * 4;
        if self.mask_bytes.get_mut().len().next_multiple_of(4) + n > self.room {
            self.draw_sprites();
        }
        let bytes = self.mask_bytes.get_mut();
        let from = bytes.len().next_multiple_of(4);
        bytes.resize(from, 0);
        bytes.extend_from_slice(bytemuck::cast_slice(words));
        (from / 4) as u32
    }

    /// The rounded clips, near `area`; `None` when a corner is too large for the GPU.
    fn clips_near(&mut self, area: [i32; 4]) -> Option<Clips> {
        clips(self.cpu.get_mut().rounds(), area.map(i64::from))
    }

    /// A quad mixing `color` at the coverage staged at `at` (`stage_mask`) over `area` (device pixels), inside the
    /// rounded clips `clips`.
    fn mask_quad(&mut self, area: [i32; 4], at: u32, color: Color, clips: Clips) {
        self.mask_quad_by(area, (at, (area[2] - area[0]) as u32), color, clips);
    }

    /// [`mask_quad`](Self::mask_quad) with the coverage's rows `stride` bytes apart from `at`.
    fn mask_quad_by(
        &mut self,
        area: [i32; 4],
        (at, stride): (u32, u32),
        color: Color,
        clips: Clips,
    ) {
        let quad = self.make_mask_quad(area, (at, stride), color, clips);
        self.pending.get_mut().quad(quad);
    }

    fn make_mask_quad(
        &self,
        area: [i32; 4],
        (at, stride): (u32, u32),
        color: Color,
        clips: Clips,
    ) -> Quad {
        Quad {
            area,
            outer: area,
            inner: [at as i32, stride as i32, 0, 0],
            rads: [0, -1, 0, 1],
            paint: [straight(color), 0, 0, 0],
            clips: clips.0,
            clip_rads: clips.1,
            masks: self.masks_open,
        }
    }

    /// Room for the coverage of a box `w` by `h` (no larger than the picture), zeroed and filled by `fill` (a row
    /// every `w` bytes); where it starts.
    fn stage_mask(&mut self, w: u32, h: u32, fill: impl FnOnce(&mut [u8])) -> u32 {
        let n = w as usize * h as usize;
        if self.mask_bytes.get_mut().len() + n > self.room {
            self.draw_sprites();
        }
        let bytes = self.mask_bytes.get_mut();
        let from = bytes.len();
        bytes.resize(from + n, 0);
        fill(&mut bytes[from..]);
        from as u32
    }

    /// Puts on the glyphs in `sink`, a quad each. They are inside the clip, and so inside the picture.
    fn put_glyphs(&mut self, sink: &mut GlyphSink) {
        self.upload_atlas(&sink.atlas);
        let rounds = self.cpu.get_mut().rounds();
        for &SunkGlyph {
            area,
            color,
            at,
            stride,
            kept,
            colored,
        } in &sink.glyphs
        {
            // A glyph is inside the clip: its clips are near it already.
            let clips = clips(rounds, area.map(i64::from)).unwrap_or(([[0; 4]; 2], [-1; 2]));
            if colored {
                // Each pixel its word: its coverage as the alpha of its colour.
                self.pending.get_mut().quad(Quad {
                    area,
                    outer: area,
                    inner: [0; 4],
                    rads: [0, -1, 5, 0],
                    paint: [0, at, stride, 0],
                    clips: clips.0,
                    clip_rads: clips.1,
                    masks: self.masks_open,
                });
                continue;
            }
            let at = if kept {
                at
            } else {
                let (w, h) = ((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
                // The sink holds its rows tightly already.
                let from = at as usize;
                self.stage_mask(w, h, |mask| {
                    mask.copy_from_slice(&sink.alpha[from..from + mask.len()]);
                })
            };
            self.mask_quad_by(area, (at, stride), color, clips);
        }
    }

    /// Sends what was placed in `atlas` to the GPU: it is there before the next submission's commands.
    fn upload_atlas(&self, atlas: &atlas::Atlas) {
        if let Some((at, bytes)) = atlas.upload() {
            #[cfg(all(feature = "gpu-profile", not(target_arch = "wasm32")))]
            let begin = std::time::Instant::now();
            self.queue.write_buffer(&self.masks, u64::from(at), bytes);
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| {
                t.atlas_uploads += 1;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    t.atlas_upload_ns =
                        t.atlas_upload_ns.saturating_add(
                            begin.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
                        );
                }
                t.atlas_bytes += bytes.len() as u64;
            });
            self.send(bytes.len());
            atlas.uploaded();
        }
    }

    /// Empties the atlas when it is nearly full, what waits drawn first. Only between draws.
    fn atlas_room(&mut self) {
        if self.glyphs.as_ref().is_some_and(|g| g.atlas.nearly_full()) {
            #[cfg(feature = "gpu-profile")]
            self.trace_event(|t| t.atlas_rotations += 1);
            self.draw_sprites();
            if let Some(g) = self.glyphs.as_mut() {
                g.atlas.empty();
            }
        }
    }

    /// Puts `colors` (straight `0xAARRGGBB`) in the atlas, in a row (`across`) or a column; where, or `None` when
    /// they do not fit.
    fn ramp(&self, colors: &[u32], across: bool) -> Option<(u32, u32)> {
        let n = colors.len() as u32;
        let (w, h) = if across { (n, 1) } else { (1, n) };
        let mut at = self.pending.borrow_mut().shelves.place(w, h);
        if at.is_none() {
            self.draw_sprites();
            at = self.pending.borrow_mut().shelves.place(w, h);
        }
        let at = at?;
        self.send(colors.len() * 4);
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| t.ramp_bytes += (colors.len() * 4) as u64);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: at.0,
                    y: at.1,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(colors),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        Some(at)
    }
}

/// `c` as it is, `0xAARRGGBB`.
fn straight(c: Color) -> u32 {
    (u32::from(c.a) << 24) | (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

/// `c` premultiplied, from 0 to 1.
fn premultiplied(c: Color) -> [f32; 4] {
    let a = f32::from(c.a) / 255.0;
    [
        f32::from(c.r) / 255.0 * a,
        f32::from(c.g) / 255.0 * a,
        f32::from(c.b) / 255.0 * a,
        a,
    ]
}

impl Probe for Gpu {
    fn pixel(&self, x: i32, y: i32) -> Option<Color> {
        let (w, h) = (self.target.width() as i32, self.target.height() as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        self.flush();
        self.read_back();
        let v = self.seen.borrow().as_ref()?[(y * w + x) as usize];
        Some(<crate::Rgba8 as crate::Pixel>::unpack(v))
    }
}

impl Renderer for Gpu {
    type Error = Error<Infallible>;

    fn size(&self) -> Size {
        self.cpu.borrow().size()
    }

    fn capabilities(&self) -> Capabilities {
        self.cpu.borrow().capabilities()
    }

    fn save(&mut self) -> Result<(), Self::Error> {
        self.cpu.get_mut().save()
    }

    fn restore(&mut self) -> Result<(), Self::Error> {
        self.cpu.get_mut().restore()
    }

    fn clip(&mut self, rect: Rect) -> Result<(), Self::Error> {
        self.cpu.get_mut().clip(rect)
    }

    fn shift_area(&mut self, rect: Rect, dy: i32) -> bool {
        let cpu = self.cpu.get_mut();
        if !cpu.gpu_plain() {
            return false;
        }
        let ((tx, ty), _) = cpu.gpu_where();
        let device = rect.translate(tx as i32, ty as i32);
        let surface = Rect::new(0, 0, self.target.width(), self.target.height());
        if device.is_empty() || device.intersect(&surface) != device {
            return false;
        }
        let by = dy.unsigned_abs();
        if by == 0 || by >= device.h {
            return true;
        }
        // Flush before the copy, and use a separate texture: wgpu does not permit a texture to be both
        // source and destination of a copy, even when the regions do not overlap.
        self.flush();
        let size = wgpu::Extent3d {
            width: device.w,
            height: device.h - by,
            depth_or_array_layers: 1,
        };
        let scratch = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sumie shift scratch"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sumie shift"),
            });
        let origin = |y| wgpu::TexelCopyTextureInfo {
            texture: &self.target,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: device.x as u32,
                y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        };
        let y = device.y as u32;
        let (from, to) = if dy > 0 { (y, y + by) } else { (y + by, y) };
        encoder.copy_texture_to_texture(origin(from), scratch.as_image_copy(), size);
        encoder.copy_texture_to_texture(scratch.as_image_copy(), origin(to), size);
        self.queue.submit([encoder.finish()]);
        *self.seen.get_mut() = None;
        true
    }

    fn will_draw(&mut self, rect: Rect) {
        self.cpu.get_mut().will_draw(rect);
    }

    fn translate(&mut self, dx: i32, dy: i32) -> Result<(), Self::Error> {
        self.cpu.get_mut().translate(dx, dy)
    }

    fn clip_rounded(&mut self, rect: Rect, radius: u32) -> Result<(), Self::Error> {
        self.cpu.get_mut().clip_rounded(rect, radius)
    }

    fn clip_path(&mut self, path: &[PathCmd]) -> Result<bool, Self::Error> {
        self.cpu.get_mut().clip_path(path)
    }

    fn transform(&mut self, to: Affine) -> Result<bool, Self::Error> {
        self.cpu.get_mut().transform(to)
    }

    fn draw_shader(
        &mut self,
        rect: Rect,
        radius: u32,
        shader: &dyn Shader,
        uniforms: Uniforms,
    ) -> Result<(), Self::Error> {
        // Its WGSL or its kernel on the GPU when it has one, else the Rust on the CPU engine, drawn as a sprite.
        let src = shader.wgsl().map(shade::Src::Function).or_else(|| {
            let (w, h) = (rect.w, rect.h);
            shader
                .kernel(&ShaderCx::new(w, h, &uniforms))
                .map(shade::Src::Kernel)
        });
        if let Some(src) = src {
            let shape = cover::Shape {
                outer: round_rect(rect, i64::from(radius) * 256),
                inner: None,
            };
            if self.quad(shape, Fill::Shader(src, uniforms)) {
                return Ok(());
            }
        }
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| {
            t.shader_cpu_fallbacks += 1;
            if src.is_some() {
                t.shader_cpu_gpu_path_unavailable += 1;
            } else {
                t.shader_cpu_no_gpu_implementation += 1;
            }
        });
        self.cpu(|c| c.draw_shader(rect, radius, shader, uniforms))
    }

    fn clear(&mut self, color: Color) -> Result<(), Self::Error> {
        // A plain clip is filled in place, as the CPU engine does; a shaped one is drawn over by its coverage.
        let Some(clip) = self.cpu.get_mut().plain_clip() else {
            return self.cpu(|c| c.clear(color));
        };
        let size = self.cpu.borrow().size();
        let full = Rect::new(0, 0, size.w, size.h);
        let area = clip.intersect(&full);
        if area.w == 0 || area.h == 0 {
            return Ok(());
        }
        self.put_drawn();
        self.pending.get_mut().sprite(Sprite {
            dst: [area.x as f32, area.y as f32, area.w as f32, area.h as f32],
            src: [0.0, 0.0, 1.0, 0.0],
            // A clear is the colour opaque, as on the CPU.
            tint: premultiplied(Color::rgb(color.r, color.g, color.b)),
            put: Put::Replace,
        });
        Ok(())
    }

    fn fill_rect(&mut self, rect: Rect, radius: u32, color: Color) -> Result<(), Self::Error> {
        let shape = cover::Shape {
            outer: round_rect(rect, i64::from(radius) * 256),
            inner: None,
        };
        if !rect.is_empty() && color.a > 0 && self.quad(shape, Fill::Solid(color)) {
            return Ok(());
        }
        self.cpu(|c| c.fill_rect(rect, radius, color))
    }

    fn stroke_rect(
        &mut self,
        rect: Rect,
        radius: u32,
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error> {
        // As the CPU engine draws it: a border as wide as half the box fills it, a square one is four bars, a rounded
        // one the ring between the outline and the outline drawn in by `width` with the radius less that.
        if !rect.is_empty() && width > 0 && color.a > 0 && self.quads_ok() {
            if width.saturating_mul(2) >= rect.w.min(rect.h) {
                return self.fill_rect(rect, radius, color);
            }
            if radius.min(rect.w / 2).min(rect.h / 2) == 0 {
                // Four bars: top and bottom full width, left and right between them.
                let side = rect.h - 2 * width;
                let bars = [
                    Rect::new(rect.x, rect.y, rect.w, width),
                    Rect::new(
                        rect.x,
                        rect.bottom().saturating_sub(width as i32),
                        rect.w,
                        width,
                    ),
                    Rect::new(rect.x, rect.y.saturating_add(width as i32), width, side),
                    Rect::new(
                        rect.right().saturating_sub(width as i32),
                        rect.y.saturating_add(width as i32),
                        width,
                        side,
                    ),
                ];
                for bar in bars {
                    self.fill_rect(bar, 0, color)?;
                }
                return Ok(());
            }
            if radius.min(rect.w / 2).min(rect.h / 2) > 0 {
                let outer = i64::from(radius) * 256;
                let ring = cover::Shape {
                    outer: round_rect(rect, outer),
                    inner: Some(round_rect(
                        rect.inset(width),
                        outer - i64::from(width) * 256,
                    )),
                };
                if self.quad(ring, Fill::Solid(color)) {
                    return Ok(());
                }
            }
        }
        self.cpu(|c| c.stroke_rect(rect, radius, width, color))
    }

    fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: u32,
        gradient: Gradient,
    ) -> Result<(), Self::Error> {
        let shape = cover::Shape {
            outer: round_rect(rect, i64::from(radius) * 256),
            inner: None,
        };
        if !rect.is_empty() && self.quad(shape, Fill::Gradient(&gradient, rect)) {
            return Ok(());
        }
        self.cpu(|c| c.fill_gradient(rect, radius, gradient))
    }

    fn draw_shadow(&mut self, rect: Rect, radius: u32, shadow: Shadow) -> Result<(), Self::Error> {
        #[cfg(feature = "gpu-shadow-cache-trial")]
        if let Some(result) = self.cached_shadow(rect, radius, shadow) {
            return result;
        }
        self.sunk(|c| c.draw_shadow(rect, radius, shadow))
    }

    fn draw_elevation(
        &mut self,
        rect: Rect,
        shape: Shape,
        key: Shadow,
        ambient: Shadow,
        cut: bool,
    ) -> Result<(), Self::Error> {
        self.sunk(|c| c.draw_elevation(rect, shape, key, ambient, cut))
    }

    fn draw_inner_shadow(
        &mut self,
        rect: Rect,
        shape: Shape,
        shadow: Shadow,
    ) -> Result<(), Self::Error> {
        self.sunk(|c| c.draw_inner_shadow(rect, shape, shadow))
    }

    fn fill_shape(&mut self, rect: Rect, shape: Shape, paint: Paint) -> Result<(), Self::Error> {
        // A box with one radius is a box and a gradient, as the CPU engine draws it.
        if self.quads_ok()
            && shape.uniform(rect).is_some()
            && !matches!(shape, Shape::Squircle { .. })
        {
            return fusuma_render::shape::fill(self, rect, shape, paint);
        }
        // Another shape (a squircle, corners of their own): its coverage, mixed on the GPU in one colour or each
        // pixel's of a gradient.
        match paint {
            Paint::Solid(_) => self.sunk(|c| c.fill_shape(rect, shape, paint)),
            Paint::Gradient(g) if self.shape_gradient(rect, shape, None, &g)? => Ok(()),
            Paint::Gradient(_) => self.cpu(|c| c.fill_shape(rect, shape, paint)),
        }
    }

    fn stroke_shape(
        &mut self,
        rect: Rect,
        shape: Shape,
        border: Border,
    ) -> Result<(), Self::Error> {
        let square = shape.uniform(rect).is_some() && !matches!(shape, Shape::Squircle { .. });
        let solid = matches!(border.paint, Paint::Solid(_));
        if self.quads_ok() && ((square && solid) || border.width == 0) {
            return fusuma_render::shape::stroke(self, rect, shape, border);
        }
        match border.paint {
            Paint::Solid(_) => self.sunk(|c| c.stroke_shape(rect, shape, border)),
            Paint::Gradient(g) if self.shape_gradient(rect, shape, Some(border.width), &g)? => {
                Ok(())
            }
            Paint::Gradient(_) => self.cpu(|c| c.stroke_shape(rect, shape, border)),
        }
    }

    fn push_layer(&mut self, rect: Rect, alpha: u8) -> Result<bool, Self::Error> {
        self.fade_layer(rect, alpha, BlendMode::Normal)
    }

    fn push_layer_blend(
        &mut self,
        rect: Rect,
        alpha: u8,
        mode: BlendMode,
    ) -> Result<bool, Self::Error> {
        self.fade_layer(rect, alpha, mode)
    }

    fn blur_backdrop(&mut self, rect: Rect, radius: u32, blur: u32) -> Result<bool, Self::Error> {
        // On the GPU: the area kept and cleared, an opaque white box drawn through the clips (which leaves their
        // coverage in its alpha), and the kept picture blurred and put over itself by that coverage. A blur of 0 is
        // one box of one pixel, the picture as it is, and an empty box has no area: both leave it as it is.
        //
        // The box covers the clip's box in device pixels, so it is drawn with no transform (the clips are in device
        // pixels already, a turned rectangle among them as a mask); inside more clips by a path than the quads take,
        // the CPU engine draws it and it goes on as a sprite, the same coverage. Nothing is read back.
        self.save()?;
        self.clip_rounded(rect, radius)?;
        let (area, (tx, ty)) = self.cpu.get_mut().gpu_clip();
        if !area.is_empty() {
            self.flush();
            let depth = self.open.len();
            self.fade
                .keep(&self.device, &self.queue, &self.target, (depth, area, true));
            let user = Rect::new(area.x - tx, area.y - ty, area.w, area.h);
            // The transform is back with the `restore` below.
            self.cpu.get_mut().gpu_untransform();
            self.fill_rect(user, 0, Color::rgb(255, 255, 255))?;
            self.flush();
            let (passes, reach) = fusuma_render::blur_passes(blur);
            self.fade.end(
                (&self.device, &self.queue, &self.target),
                (depth, area, area),
                fade::End::Backdrop { passes, reach },
                &[],
            );
        }
        self.restore().map(|()| true)
    }

    fn saturate_backdrop(
        &mut self,
        rect: Rect,
        radius: u32,
        amount: u16,
    ) -> Result<bool, Self::Error> {
        if amount == 1000 || rect.is_empty() {
            return Ok(true);
        }
        let Some(matrix) = gpu_matrix(Filter::Saturate(amount)) else {
            return Ok(false);
        };
        self.save()?;
        self.clip_rounded(rect, radius)?;
        let (area, (tx, ty)) = self.cpu.get_mut().gpu_clip();
        if !area.is_empty() {
            self.flush();
            let depth = self.open.len();
            self.fade
                .keep(&self.device, &self.queue, &self.target, (depth, area, true));
            let user = Rect::new(area.x - tx, area.y - ty, area.w, area.h);
            self.cpu.get_mut().gpu_untransform();
            self.fill_rect(user, 0, Color::WHITE)?;
            self.flush();
            self.fade.end(
                (&self.device, &self.queue, &self.target),
                (depth, area, area),
                fade::End::SaturateBackdrop(matrix),
                &[],
            );
        }
        self.restore().map(|()| true)
    }

    fn push_blur_layer(&mut self, rect: Rect, sigma: u32) -> Result<bool, Self::Error> {
        self.push_filter_layer(rect, Filter::Blur(sigma))
    }

    fn push_compose_layer(&mut self, rect: Rect, compose: Compose) -> Result<bool, Self::Error> {
        if compose == Compose::SrcOver {
            return self.fade_layer(rect, 255, BlendMode::Normal).map(|_| true);
        }
        self.alone_layer(rect, Alone::Compose(compose), fade::End::Compose(compose))
    }

    fn push_filter_layer(&mut self, rect: Rect, filter: Filter) -> Result<bool, Self::Error> {
        if let Filter::Opacity(a) = filter {
            let alpha = (u32::from(a.min(1000)) * 255 + 500) / 1000;
            return self.fade_layer(rect, alpha as u8, BlendMode::Normal);
        }
        let end = match filter {
            // A plain layer at full strength: it reports that it does nothing, as the CPU engine's.
            Filter::Blur(0) => return self.fade_layer(rect, 255, BlendMode::Normal),
            Filter::Blur(sigma) => fade::End::Blur(sigma),
            Filter::DropShadow {
                offset,
                sigma,
                color,
            } => fade::End::Shadow {
                offset,
                sigma,
                color,
            },
            _ => match gpu_matrix(filter) {
                Some(m) => fade::End::Color(m),
                // Every colour filter has a matrix that fits (`every_colour_filter_fits_the_gpu`): not reached; the
                // group would be drawn as it is, as a backend that cannot filter draws it.
                None => return self.fade_layer(rect, 255, BlendMode::Normal).map(|_| false),
            },
        };
        self.alone_layer(rect, Alone::Filter(filter), end)
    }

    fn push_mask_layer(&mut self, rect: Rect, alpha: &[u8]) -> Result<bool, Self::Error> {
        let fits = (rect.w as usize).checked_mul(rect.h as usize) == Some(alpha.len())
            && !alpha.is_empty();
        // Under a transform or with a mask of the wrong size the CPU engine opens a plain layer or a clip by the mask,
        // which keep nothing and which the GPU draws through: no copy.
        if !fits || !self.cpu.get_mut().gpu_plain() {
            let r = self.cpu.get_mut().push_mask_layer(rect, alpha);
            if r.is_ok() {
                self.open.push(Open::Nothing);
            }
            return r;
        }
        match self.cpu.get_mut().gpu_push_alone(rect, Alone::Mask)? {
            Some(crate::cpu::AloneArea { area, device, put }) => {
                self.flush();
                *self.seen.get_mut() = None;
                let depth = self.open.len();
                self.fade
                    .keep(&self.device, &self.queue, &self.target, (depth, area, true));
                self.open
                    .push(Open::Put(area, put, fade::End::Mask(device)));
                self.group_masks.push(alpha.to_vec());
                Ok(true)
            }
            // No area: as the CPU engine, the layer is ended and each thing masked as it is drawn (a clip by the mask).
            None => {
                self.cpu.get_mut().pop_layer()?;
                let r = self.cpu.get_mut().push_mask_layer(rect, alpha);
                if r.is_ok() {
                    self.open.push(Open::Nothing);
                }
                r
            }
        }
    }

    fn pop_layer(&mut self) -> Result<(), Self::Error> {
        *self.seen.get_mut() = None;
        self.cpu.get_mut().pop_layer()?;
        match self.open.pop() {
            Some(Open::Put(area, put, end)) => {
                self.flush();
                let depth = self.open.len();
                let mask = match end {
                    fade::End::Mask(_) => self.group_masks.pop().unwrap_or_default(),
                    _ => Vec::new(),
                };
                self.fade.end(
                    (&self.device, &self.queue, &self.target),
                    (depth, area, put),
                    end,
                    &mask,
                );
            }
            Some(Open::Nothing) | None => {}
        }
        Ok(())
    }

    fn fill_circle(&mut self, center: Point, radius: u32, color: Color) -> Result<(), Self::Error> {
        if color.a > 0 && self.quads_ok() {
            let Some(disc) = self.cpu.get_mut().circle_shape(center, radius) else {
                return Ok(());
            };
            if self.quad(disc, Fill::Solid(color)) {
                return Ok(());
            }
        }
        self.cpu(|c| c.fill_circle(center, radius, color))
    }

    fn fill_path(&mut self, path: &[PathCmd], color: Color) -> Result<(), Self::Error> {
        if color.a == 0 || (self.quads_ok() && self.path_mask(path, None, color)) {
            return Ok(());
        }
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| t.path_cpu_fallbacks += 1);
        self.cpu(|c| c.fill_path(path, color))
    }

    fn stroke_path(
        &mut self,
        path: &[PathCmd],
        width: u32,
        color: Color,
    ) -> Result<(), Self::Error> {
        if width == 0
            || color.a == 0
            || (self.quads_ok() && self.path_mask(path, Some(width), color))
        {
            return Ok(());
        }
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| t.path_cpu_fallbacks += 1);
        self.cpu(|c| c.stroke_path(path, width, color))
    }

    fn stroke_path_styled(
        &mut self,
        path: &[PathCmd],
        style: &fusuma_render::StrokeStyle<'_>,
        color: Color,
    ) -> Result<bool, Self::Error> {
        use fusuma_render::{StrokeCap, StrokeJoin};
        if style.cap == StrokeCap::Round
            && style.join == (StrokeJoin::Miter { limit: 4000 })
            && style.is_solid()
        {
            self.stroke_path(path, style.width, color)?;
            return Ok(true);
        }
        // Validate transparent no-ops on the CPU without constructing a potentially huge dash outline.
        if color.a == 0 {
            return self.cpu(|c| c.stroke_path_styled(path, style, color));
        }
        // The CPU builds the styled outline and its coverage; the GPU mixes the same coverage over its picture.
        if self.sync_masks() {
            let mut spans = core::mem::take(self.spans.get_mut());
            let covered = self
                .cpu
                .get_mut()
                .gpu_stroke_style_cover(path, style, &mut spans);
            let mut cut = core::mem::take(&mut self.cut);
            cut.clear();
            self.cut_runs(&spans.runs, &spans.alpha, &mut cut);
            *self.spans.get_mut() = spans;
            let clip = self.cpu.get_mut().gpu_where().1;
            let drawn = matches!(covered, Ok(true)) && self.put_cut(&cut, color, (0, 0), clip);
            self.cut = cut;
            if !covered? {
                return Ok(false);
            }
            if drawn {
                return Ok(true);
            }
        }
        // Clips the quad pipeline cannot represent use the general CPU fallback.
        self.cpu(|c| c.stroke_path_styled(path, style, color))
    }

    fn draw_text(&mut self, text: &str, at: Point, style: &TextStyle) -> Result<(), Self::Error> {
        let size = self.cpu.get_mut().size();
        if style.color.a == 0
            || !self.quads_ok()
            || self
                .clips_near([0, 0, size.w as i32, size.h as i32])
                .is_none()
        {
            return self.cpu(|c| c.draw_text(text, at, style));
        }
        // Glyphs go up as coverage, colour ones as a word a pixel, kept in the atlas and mixed on the GPU (a colour one
        // that does not fit the CPU engine draws, and it is put on after).
        self.put_drawn();
        self.atlas_room();
        if let Some(g) = self.glyphs.as_ref() {
            self.upload_atlas(&g.atlas);
        }
        let mut sink = self.glyphs.take().unwrap_or_default();
        sink.glyphs.clear();
        sink.alpha.clear();
        #[cfg(feature = "gpu-profile")]
        {
            sink.atlas_hits = 0;
            sink.atlas_misses = 0;
        }
        self.cpu.get_mut().glyph_sink = Some(sink);
        let r = self.cpu(|c| c.draw_text(text, at, style));
        let mut sink = self.cpu.get_mut().glyph_sink.take().unwrap_or_default();
        #[cfg(feature = "gpu-profile")]
        self.trace_event(|t| {
            t.glyph_atlas_hits += sink.atlas_hits;
            t.glyph_atlas_misses += sink.atlas_misses;
        });
        self.put_glyphs(&mut sink);
        self.glyphs = Some(sink);
        r
    }

    fn measure_text(&self, text: &str, style: &TextStyle) -> Size {
        self.cpu.borrow().measure_text(text, style)
    }

    fn measure_text_ink(
        &mut self,
        text: &str,
        at: Point,
        style: &TextStyle,
    ) -> Option<fusuma_render::TextInkMetrics> {
        self.cpu.get_mut().measure_text_ink(text, at, style)
    }

    fn caret_x(&self, text: &str, style: &TextStyle, at: usize) -> u32 {
        self.cpu.borrow().caret_x(text, style, at)
    }

    fn index_at(&self, text: &str, style: &TextStyle, x: i32) -> usize {
        self.cpu.borrow().index_at(text, style, x)
    }

    fn selection_spans(
        &self,
        text: &str,
        style: &TextStyle,
        lo: usize,
        hi: usize,
        out: &mut dyn FnMut(i32, i32),
    ) {
        self.cpu.borrow().selection_spans(text, style, lo, hi, out);
    }

    fn draw_image(&mut self, image: &Image<'_>, at: Point) -> Result<(), Self::Error> {
        let rect = Rect::new(at.x, at.y, image.width(), image.height());
        if self.put_image(image, rect, None) {
            return Ok(());
        }
        self.cpu(|c| c.draw_image(image, at))
    }

    fn draw_image_in(&mut self, image: &Image<'_>, rect: Rect) -> Result<(), Self::Error> {
        if self.put_image(image, rect, None) {
            return Ok(());
        }
        self.cpu(|c| c.draw_image_in(image, rect))
    }

    fn fill_image(
        &mut self,
        rect: Rect,
        image: &Image<'_>,
        place: Rect,
        extend: fusuma_render::Extend,
    ) -> Result<(), Self::Error> {
        if self.put_image(image, rect, Some((place, extend))) {
            return Ok(());
        }
        self.cpu(|c| c.fill_image(rect, image, place, extend))
    }
}

impl Gpu {
    /// Adds a font behind every font role (see [`Embedded::add_fallback_font`]).
    pub fn add_fallback_font(&mut self, data: &'static [u8]) -> bool {
        self.cpu.get_mut().add_fallback_font(data)
    }

    /// Draws the font roles with `set`'s families from now on.
    pub fn set_fonts(&mut self, set: fusuma_fonts::FontSet) {
        self.cpu.get_mut().set_fonts(set);
    }
}

#[cfg(all(test, feature = "gpu-compact-path-trial"))]
mod compact_path_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn path_work_saturates_independently() {
        let mut trace = GpuTrace {
            path_coverage_segments: u64::MAX - 2,
            path_coverage_tiles: u64::MAX - 1,
            ..GpuTrace::default()
        };
        trace.add_path_work(3, 5);
        assert_eq!(trace.path_coverage_segments, u64::MAX);
        assert_eq!(trace.path_coverage_tiles, u64::MAX);
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn path_work_counts_misses_and_clipped_rasterizations_not_hits() {
        let mut g = match Gpu::new(32, 32) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(_) => return,
        };
        let rect = |width, height| {
            [
                PathCmd::MoveTo(Point::new(0, 0)),
                PathCmd::LineTo(Point::new(width, 0)),
                PathCmd::LineTo(Point::new(width, height)),
                PathCmd::LineTo(Point::new(0, height)),
                PathCmd::Close,
            ]
        };
        let p = rect(8, 8);
        let before = g.trace();
        g.fill_path(&p, Color::WHITE).unwrap();
        let first = g.trace();
        assert_eq!(first.path_misses - before.path_misses, 1);
        assert_eq!(
            first.path_coverage_segments - before.path_coverage_segments,
            4
        );
        assert_eq!(first.path_coverage_tiles - before.path_coverage_tiles, 1);
        g.fill_path(&p, Color::WHITE).unwrap();
        let hit = g.trace();
        assert_eq!(hit.path_hits - first.path_hits, 1);
        assert_eq!(hit.path_coverage_segments, first.path_coverage_segments);
        assert_eq!(hit.path_coverage_tiles, first.path_coverage_tiles);
        g.fill_path(&rect(2000, 2000), Color::WHITE).unwrap();
        let clipped = g.trace();
        assert_eq!(clipped.path_clipped - hit.path_clipped, 1);
        assert_eq!(
            clipped.path_coverage_segments - hit.path_coverage_segments,
            4
        );
        assert_eq!(clipped.path_coverage_tiles - hit.path_coverage_tiles, 4);
    }

    #[test]
    fn regression_atlas_cycling_restages_kept_path_only_after_rotation() {
        let mut g = match Gpu::new(8, 8) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(e) => {
                std::eprintln!("atlas cycling test skipped: {e}");
                return;
            }
        };
        g.keep_at_most(64);
        let base = g.room as u32;
        let mut hot = kept::Cut {
            bytes: alloc::vec![3; 4],
            ..kept::Cut::default()
        };
        for generation in 0..3 {
            let before = g.sent();
            g.atlas_path(&mut hot);
            assert_eq!(hot.atlas, Some((generation, base)));
            g.atlas_path(&mut hot);
            assert_eq!(
                g.glyphs.as_ref().unwrap().atlas.upload().unwrap().1.len(),
                4
            );
            let mut fill = kept::Cut {
                bytes: alloc::vec![4; 52],
                ..kept::Cut::default()
            };
            g.atlas_path(&mut fill);
            g.atlas_room();
            assert_eq!(g.glyphs.as_ref().unwrap().atlas.generation, generation);
            let mut last = kept::Cut {
                bytes: alloc::vec![5; 4],
                ..kept::Cut::default()
            };
            g.atlas_path(&mut last);
            g.atlas_room();
            assert_eq!(g.glyphs.as_ref().unwrap().atlas.generation, generation + 1);
            assert_eq!(g.sent() - before, 60, "pending bytes go up before reset");
            assert!(g.glyphs.as_ref().unwrap().atlas.upload().is_none());
            // `hot` keeps its CPU coverage and old generation across the reset.
            assert_eq!(hot.atlas, Some((generation, base)));
        }
        let before = g.sent();
        g.atlas_path(&mut hot);
        assert_eq!(hot.atlas, Some((3, base)));
        g.flush();
        assert_eq!(g.sent() - before, 4);
        g.atlas_path(&mut hot);
        g.flush();
        assert_eq!(g.sent() - before, 4, "same-generation hit stays resident");
    }

    #[cfg(feature = "gpu-profile")]
    #[test]
    fn regression_atlas_path_budget_and_oversized_immediate_upload() {
        let mut g = match Gpu::new(8, 8) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(e) => {
                std::eprintln!("atlas budget test skipped: {e}");
                return;
            }
        };
        let before = g.trace();
        let mut one = kept::Cut {
            bytes: alloc::vec![3; 128 * 1024],
            ..kept::Cut::default()
        };
        let mut two = kept::Cut {
            bytes: alloc::vec![4; 128 * 1024],
            ..kept::Cut::default()
        };
        let mut three = kept::Cut {
            bytes: alloc::vec![5; 4],
            ..kept::Cut::default()
        };
        let mut large = kept::Cut {
            bytes: alloc::vec![6; 256 * 1024 + 4],
            ..kept::Cut::default()
        };
        g.atlas_path(&mut one);
        g.atlas_path(&mut two);
        assert_eq!(g.trace().atlas_uploads - before.atlas_uploads, 0);
        g.atlas_path(&mut three);
        assert_eq!(g.trace().atlas_uploads - before.atlas_uploads, 1);
        assert_eq!(g.trace().atlas_bytes - before.atlas_bytes, 256 * 1024);
        g.atlas_path(&mut large);
        assert_eq!(g.trace().atlas_uploads - before.atlas_uploads, 3);
        assert_eq!(g.trace().atlas_bytes - before.atlas_bytes, 512 * 1024 + 8);
        assert!(
            one.atlas.is_some()
                && two.atlas.is_some()
                && three.atlas.is_some()
                && large.atlas.is_some()
        );
        g.flush();
        assert_eq!(g.trace().atlas_uploads - before.atlas_uploads, 3);
    }

    // Advance the counter to rollover without billions of clips. Neither the stored GPU
    // mask nor its serial is edited, so the fixture exercises rollover invalidation itself.
    fn rollover_collision(nested: bool) {
        let mut g = match Gpu::new(64, 64) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(e) => {
                std::eprintln!("clip rollover test skipped: {e}");
                return;
            }
        };
        let a = [
            PathCmd::MoveTo(Point::new(2, 2)),
            PathCmd::LineTo(Point::new(60, 2)),
            PathCmd::LineTo(Point::new(2, 60)),
            PathCmd::Close,
        ];
        let b = [
            PathCmd::MoveTo(Point::new(60, 60)),
            PathCmd::LineTo(Point::new(2, 60)),
            PathCmd::LineTo(Point::new(60, 2)),
            PathCmd::Close,
        ];
        let open = |g: &mut Gpu, path: &[PathCmd]| {
            g.clear(Color::BLACK).unwrap();
            if nested {
                g.save().unwrap();
                let parent = [
                    PathCmd::MoveTo(Point::new(0, 0)),
                    PathCmd::LineTo(Point::new(64, 0)),
                    PathCmd::LineTo(Point::new(32, 64)),
                    PathCmd::Close,
                ];
                assert!(g.clip_path(&parent).unwrap());
            }
            g.save().unwrap();
            g.cpu.get_mut().test_set_mask_serial(u32::MAX);
            assert!(g.clip_path(path).unwrap());
        };
        let close = |g: &mut Gpu| {
            g.restore().unwrap();
            if nested {
                g.restore().unwrap();
            }
        };
        let layer = usize::from(nested);
        open(&mut g, &a);
        let (old_id, old_area, old_alpha) = {
            let cpu = g.cpu.borrow();
            let (id, area, alpha, _) = cpu.gpu_masks().nth(layer).unwrap();
            (id, area, alpha.to_vec())
        };
        g.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::WHITE)
            .unwrap();
        g.flush();
        assert!(
            !g.cpu.get_mut().take_mask_serial_wrap(),
            "synchronization must consume the wrap signal"
        );
        let old_pixels = g.read();
        assert_eq!(g.mask_layers[layer], Some(old_id));
        close(&mut g);

        open(&mut g, &b);
        let (new_id, new_area, new_alpha) = {
            let cpu = g.cpu.borrow();
            let (id, area, alpha, _) = cpu.gpu_masks().nth(layer).unwrap();
            (id, area, alpha.to_vec())
        };
        assert_eq!(old_area, new_area);
        assert_ne!(old_alpha, new_alpha);
        assert_eq!(old_id, 0);
        assert_eq!(
            old_id, new_id,
            "the CPU counter must wrap to the resident tag"
        );
        assert_eq!(g.mask_layers[layer], Some(old_id));
        // Another clip may be opened and restored before any GPU synchronization.
        // Its nonzero serial must not erase the earlier wrap notification.
        g.save().unwrap();
        assert!(g.clip_path(&a).unwrap());
        g.restore().unwrap();
        assert_eq!(g.cpu.borrow().gpu_masks().nth(layer).unwrap().0, new_id);
        g.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::WHITE)
            .unwrap();
        g.flush();
        let collided = g.read();
        close(&mut g);

        // Same renderer, adapter, mask B and draw; force a cold upload for the reference.
        open(&mut g, &b);
        g.mask_layers[layer] = None;
        g.fill_rect(Rect::new(0, 0, 64, 64), 0, Color::WHITE)
            .unwrap();
        g.flush();
        let fresh = g.read();
        close(&mut g);
        assert_ne!(old_pixels, fresh, "fixture must distinguish the two clips");
        assert!(
            collided == fresh,
            "serial collision reused different clip coverage"
        );
    }

    #[test]
    fn regression_root_clip_serial_collision_uses_current_coverage() {
        rollover_collision(false);
    }

    #[test]
    fn regression_nested_clip_serial_collision_uses_current_coverage() {
        rollover_collision(true);
    }

    #[test]
    fn regression_clip_serial_collision_preserves_queued_draw_order() {
        let mut g = match Gpu::new(64, 64) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(e) => {
                std::eprintln!("queued clip rollover test skipped: {e}");
                return;
            }
        };
        let a = [
            PathCmd::MoveTo(Point::new(2, 2)),
            PathCmd::LineTo(Point::new(60, 2)),
            PathCmd::LineTo(Point::new(2, 60)),
            PathCmd::Close,
        ];
        let b = [
            PathCmd::MoveTo(Point::new(60, 60)),
            PathCmd::LineTo(Point::new(2, 60)),
            PathCmd::LineTo(Point::new(60, 2)),
            PathCmd::Close,
        ];
        let scene = |g: &mut Gpu, cold: bool| {
            g.clear(Color::BLACK).unwrap();
            for (path, color) in [(&a, Color::rgb(255, 0, 0)), (&b, Color::rgb(0, 255, 0))] {
                g.save().unwrap();
                g.cpu.get_mut().test_set_mask_serial(u32::MAX);
                assert!(g.clip_path(path).unwrap());
                if cold {
                    g.mask_layers[0] = None;
                    g.root_clip = None;
                }
                g.fill_rect(Rect::new(0, 0, 64, 64), 0, color).unwrap();
                g.restore().unwrap();
                if cold {
                    g.flush();
                }
            }
            g.flush();
            g.read()
        };
        let queued = scene(&mut g, false);
        let sequential = scene(&mut g, true);
        assert!(
            queued == sequential,
            "rollover changed pending draw ordering"
        );
    }

    #[test]
    #[ignore = "GPU atlas frame benchmark, run by hand"]
    fn atlas_frame_distribution() {
        use fusuma_render::TextStyle;
        use std::time::Instant;
        for capacity in [32 << 10, 64 << 10, 128 << 10] {
            let mut g = match Gpu::new(320, 180) {
                Ok(g) => g,
                Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
                Err(e) => {
                    std::eprintln!("atlas benchmark skipped: {e}");
                    return;
                }
            };
            g.keep_at_most(capacity);
            let mut times = Vec::new();
            let mut cleared = Vec::new();
            let mut ordinary = Vec::new();
            let mut bytes = 0u64;
            let mut generations = 0u32;
            let text = "Sphinx 0123456789 AaBbCcDd";
            for i in 0..360u32 {
                let generation_before = g.glyphs.as_ref().unwrap().atlas.generation;
                let sent = g.sent();
                let start = Instant::now();
                g.clear(Color::BLACK).unwrap();
                g.draw_text(
                    "Hot line 012345",
                    Point::new(0, 0),
                    &TextStyle::new(20, Color::WHITE),
                )
                .unwrap();
                g.draw_text(
                    text,
                    Point::new(0, 45),
                    &TextStyle::new(16 + i % 24, Color::WHITE),
                )
                .unwrap();
                let after = g.sent();
                g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1e6;
                if i >= 60 {
                    times.push(elapsed);
                    bytes += after - sent;
                    let changes = g
                        .glyphs
                        .as_ref()
                        .unwrap()
                        .atlas
                        .generation
                        .wrapping_sub(generation_before);
                    generations += changes;
                    if changes > 0 {
                        cleared.push(elapsed);
                    } else {
                        ordinary.push(elapsed);
                    }
                }
            }
            times.sort_by(f64::total_cmp);
            cleared.sort_by(f64::total_cmp);
            ordinary.sort_by(f64::total_cmp);
            let median = |v: &[f64]| if v.is_empty() { 0.0 } else { v[v.len() / 2] };
            std::println!(
                "atlas capacity {capacity} samples {} median {:.1} p95 {:.1} p99 {:.1} max {:.1} us bytes {bytes} generations {generations} clear_median {:.1} ordinary_median {:.1} readbacks {}",
                times.len(),
                times[times.len() / 2],
                times[times.len() * 95 / 100],
                times[times.len() * 99 / 100],
                times[times.len() - 1],
                median(&cleared),
                median(&ordinary),
                g.read_backs()
            );
        }
    }

    #[test]
    #[ignore = "GPU path-cache frame benchmark, run by hand"]
    fn path_cache_frame_distribution() {
        use std::time::Instant;
        let paths: Vec<Vec<PathCmd>> = (0..=64)
            .map(|seed| {
                let mut path = alloc::vec![PathCmd::MoveTo(Point::new(seed, 0))];
                for i in 0..96 {
                    path.push(PathCmd::LineTo(Point::new(1000, i * 10 + 3)));
                    path.push(PathCmd::LineTo(Point::new(0, i * 10 + 8)));
                }
                path.push(PathCmd::Close);
                path
            })
            .collect();
        for (label, count) in [("0.9x", 29usize), ("1.1x", 36), ("2x", 64)] {
            let mut g = match Gpu::new(64, 64) {
                Ok(g) => g,
                Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
                Err(e) => {
                    std::eprintln!("path benchmark skipped: {e}");
                    return;
                }
            };
            // Disable the separate GPU atlas to isolate the CPU path-cache policy.
            g.keep_at_most(0);
            let mut times = Vec::new();
            let (mut bytes, mut hits) = (0u64, 0usize);
            for i in 0..360usize {
                let before_hits = g.kept.hits;
                let sent = g.sent();
                let start = Instant::now();
                g.clear(Color::BLACK).unwrap();
                g.fill_path(&paths[0], Color::rgb(10, 160, 240)).unwrap();
                g.fill_path(&paths[1 + i % count], Color::rgb(240, 150, 10))
                    .unwrap();
                let after = g.sent();
                g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1e6;
                if i >= 60 {
                    times.push(elapsed);
                    hits += g.kept.hits - before_hits;
                    bytes += after - sent;
                }
            }
            times.sort_by(f64::total_cmp);
            let usage = g.kept.benchmark_usage();
            let reads = g.read_backs();
            let checksum = g
                .read()
                .iter()
                .fold(0u64, |a, &p| a.wrapping_mul(31).wrapping_add(u64::from(p)));
            std::println!(
                "path {label} samples {} median {:.1} p95 {:.1} p99 {:.1} max {:.1} us bytes {bytes} hits {hits}/{} entries {} kept_bytes {} readbacks {reads} checksum {checksum:016x}",
                times.len(),
                times[times.len() / 2],
                times[times.len() * 95 / 100],
                times[times.len() * 99 / 100],
                times[times.len() - 1],
                times.len() * 2,
                usage.0,
                usage.1
            );
        }
    }

    #[test]
    fn regression_path_cache_pressure_preserves_hot_coverage_and_pixels() {
        use fusuma_render::Probe;
        let mut g = match Gpu::new(32, 32) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(_) => return,
        };
        g.keep_at_most(0);
        let mut c = crate::new(32, 32).unwrap();
        let make = |seed| {
            let mut path = alloc::vec![PathCmd::MoveTo(Point::new(seed, 0))];
            for i in 0..96 {
                path.push(PathCmd::LineTo(Point::new(1000, i * 10 + 3)));
                path.push(PathCmd::LineTo(Point::new(0, i * 10 + 8)));
            }
            path.push(PathCmd::Close);
            path
        };
        let hot = make(0);
        for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
            r.fill_path(&hot, Color::WHITE).unwrap();
        }
        let before = g.kept.hits;
        for seed in 1..=36 {
            let cold = make(seed);
            for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
                r.clear(Color::BLACK).unwrap();
                r.fill_path(&cold, Color::rgb(10, 160, 240)).unwrap();
                r.fill_path(&hot, Color::rgb(240, 150, 10)).unwrap();
            }
        }
        assert_eq!(
            g.kept.hits - before,
            36,
            "hot path stays cached through pressure"
        );
        let cached = g.kept.get(&hot, None).unwrap().clone();
        let pixels = g.read();
        // Recompute both paths on the same adapter, with no kept coverage. The complete image and coverage must be
        // identical: this tests eviction and reuse without conflating them with device-specific fixed blending.
        g.kept = kept::Kept::default();
        g.clear(Color::BLACK).unwrap();
        g.fill_path(&make(36), Color::rgb(10, 160, 240)).unwrap();
        g.fill_path(&hot, Color::rgb(240, 150, 10)).unwrap();
        let fresh = g.kept.get(&hot, None).unwrap();
        assert_eq!(cached.solids, fresh.solids);
        assert_eq!(cached.boxes, fresh.boxes);
        assert_eq!(cached.bytes, fresh.bytes);
        assert_eq!(pixels, g.read(), "cached and recomputed GPU pictures");
        // Independent, pinned CPU reference at the WARP failure point. Only adapters whose blend probe is exact
        // promise the full CPU picture to the bit (WARP and lavapipe have documented fixed-blend differences).
        let p = c.pixel(9, 7).unwrap();
        assert_eq!((p.r, p.g, p.b, p.a), (229, 143, 10, 255));
        if g.blends_exactly().expect("blend probe readback") {
            for y in 0..32 {
                for x in 0..32 {
                    let p = c.pixel(x, y).unwrap();
                    let expected = u32::from(p.a) << 24
                        | u32::from(p.r) << 16
                        | u32::from(p.g) << 8
                        | u32::from(p.b);
                    assert_eq!(pixels[(y * 32 + x) as usize], expected, "{x},{y}");
                }
            }
        }
    }

    #[test]
    fn regression_translated_path_hits_the_same_cache_entry() {
        use fusuma_render::Probe;
        let mut g = match Gpu::new(64, 64) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(_) => return,
        };
        let mut c = crate::new(64, 64).unwrap();
        let path = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::CubicTo(Point::new(39, -9), Point::new(42, 42), Point::new(4, 33)),
            PathCmd::LineTo(Point::new(0, 0)),
            PathCmd::Close,
        ];
        for (x, y, clip) in [
            (-22, -9, Rect::new(0, 0, 64, 64)),
            (4, 5, Rect::new(10, 12, 20, 30)),
            (27, 21, Rect::new(0, 0, 64, 64)),
            (50, 45, Rect::new(20, 20, 30, 30)),
        ] {
            for r in [&mut g as &mut dyn Renderer<Error = _>, &mut c] {
                r.save().unwrap();
                r.clip_rounded(clip, 3).unwrap();
                r.translate(x, y).unwrap();
                r.fill_path(&path, Color::rgba(100, 40, 200, 190)).unwrap();
                r.stroke_path(&path, 5, Color::rgba(20, 200, 60, 170))
                    .unwrap();
                r.restore().unwrap();
            }
            if x == -22 {
                assert!(
                    g.kept.get(&path, None).unwrap().atlas.is_some(),
                    "fill uploaded on first draw"
                );
                assert!(
                    g.kept.get(&path, Some(5)).unwrap().atlas.is_some(),
                    "stroke uploaded on first draw"
                );
            }
        }
        assert_eq!(
            g.kept.hits, 8,
            "two inspection hits and two paths reused at three translations"
        );
        if g.blends_exactly() == Some(true) {
            for y in 0..64 {
                for x in 0..64 {
                    assert_eq!(g.pixel(x, y), c.pixel(x, y), "at {x},{y}");
                }
            }
        }
        let first = g.kept.get(&path, None).unwrap().atlas.unwrap();
        g.fill_path(&path, Color::WHITE).unwrap();
        assert_eq!(
            g.kept.get(&path, None).unwrap().atlas,
            Some(first),
            "a hit must not upload again"
        );
        g.flush();
        g.glyphs.as_mut().unwrap().atlas.empty();
        g.fill_path(&path, Color::WHITE).unwrap();
        let renewed = g.kept.get(&path, None).unwrap().atlas.unwrap();
        assert_ne!(
            renewed.0, first.0,
            "an emptied atlas must receive the coverage again"
        );
        g.keep_at_most(0);
        assert!(
            g.kept.get(&path, None).is_none(),
            "replacing the atlas forgets old locations"
        );
    }

    #[test]
    fn regression_cut_crop_rejects_touching_and_disjoint_edges() {
        let b = [0, 0, 2, 2];
        for clip in [
            Rect::new(2, 0, 1, 2),
            Rect::new(0, 2, 2, 1),
            Rect::new(3, 0, 1, 2),
            Rect::new(0, 3, 2, 1),
        ] {
            assert_eq!(crop_cut(b, (0, 0), clip), None);
        }
        assert_eq!(
            crop_cut(b, (4, 6), Rect::new(5, 7, 2, 2)),
            Some(([5, 7, 6, 8], 1, 1))
        );
    }

    #[test]
    fn regression_cached_stroke_box_contains_the_complete_outline() {
        let mut c = crate::new(32, 32).unwrap();
        let mut spans = Spans::default();
        let mut seed = 7u32;
        let mut point = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = ((seed >> 16) % 17) as i32 - 8;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            Point::new(x, ((seed >> 16) % 17) as i32 - 8)
        };
        for _ in 0..500 {
            let path = [
                PathCmd::MoveTo(point()),
                PathCmd::CubicTo(point(), point(), point()),
                PathCmd::LineTo(point()),
                PathCmd::LineTo(point()),
            ];
            let b = kept::local_box(&path, Some(40), (0, 0)).unwrap();
            c.gpu_path_cover_at(
                &path,
                Some(40),
                (0, 0),
                (-1000, -1000, 1000, 1000),
                &mut spans,
            )
            .unwrap();
            let a = spans.area;
            assert!(
                i64::from(a.0) >= b[0]
                    && i64::from(a.1) >= b[1]
                    && i64::from(a.2) <= b[2]
                    && i64::from(a.3) <= b[3],
                "{path:?} {b:?} {a:?}"
            );
        }
    }

    #[test]
    fn regression_local_path_cache_refuses_a_truncated_outline() {
        let mut c = crate::new(32, 32).unwrap();
        let path = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(10, 10)),
        ];
        let mut spans = Spans::default();
        assert_eq!(
            c.gpu_path_cover_at(&path, Some(4), (0, 0), (0, 0, 1, 1), &mut spans),
            None
        );
        assert_eq!(
            c.gpu_path_cover_at(&path, Some(4), (0, 0), (-20, -20, 20, 20), &mut spans),
            Some(())
        );
    }

    #[test]
    fn regression_clipped_path_coverage_reports_real_device_bounds() {
        let mut c = crate::new(32, 32).unwrap();
        c.clip_rounded(Rect::new(10, 12, 8, 9), 0).unwrap();
        let path = [
            PathCmd::MoveTo(Point::new(-2000, -2000)),
            PathCmd::LineTo(Point::new(2000, -2000)),
            PathCmd::LineTo(Point::new(2000, 2000)),
            PathCmd::LineTo(Point::new(-2000, 2000)),
            PathCmd::Close,
        ];
        let mut spans = Spans::default();
        assert_eq!(c.gpu_path_cover(&path, None, &mut spans), Some(()));
        assert_eq!(spans.area, (10, 12, 18, 21));
        assert!(!spans.runs.is_empty());
        let invalid = [PathCmd::MoveTo(Point::new(i32::MAX, 0))];
        assert_eq!(c.gpu_path_cover(&invalid, None, &mut spans), None);
        assert!(spans.runs.is_empty());
    }

    #[test]
    fn regression_uncacheable_path_falls_back_and_touching_cuts_are_empty() {
        let mut g = match Gpu::new(32, 32) {
            Ok(g) => g,
            Err(e) if std::env::var_os("SUMIE_GPU_REQUIRED").is_some() => panic!("{e}"),
            Err(_) => return,
        };
        let invalid = [PathCmd::MoveTo(Point::new(i32::MAX, 0))];
        assert!(!g.path_mask(&invalid, None, Color::WHITE));
        let cut = kept::Cut {
            boxes: alloc::vec![[0, 0, 2, 2]],
            bytes: alloc::vec![255; 4],
            ..kept::Cut::default()
        };
        assert!(g.put_cut(&cut, Color::WHITE, (0, 0), Rect::new(2, 0, 1, 2)));
        assert!(g.put_cut(&cut, Color::WHITE, (0, 0), Rect::new(0, 2, 2, 1)));
        assert!(g.pending.borrow().quads.is_empty());
        assert!(g.put_cut(&cut, Color::WHITE, (4, 6), Rect::new(4, 6, 2, 2)));
        let path = [
            PathCmd::MoveTo(Point::new(-2000, -2000)),
            PathCmd::LineTo(Point::new(2000, -2000)),
            PathCmd::LineTo(Point::new(2000, 2000)),
            PathCmd::LineTo(Point::new(-2000, 2000)),
            PathCmd::Close,
        ];
        assert!(g.path_mask(&path, None, Color::WHITE));
        use fusuma_render::Probe;
        assert_eq!(g.pixel(16, 16), Some(Color::WHITE));
        assert_eq!(g.kept.hits, 0);
    }

    /// An error the device reported while the engine was made is the engine's error, whatever was made.
    #[test]
    fn an_error_while_the_engine_is_made_is_a_shaders_error() {
        let error = || wgpu::Error::Validation {
            source: alloc::boxed::Box::new(core::fmt::Error),
            description: "FXC gave up".into(),
        };
        let made = checked(Err(GpuError::BadSize), Some(error()));
        assert!(
            matches!(made, Err(GpuError::Shaders(ref e)) if e.contains("FXC gave up")),
            "{made:?}"
        );
        assert!(
            alloc::string::ToString::to_string(&made.unwrap_err())
                .starts_with("the GPU would not make sumie's pipelines")
        );
        assert_eq!(
            checked(Err(GpuError::NoAdapter), None).err(),
            Some(GpuError::NoAdapter)
        );
    }
}
