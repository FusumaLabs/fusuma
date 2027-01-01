# Fusuma retest: path uploads, shader fallback and dense layout

**Correction to [audit 2](../engine-audit-5e4c0f11/README.md):** withdraw the 96–128-path crossover for all-new geometry. That run described changing frames, not a fully cold geometry stream. Cases shared the same `Gpu`, and the first N path sets in case N+1 repeated the previous cases' geometry. It measured a changing cache-hit ratio alongside the change in path count. The 512-path gap was real; the shape of the curve was misleading.

## Scope

Measured upstream `efd36a89f8269115d0275cf4635d536e89ae1d29` in a detached checkout. Follow-up `8bebc40c` added two ordering regressions and docs only, not a change to the timed engine. The local development checkout `68512b1f` was not the target. CodeGraph (21,055 nodes / 132,335 edges, including audit fixtures) traced `atlas_path`, `put_cut`, `draw_sprites`, `upload_atlas`, `atlas_room` and glyph/picture callers. Compared the two upstream changes since `5e4c0f11`:

- `ad1864f7` separates host time spent on path coverage, splitting, cache insertion and atlas writes. Those timers are behind `gpu-profile`; no change to default upload policy.
- `efd36a89` adds a geometry test, **not** the reverted first-child scan optimization. No Tsubo solver, shader or shadow algorithm changed. The previous feature inventory and historical CPU/hybrid gallery results remain separate evidence, not fresh measurements here.

Apple M4 Pro / Metal, release, locked offline, Taffy 0.16.1 and compute Vello 0.12.1 via the previous report's comparator patch. Both GPU engines use one device and queue per process, matched external copy and exact submission wait; no display present. UI colors opaque, 320×192, 8 rectangles plus overlapping sawtooth bands. Path commands are prepared before timing. Each frame alternates engine order. Warm 24, measure 160; first and last timed images read back outside timing. Shared cache: baseline/trial/trial/baseline. Isolated table: repeated with reversed variant and case order, four processes per variant per displayed row. Median of process percentiles (average middle two), not pooled samples. Stage counts come from separate profiled processes; wall time inside a queue call isn't GPU execution time. **Diagnostic, not release qualification:** AC power, no recorded thermal warning, host load above the project's ≤2 quiet threshold. Do not treat small differences or tails as a stable ranking. No browser, mobile, lavapipe or end-to-end UI measurement.

## Why the old curve bent

The shared-device scaling run reproduced 5,120 hits out of 10,240 paths at 64; 10,240/15,360 at 96; 14,900/20,480 at 128. At 160 paths the cache missed 16,142 times but **22,352** writes occurred: some retained CPU entries needed re-upload after atlas rotation. By 256 and 512 every call missed. This is a useful *mixed-cache* test. It is not a clean way to choose the point to switch to GPU rasterization. No separate cache-size discontinuity was proven. See `shared.txt`.

For the controlled test, each case starts a separate process, warms pipelines using different geometry and checks measured reuse via counters. `first8` and `first16` take prefixes of a 32-path grid; `layersN` overlaps N distinct 32-path sets, not N compositor layers. `large-stream` is four larger, more segmented paths. `tiny-stable` repeats 32 paths throughout.

## Isolated results: p50 / p95 in µs

| Fixture | Sumie | Sumie trial | Compute paired with baseline | Compute paired with trial |
|---|---:|---:|---:|---:|
| tiny-stable | 251/1263 | 256/1216 | 655/1473 | 663/1522 |
| first8 | 323/1485 | 327/1393 | 637/1484 | 701/1526 |
| first16 | 376/1559 | 347/1616 | 658/1573 | 648/1530 |
| tiny-stream | 480/1619 | 391/1471 | 670/1520 | 667/1524 |
| large-stream | 370/1479 | 351/1446 | 640/1505 | 620/1430 |
| layers2 | 680/1808 | 511/1680 | 680/1521 | 667/1442 |
| layers3 | 1036/2028 | 639/1866 | 722/1107 | 742/1572 |
| layers4 | 1114/2032 | 781/1806 | 736/1522 | 783/1534 |
| layers8 | 2156/3582 | 1084/2209 | 957/1765 | 816/1711 |
| layers16 | 4033/5403 | 1962/3366 | 1262/2080 | 1083/2101 |

The two Vello columns run the same code. Their variation is a warning against small-margin conclusions. Each isolated stream had **zero measured hits**; stable had 5,120 hits and no writes. At 64 paths baseline medians tied, by 96 compute led in all four baseline processes. Trial moves the rough median tie to 128; p95 is still worse there. Do not select a shipping cutoff from these workloads. Across isolated sampled images the maximum absolute channel difference vs compute was 6/255, not proof of bit identity between variants.

**512 paths:** 4.033 → 1.962 ms median, 5.403 → 3.366 ms p95. All four trial medians (1.76–2.15 ms) beat all four baseline medians (3.94–4.20 ms). Compute still leads. Independent shared-cache runs also improved (3.30–3.34 → 1.51–1.53 ms). In isolated profiles, 81,912 → 162 writes over 160 frames, identical 18,173,376 atlas bytes, two rotations, 162 submissions and zero path fallbacks. Host queue-call time fell from 190.0 → 5.3 ms total. This removes calls, **not** payload. The remaining 98.5 ms coverage, 19.9 ms splitting and 29.9 ms admission total about 927 µs/frame in the instrumented trial; quad traffic is 91.6 MB over the run, five times atlas traffic. Do not subtract these host timers from uninstrumented GPU timings.

**Next steps:** qualify batching first. Then independently test compact edge/solid instance encoding, skipping admission for known one-shot paths, and GPU coverage for high miss rates. Keep the stable fast path. Gate by p95, memory and identical baseline/trial snapshots across all frames, not just average speed. At 8 paths and for stable icons the numbers do not support claiming a gain.

## Shadows and shaders

Baseline, 1024×600, median of three process p50s, 24 warm + 80 measured, same fixtures as audit 2. CPU ends at a pixel probe; GPU includes copy and wait.

| Case | CPU µs | GPU µs | GPU p95 µs |
|---|---:|---:|---:|
| Clear | 22 | 248 | 1,216 |
| Full group shadow | 11,596 | 3,417 | 6,871 |
| Tight group shadow | 898 | 1,034 | 2,141 |
| Rust ramp | 396 | 1,314 | 2,160 |
| Native WGSL ramp | 399 | 296 | 726 |
| Parsed text ramp | 7,190 | 9,211 | 9,933 |

Bounding the same 224×104 foreground with a 264×144 layer instead of full surface yielded 12.9× CPU and 3.3× GPU with zero final pixel difference in all three runs. This is a caller optimization for a specific halo, not evidence that standard widgets use full layers. Derive support from each kernel, offsets and clips. At 320×192 the GPU difference was small (~1 ms for either layer); twelve ordinary shadows took 347–349 µs on baseline. Ramps matched exactly at final readback. WGSL sent 256 vs 2,457,600 bytes/frame for parsed text. Prioritize visible fallback diagnostics, safe GPU lowering and bounds planning before adding decorative effects. Previous sigma/coordinate sweep not repeated.

## Trial: coalesce coverage uploads before consuming draws

[Experiment only](batch.patch). Baseline `crates/sumie/src/gpu/mod.rs:2164–2177` immediately uploads each `Cut` on placement. Atlas already has contiguous word-padded staging. Trial leaves paths pending and drains before `draw_sprites` and before lending the glyph sink. `upload_atlas` accepts a shared reference; a `Cell` marks sent data so the next successful insertion clears the staging vector without reallocating. Pictures and glyphs retain their original explicit flushes. `atlas_room` draws before reset, `keep_at_most` draws before replacement and `resize` flushes. The patch also avoids taking/restoring the whole atlas on every path; this measures the combined change, not isolated queue-call overhead.

Risks: larger peak staging capacity and its retention, callback ordering when the sink is borrowed, extra work on empty flushes and cache pressure. Before shipping, cap pending bytes, measure peak/retained allocation, check mixed glyph/image/path streams, fallback and resizing, and validate on a second backend. Do not weaken ordering tests. The trial is a diagnostic diff, not linted production code.

**Checks with the prototype:** 75 passed, 1 ignored in Sumie GPU integration; 3 passed, 2 ignored in the dynamic fixture suite (geometry and CPU/GPU parity with hybrid Vello). In a second checkout at `8bebc40c38ca1f34a3f177c92a55546f05b09b90` with its original lockfile plus only the batching trial, the new failed-placement/padding and pending path/picture rotation tests passed on Metal with both `gpu` and `gpu-profile` (non-timing build, release LTO disabled, 16 codegen units). The latter feature asserts a rotation took place. These are not exhaustive pixel proofs.

## Layout

Fresh geometry regression passed (height 100 → 120 → 100; retained vs fresh vs Taffy). Three-process medians of the existing seven 200-edit means, ns/edit, toolkit / standalone / Taffy: column shrink **1,132 / 912 / 632**, column grow 781 / 620 / 737, row shrink 882 / 771 / 921. A repeated first-child read alone does not establish the reason for the slowdown. No first-scan trial applied.

For 1,024 children on 3 columns, matched dense layout 58.00 vs 1,875.38 µs; on 4 columns 50.79 vs 1,001.71 µs. All child rectangles and root height checked. Default Taffy rounding and style update included. Separate 6,400-item packer tests: 18.9 µs single-row control, **20.67 ms** for tall items behind a short hole and **20.49 ms** for span eight on nine columns. Both remain quadratic in this range. Prior cursor prototype was not applied. Prioritize a correct bounded hint for repeated footprints, plus mixed shapes, small scratch and footprint checks, over tuning a sub-microsecond scan.

Seed 42, 100,000 grid oracle cases: 54,796 exact; 26,510 nonexact within one; 18,693 overflow-policy; 1 outside tolerance (case 17,849, child width 169 vs 167). The test completes successfully while reporting this discrepancy. Do not label the full set CSS-conformant. See [layout data](layout.txt) and [retained samples](retained.json).

## Reproduce

Use a disposable checkout of `efd36a89`. Set `A` and `B` to the absolute paths of the earlier `engine-audit-5e4c0f11` and this report directory. Patches were also checked on `8bebc40c`. Do not apply to a development checkout.

```sh
git apply "$A/comparators.patch" "$A/layout.patch"
cp "$A/effect_audit.rs" crates/vello-oracle/tests/
git apply "$B/scale.patch"
cp crates/vello-oracle/tests/effect_audit.rs crates/vello-oracle/tests/isolated_audit.rs
git apply "$B/isolate.patch"
export SUMIE_GPU_REQUIRED=1
# Baseline. Repeat builds with git apply "$B/batch.patch" for trial.
# Save both sets of executables under distinct paths before timing.
for features in gpu gpu-profile; do
  cargo test --release --locked --offline -p vello-oracle --features "$features" \
    --test isolated_audit --test effect_audit --no-run
done
# BIN refers to one copied isolated_audit executable. Run instrumented
# variants separately, then plain baseline/trial/trial/baseline.
for name in tiny-stable first8 first16 tiny-stream large-stream layers2 layers3 layers4 layers5 layers6 layers8 layers16; do
  AUDIT_CASE="$name" "$BIN" compute --nocapture
done
# For shared cache use effect_audit with --nocapture --test-threads=1.
# Large effects only, on baseline; AUDIT_LARGE is compile-time, unset otherwise.
AUDIT_LARGE=1 cargo test --release --locked --offline -p vello-oracle --features gpu --test isolated_audit effects -- --nocapture
cargo test --release --locked --offline -p tsubo --test walk audit_ -- --nocapture --test-threads=1
ORACLE_SEED=42 ORACLE_CASES=100000 cargo test --release --locked --offline -p tsubo --test wrap_oracle grids_agree -- --nocapture
cargo test --release --locked --offline -p fusuma-ui --features alloc,box-model --test walks_agree regression_column_shrink
cargo test --release --locked --offline -p fusuma-ui --features alloc,box-model --test walks_agree lay04_retained_flex_samples -- --ignored --nocapture
```

Files: [scale instrumentation](scale.patch), [process filter](isolate.patch), [shared-cache records](shared.txt), [isolated and large-surface records](isolated.txt). TIME fields: case, engine, samples, p50/p95/p99 in ns. STAGES accumulates 160 frames; cover/cut/keep/write are ns. DIFF records max channel error, count above 8, nonwhite count and full-frame mean of max channel error. Compute differences are observations, not equality assertions. Process IDs 0/5 are profiled base/trial, 1/4 plain base, 2/3 plain trial. Reverse repeat: 6/9 trial and 7/8 base, case order layers16, layers8, layers4, layers3, layers2, tiny-stream, first16, first8, tiny-stable, large-stream. Only these ten common cases enter the table.
