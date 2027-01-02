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

The key and the lifetime such a resident mask would need are `crates/sumie/tests/resident_shadow_mask_keys.rs`: a test-only model, held to the CPU engine's own captures, with no adapter and no renderer change. The key is the box's width and height, the corner radius, the blur, the spread and the shadow's alpha; the box's position, the shadow's offset, the renderer's whole-pixel translation and every colour channel are outside it and only move or tint the plane. The store is capped in bytes, evicts the least recently used, refuses a plane that cannot fit, replaces an entry in place on an overwrite and makes every older handle stale, and drops everything on a resize or a lost device. The mask's own bytes are the same on another target, so the scope is a lifetime rule and not a key field. Run `cargo test --locked -p sumie --test resident_shadow_mask_keys` (no feature, or `--features alloc`): five geometries and their opacities reproduce the CPU capture byte for byte at four whole-pixel anchors and three colours, one upload each. This is not a GPU result and says nothing about latency.

`crates/sumie/tests/text_shader_prepared_demo.rs` demonstrates the native host lifecycle: prepare once, use the compiling renderer, fall back outside the declared domain or on a different renderer, and rebuild explicitly between frames. The example does not change `Renderer`, `ShaderBox`, or ordinary shader routing.

## Motion damage

`sumie::effect_bounds::plan_motion` accepts complete pre-clip ink with per-edge padding. Plan source capture before clipping; intersect outputs independently with each frame's clip, then union the visible old/new damage. Reconstruct the background for that damage. On `None` use the existing conservative repaint. No automatic scene inspection. Unsupported scopes including nested, transformed and backdrop-dependent content are not safe to narrow. Check motion, insertion and removal against complete frames with `cargo test -p sumie --features alloc --test effect_motion`.

The test-only `sumie/tests/effect_motion_harness.rs` unions per-item old/new damage and replays the whole scene in draw order under that damage clip. Five 200×140 frames cover fixed and changing clips, insertion/removal, blur-radius change and an unchanged frame. The three changing transitions repaint 56%, 17% and 41% of the surface and match full CPU renders byte for byte. Unsupported scope repaints the full surface. No production scene planner or performance claim.

The test-only `sumie/tests/effect_damage_tiles.rs` takes that one step further for two widely separated cards: it rounds each planned damage *up* to whole 16-pixel tiles, so a tile edge never crops a damage, its visible ink or its effect reach; it coalesces tiles that share a pixel or an edge into one repaint region; then it replays the whole scene, background, both cards and both chips, inside each region. On 320×192 the two-card frame repaints 16.2% of the surface in two regions 80 px apart, against 22.7% for one rectangle round both cards, the right-card-only frame 6.2% and the left-card-only frame 11.7%, all byte-identical to full CPU renders and with no pixel written outside a region. Adjacent tiles coalesce to one region and paint the same pixels as the two abutting tiles; a shadow that reaches over the other card's ink coalesces into one region, and dropping that card from the replay leaves 409 pixels wrong; two haloes that overlap become one region holding both complete layers. Four compiled single-condition mutants were caught: inward tile rounding, `meets` ignoring a shared edge, a declined plan narrowing instead of failing closed, and damage claimed for an unchanged card. Ink-only damage and inward rounding each leave pixels behind (629 and 510 px), which is why the control grows outward. Unsupported scope and off-surface ink repaint the whole surface. CPU only; no GPU run, no timing and no production routing.

## Rejected four-floor experiment

Three or four mutually incomparable footprints defeat the shared lower bound. On a quiet M4 Pro (one-minute load 1.62–1.80, AC), [ABBA](dense.txt) at 6,400 placements showed ~16.27 ms → 0.098 ms for three shapes in four columns and ~94.27 ms → 0.188 ms for four in nine. But small 1×1 items in four columns went from 26–28 to 37–40 µs. `Packer` grew 80→104 bytes on M4 and 76→96 bytes on thumbv6m. No bound for five shapes (the measurement below bounds it). Only oracle/visit controls ship; do not promote the patch by default.

To reproduce, use a disposable checkout of `e009c261` and an absolute path to this evidence folder. Replace `FILE` in `f8-dense-bench-v2.rs` with the absolute path to `crates/tsubo/src/dense.rs`, compile with `rustc --edition 2024 -O`, then apply `f8-dense-prototype.patch` there and compile a separate executable. Run old/new/new/old and compare checksums. The synthetic harness reports sorted indices 5 and 9 of ten samples, not a population tail estimate. Do not apply the historical patch on top of current controls.

### Packed hints: unshipped prototype

[Patch and reproduction receipt](packed-hints/README.md) pin an eight-entry packed frontier to `2cedf343`. Across 36 matched 6,400-item pairs, the placement checksums agreed and the three-, four-, and eight-shape fixtures visited far fewer rows; 1×1 and single-footprint 1×3 visit counts were unchanged. `Packer` stayed at 80 bytes on the host and shrank from 76 to 72 on thumbv6m. That does not prove unchanged common-case throughput: the wide one-row path scans the frontier, and the host was too busy for quiet timing. Apply the patch only in a disposable worktree; it is not enabled in Tsubo.

### How many hints it takes, and why four is not a number to pick

Row visits count search work, not total placement cost or latency. A past place may only start a search past rows it proves failed, and a place proves a failure only for footprints that *contain* it (if a smaller footprint cannot fit at a row, neither can a containing footprint). In this model, one entry per incomparable footprint recovers every shape-specific hint. That is not a lower bound for other indexing schemes. The claims below are pinned by `incomparable_footprints_need_one_retained_entry_each` (`cargo test -p tsubo --lib dense -- --nocapture`: 400 children, every fifth against a shorter slice, the packer's answers held to an independent first fit). The table and the two sweeps come from a throwaway release harness over the same workloads at 1,600 children, not kept in the tree.

| Workload (three seeds, 1,600 children) | Rows today | One entry per footprint | Model capacity |
|---|---:|---:|---:|
| four incomparable `4×2 3×3 2×4 1×5`, 5 columns | 540,811 | 12,266 | 4 |
| the same, 9 columns | 1,247,780 | 7,824 | 4 |
| three incomparable `3×2 2×3 1×4`, 5 columns | 475,285 | 6,940 | 3 |
| the same, 9 columns | 797,040 | 4,583 | 3 |
| eight incomparable in a chain, 9 columns | 2,170,767 | 336,024 | 7 |

One entry fewer gives nothing back: 1,072,678 visits for the four-shape set in five columns, at or above what the packer keeps today. Over 200 random incomparable sets (k = 2..7 shapes, 4..15 columns, 600 children) k entries reach the unbounded ideal in 200 of 200 and k−1 costs 26,472,993 against 31,721,544 today, worse than today in 78 of 200. Nested footprints do give partial credit: `1×2 1×3 1×4` reaches its 663 with three entries and 895 with two. In a separate sweep of 200 cases with 9–14 incomparable footprints, eight entries cost 98,564,221 visits versus 102,444,416 today and 4,080,233 unbounded. This shows loss of most of the potential gain, not a guarantee against regressions.

A candidate packing fits within the measured object sizes: `Packer` measures 80 bytes on the Mac and 76 on thumbv6m, of which `floor`, `older` and `previous` take 36. Packed entries (`span` 4 bits, `height` 8, `row` 20, one `u32` each) measure 80 / 72 for eight and 80 / 76 for nine — the same size off-chip, 4 bytes smaller on the chip. Such a swap is not applied here: it reaches the ideal for up to eight footprints in play and no further, it needs one-row children to skip the entry list to keep the small-item placement this section rejected the patch for, its answers are unchanged by construction (any start row is a lower bound, so first fit is untouched), and the workspace gate was not run. These visit counts describe the tested hint model. They establish neither an asymptotic bound nor a speedup.
