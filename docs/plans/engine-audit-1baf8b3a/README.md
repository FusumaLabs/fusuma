# Fusuma performance and parity audit — 1baf8b3a

**Keep the specialized engines. Fix dense packing before chasing smaller wins.** Tsubo handles the ordinary resize and retained-edit workloads well, but a three-column dense grid takes 20.1 ms for layout alone at 6,400 items. Sumie wins the static UI sweep, not the general path benchmark. Geometry reuse changes the GPU winner. Neither comparison establishes full CSS, visual, or end-to-end frame parity.

## Scope and evidence

Audited [origin/main at 1baf8b3a](https://github.com/FusumaLabs/fusuma/tree/1baf8b3a4cf71d2e22e4dfd4f83c6b17798394e1) in a detached worktree, not the 348-commit-older checkout at 68512b1f. All source references below refer to that snapshot. CodeGraph 1.6.7 indexed 20,990 nodes and 131,892 edges. Traced host reconciliation, layout walks, packing and path dispatch; checked actual Rust branches and benchmark boundaries against source. Graph edges are not runtime profiles.

Apple M4 Pro, Metal, macOS 27.3.1, rustc 1.100.0, locked offline release builds, serial measurements on a shared machine. No cross-device inference. [Selected test and timing output](observations.txt) · [vector quantiles and geometry hashes](vectors.csv) · [test-only diagnostic changes](diagnostics.patch). These are excerpts, not a full raw-frame archive. No product changes.

Comparators from Cargo.lock: Taffy 0.15.1 with tree, flexbox and grid; single-threaded `vello_cpu` 0.4.0 u8 pipeline; `vello_gpu` 0.4.0 **sparse strips**, formerly Vello Hybrid, not compute-centric `vello`. It also builds strips on CPU (`vello_gpu/src/lib.rs:8–14,66–76`, `scene.rs:361–393`). The GPU figures include host work. No comparison to an optimized parallel Vello CPU configuration.

## 1. Tsubo vs Taffy

### The strongest wins and the counterexample

Two walks matter: standalone `tsubo::tree` over caller storage, and the Fusuma widget tree using Tsubo primitives. A result for one does not automatically transfer to the other. The matched harness verifies geometry against fresh trees and Taffy, alternates engine order and separates setup, first layout and retained changes. Below: **ns per edit**, range across three runs of the median of seven 200-edit batch means. Allocator instrumentation enabled. Not p95 latency. `crates/fusuma-ui/tests/walks_agree.rs:2610–2855`.

| Matched retained fixture | Standalone | Toolkit | Taffy |
|---|---:|---:|---:|
| Fractional column wrap | 195–202 | 253–274 | 431–466 |
| Fractional column half | 197–216 | 252–269 | 442–478 |
| Row wrap grow | 563–591 | 634–657 | 975–981 |
| Row wrap shrink | 704–767 | 842–874 | 873–903 |
| Column wrap grow | 611–626 | 768–778 | 708–719 |
| Column wrap shrink | 831–932 | 1,012–1,116 | 566–626 |
| Equal four-column grid, 12 leaves | 571–611 | 709–738 | 4,532–4,860 |

**Column shrink loses in both walks**, by ~1.4–1.5× standalone and ~1.8× toolkit. Column grow changes winner at the widget boundary. Small absolute cost: do not project this ratio onto a whole app. In run one, column shrink first layout was 903/1,160/584 ns respectively, setup 166/298/321 ns; cheaper construction does not cure repeated layout. A separate 600-child transposition measured 48.2 µs row vs 64.6 µs column (toolkit only). Instrument `place_column_wrap` → `ColumnCells` → `cols`, `shifts`, `next` and cell reads (`tsubo/src/tree.rs:2221–2260` under `crates/`), then compare visits per line and constraint solves. The timing does not identify a particular call as the cause.

Larger existing-tree resize tests: standalone 838 boxes **37.8 vs 80.4 µs**, wrapping 600 boxes **19.1 vs 46.7 µs**. Toolkit 902 nodes **44.4 vs 94.1 µs**, 600 wrapped **31.2 vs 45.3 µs**. These are separate fixtures. “From scratch” here means changed width, not tree creation. Dashboard checks are weaker than the matched harness (standalone checks last width, toolkit samples last card); Taffy style clone/set and output rounding are timed. `crates/tsubo/tests/taffy_oracle.rs:1159–1185`, `crates/fusuma-ui/tests/taffy_bench.rs:200–295`.

### Retained edits: how much is rounding?

Tsubo marks ancestors until already marked, returns early for a clean root with unchanged bounds, and bounds soft-wrap correction to two extra rounds. This depends on the adapter implementing dirty state, not the all-dirty defaults. Bounded correction is not a proof of convergence (`crates/tsubo/src/tree.rs:373–380,825–841,1486–1526`). Taffy also caches layouts and measurements and stops invalidation on empty caches. Its default rounded output still recursively visits the tree (`taffy-0.15.1/src/tree/cache.rs:216–262`, `tree/taffy_tree.rs:939–986`, `compute/mod.rs:342–355,375–434`).

Diagnostic: same 902-node binary, default / unrounded / unrounded / default process order. µs per operation, two run means per mode:

| Change | Toolkit, all runs | Taffy default | Taffy `disable_rounding()` |
|---|---:|---:|---:|
| Width | 44.1–50.1 | 94.7–94.9 | 89.1–89.5 |
| Cell still fits | 1.4–1.6 | 20.0–20.2 | 14.0–14.6 |
| Cell grows | 3.2–3.3 | 28.0–28.2 | 21.9–22.0 |

Rounding accounts for roughly 6 µs here, **not the entire gap**. Unrounded output is a sensitivity test, not equivalent pixel geometry. The harness counted 0 vs 1,551 allocations on one width change; not total storage or a general per-frame guarantee. In the standalone 1,601-box wrapping-text test, the small and tall edits both measured two nodes, but placed 0 vs 1,600 and took 1.6 vs 24.4 µs. Placement fan-out matters even with excellent measurement reuse.

### Largest performance risk: two different dense-grid cliffs

1. **Reading order after backfill.** In the existing 6,400-child holes/row-span fixture, 31.215 ms fallback vs 1.508 ms indexed. Index alone costs 6,400 × 24 bytes = 150 KiB on this host, plus occupancy storage. Ordered dense was 0.274 ms on a different fixture. Unordered fallback rescans in batches; indexed traversal trades storage and sorting for fewer scans (`crates/tsubo/src/tree.rs:598–669,778–821`).
2. **Finding a free cell before reading order.** New diagnostic: dense, every child spans two columns and one row, sufficient row scratch, mark root dirty before each layout. Medians of seven batches of ten. Only change for final control is column count; same 400 px width, so cell geometry also changes.

| Children | 400 | 800 | 1,600 | 3,200 | 6,400 |
|---|---:|---:|---:|---:|---:|
| Three columns, index supplied, ms | 0.094 | 0.354 | 1.340 | 5.233 | 20.112 |

At 6,400: **20.147 ms without index; 0.292 ms with four columns and index**. Repeated three-column run: 20.137 ms. `Packer::place` starts at `from`, advancing only past completely full rows (`crates/tsubo/src/dense.rs:37–63`). Every row retains one unusable cell. The next span-2 request revisits earlier rows; a single packing pass examines ~20.5 million candidate rows at 6,400. Doubling children nearly quadruples time. Ordered output means the supplied reading-order index cannot help. This is a standalone stress case, not evidence that normal widget screens miss frames.

**Fix experiment:** track a monotone earliest possible row per span for single-row items, invalidated on occupancy reset. Do not advance a span-1 cursor past holes or reuse a multi-row failure for a shorter item. Check wide rows, scratch exhaustion, resets, smaller later items and random placements against the independent first-fit implementation (`dense.rs:144–227`). Gate row-probe counts, not noisy CI clocks. Target <2.5× probes per doubling on this fixture, unchanged coordinates and no required heap. Preserve the existing ordered fast path.

Other scaling: 10,000 nodes/128 extended templates, unindexed → indexed preflight prefix 632 → 67 µs, end-to-end 1,115 → 336 µs (one run, batch p50). Lookup optimization is not a universal bound on track sizing; `crates/tsubo/src/extended_grid.rs:156–163` describes a quadratic worst case.

### What “parity” counts

321 Tsubo tests including manual benchmarks passed; ordinary toolkit `walks_agree` 46 passed. In the 13 named cases, toolkit with alloc and standalone with index each scored **11 exact, 2 unsupported**. Without row scratch standalone scored 10 exact, 3 unsupported. Known divergences include legacy content-sized wrapped percent width (0 vs 25 px) and a row span crossing the column-16 boundary; no row scratch can change dense ordering. Compact explicit tracks, extended templates and dense occupancy have different limits. Standalone dense supports up to 16 columns, not the eight stated in older docs (`dense.rs:20–39`). Generic RTL and general CSS track distribution are not guaranteed. See `crates/fusuma-ui/tests/walks_agree.rs:2033–2079,2277–2313,2380–2436` and `docs/CSS.md:47–53`.

Seed 7 nested flex: 0 failures **among 2,017 of 5,000**; overflow excluded, ±2 px per component. Wrapping rows: 0/10,000 outside their predicate. Neither means universal exactness. Grid baseline: 1/10,000 outside the predicate, still passes by design.

I instrumented the existing flat-grid generator without changing its inputs or pass rule. Seeds 7, 42, 2026 × 100,000. For every grid, take the maximum absolute difference in x, y, width or height over all children vs Taffy rounded output. Split on whether **any** child satisfies the oracle's narrowing predicate. `crates/tsubo/tests/wrap_oracle.rs:908–1092`.

| Grid cohort | Exact | Max delta 1 px | Max delta ≥2 px | Total |
|---|---:|---:|---:|---:|
| No narrowed child | 164,664 | 75,161 | 2 | 239,827 |
| Narrowing predicate triggered | 0 | 4,174 | 55,999 | 60,173 |
| All | 164,664 | 79,335 | 56,001 | 300,000 |

**54.89% exact; 81.33% within one pixel; only two cases outside the repository predicate.** Not contradictory: it permits x drift up to 2 px, exempts narrowed widths and sometimes their positions. The generator pairs Tsubo content sizing with a Taffy minimum width; intrinsic clamping vs overflow is a policy difference, not 55,999 proven solver bugs. The narrowing bucket is defined by output, not proof of cause. Largest component delta 95 px. Outside that bucket 239,825/239,827 were within 1 px. Do not extrapolate these percentages to real screens.

Pin seed 7 case 9933 (four auto tracks then fixed 40; child index 8 width 335 vs 333) and seed 42 case 17849 (auto/auto/auto/fixed 37/auto; child 1 width 169 vs 167). Keep exact, rounded, overflow-policy and unexplained counts separate. Compare against browser geometry before changing intrinsic sizing to match a library.

## 2. Sumie vs Vello

### Static gallery: robust CPU lead with a repeatable exception

126 design/theme/page combinations, 1024×600, full redraw. Sum of best-of-six page times, **not a frame or percentile**. Both CPU paths force completion with a pixel read. Sumie first, warm caches, fixed order (`crates/vello-oracle/tests/gallery_pages.rs:81–147,187–188`).

| CPU sweep | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| Sumie ms | 45.0 | 43.5 | 43.8 |
| Vello CPU ms | 71.4 | 68.9 | 69.8 |
| Vello time / Sumie time | 1.59× | 1.58× | 1.59× |

At printed precision Sumie won 124/126 each run. Cyberdeck List lost both themes every time: dark 550–560 vs 500–530 µs, light 530–570 vs 500–520 µs. Avoid retrying the rejected arithmetic shortcut (`docs/plans/CYBERDECK-UNIT-SLOPE-TRIAL.md`); compare coverage reuse across rows or repeated decoration before specializing arithmetic again.

All CPU sweeps: worst page mean RGB difference 0.334/255 (light Icons), maximum channel difference 1 where both 3×3 neighborhoods were flat. Thresholds <1 mean and ≤8 off edges; not a bound on all edges or alpha. Matched GPU native and copied outputs passed all 126 cases, including opaque alpha, RGB mean <2, worst 32×32 tile mean ≤16 and ≤2% pixels with any channel error >10 (`tests/support/matched_gallery.rs:165–192,245–271`, `tests/gpu_pages.rs:41–45,97–100` in vello-oracle). Not bit equality. Both adapters share Fusuma text shaping, so this does not independently validate shaping or fallback fonts.

### Matched GPU: medians vs tails

Same device and queue, engine and mode order balanced, one external copy for **each** engine, native target formats preserved, blocking completion, 1,000 observations per engine per mode per case. µs p50 / p95 / p99, rounded. No OS presentation, vsync, input handling or timed readback. `crates/vello-oracle/tests/support/matched_gallery.rs:195–237,277–386`. The older queued gallery charges a copy only to Vello; not used for a raster speed claim.

| Scene, copy mode | Sumie | Vello GPU |
|---|---:|---:|
| Fusuma dark Icons | 352 / 666 / 876 | 650 / 1,096 / 1,171 |
| Cyberdeck light List | 396 / 736 / 930 | 684 / 951 / 1,177 |
| Fusuma light Charts | 610 / 1,075 / 1,215 | 748 / 1,050 / 1,251 |
| Cyberdeck light Charts 1 | 656 / 1,094 / 1,257 | 774 / 1,052 / 1,188 |
| Cyberdeck light Charts 2 | 663 / 809 / 1,364 | 767 / 875 / 1,077 |
| Cyberdeck light Charts 3 | 662 / 751 / 953 | 764 / 841 / 983 |

Cyberdeck Charts median consistently favors Sumie; p95 winner changes, p99 favors Vello twice. Run 1 copy submit p50 261 vs 530 µs, wait p50 393 vs 245 µs. Host submission gains partly disappear by completion. Percentiles are not additive; blocking wait includes queue and host scheduling, not pure shader time. Repeat on a quiet machine with GPU timestamps and real presentation before treating tail differences as regressions. Pixel sweep covers 126 cases; matched timing here covers only four.

### Vector stress: reuse reverses the GPU winner

320×192, eight UI rectangles plus 32 small paths (256 commands) or four larger paths (144 commands). Stable repeats, cycle reuses 32 phases, stream uses new geometry. Generated before timing. Separate processes per engine, 32 warm frames, 512 measured frames; µs p50/p95 using nearest rank. Matched geometry hashes. CPU forces completion; GPU copies and waits. `crates/vello-oracle/tests/dynamic_vector_bench.rs:68–126,253–345,642–725`.

| Geometry | Sumie CPU | Vello CPU | Sumie GPU | Vello GPU |
|---|---:|---:|---:|---:|
| Tiny stable | 42/51 | 35/41 | 179/302 | 273/625 |
| Tiny cycle | 43/52 | 35/38 | 211/384 | 231/498 |
| Tiny stream | 45/56 | 35/42 | 341/561 | 238/444 |
| Large stable | 26/33 | 25/27 | 174/289 | 231/504 |
| Large cycle | 29/37 | 25/34 | 203/330 | 232/502 |
| Large stream | 33/41 | 26/34 | 263/430 | 233/505 |

Vello CPU wins all six medians. Sumie GPU wins stable and cycling medians but loses both streams. The 128-frame first run with opposite process order gave the same directions, not stable magnitudes (tiny stable CPU 82 vs 35 µs then 42 vs 35). Tiny stream GPU was 373 vs 242 µs then 341 vs 238. Do not compare these small synchronized GPU frames with batched throughput. Fixture pixel tests ran in the 128-frame pass; matching geometry hashes in the longer run are not pixel checks.

**Mechanism.** CPU `fill_path` constructs the outline and computes coverage (`crates/sumie/src/cpu/mod.rs:3689–3709`). GPU `fill_path` → `path_mask` → lookup → on miss `gpu_path_cover_at` on CPU → `cut_runs` → atlas → draw and keep (`crates/sumie/src/gpu/mod.rs:2068–2124,3229–3253`). The full CPU-sprite fallback is a different branch. Separate 128-frame `gpu-profile` run:

| Tiny case | Hits / misses | Reported sent bytes | Full path fallbacks |
|---|---:|---:|---:|
| Stable | 4,096 / 0 | 0 | 0 |
| Cycle | 4,096 / 0 | 4,784,128 | 0 |
| Stream | 0 / 4,096 | 5,849,472 | 0 |

Large stream also missed all 512 and sent 3,719,912 bytes. A coverage hit does not imply zero upload; zero fallbacks does not imply zero CPU raster. Counters do not isolate how much time each stage consumes. Increasing cache size alone cannot create reuse in a one-shot stream. Compare bypassing admission on first use, batching small uploads, and retaining cycling coverage on device as separate experiments. Track cold, hot, streaming and mixed hot-plus-stream pressure, transferred bytes, CPU coverage time and end-to-end completion. Preserve existing hot paths and bound memory (`gpu/kept.rs:10–60`).

### Feature parity is directional

- Vello CPU supports mask layers; upstream `vello_gpu` does not and the oracle declines them. Sumie GPU can isolate and mask a group with extra flush/save/copy work. Sumie CPU declines transformed masks and can fall back to per-draw masking when isolation storage is unavailable, affecting overlapping translucency. Test this separately from opaque gallery output (`crates/sumie/src/{cpu/mod.rs:3347–3407,gpu/mod.rs:3158–3187}`, `crates/vello-oracle/src/gpu.rs:935–939`, `vello_gpu/src/scene.rs:738–753`).
- Resource tiers matter: no-alloc CPU has a 160-edge limit, rectangular path clipping and integer translations. Transformed text, gradients and some effects have bounded scratch; oversized transformed images have virtual sampling. Desktop results do not qualify RGB565/no-alloc, WebGPU or integrated mobile memory budgets (`crates/sumie/src/raster/fill.rs:20–37`, `cpu/mod.rs:2899–2958`, `cpu/transform.rs:509–522,844–928`).

## 3. Whole-toolkit priorities

`Host::sync_children_themed` resets message bookkeeping and calls `rebuild_all` on the retained parent; a clean layout subtree does not automatically eliminate view traversal (`crates/fusuma/src/reactive/host.rs:87–105`). `trading_bench` on 924 nodes, 400 ticks: plain view/rebuild 28.2 µs + layout 35.7 µs; lazy 3.3 + 25.3 µs. Combined ~64 → 29 µs, not an 8.5× whole-frame win. `rebuild_bench` 1,600 rows: full sync ~143–144 µs, virtual pool of 30 ~1 µs even at 100,000 logical rows. The benchmark's “unchanged” sync resets the prior hot row on later iterations, and the virtual benchmark times sync only with integer µs granularity. Neither measures scrolling, raster or input-to-present latency.

| Priority | Next change or experiment | Acceptance evidence |
|---|---|---|
| 1 | Bound repeated dense searches; expose scratch/index requirements | Differential placement, probe scaling, 3 vs 4 column controls, no new mandatory allocation |
| 2 | Separate overflow-policy and exact comparisons; pin the two grid outliers | Preserve supported exact cases; classify each drift rather than loosening tolerance |
| 3 | Profile streaming vector coverage, cache admission and upload separately | Balanced process pairs, matched output and geometry, lower stream median without stable/cycle regressions or cache growth |
| 4 | Measure real scroll, resize, edits and animation at 1×/2× on desktop and a constrained target | Per-frame update/layout/damage/encode/submit/completion/present, p50/95/99, missed refreshes, allocation and peak memory; test cold and warm |
| 5 | Reduce column-shrink passes and List repaint work only when profiles justify them | Keep matched row/grow controls, full geometry and pixel gates; report absolute savings |

The 20 ms layout alone exceeds 60 Hz's 16.67 ms budget in the stress fixture. The sub-ms gallery measurements do **not** establish 120 Hz for an application. No device energy, peak RSS, mobile, browser or compositor claim was measured.

## Reproduction

Use a clean detached checkout at the pinned commit. Run commands serially; all cargo invocations below use `--release --locked --offline` (remove offline if dependencies are not cached). `observations.txt` includes selected output only. Initial broad ignored-test invocations required operator inputs: GPU runs were repeated with all frame variables set (23 passed); `browser_dense_overflow_walks` needs an external case file and was not evaluated. Do not interpret that missing input as a layout failure or a browser pass.

```sh
cargo test --release --locked --offline -p tsubo --tests -- --include-ignored --nocapture --test-threads=1
cargo test --release --locked --offline -p fusuma-ui --features box-model --test taffy_bench -- --ignored --nocapture --test-threads=1
cargo test --release --locked --offline -p fusuma-ui --features box-model,alloc --test walks_agree -- --include-ignored --skip browser_dense_overflow_walks --nocapture --test-threads=1
cargo run --release --locked --offline -p fusuma --example trading_bench
cargo run --release --locked --offline -p fusuma --example rebuild_bench
cargo test --release --locked --offline -p vello-oracle --test gallery_pages sumie_draws_every_page_as_vello -- --ignored --nocapture
SUMIE_GPU_REQUIRED=1 PERF02_CASE=1/false/Charts PERF02_FRAMES=1000 PERF02_HOST_FRAMES=1000 PERF02_COMPLETION_FRAMES=1000 cargo test --release --locked --offline -p vello-oracle --features gpu --test gpu_pages -- --include-ignored --nocapture --test-threads=1
# Repeat just matched_gallery_native_and_external_copy with PERF02_CASE=1/false/List, 0/true/Icons, 0/false/Charts and 1/false/Charts.
VECTOR_MODE=gpu VECTOR_ENGINE=sumie VECTOR_FRAMES=512 cargo test --release --locked --offline -p vello-oracle --features gpu --test dynamic_vector_bench benchmark_vector -- --ignored --nocapture
# Repeat cpu/gpu × sumie/vello; 128 frames Sumie first, 512 Vello first. For parity run nonignored dynamic_vector_bench tests with SUMIE_GPU_REQUIRED=1.
cargo test --release --locked --offline -p vello-oracle --features gpu-profile --test dynamic_vector_bench profile_vector_counters -- --ignored --nocapture
```

For diagnostics only, apply the adjacent `diagnostics.patch` with `git apply` in a disposable checkout **after** baseline runs. It targets the original tests; measurements used separate copies to preserve originals. `split` rows are no narrowing / any narrowing, columns exact / one / two or more pixels.

```sh
ORACLE_SEED=7 ORACLE_CASES=100000 cargo test --release --locked --offline -p tsubo --test wrap_oracle grids_agree_with_taffys_css_grid -- --nocapture
# Repeat seeds 42 and 2026.
cargo test --release --locked --offline -p tsubo --test walk speed_of_dense_grid_median -- --ignored --nocapture
UNROUNDED=1 cargo test --release --locked --offline -p fusuma-ui --features box-model --test taffy_bench ours_against_taffy -- --ignored --nocapture
# Run with UNROUNDED absent, present, present, absent (presence, not value).
```
