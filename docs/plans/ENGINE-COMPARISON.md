# Sumie vs Vello, Tsubo vs Taffy — performance and feature work order

Baseline `4581242`, Apple M4 Pro, aarch64 macOS, release LTO. Read with `SUMIE.md`, `TSUBO.md`, `NEXT.md`, `AUDIT.md`. This is a proposed work order, not an instruction to switch engines. CodeGraph located call paths; source, locked dependencies and local release measurements establish the findings. **Win the UI workload, not a feature count.** Keep Taffy and Vello independent test oracles. Do not compare chip capabilities to desktop throughput as one score.

**CPU timing correction:** the original Vello CPU timings below measured command submission without forcing its lazy rasterization. They are retained as historical measurements, not full-frame comparisons; CPU speed ratios, win counts and the purported 27–30% Charts/List losses are invalid. The corrected E5 results and profiler evidence follow. GPU and layout measurements are unaffected by this particular defect.

## Reproduction

Run serially on an idle machine; omit `--offline` only to populate missing dependencies. Save complete logs and toolchain/adapter metadata with future benchmark artifacts.

```sh
cargo test --locked --offline --release -p tsubo --test taffy_oracle --test walk -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -p vello-oracle --test gallery_pages -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -p vello-oracle --features gpu --test gpu_pages -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -p sumie --features alloc --test reuse_bench --test speed -- --ignored --nocapture --test-threads=1
```

### Repeatability check

Detailed tables below use run 1. Two further runs used the same layout and GPU commands; CPU gallery repeats also enabled the oracle's `gpu` build feature, still drawing through the CPU adapters. These are exploratory ranges, not confidence intervals.

| Total for workload, ours / comparator | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| CPU gallery ms | 47.2 / 60.0 | 46.2 / 57.7 | 45.7 / 57.7 |
| GPU synchronized ms | 65.8 / 95.0 | 65.0 / 96.5 | 63.9 / 95.8 |
| GPU queued ms | 33.6 / 72.7 | 33.9 / 72.3 | 33.5 / 72.0 |
| Dashboard µs | 29.4 / 92.5 | 28.7 / 88.6 | 28.6 / 89.4 |
| Wrapped row µs | 19.1 / 51.7 | 18.7 / 49.1 | 17.5 / 50.3 |
| Dense 6,400, Tsubo only ms | 28.58 | 27.80 | 27.92 |

The original CPU results made Cyberdeck dark List and Charts appear slower, but the Vello side omitted rasterization (see E5 below). Dark Data's GPU throughput loss **did not repeat** (0.40 vs 0.43 and 0.17 vs 0.44 ms); instrument spikes, don't add page-specific optimizations. Running `cargo test --locked --offline --release -p tsubo --test taffy_oracle --test walk --test wrap_oracle -- --test-threads=1 --nocapture` also passed 65 non-benchmark tests; nested flex reported zero differences outside tolerance among 2,017 compared trees, seed 7. Not a CSS conformance percentage.

### Sumie vs Vello 0.4.0

The existing oracle compares Fusuma adapters, not all Vello configurations. CPU `u8_pipeline`, no multithreading feature requested. 1024×600, two designs, dark/light, available pages only. Sums of page timings below, **not** per-frame times. CPU uses minimum of six full invalidations; GPU measures both minimum of six synchronized frames and throughput over 20 queued frames with one final wait. Renderer order fixed, app state reused. Vello GPU includes a present copy; Sumie uses its target directly. Neither GPU timing includes readback. Measure equal offscreen targets and equal final presentation separately before generalizing.

| CPU sweep | Sumie ms | Vello CPU ms | Vello / Sumie |
|---|---:|---:|---:|
| Fusuma | 17.7 | 28.9 | 1.63× |
| Cyberdeck | 29.5 | 31.1 | 1.05× |
| Combined | 47.2 | 60.0 | 1.27× |

The sweep compared 126 images: worst mean absolute RGB channel error 0.336/255 (Fusuma light Icons), maximum flat-region error 1; the pixel gate passed. The former 99-win/2-tie/25-loss timing count and all CPU ratios in the table are invalid because Vello had not rasterized. No claim of identical rendering. See E5 for corrected timings; decor-isolation remains future work.

| GPU sweep | Sumie synchronized / queued ms | Vello GPU synchronized / queued ms | Vello / Sumie |
|---|---:|---:|---:|
| Fusuma | 29.2 / 14.3 | 46.5 / 35.3 | 1.59× / 2.47× |
| Cyberdeck | 36.6 / 19.3 | 48.5 / 37.4 | 1.33× / 1.94× |
| Combined | 65.8 / 33.6 | 95.0 / 72.7 | 1.44× / 2.16× |

GPU adapters actually ran: 124/126 synchronized wins, 125/126 queued wins on rounded values. Dark Data lost both (0.77/0.62 vs 0.63/0.47); dark All lost synchronized only. Repeat before optimizing a single outlier. The original image metric undercounted errors; corrected same-frame evidence is under E1 below. Sumie's CPU minimum sweep is shorter than its GPU synchronized sweep here, but longer than queued GPU. **Do not choose a backend by this table alone**: costs of final display, CPU availability, idle wakeups and target resolution matter.

`sumie/tests/speed.rs` is a different target: RGB565 on desktop, best of five batches. Selected samples: parsed TextShader 240×120 **858.4 µs** (includes parsing), radial round gradient 400×400 **558.5 µs**, smoothed image 240×120 **161.6 µs** vs stretched 22.5, rounded backdrop blur 240×120 **120.4 µs**, across gradient 400×400 **45.5 µs**. These operations are not visually equivalent. `reuse_bench` reports zero warm allocations for its transformed gradient, isolated compose and squircle. Neither suite measures real MCU wall time or every path.

### Tsubo vs Taffy 0.15.1

| 2,000 alternating-width layouts | Tsubo | Taffy | Ratio |
|---|---:|---:|---:|
| 838-box dashboard | 29.4 µs | 92.5 µs | 3.15× |
| 600-box wrapped row | 19.1 µs | 51.7 µs | 2.71× |

Tests `taffy_oracle.rs:1102` and `walk.rs:2057` reuse trees. First includes Taffy's root style clone/set and checks last width, not all rectangles. Second checks initial root height. These are API-level resize wins, not proofs of identical work, construction speed, grid superiority or better incremental performance vs Taffy. Benchmark both cold construction and already-built equivalent trees. Assert all rectangles outside timed section at both widths, including overflow, using documented per-case rounding rules.

**Incremental, Tsubo only:** 1,601 boxes: 67.6 µs full → 1.78 µs same-size text edit → 21.8 µs taller edit. Wrapped-text variant 74.0 → 1.9 → 21.7 µs; taller edit measured 2 but placed 1,600. Placement propagation is the next question, not just measuring fewer leaves. Distinguish mandatory movement of every visible item from work on offscreen or unchanged subtrees.

**Scaling cliff:** standalone `walk.rs:2140`, four columns, root touched each round. ns/child:

| Children | 100 | 400 | 1,600 | 6,400 |
|---|---:|---:|---:|---:|
| Plain | 37 | 35 | 39 | 38 |
| Row spans | 52 | 50 | 55 | 55 |
| Dense | 89 | 226 | 1,199 | 4,466 |
| Dense + row spans | 107 | 243 | 1,230 | 4,512 |

Dense at 6,400 ≈28.6 ms vs plain 0.243 ms; already beyond a 60 Hz frame before painting. Dense cases also vary column spans, so add a matching non-dense control. This is **standalone Tsubo**, not a measurement of Fusuma's different dense walk.

## E5 — CPU page profile and oracle timing correction

The oracle timed `Showcase::frame` for Vello but `vello_oracle::CpuScene` renders lazily in `pixels()`, reached by `Probe::pixel`. Timing therefore omitted Vello rasterization and allowed pending work to accumulate. With 20,000 Cyberdeck Charts invalidations and no pixel reads, `regression_profiled_frame_finishes_before_next` failed twice with Vello 0.4.0 `alpha_idx too large`; completing each frame with `pixel(0,0)` prevents it. Both engines now read the same pixel inside the timed interval. The image threshold was not changed; 126 pre/post side-by-side PPM pairs were byte-identical.

Three corrected release sweeps on Apple M4 Pro, macOS 26.7.3, rustc 1.100.0, LTO, 1024×600, dark/light, min of six invalidated frames (ms; sumie / Vello CPU):

| Cyberdeck | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| dark List | 0.61 / 0.58 | 0.60 / 0.59 | 0.60 / 0.60 |
| light List | 0.57 / 0.58 | 0.59 / 0.59 | 0.61 / 0.59 |
| dark Charts | 0.67 / 0.74 | 0.68 / 0.76 | 0.67 / 0.79 |
| light Charts | 0.72 / 0.86 | 0.71 / 0.86 | 0.81 / 0.75 |

The 27–30% loss is **not reproduced under completed-frame timing**. Dark List is near a tie; dark Charts favors sumie on these runs. This is not a robust cross-machine or tail-latency claim.

Profile-only: 12,000 completed full frames per dark page/engine, `sample` at 1 ms for 5 s; release LTO with `CARGO_PROFILE_RELEASE_STRIP=none` and debug 0. Mean wall time: Charts sumie 0.768 / Vello 0.827 ms; List 0.628 / 0.649 ms. Sumie's three largest **exclusive top-of-stack** entries (worker-thread samples; percentages are samples, not time saved):

| Page | #1 | #2 | #3 |
|---|---|---|---|
| Charts, 3,817 samples | `coverage_in` 624 (16.3%) | `Buffer::fill_solid` 393 (10.3%) | `clip_cover` 328 (8.6%) |
| List, 3,858 samples | `coverage_in` 1,133 (29.4%) | `Buffer::fill_solid` 445 (11.5%) | `Cells::line` 353 (9.1%) |

Vello's top three were strip render / strip generation / bucket-and-rasterize on Charts (732/346/331 of 3,845) and strip render / bucket-and-rasterize / fine paint on List (889/412/380 of 3,849). Inlining and the test harness affect attribution; these are investigation leads, not proof of a cause or an optimization. No rasterizer was changed. Reproduce the targeted profile with `FUSUMA_ORACLE_PAGE=Charts FUSUMA_ORACLE_ENGINE=sumie FUSUMA_ORACLE_FRAMES=12000 cargo test --locked --release -p vello-oracle --test gallery_pages regression_profiled_frame_finishes_before_next -- --exact --ignored --nocapture`; use `List` and `vello` for the others, with `CARGO_PROFILE_RELEASE_STRIP=none` for symbols.

## Fix evidence and correctness first

1. **E1 — GPU oracle arithmetic: fixed.** The RGB channel differences are widened before summation; the regression checks 0, 255, 256, 510 and 765 against the CPU oracle's per-channel accumulation in both directions. On the same Metal-captured frames, 70/126 page means changed (69 at three printed decimals); Fusuma light Icons went from 0.300528 to 0.334556/255, the corrected maximum. The GPU page comparison passed unchanged at its <2.0 bound; five manual channel/operator mutants were caught. **Still open:** localized max/count and alpha-sensitive fixtures, and making missing adapters an explicit skipped result or required failure on a designated GPU runner. The ignored benchmark currently returns success when an adapter is unavailable; this Metal run actually rendered all 126 pages.
2. **E2 — Path cache accounting: fixed.** The 16 MiB logical budget now charges `size_of::<PathCmd>()` per command, the key/value entry and initialized coverage contents through one helper. On this host `PathCmd` is 28 bytes (not 12). Same-key and hash-collision replacements subtract the old charge before deciding whether to evict; an oversized candidate leaves old entries alone. Exact-boundary, replacement, collision, oversized and many-small-entry regressions pass; seven changed-line mutants were caught and 53 Metal GPU tests pass. This bounds the accounting, not RSS: hash-table spare capacity, allocator metadata and spare vector capacity are not included.
3. **E3 — Dense row narrowing in UI: fixed.** An end-to-end 4,373-child, two-column grid with 15-row spans reproduced child 4,370 at row 65,535 instead of 65,550 and an extent of 65,550 instead of 65,595. Rows and sort keys now remain `u32` in the dense side table; Node remains 224 bytes. Unexpected short scratch appends and marks new rows instead of overlapping the origin; this exceptional fallback may skip an earlier hole. The large-grid and injected-short-scratch regressions pass; all 15 changed-line mutants were caught (one in an isolated rerun after timing out). Layout gate, all ten 40,000-case walk-oracle runs, release workspace, clippy, quality and design checks pass.
4. **E4 — Transforms and compositing.** `sumie/src/cpu/transform.rs:381–400,907` clips visible source scratch dimensions to 4096; tests pin truncation. Not a limit on all primitives. Test scaled-down wide images, large offscreen text and rotated effects where far edge should remain visible. Tile only scratch-dependent paths, with filter halos and global sampling origin. Compare seams at 4095/4096/4097 to smaller reference slices. Separately address W9 alpha overlap in `cpu/icon.rs:434` and premultiplied rounding in `cpu/transform.rs:892`. Styled strokes exceeding GPU clip capacity may round differently over existing pixels (`sumie/README.md:64`); test deep clips over translucent backgrounds.
5. **E5 — Layout edge cases.** `tsubo/src/tree.rs:774` stops soft-wrap settling after two extra rounds and clears marks. Not a demonstrated bug: generate deeply nested percentage/ratio/wrap cases, compare another forced full pass, detect oscillation and specify deterministic fallback. `tree.rs:564` clears first cell as dense sentinel after scratch exhaustion, but earlier siblings may retain cells. Test scratch large → short → large and define whether stale `Nodes::cell` values are observable. Preserve ordinary placement fallback.

## Sumie: how to extend the lead

Proceed in small experiments. Promote only when the target trace improves and unrelated pages stay within measured noise. Separate existing machinery from proposals:

| Order | Work and source | Experiment and acceptance |
|---|---|---|
| S-A | Profile losing pages and frame tails | Instrument `Gpu::draw_sprites`, `put_drawn`, `path_mask`, `atlas_room`, `gpu/shade.rs` and CPU `rasterize_in`. Count submits, runs, uploaded bytes by kind, clipped area, fallback pixels by reason, glyph/path misses, rasterized edges, masks and temporary peak bytes. `Gpu::sent()` flushes: sample at frame boundaries only. Compare dark Data with light Data, Cyberdeck Charts/List with flat decor and identical data. Require a trace attributing a loss before changing code. |
| S-B | Reduce CPU hot-loop work | Separate `TextShader::parse` from `run` and reuse expression programs. Hoist constants and per-frame/row terms; specialize `shade_row` before W7. Preserve saturating/exceptional arithmetic, including division by zero. `cpu/mod.rs:1736` already has a 256-color radial table; test mirrored distances and integer threshold runs instead of per-pixel root, not another color LUT. Test odd centers, clipping, transparent stops, RGB565 and RGBA8 against scalar reference. For repeated scaled pictures, benchmark cached sampling indices/weights with bounded memory. |
| S-C | Reduce cache cliffs, not just average cost | CPU `cpu/text.rs:207` clears masks/hints above 4,096 entries; GPU `gpu/mod.rs:2467` drains then clears a near-full atlas; `gpu/kept.rs` clears its entire path map on budget overflow. Exercise 0.9×, 1.1×, 2× capacity with mixed scripts, zoom and animated icons. Compare segmented hot/cold pages or generations to current clear-all. Keep exact path comparison; test stale atlas generations, device loss, resize, font/theme changes, large one-shot content. Accept on p99, bytes and hit rate together. |
| S-D | Retain unchanged draw work (S6) | `gpu/mod.rs:1260` already reuses buffers but writes complete pending sprite/quad arrays per flush. Retain stable chunks **above** flush, by node generation and paint dependencies. First prototype repeated static panels + moving caret; separate translation, opacity and clip updates from geometry. Coalesce dirty ranges; preserve painter order and invalidate backdrop readers when content behind changes. Measure replay cost vs existing damage path, not only full redraw. No stale pixels, no steady readbacks, no extra idle frames. |
| S-E | Close Vello's potential advantage on dynamic vector scenes | `path_mask:1876` checks bounds and hashes paths even for cache hits; non-cacheable paths use clipped CPU coverage. Add immutable path handles with revision-based invalidation for reused charts; preserve slice API. Test panning, scale/rotate, morphing curves, stroke dashes, deep clips and large SVG/map scenes. Compare native affine quads, CPU-generated sparse strips and GPU path binning only where uploads/CPU raster dominate. Keep tiny-shape fast path and bounded chip implementation. A GPU pipeline isn't a win if submission overhead eats it. |
| S-F | Complete visual features independently | Finish asymmetric shadows (W3), WGSL for compatible TextShader subset (W7; expression shader, not glyphs), bitmap emoji CBDT/sbix in addition to COLR. Then retained transformed layers, optional Kawase backdrop, glow and animated border paint. Existing `Shader::wgsl`/kernel support is not missing. Benchmark cold compilation separately. Keep approximate blur opt-in, never silently change reference pixels. |

**S-B measured slice.** `TextShader` already parses into a reusable fixed-size program; the old sumie speed test parsed inside every timed draw and did not represent reuse. The benchmark now parses before timing. Row execution folds frame- and row-invariant subexpressions without allocation, using the same saturating/exceptional arithmetic as scalar evaluation; an independent copy of the old evaluator checks both entry points. Radial rows carry their quantized distance index and update it by exact integer thresholds instead of taking a root for each pixel; clipped, odd/even, translucent, multi-stop and chunk-boundary RGB565/RGBA8 fixtures compare with the original scalar root. No public API or tolerances changed. There is additional fixed-size row scratch; actual MCU stack usage and performance are not measured.

On the M4 Pro, release LTO, 20 alternating AB/BA old/new process pairs, each with 10 warmups and 100 timed draws: reused 240×120 text shader median-of-process medians **781.0 → 722.8 µs**, median-of-process p95 **808.05 → 745.55 µs**, median paired ratios **0.9272 / 0.9193**. Rounded 400×400 radial: **545.65 → 249.9 µs**, p95 **568.65 → 305.7 µs**, ratios **0.4564 / 0.5292**. Checksums match for each pair. Other workers were active; these are shared-load microbenchmarks, not idle-host measurements or frame-tail guarantees. The ratios are medians of paired per-process median and p95 ratios, not pooled p95s. No scaled-picture caching was attempted.

Changed-line mutation runs: fusuma-render 49 caught, 2 unviable, 1 equivalent (removing the single-constant row fast path uses the general interpreter and produces the same output, slower); sumie 34 caught, 2 timeouts (mutations of `k -= 1` and `k += 1` can make the threshold loop nonterminating; timeouts are not counted as kills). Scalar differential fixtures, CPU shared conformance, no-default-feature checks, the 53-test required-adapter Metal GPU suite, and the full quality gate were run; see the commit for final gate state. No change was made to GPU math. W7, wider workload benchmarking and radial performance on chips remain open.

**S-C CPU glyph-cache slice.** The 4,096-mask clear-all cliff is reproducible. A bounded second-chance queue now evicts at most one mask per lookup after probing at most eight entries, instead of clearing every mask and hint. The cache may briefly contain 4,097 masks; hint instances are separately bounded to 4,096. A hit at exactly 4,096 does not evict, an evicted real glyph is regenerated with identical coverage, and monotonic serials still distinguish GPU atlas entries. Frequently used entries get a second chance, not guaranteed LRU. Icons, GPU atlas and GPU path-cache clear-all remain unchanged and need their own measured traces.

Twenty alternating AB/BA release-process pairs on the M4 Pro under shared load, 102/130/234 measured frames after warmup. Each frame lays out a changing-size 70-character Latin/Greek/Cyrillic sample and a fixed hot line; labels approximate distinct-key working sets, not exact capacity ratios, and available fonts may not cover every script. Median-of-process frame median / p95 / p99 (µs), before → after: **0.9× 6.9/8.0/8.35 → 6.5/7.55/7.85**, **1.1× 1024.2/1163.5/1557.8 → 132.2/169.75/184.85**, **2× 1150.4/1375.1/1415.6 → 1131.1/1347.85/1369.6**. Median paired ratios for those three statistics: 0.941/0.944/0.934, 0.128/0.146/0.119, and 0.986/0.983/0.971. Hot-line misses / lookups were 0/2550 → 0/2550, 50/3250 → 7/3250, and 100/5850 → 12/5850. Coverage checksums match per pair. This is a glyph-layout/mask trace, not an end-to-end application or idle-host benchmark; only 1–3 observations determine each p99.

Memory tradeoff at trace end: 1.1× retained mask-vector capacity **1,051,893 → 2,063,232 bytes**, plus **262,144 bytes** new queue capacity; at 2× **8,083,995 → 8,726,431 bytes** plus the same queue. These are not peak RSS and exclude B-tree nodes, allocator overhead and hint-instance memory. The 0.9× queue held 131,072 bytes. `regression_hot_glyph_survives_capacity_pressure` first failed (serials 1/2/3 → 4/5/6); capacity, hint-bound and regenerated-coverage regressions pass. Changed-line mutation: 13 caught, 1 unviable; 53 required-adapter Metal GPU tests pass. The full quality and design gates are recorded with the commit; no new pixel tolerance.

**S-C GPU path-cache slice.** The old 16 MiB logical budget cleared every path on overflow. A byte-accounted, bounded second-chance clock now probes at most eight entries per insertion, retaining recently reused paths; if a large candidate cannot fit after those probes it is drawn but not cached. Exact path/stroke comparison and collision replacement remain; the logical charge includes one queue key per entry but not spare HashMap/queue capacity or allocator metadata. The `regression_hot_path_survives_budget_pressure` initially failed, and additional regressions cover collision queue consistency, large replacements, budget boundaries, bounded probes, and exact CPU/Metal pixels after real path-cache pressure.

Twenty alternating AB/BA release-process pairs, M4 Pro Metal, 300 synchronized frames per sample after warmup: each frame draws a static path and one changing ~0.5 MiB coverage path; the separate GPU atlas is disabled to isolate CPU path-cache policy. Approximate working-set ratios are based on measured logical entry size. Median-of-process median / p95 / p99 (µs), before → after: **0.9× 198.3/296.6/326.4 → 198.15/295.2/323.7**, **1.1× 1635.45/1731.85/3205.4 → 1634.55/1705.4/1757.6**, **2× 1643.55/1742.3/3211.9 → 1637.8/1711.1/1762.9**. Median paired ratios: 1.001/0.992/0.987, 1.000/0.986/0.548, 0.995/0.984/0.548. Hits / 600 lookups: 600 → 600, 290 → 300, 290 → 300. Per-trace upload totals were unchanged, checksum matched, and there were no timed readbacks. End-of-trace logical cache bytes rose at 1.1× from 10,370,377 to 16,584,421 and at 2× from 13,027,486 to 16,651,345; this is intentional retention, not RSS. Shared load and the synthetic dynamic path limit generalization. Changed-line mutation: 32 caught, 1 unviable; full gates and required-adapter GPU suite recorded with the commit.

**S-C atlas negative result.** A separate 300-frame synchronized text trace with 32/64/128 KiB atlas budgets showed clear-all generations at 32 and 64 KiB. A two-page prototype was tested in 20 alternating process pairs and discarded: at 32 KiB median / p95 / p99 were **191.2/232.05/288.1 → 196.55/234.2/298.1 µs** (paired ratios 1.032/1.016/1.031), rotations 44 → 82, uploaded bytes 2,724,804 → 2,716,368; at 64 KiB p99 was 277.95 → 269.55 µs (ratio 0.980), rotations 22 → 44 and bytes 2,699,780 → 2,698,784. At 128 KiB neither rotated. The prototype increased rotations without a robust tail win, so atlas behavior is unchanged; this does not prove that other workloads or a different allocator cannot improve it. Icon masks also remain clear-all and have not been benchmarked.

**Other experiments:** cache alpha-only shadows of resizable cards as nine-slice masks where corners cannot overlap; fallback for small boxes. For software drawing compare single-thread vs independent dirty tiles only above measured crossover; include halos for blur and serialize backdrop dependencies. On e-paper, optimize changed pixels, aligned transfer windows and number of panel refreshes rather than FPS. For no-alloc raster, test offscreen edges against 160-edge cap before trying early clipping: preserve winding, joins and dash phase. Oversized paths currently report `TooComplex`; never partially draw on failure.

## Tsubo: how to extend the lead

**T-A — Fix dense scaling first.** The original `tsubo/src/tree.rs:414,469–514` took a batch of 16 cells in reading order by scanning the entire sibling list for each batch. At 6,400 items that was roughly 400 scans × 6,400 siblings per complete enumeration, before repeats. The bounded fallback is still quadratic even if packing is cheap. `dense.rs:place` also searches from the earliest unfinished row: persistent narrow holes can force repeated scans for wide items. Instrument the two independently (visits, row probes, sort work, scratch bytes). A larger constant batch is not a fix.

- Fast path: detect monotone cell order during pack and walk directly when possible. Otherwise offer caller-provided reading-order scratch or a next-link side table; sort `(row,col,id)` once, reuse across sizing and placement. Preserve stable source order for focus and semantics. Keep current bounded fallback without scratch. `fusuma-ui/src/dense.rs` already sorts and links cells; benchmark separately and reuse its temporary `taken`/`placed` buffers if allocation profiles justify it.
- For packing under adversarial holes try one earliest possible row per **width** where rejection is independent of requested height. Never skip a row just because a taller item failed. Compare with brute-force first-fit on random tiny grids. Proposed goal: 6,400 benchmark <3 ms on this host with scratch, 4× nodes ≤6× runtime, plain grid ≤5% regression; use counters for portable CI. Preserve no-alloc, cursor and Node budgets.

**E2 dense-walk result.** The grid walk detects placements already in sibling order and visits them directly without an index. Otherwise callers can provide per-grid `Nodes::dense_index`/`dense_index_mut` slices; packing sorts an index once, which measurement and placement reuse. Missing/short index storage keeps the old bounded batch walk; the separate row-byte scratch remains required and exhaustion falls back to ordinary grid placement. Source/focus order is unchanged. On the 64-bit M4 Pro, an index entry is 24 bytes (153,600 bytes for 6,400 entries), lent by the caller, never allocated by tsubo. Seven samples of ten full layouts each, serial same sitting, 6,400 children: ordered dense **26.534 → 0.276 ms**, backfilled dense with row spans **35.275 → 1.656 ms** with index, and matching plain grid **0.402 → 0.398 ms**. Indexed 1,600 children: 0.354 ms (4× nodes, 4.68× time); without index the backfilled case remains 34.343 ms. These are one-host medians, not tail latencies or a hardware-independent guarantee. `regression_ordered_dense_grid_does_not_rescan_siblings_per_batch` first failed at 658,406 style reads for 1,600 children; indexed/fallback randomized, nested, short-buffer and row-scratch exhaustion regressions compare rectangles. `walks_agree` passed five 40,000-case seeds in each feature set with caller indexes, layout gate, workspace all-feature clippy with warnings denied and design check pass. Changed-line mutation run: 33 caught, 15 unviable, one equivalent (`<` → `<=` in the monotonicity check; `Packer` reserves at least one free cell per child, so their start positions cannot tie). No timeouts. Adversarial row-probe scaling in `Packer` is not fixed or measured here.

**T-B — Share rules, not storage.** `tsubo::tree` and `fusuma-ui/src/layout.rs` use different walks. Keep them if profiling justifies it; extract common sizing/rounding functions, one discrepancy and test per change. Compare incremental vs from-scratch after mutation, resize, removal, reorder and text scaling. `taffy_oracle.rs:415` skips overflowing cases and allows 2 px in nested flex; wrapping oracle is stricter. Publish matched/exact/rounded/unsupported/skipped/failed counts per family, not a single misleading percent. Add overflow, baseline, pins, max-lines and orthogonal flows. Include Taffy fixtures and small browser-derived references where Taffy and CSS differ. Never widen tolerance for a green build.

**T-C — Avoid unnecessary work.** Track full Style loads and `Child` reconstruction across 7/8/9/32/256 siblings, width-dependent text calls, flex freeze passes, and dirty/placed counts. Reuse measured paragraphs by text revision, style/font generation, scale and constraint; ensure baseline, line breaking and ellipsis share the same result. Use `Nodes::content_at` where appropriate. Explore caller-owned scratch for long lines and split cold style data only after measuring. Check software wide-integer cost on 32-bit; keep exact overflow-safe reference. Add viewport-relative movement for large lists only if it preserves hit testing, invalidation and accessibility.

### CSS-inspired feature order

| Priority | Feature | Scope and tests |
|---|---|---|
| 1 | Logical inline/block edges, RTL, four insets | Mirror nested rows, grid placement, start/end margins and overlay anchors. Direction is not equivalent to reversing children or shaping bidi text. Keep keyboard order explicit. Test Arabic/Hebrew with mixed LTR controls. |
| 2 | Precise sizing preset | Fractional percentages are available as `Length::PercentBasisPoints` (evidence below); opt-in CSS defaults (`shrink:1` vs current 0), definite vs indefinite sizes, `min-content`, `max-content`, `fit-content`, box sizing and bounded `clamp` remain. Preserve the pinned wrapped 50%-child behavior in legacy mode. |
| 3 | Responsive grid | Add `minmax`, explicit row tracks, intrinsic and fraction distribution, then full repeated `auto-fill`/`auto-fit` including empty-track collapse. `areas::auto_fill` and named area templates already exist; do not reimplement those helpers. Add line placement and negative indices before named lines/subgrid. Exercise content and spans across tracks. |
| 4 | Flex and overflow completeness | Column wrapping, wrap-reverse and line alignment; stable visual `order` decoupled from source order. Define scrollable content extent separate from paint overflow; expose first/last baseline. Test focus, scroll anchoring, sticky and clipped children in both walks. |
| 5 | Capacity tiers | Equal grids reach 255 columns but row spans must lie wholly inside columns 0–15. Explicit and dense tracks limited to 8. Offer wider caller-provided occupancy/track scratch with diagnostics on fallback, not larger fixed arrays for every MCU. Expose why a span was reduced. |

Taffy 0.15.1 has broader grid, direction, inset and optional block-layout vocabulary (`src/style/mod.rs`); repo oracle enables flex/grid, not block. No need to mimic document flow unless product needs it. Tsubo's differentiators are caller-owned storage, deterministic integer geometry, dirty propagation and integration with desktop through MCU. Do not equate CSS parity with passing Taffy on a restricted subset.

**Fractional percentage evidence.** `Length::PercentBasisPoints` expresses hundredths of one percent, rounded to the nearest pixel with half pixels up and saturation at `u32::MAX`. Whole-percent behavior and the wrapped-percent legacy rule are unchanged. The Taffy regression matches 12.5% of 200 px; fractional values are also generated in the five `walks_agree` seeds (40,000 cases each in `box-model` and `box-model,alloc`). The allocation-free paths, workspace layout gate with warnings denied, design check and 224-byte Node check pass. Changed-line mutation checks: tsubo 36 caught, one equivalent (`>` to `>=` at the saturation boundary returns the same maximum); fusuma-ui 15 caught. Twenty alternating AB/BA process samples of the 902-node dashboard's average full-layout time on a busy shared host: before median 45.1 µs, p95 74.9 µs; after median 44.2 µs, p95 50.5 µs. These are percentiles of batch averages, not individual-layout latency, and concurrent work makes the tails noisy; they do not establish a performance improvement. No broader CSS preset or intrinsic track sizing is implied.

### Differentiators worth prototyping after correctness

- **Container adaptation without a stylesheet engine:** choose typed style variants from definite upstream constraints. Detect cycles, pin deterministic fallback. Test same panel in sidebar, split view and full window.
- **Scroll anchoring + variable-height virtualization:** existing `fusuma-ui/src/virtual_list.rs` is starting point. Add optional prefix index for measured heights, estimated extents and stable anchor keys. Insert above viewport without jumping; O(log n) offset lookup where measured worthwhile. Extend to grids only after list tests.
- **Anchor fallback lists:** extend existing `anchor::place` flip/clamp with ordered positions scored by visible area, safe area, IME occlusion and previous choice. Prevent oscillation on resize.
- **Layout-to-render change stream:** optional visitor emits stable ID, old/new bounds, clip and movement kind. Translation-only subtrees can move in Sumie without re-rasterization. Keep damage conservative for shadows, masks and backdrop. Use same stream for a debug overlay explaining why something remeasured or painted. No mandatory allocation or renderer dependency in Tsubo.
- **Shared track groups:** opt-in cross-panel alignment of labels, table columns and baselines before general subgrid. Compare two-pass cost and bound dependencies. Defer masonry, vertical writing and full block layout until a real application requires them.

## Benchmark contract and handoff

1. Start E1–E3 as separate regression-first changes. Then run S-A and T-A independently. Before changing public interfaces consult `docs/plans/README.md` and repo skills. Keep engine improvements separate from visual features. Do not merge crates, change defaults or publish.
2. Build standalone comparators per TSUBO T0/T1 and SUMIE S6. Pin versions and features; use identical recorded inputs and validate output before timing. Include minimum, median, p95/p99, confidence intervals across alternating AB/BA process runs, allocations, peak scratch, CPU time, GPU timestamps where available, uploads, present latency and readbacks. Separate cold creation/compilation, warm redraw, idle, damage, scroll, resize and animation. Use hundreds of frames per trace and enough samples for tail estimates. Store raw results and environment; mark unavailable hardware skipped, never passed.
3. Matrix: gallery including newer designs, editor typing/IME, multilingual document, 100k-row virtual list, parameter-driven charts, SVG/map zoom, mixed backdrop+clips, 1×/2×/4K, 1% vs 100% damage. Layout: 100–10k nodes, flat/deep, dense holes, text-heavy, constrained flex, RTL, one dirty leaf, viewport change, no-op. Compare equivalent text measurement callbacks. Run Metal, integrated/discrete Vulkan or DX12, browser and a real MCU separately. Software adapters for correctness, not hardware ranking.
4. Proposed targets, not results: ≥20% lower median on primary UI traces with no material p95 regression; investigate repeatable >5% regression on protected paths; dynamic vector within 1.5× Vello time before claiming broad competitiveness. Combined frame p95 inside 16.67 ms at 60 Hz and 8.33 ms at 120 Hz on named reference devices. On chips report RAM, stack, firmware, bus and power instead. Require existing pixel, damage, fuzz, allocation, feature and mutation gates; `just layout-gate` for layout, project gates before commits. No new tolerance or Node growth without approval.
5. Report: before/after by scenario, worst loss, correctness changes, unavailable tests, evidence links and go/no-go for next package. Keep a negative result if it prevents wasted work.

