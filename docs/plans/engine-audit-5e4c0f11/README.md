# Second Fusuma engine audit: layout, compute rendering, shadows and shaders

**Decision:** keep the existing small-scene renderer. First bound effect regions and make shader execution visible. Add a batched path for changing vectors, rather than routing the whole UI through compute. For layout, keep the integer fast path; finish dense placement and turn predictable resource usage into a public feature.

## What changed since the first audit

Pinned [5e4c0f11](https://github.com/FusumaLabs/fusuma/tree/5e4c0f11eb0a91e897a7e0e668d96f68b2170e16), four commits beyond [the first audit](../engine-audit-1baf8b3a/README.md). CodeGraph: 21,014 nodes, 132,056 edges. Traced Packer, both layout walks, shader dispatch, filter layers, masks, damage and paint. Verified actual source and wrote targeted benchmarks in a disposable worktree. No modifications to production code in the working checkout.

- **New comparators:** Taffy **0.16.1** instead of the repo's 0.15.1, and direct **compute Vello 0.12.1** with Area AA, rather than treating `vello_gpu` 0.4.0 as compute Vello. The projects are different; previous CPU and hybrid results still apply only to their tested versions. New dependencies are experiment-only. No claim these are the latest published versions.
- **Machine:** Apple M4 Pro, macOS 27.3.1, Metal, rustc 1.100.0, offline release. Three serial processes per primary comparison. Excluded an exploratory run timing Vello path conversion and two overlapping batches; used isolated reruns only. CPU and GPU effect measurements are not identical work: GPU includes external copy and completion wait; CPU ends at a pixel probe. Not presentation, throughput or energy measurements.
- [Measurements including p95/p99 and pixel differences](measurements.txt), [matched retained timings](retained.json), [render harness](effect_audit.rs), [comparator dependency patch](comparators.patch), [layout harness](layout.patch), [experimental cursor](cursor-trial.patch). Paths in this document refer to pinned source, not local main.

## 1. Shadows: bound the work before changing the math

Sumie already has three distinct mechanisms. Do not conflate their blur parameters:

1. `draw_shadow`, `draw_elevation` (key + ambient, optional cutout), `draw_inner_shadow`. Analytic approximation with an error-function table, per-corner geometry, spread and offsets. `Soft` uses a deviation of 3/8 of its blur. On GPU these enter `sunk`: CPU generates runs, GPU blends them, or the renderer uses its CPU fallback. A GPU target does not make these native GPU distance evaluations. See `crates/sumie/src/raster/soft.rs:1–9,64–67,192–221`, `cpu/mod.rs:1927–1978,3165–3265`, `gpu/mod.rs:2455–2477,2979–3002`.
2. `Filter::DropShadow` blurs the actual alpha of an isolated group, including holes. Sigma is explicit. More appropriate for icons and arbitrary content than a rectangular approximation. `crates/fusuma-render/src/effects.rs:398–411`, `crates/sumie/src/gpu/mod.rs:3119–3154`.
3. Backdrop blur samples what is **behind** a pane. The toolkit already supports frost saturation, blur, tint, edge light and fallback. Backdrop windows have bounded reach, repeated for larger radii. `crates/fusuma-ui/src/paint.rs:778,824–869`, `crates/fusuma-render/src/effects.rs:562–573`, `crates/sumie/src/gpu/blur.wgsl:21–46`.

### Region experiment: identical final image, much less work

A 224×104 opaque rounded box at (48,44), alpha-160 black group shadow, σ=5, offset (0,3). Changed **only** the caller-supplied isolation rectangle from full surface to (28,24,264,144). Same clear, content, format, copy and synchronization. Median of three process p50s in µs:

| Surface | CPU full → tight | GPU full → tight | GPU p95 full → tight |
|---|---:|---:|---:|
| 320×192 | 929 → 830 | 1,032 → 1,021 | 2,191 → 2,261 |
| 1024×600 | **11,266 → 855** | **2,923 → 1,011** | **6,396 → 2,067** |

**13.2× CPU and 2.9× GPU at 1024×600**, with zero channel difference across each final full-vs-tight readback. The small GPU case barely changes: target fixed overhead and synchronization matter. This is a demonstrated API usage improvement, not evidence that current toolkit widgets allocate full-screen shadows. `push_filter_layer` is a low-level facility; the standard frost path is different. Never replace every layer with a fixed 20 px halo.

**Feature to ship:** a bounds planner returning required input, paint output, damage and scratch bytes per effect. For a drop shadow union foreground with shifted, filter-expanded alpha support. Include fractional transforms, AA fringe, old/new positions, clips, nested layers and the actual filter kernel's support. Propagate dependencies backward when requesting source pixels and forward for damage. Backdrop layers also depend on changes behind them. Check accelerated vs full rendering on transparent and clipped content; include objects touching screen edges. Use existing `shadow_reach` for its intended box model, not as the group Gaussian contract.

### Where repeated shadow cost comes from

320×192, 24 warm frames + 160 timed frames, µs. Twelve-box fixtures use 58×38 cards. GPU sent bytes are the renderer's `sent()` delta per frame, not GPU memory bandwidth. Counts omit some uniforms and internal texture traffic. Variants change geometry, cutout and shadow count, not just corner shape.

| Draw | CPU p50 | GPU p50 / p95 | Sent bytes/frame |
|---|---:|---:|---:|
| Clear only | 2 | 203 / 395 | 0 |
| One uniform shadow, blur 12 | 32 | 229 / 429 | 15,372 |
| One uniform shadow, blur 32 | 74 | 253 / 432 | 25,232 |
| 12 uniform shadows | 143 | 344 / 611 | 40,320 |
| 12 asymmetric cutouts | 204 | 421 / 749 | 53,760 |
| 12 asymmetric inset shadows | 157 | 385 / 747 | 26,448 |
| 12 asymmetric key + ambient cutouts | 343 | 640 / 1,151 | 102,624 |
| Frost primitive: backdrop blur 12 over seam | 192 | 679 / 1,364 | 256 |

Separate profile run: key + ambient invoked 1,920 CPU callbacks over 160 frames (12/frame), one draw submission/frame. Group and backdrop cases reported two draw submissions/frame and zero CPU callbacks. The final CPU/GPU pixels matched exactly for all 14 small effect cases, including baseline. Five asymmetric CPU tests, two asymmetric GPU tests and one shader regression passed. The manual before/after uniform snapshot capture remained ignored; no claim of historical pixel identity.

**Next prototype:** retain alpha coverage independently of tint/opacity and integer translation. Start with whole-mask reuse for identical boxes. Key on physical dimensions, radii, spread, blur, device scale, subpixel phase, shadow kind and the relative offset of any cutout. Cache pre-clip coverage, apply dynamic clipping afterward. Verify whether quantizing before tint changes exact alpha; keep higher precision or include opacity if needed. Then test nine-slice reuse only where corner supports cannot overlap and the reference's center is invariant. `Soft` adjusts narrow boxes; blindly stretching cached masks can change the image. Compare against an integer WGSL implementation using the same tables, including cache-thrashing animations. Goal: eliminate repeated CPU callbacks on warmed reusable cards without degrading cold or tiny scenes.

### Shadow quality: a half-pixel issue that average error hides

Independent cross-engine sweep: 224×104 shadow, radii 0/10/40, blur 4/12/32/64, nine Vello deviation factors. Same-coordinate factor 0.375 minimized full-image mean error in 11/12 cases; for radius 0 blur 4, factor 0.4 improved mean by only 0.0002. **The discrepancy was mostly pixel origin, not softness.** Holding deviation fixed, offset the reference shadow rectangle only. Error metric: maximum absolute RGBA-channel difference per pixel, in 8-bit levels. Examples:

| Corner / blur | Same coords: max / pixels >8 | Vello rectangle shifted (−0.5,−0.5): max / pixels >8 |
|---|---:|---:|
| 10 / 4 | 41 / 1,904 | 2 / 0 |
| 10 / 12 | 14 / 2,461 | 1 / 0 |
| 40 / 4 | 44 / 1,711 | 4 / 0 |
| 10 / 32 | 6 / 0 | 2 / 0 |

All 12 aligned cases had max ≤4. Opposite and single-axis shifts were controls. This is consistent with `Soft` evaluating pixel centers and `vello_shaders-0.12.1/shader/fine.wgsl`'s blur branch using integer sample positions. **Do not move Fusuma production geometry** to match a differently sampled implementation. Pin both raw and normalized tests, with a continuous reference or supersampled alpha mask as a third judge; add thin shapes, translucent backgrounds, nonzero offsets/spread and animation. Normalization here applies only to this compute shadow primitive. The same-coordinate shadow timing rows in the logs are not pixel-equivalent speed comparisons.

## 2. Shader support: an execution gap, not missing WGSL

`Shader` already exposes scalar `shade`, `shade_row`, optional WGSL function and optional compute `Kernel`. The GPU chooses WGSL first, then kernel if no WGSL is supplied; unsupported dispatch falls back to CPU pixels. WGSL functions run as compute jobs followed by a compositing quad. The kernel contract has 32 parameter words but does not supply an arbitrary input picture. The shader module/pipeline is cached. `TextShader` parses bounded expressions (40 operations, depth 12), folds row invariants and has no GPU implementation. `ShaderBox` exposes three integers plus time, even though the renderer's `Uniforms` has four integers. See `crates/fusuma-render/src/shader.rs:101–149`, `shader_text.rs:16–18,411–444`, `crates/sumie/src/gpu/{mod.rs:2848–2875,shade.rs:1–34}`, `crates/fusuma-ui/src/shader_box.rs:25–37,105–125`.

### Matched animated ramp

Same RGB output: `(x*255/w, y*255/h, t)`, opaque, 0 ≤ t < 256. Text parsed **once**. WGSL and scalar Rust implement the same integer formula in this range. Confirmed final image equality across the three implementations and across CPU/GPU. No parse cost, no shader compilation in warm timings. 24 warm frames; 160 or 80 measured for small/large respectively. µs, median of process percentiles:

| Surface / implementation | CPU p50 | GPU p50 / p95 | Sent bytes/frame |
|---|---:|---:|---:|
| 320×192 Rust only | 42 | 337 / 571 | 245,760 |
| 320×192 WGSL + Rust | 42 | **242 / 393** | **256** |
| 320×192 parsed text | 676 | 1,033 / 2,169 | 245,760 |
| 1024×600 Rust only | 376 | 1,273 / 1,755 | 2,457,600 |
| 1024×600 WGSL + Rust | 376 | **291 / 695** | **256** |
| 1024×600 parsed text | 6,948 | 8,723 / 9,625 | 2,457,600 |

Large WGSL vs text: **30× lower median elapsed time**, 9,600× fewer reported bytes for this ramp. At 120 Hz, 8.33 ms is the entire frame; the synchronized text fixture alone exceeds it. This is not a prediction of presentation FPS. The profile run recorded 160 fallbacks and 9,830,400 staged pixels for both small Rust-only and text, zero for WGSL. A 12-quad WGSL frame sent 3,072 bytes, p50 262 µs. This is a workload for batching, not a reason to compile every small static fill.

### What to add, in order

1. **Execution report and prewarm.** Expose selected backend, reason for fallback, first-use pipeline cost, staged bytes, area and damage. Add a development assertion for unexpected fallback. Today `Capabilities.effects` is too coarse. Track pipeline eviction on device change and report compile failures once. First-frame performance was not measured here.
2. **Portable effect program.** Compile the validated expression representation to both a row evaluator and a restricted GPU backend. Start with affine ramps and bounded integer math. Prove intermediates fit WGSL's integer semantics; do not silently replace the interpreter's i64 behavior, signed division, saturation or sine table with approximate floating point. Otherwise select exact CPU or explicit approximate mode. Cache by normalized program and ABI, not time or colors. Do not turn untrusted expression strings into unrestricted WGSL. Support build-time generated static modules or a bounded bytecode interpreter: today's `Wgsl` uses static strings.
3. **Shader as paint, mask and layer filter.** Make the same program usable on paths, text coverage, strokes, borders and scene layers rather than just a box. Specify local/device UVs, premultiplied alpha, color space and sampling outside bounds. Expose read-only source, optional backdrop and explicit two-pass history with ping-pong buffers. No read/write feedback alias. Keep procedural-only shaders allocation-free. Limit resolution, scratch, input count and passes by target.
4. **Composable materials.** Offer frost with blur/saturation/tint/edge light as one reusable recipe, plus alpha-derived glow, inset rim, gradient stroke, soft contact shadow and optional noise. Use a typed effect list with reach and fallback metadata, not one bespoke widget per effect. Existing `fx.rs` already provides glow, shimmer, aurora, hatch, etc.; avoid duplicating them. Keep third-party shader libraries outside Fusuma per `docs/plans/SHADERS.md`; support app-level shared-device textures via `Gpu::set_texture` / `draw_lent_image`.
5. **Reduced motion and damage-aware animation.** Request frames only when visible and inputs changed. Allow fixed-rate or quantized clocks, frozen accessible alternatives, and affected subrects. Shared gradient/phase effects should update uniforms, not relayout widgets. Add deterministic replay at fixed times and CPU visual fallback for device loss.

## 3. Sumie vs compute Vello: where batching matters

Same device and queue, native textures, identical external copy per renderer and blocking wait. Order alternates each frame. 320×192, opaque, 8 UI rects plus filled paths. Prepared path commands and equivalent Béziers outside timing; both record their scenes inside. More paths mean additional **overlapping sets of 32**, not more screen area. `layersN` labels mean overdraw sets, not isolated compositor layers. At the first and last measured frames, max channel error ≤6 for the path cases. No threshold asserted for compute; readbacks are recorded diagnostics. 24 warm + 160 timed frames, three processes. µs:

| Geometry | Sumie p50 / p95 | Compute Vello p50 / p95 |
|---|---:|---:|
| 4 changing larger paths | 271 / 518 | 417 / 534 |
| 32 stable small paths | 182 / 282 | 415 / 605 |
| 32 changing | 348 / 649 | 414 / 523 |
| 64 changing | 373 / 660 | 418 / 615 |
| 96 changing | 399 / 689 | 418 / 587 |
| 128 changing | 451 / 721 | 421 / 612 |
| 256 changing | 1,560 / 2,077 | 491 / 904 |
| 512 changing | 3,252 / 3,745 | 720 / 984 |

On these fixtures the median winner changes between 96 and 128, **but p95 already favors compute at 32 changing paths**. At 512 the median difference is 4.5×. This does not contradict the hybrid renderer winning at 32 changing paths in the first audit. A one-size-fits-all path threshold would be brittle. The jump from 128 to 256 is measured, not attributed: vary cache occupancy, path order, overlap and viewport independently. Measure unique coverage misses, evictions, tessellation/coverage CPU time, flushes, transfers, target occupancy and GPU timestamps. Current path: `crates/sumie/src/gpu/mod.rs:2068–2124`, `gpu/kept.rs:1–55`.

**Strategy to beat both:** retain translated coverage for repeated icons and sparse updates. For transient paths, prototype bypassing cache admission and batching segments and coverage into fewer uploads. Then test a tiled compute route for dense changing geometry. Choose once per compatible batch, preserving draw order, clip, blend and layer boundaries. Use a cost model based on segments, estimated covered tiles and cache reuse, not path count alone. Benchmark non-overlapping, zoomed, stroked, clipped, transparent and mixed scrolling scenes; compare compute, hybrid and Sumie in the same run before choosing a shipping policy. Initial local target: 512-path p50 ≤720 µs and p95 ≤984 µs with no material stable-icon regression. These are comparison targets, not universal CI thresholds.

## 4. Tsubo vs Taffy 0.16.1

### Prior fix verified; two additional cases remain

Upstream `8c615e58` tracks blocked row prefixes by span. The previous three-column, span-two 6,400-node layout fell from 20.112 ms to **0.409 ms** with index supplied. New no-index 0.357 ms and four-column control 0.303 ms. Before and after from separate audit sessions; not a controlled commit bisect. `f827a284` also now classifies differences: 100,000 seed-42 grids vs Taffy 0.16.1 yielded 54,796 exact, 26,510 nonexact within one, 18,693 overflow-policy and one outside tolerance. The latter is the same case 17,849 as before. No general CSS pass percentage follows from this.

New matched retained grid: alternate 384/408 px, fixed 10 px item heights, two-column spans, dense flow, both widths divisible by both column counts. Check all child rectangles and root height after every layout. Three processes, 4 warm + 22 measured width changes each, order alternates in pairs. Median of process lower medians, µs; includes Taffy style clone/set and default rounding. No construction timing.

| Children | 3 cols Tsubo / Taffy | 4 cols Tsubo / Taffy |
|---:|---:|---:|
| 32 | 1.71 / 8.71 | 1.50 / 7.58 |
| 128 | 6.46 / 47.21 | 6.29 / 39.13 |
| 512 | 29.46 / 507.71 | 25.92 / 306.96 |
| 1,024 | **57.42 / 1,849.13** | **50.92 / 1,002.33** |

Not all wins. In the existing matched 200-edit batch harness, median of three process medians, toolkit / standalone / Taffy: column-wrap shrink **1,150 / 932 / 661 ns**, column grow 773 / 623 / 752 ns, row shrink 871 / 773 / 933 ns, 12-leaf equal grid 730 / 593 / 4,749 ns. Process one was slower across engines; see `retained.json`. Prioritize correctness and scaling over squeezing sub-µs fixtures.

### New adversarial packing experiments

`crates/tsubo/src/dense.rs:41–130`: narrow packing cannot discard a top row with a short opening simply because an item is tall. Wide packing uses a different two-byte implementation and only skips fully occupied rows. Reproduced both in isolation, not entire layout. Median of 11 loops; milliseconds for 6,400 placements:

| Pattern | Pinned | Experimental cursor |
|---|---:|---:|
| Three cols, one-row control | 0.0164 | 0.0182 |
| Three cols, repeated 1×2 behind one short opening | **20.4621** | **0.0296** |
| Nine cols, repeated 8×1 | **19.8798** | **0.0230** |

For the tall case start with a 2×1 then 3×1, leaving a one-cell opening above an occupied row. The same opening keeps the span-only cursor anchored. For wide rows, one cell remains empty on every row. At 1,600/3,200/6,400, wide rose 1.23/5.03/19.88 ms. Neither is fixed by a reading-order index.

The [trial](cursor-trial.patch) remembers the previous matching footprint and row. With monotone occupancy, all earlier starts rejected for **that footprint** remain invalid; recheck the successful row, never skip it. The tests insert a short child afterward and verify that it still fills the first hole. Existing independent first-fit tests and the nonignored Tsubo suite passed (includes a duplicate walk module in the experimental run, so test counts are not unique coverage). **Not production-ready:** on this host the packer grew 144 → 168 bytes, the small control slowed, and alternating shapes can defeat a single cached key. Before merging, try a bounded same-size representation or optional caller scratch, mixed-span differential tests, undersized storage and MCU stack measurements. Preserve the existing blocked prefix independent of the tall hint.

### Features worth building beyond raw CSS parity

| Priority | Proposal | What would distinguish it / how to prove it |
|---|---|---|
| 1 | **Explainable layout + resource preflight** | Return expected row/index/template scratch and explicit fallback reasons. Optional trace: why a node remeasured, which constraint won, overflow owner, placement fan-out. Same fixture trace on MCU and desktop. No mandatory heap or trace cost when off. |
| 2 | **Responsive local tracks** | Wire `extended_grid`'s definite `minmax(fixed,fr)` into both walks where missing, then add intrinsic sizing, collapsing auto-fit, named lines and shared parent tracks. Add opt-in container-local breakpoints based on definite parent constraints, not just screen size. Detect dependency cycles. Gate with browser, Taffy and independent integer fixtures. |
| 3 | **Virtualized variable-height grids** | Preserve first visible key + intra-item offset during async measurements, insertion, column changes and font scaling. Combine pinned rows/columns, scroll anchoring, focus and accessibility order. Prove cost follows visible + changed items, not 100k logical rows. Keep dense visual order separate from reading order. |
| 4 | **Bounded transitions** | Pair old/new rectangles by stable ID, animate paint transforms where layout need not change, carry effect bounds into damage and inverse transforms into hit tests. Reduced motion should land on identical geometry. |
| 5 | **Cross-target contract** | Opt-in strict mode rejects unsupported styling or insufficient scratch rather than silently changing layout. Publish no-alloc, embedded, desktop, browser and GPU support matrices and memory cost per feature. |

Taffy already exposes named grid concepts, explicit and implicit tracks, direction and optional features including balanced flex in its own crate (`taffy-0.16.1/src/style/{mod,grid}.rs`, Cargo features). The timing build enabled tree, flex, grid and std, not every optional feature. `crates/tsubo/src/extended_grid.rs:1–7` describes a standalone definite-axis solver, not a complete CSS walk. Fusuma already has areas, anchoring, sticky/snap, responsive screens and virtual lists; extend these rather than relabeling them. Subgrid and container queries would revisit deliberate scope decisions in `docs/CSS.md`. Toolkit integration is a product advantage, not a missing responsibility of a standalone layout library.

## 5. Delivery sequence

1. **First:** expose the exact chosen shader route, bounds and work counters; ship a tested filter-region helper. Add raw and pixel-origin-normalized shadow comparison tests. Add the two packing controls before choosing a cursor representation.
2. **Second:** native lowering for safe shader expressions, shader prewarm, reusable shadow coverage. Target zero warm full-surface sprite uploads for supported ramps; retain exact CPU output in deterministic mode. Benchmark 1, 12 and 100 moving cards at multiple scales and memory caps.
3. **Third:** benchmark a streamed vector batch prototype and opt-in shader-as-paint/filter API. Gate on mixed scenes, not just overdraw. Keep lighting, distance fields, displacement, glow and glass recipes above primitive backends.
4. **Then:** integrate local responsive grids, variable-height virtualization and an inspector connecting invalidation → measure → paint → damage → GPU work. Validate on a low-memory board, mobile GPU and WebGPU before setting defaults. Report missed refreshes, power and peak memory as well as elapsed time.

## Reproduce in a disposable checkout

Set `A` to this report's absolute directory. Use a clean checkout of `5e4c0f11eb0a91e897a7e0e668d96f68b2170e16`. Do not apply audit patches to an active development checkout. Cargo commands used release and offline caches. The experiment used `layout_audit.rs` as a copy of `walk.rs`; the distributable patch appends only the two new tests directly to `walk.rs` to avoid duplicate tests. The earlier span-two control used only the `walk.rs` hunk of the previous report's diagnostics, separately.

```sh
git apply "$A/comparators.patch" "$A/layout.patch"
cp "$A/effect_audit.rs" crates/vello-oracle/tests/
cargo test --locked --offline --release -p tsubo --test walk audit_ -- --nocapture --test-threads=1
ORACLE_CASES=100000 ORACLE_SEED=42 cargo test --locked --offline --release -p tsubo --test wrap_oracle grids_agree -- --nocapture
cargo test --locked --offline --release -p fusuma-ui --features alloc,box-model --test walks_agree lay04_retained -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -p sumie --features gpu --test asymmetric_shadow_gpu --test asymmetric_shadow --test shader_eng04 -- --test-threads=1
cargo test --locked --offline --release -p vello-oracle --features gpu --test effect_audit -- --nocapture --test-threads=1
AUDIT_SIGMA=1 cargo test --locked --offline --release -p vello-oracle --features gpu --test effect_audit compute -- --nocapture
AUDIT_LARGE=1 cargo test --locked --offline --release -p vello-oracle --features gpu --test effect_audit effects -- --nocapture
cargo test --locked --offline --release -p vello-oracle --features gpu-profile --test effect_audit effects -- --nocapture
# Trial only, after baseline:
git apply "$A/cursor-trial.patch"
cargo test --locked --offline --release -p tsubo --test walk audit_ -- --nocapture --test-threads=1
cargo test --locked --offline --release -p tsubo --tests -- --test-threads=1
```

`AUDIT_LARGE` is compile-time (presence, not value); unset it for other tests. `AUDIT_SIGMA` runs only the diagnostic sweep. `TIME` fields: scene, engine, samples, p50/p95/p99 ns (nearest rank). `DIFF` is a diagnostic except the Sumie CPU/GPU and shader equality assertions. Figures summarize warm processes, not distributions pooled across frames. No browser, thermal-control, low-end hardware, compute-Vello gallery or first-frame qualification was performed.
