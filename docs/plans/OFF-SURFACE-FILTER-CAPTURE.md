# CPU filter capture beyond the destination

## Observed limitation and production trace

A fully off-surface source can cast a shifted shadow onto the destination. The
current CPU filter layer loses that contribution. The independent padded-target
control in `tests/effect_surface_fence.rs` establishes one left-edge example;
`tests/off_surface_shadow_trace.rs` exercises all four edges, an output clip,
and an in-surface reference. These tests deliberately record **current** output
and should be inverted to padded-reference equality when a real fix lands.
Neither the surface-aware bounds fence nor rejecting a planner optimization
repairs the underlying renderer. GPU behavior is a separate qualification.

## Why a rectangle expansion is not a fix

`Embedded::push_alone` saves destination pixels through `push_layer_kept`,
clears that same `T`, and captures the group by drawing into `T` itself.
`clip_grown` first intersects with `Rect::new(0, 0, size.w, size.h)`.
`Frame::read_row` rejects a negative or otherwise out-of-frame source, whereas
`Frame::put_colors` clips writes to the framebuffer. At pop, `alone_back`
reads the group from `T`, applies the filter and restores/composites the saved
rows. Allowing a negative `area` or growing only the state clip therefore
cannot capture the missing pixels and can break layer saving/restoration.

Drawing also goes through distinct `DrawTarget::fill_solid`, `blend_span`,
`blend_row`, `blend_colors`, `put_colors`, and raster/transform paths. Redirecting
only one primitive to a scratch buffer misses others. Existing path masks and
rounded clips are maintained in device coordinates; they must not be silently
reinterpreted in scratch coordinates. A generic `Embedded<T, L>` cannot simply
replace its `T` with an unrelated framebuffer after `push_filter_layer`.
Nested groups and callers' `save`/`restore` can interleave with layer lifetime.

## Explicit zero-blur pixel pilot

`effect_capture::Scratch::composite_shifted_shadow` is an explicit, caller-invoked
CPU RGBA8 primitive, not a renderer integration. Given already captured complete
premultiplied foreground pixels and a rectangular output clip, it composites the
zero-sigma shifted shadow and then foreground into a caller-owned tightly packed
surface. It uses the CPU filter's tint arithmetic and framebuffer blend rounding.
The declared output must contain the complete foreground and shifted footprint;
invalid coordinates, insufficient footprint or short destination reject before
destination mutation. The scratch plane is unchanged. No allocation, callback,
blur, transforms, nested layers, path masks, target redirection, RGB565, or
fallback routing is provided. The caller must enforce these restrictions and
capture all foreground first; this function cannot verify scene completeness.

Standalone tests compare four off-surface edges, a corner and an overlapping
in-surface case to an independently translated padded two-pass reference, with
translucent input and shadow and a smaller output clip. They verify failure
atomicity for several offsets and short destination storage. These are unit-level
pixel controls, not `Embedded` integration, GPU parity or a performance result.
The general off-surface filter-layer bug above **remains open**.

## Explicit solid-rectangle renderer caller

`Embedded<Frame32<_>>::draw_captured_rect_shadow` now explicitly captures a
single unrounded solid rectangle, including translucent or transparent colours,
in caller-supplied RGBA8 scratch and
composites its zero-sigma shadow, followed by its foreground, directly to the
framebuffer. Complete source pixels may lie outside the destination. The
current rectangular output clip is preserved; no other existing drawing or
filter-layer routing is changed. Unsupported state (including translation,
transforms, masks, rounded clips and open layers), unrepresentable or empty
bounds, invisible output and short scratch return
`false` before modifying either scratch or the framebuffer. This is not a
fallback: callers must explicitly choose a suitable alternative when it rejects.

The production `Embedded`/`Frame32` caller was built directly from this source
with Rust 1.90 and 1.100, using freshly compiled locally cached dependency
sources, and four named integration tests passed on both; the installed Rust
1.100 build also passed all four with `alloc`. They compare every
pixel against an independently padded scene drawn with ordinary `fill_rect`,
covering all four off-surface edges, a corner, overlap, a clipped viewport and
a translucent shadow. Real-source compiled mutants for offset, translation,
rounded-clip and open-layer guards were caught. These direct Rust builds do not
substitute for Cargo feature-matrix or hosted qualification; the cached source
was not independently authenticated. The later translucent zero-sigma slice
compares all 256 foreground alpha values against a padded ordinary filter layer
in an `alloc` direct build and against independently composed padded rectangles
without `alloc`; rounded clips and insufficient scratch still reject before writes.
This is not a GPU, Cargo feature-matrix or hosted result. The separate blurred
caller still accepts only opaque foregrounds. GPU, RGB565, transforms, nested
groups and arbitrary captured content remain unsupported. The ordinary
off-surface filter-layer bug above **remains open**.

## Explicit blurred opaque-rectangle caller (local controls)

`Embedded<Frame32<_>>::draw_captured_rect_blurred_shadow` is a separate,
`alloc`-gated caller for an opaque, axis-aligned rectangle and sigma 1–16.
It synthesizes the isolated shifted rectangle into one caller-owned RGBA8
plane, expands the working bounds by the production box kernel's complete
reach, blurs with that same CPU kernel, then composites shadow and foreground
through the original rectangular output clip. Bounds, supported renderer state,
and scratch capacity are checked before either buffer changes. This is not a
general drawing callback or the ordinary filter-layer path.

Four direct-build tests compare the real target with an ordinary padded CPU
filter layer for sigma 1, 3, 8 and 16, all four edges, a corner, translucent
shadow, nonopaque background, offsets and clipped output. They also check
exact scratch capacity and rejection of unsupported state. The code and the
locked locally cached dependency sources were rebuilt directly for Rust 1.90
and the installed Rust 1.100, not through Cargo. Hosted Cargo and feature gates,
RGB565 and GPU parity, timing, arbitrary translucent foreground, masks,
transforms and nested groups are not qualified. The ordinary off-surface
filter-layer bug remains open.

## Narrow, implementable next slice (not implemented)

1. Introduce a separate, explicit **opt-in isolated RGBA8 capture operation**
   whose caller provides complete device-space foreground bounds and a drawing
   callback. Reject without invoking the callback when eligibility cannot be
   established. Restrict its first version to a single blur or drop shadow,
   no transform beyond a checked integer translation, no nested layer,
   backdrop, path/rounded mask, or other unsupported state; leave the existing
   generic streaming layer untouched. Confirm the clip contract for inherited
   output clips versus clips established inside the group before exposing it.
2. In checked `i64`, compute the required source and filter footprint including
   the filter's **actual** reach and shadow offset, then intersect only the
   composite output with the original destination clip and surface. Preserve a
   separate capture origin and original output clip. Reject empty, overflowed,
   nonrepresentable or over-budget footprints rather than clamping them. Bound
   all concurrently live group, shadow, layer and filter scratch bytes; check
   multiplication and allocation failure before executing the callback or
   changing the destination. Specify transparent out-of-bounds samples and
   verify current blur edge handling against the padded reference.
3. Draw the callback into an isolated RGBA8 scratch renderer translated by the
   checked capture origin, with a scratch clip that admits the required input;
   require the callback to use only the supported drawing contract. Apply the
   existing filter in that coordinate system, and blend shadow then foreground
   exactly once over the destination within the saved output clip, without
   modifying anything else. Require target replacement/blending guarantees as
   appropriate; if they or an exact clip cannot be preserved, decline before
   drawing. Don't infer source ink from a layout box or use the mathematical
   planner as proof that the original renderer can capture it.
4. Test opaque and translucent scenes against independently translated padded
   references for each edge and corner, positive and negative offsets, nonzero
   sigma and nonzero translation, tight output clips, group draw order and
   full-frame unchanged pixels. Include partial intersection and contained
   controls. Test overflow, excessive scratch, allocation rejection and every
   unsupported state before any callback/target mutation; test callback errors
   and restoration. Prove nonzero named test selection and compile mutants for
   origin, output clip, each bound and budget guard. Test RGB565 and no-alloc
   rejection/fallback without changing their behavior. Extend separately to
   transforms, mask clips and nested layers only with their own exact controls.

A callback would be a new API and changes when drawing executes; it cannot be
silently substituted for `Renderer::push_filter_layer` / `pop_layer`. No
performance, bounded-allocation implementation, GPU equivalence, or release
qualification is claimed by this plan.

### Isolated caller-owned tile (zero blur)

`Embedded<Frame32<_>>::draw_captured_tile_shadow` accepts a complete tightly
packed, row-major premultiplied `0xAARRGGBB` tile, including pixels outside the
surface. It validates exact length, channel premultiplication, renderer state,
geometry and one caller-owned scratch plane before writes, then composites the
zero-blur shadow and foreground through the rectangular output clip. It does
not capture draw calls or alter ordinary filter layers. The caller establishes
that the tile represents a complete isolated group. RGB565, nonzero blur,
transforms, masks and nested layers remain unsupported. The framebuffer tests
compare against both an independent padded pixel calculation and the ordinary
padded CPU filter layer; hosted Cargo, GPU parity and timing remain required.
