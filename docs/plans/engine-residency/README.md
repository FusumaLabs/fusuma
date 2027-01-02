# Resident text paints, effect damage and dense placement

Continuation of [the fifth audit](../ENGINE-FIFTH.md), base `e009c261`. The timing cohorts below have different host conditions. Never pool them.

## Resident shader controls

Same opaque integer ramp, clipped draw and external texture copy with completion wait. Eight frame times (including out-of-domain fallback) checked against exact pixels on Metal. `gpu-profile` distinguishes ordinary CPU fallback, resident compute and native WGSL. The default renderer does not automatically compile text shaders. Checked lowering also supports `abs` outside `i32::MIN` and `clamp` including reversed bounds (CPU lower bound wins); `sin` still falls back by default. Explicit `Program::with_extras(..., &[Extra::Sine])` emits the integer CPU parabola for the full proved i32 argument domain; Metal controls compare all 256 residues and extreme inputs.

M4 Pro, medians of four fresh-process p50/p95 pairs, µs. [Receipts](paint.txt) include construction separately, 16 warm frames and 64 measured per route. Diagnostic only: load ~7 exceeds 2, no automatic threshold or display timing. Shared device initialization and first-frame order make the cold frame numbers unsuitable for route ranking.

| Surface | Ordinary text | Checked resident | Native WGSL |
|---|---:|---:|---:|
| 64×64 | 304/374 | 236/310 | 235/323 |
| 320×192 | 1,128/1,174 | 283/320 | 284/341 |
| 1024×600 | 9,339/9,522 | 629/868 | 625/829 |

```sh
export SUMIE_GPU_REQUIRED=1
cargo test --locked --release -p vello-oracle --features gpu-profile --test text_shader_resident_bench
RESIDENT_SIZE=320x192 cargo test --locked --release -p vello-oracle --features gpu --test text_shader_resident_bench benchmark_resident_shader_routes -- --ignored --nocapture --test-threads=1
```

## GPU experiments (tests only)

- `vello-oracle/tests/compute_triangle_coverage.rs`: integer convex polygons (3–8 corners), 94 cases across three frames using reused buffers. The GPU kernel and an independent CPU-side integer twin compare coverage with Sumie CPU paths. Reject coordinates outside ±128 and reduced slope denominators that are neither odd nor a power of two. No arbitrary curves, general rasterization or speed claim.
- `sumie/tests/resident_shadow_prototype.rs`: fixed 64×64 RGBA lent texture, not an alpha atlas. Translated cards (1, 12, 100), clipping, two color/opacity pairs, intervening translucent draws and texture removal checked on Metal. For 12 cards across three frames at alpha 137, renderer traffic fell from 114,988 to 34,416 bytes. Include the separate 16,384-byte initial upload for 50,800 total. No general color reuse, transforms, transparent-target parity, cache eviction policy or latency claim.

Run `nu scripts/ci/gpu.nu` with a supported native adapter. Both experiments require exact named passes. Neither changes production draw routing.

The R8 shadow control uploads 8,192 mask bytes plus 96 tint-uniform bytes for six styles (two opacities, three colours), versus 98,304 RGBA texture bytes. Matching opacity baked into each mask gave exact Metal pixels; scaling a full-opacity mask at draw time differed by up to one channel level for one shadow and four for stacked shadows. The stand-in still allocates and writes an RGBA texture per style on GPU; this is not native R8 sampling, a resident cache, total GPU memory accounting, or a latency result.

`crates/sumie/tests/text_shader_prepared_demo.rs` demonstrates the native host lifecycle: prepare once, use the compiling renderer, fall back outside the declared domain or on a different renderer, and rebuild explicitly between frames. The example does not change `Renderer`, `ShaderBox`, or ordinary shader routing.

## Motion damage

`sumie::effect_bounds::plan_motion` accepts complete pre-clip ink with per-edge padding. Plan source capture before clipping; intersect outputs independently with each frame's clip, then union the visible old/new damage. Reconstruct the background for that damage. On `None` use the existing conservative repaint. No automatic scene inspection. Unsupported scopes including nested, transformed and backdrop-dependent content are not safe to narrow. Check motion, insertion and removal against complete frames with `cargo test -p sumie --features alloc --test effect_motion`.

The test-only `sumie/tests/effect_motion_harness.rs` unions per-item old/new damage and replays the whole scene in draw order under that damage clip. Five 200×140 frames cover fixed and changing clips, insertion/removal, blur-radius change and an unchanged frame. The three changing transitions repaint 56%, 17% and 41% of the surface and match full CPU renders byte for byte. Unsupported scope repaints the full surface. No production scene planner or performance claim.

## Rejected four-floor experiment

Three or four mutually incomparable footprints defeat the shared lower bound. On a quiet M4 Pro (one-minute load 1.62–1.80, AC), [ABBA](dense.txt) at 6,400 placements showed ~16.27 ms → 0.098 ms for three shapes in four columns and ~94.27 ms → 0.188 ms for four in nine. But small 1×1 items in four columns went from 26–28 to 37–40 µs. `Packer` grew 80→104 bytes on M4 and 76→96 bytes on thumbv6m. No bound for five shapes. Only oracle/visit controls ship; do not promote the patch by default.

To reproduce, use a disposable checkout of `e009c261` and an absolute path to this evidence folder. Replace `FILE` in `f8-dense-bench-v2.rs` with the absolute path to `crates/tsubo/src/dense.rs`, compile with `rustc --edition 2024 -O`, then apply `f8-dense-prototype.patch` there and compile a separate executable. Run old/new/new/old and compare checksums. The synthetic harness reports sorted indices 5 and 9 of ten samples, not a population tail estimate. Do not apply the historical patch on top of current controls.
