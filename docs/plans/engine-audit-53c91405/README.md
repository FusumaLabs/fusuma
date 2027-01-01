# Fourth Fusuma audit — defaults vs opt-in trials

Measured `53c91405b0f0e431deb7653e80af9094f7c4cee9` (43 commits after `8bebc40c`); checked the next test-only change `b2a2f61773aae7b4daf829cb0bd862e3a38dad4e` separately. Source review with CodeGraph (21,231 nodes / 133,437 edges) and detached checkouts, not the dirty `68512b1f` development checkout. [Previous report](../engine-audit-efd36a89/README.md).

**Decisions:** keep upstream batching and repeated-footprint search. Address alternating footprints next. Keep both path switches opt-in. Prefer admission for known one-shot streams; do not enable it globally. Test shadow reuse on moving mixed cards before extending it. Filter bounds and native shader lowering remain larger full-screen opportunities.

## Rendering

Median of four process p50/p95 values in µs (not pooled). Each row in each process starts with a new device. 320×192, 8 UI rectangles, 24 warm frames + 160 measured, identical external copy and exact completion wait, alternating engine order. Compute Vello 0.12.1 column paired with switches off. All switching measurements use a trial-capable release build, **off means runtime off**, not a separately compiled minimal binary. 128/512 are overlapping sets of 32 changing paths, not separate compositing layers. No measured cache hits in the streams. Largest sampled channel error against compute: 6/255, not bit parity. No claim about end-to-end display latency.

| Paths | Sumie off | Admission | Compact | Both | Compute Vello |
|---|---:|---:|---:|---:|---:|
| Stable 32 | 191/462 | 186/370 | 187/322 | 190/433 | 466/681 |
| Stream 32 | 288/518 | 280/510 | 287/537 | 279/484 | 423/651 |
| Stream 128 | 516/842 | 479/764 | 497/820 | 461/725 | 437/663 |
| Stream 512 | 1546/2052 | 1328/1759 | 1526/2155 | 1304/1803 | 672/1189 |

- **Batching shipped** (`41f754bb`). `crates/sumie/src/gpu/mod.rs:2325` limits deferred staging to 256 KiB and handles larger masks separately. At 512 paths the off profile recorded 81,920 misses, 162 writes over 160 frames, 18,173,376 atlas bytes, two rotations, zero full fallbacks. No longer one queue write per path. Don't compare absolute timings across machines or prior load regimes.
- **Admission** (`gpu/admission.rs`, `gpu/kept.rs:170`) stores 256 sets × 4 fingerprints. On a first observation it avoids retention, not current-frame coverage. In the 512 profile `keep` host time dropped from 33.88 to 7.13 ms total (~167 µs/frame less). All four admission p50s beat every off p50 here. Both switches saved ~16% vs off, but compute still took roughly half the time. Coverage alone was 96.2 ms across 160 frames with both. Next test batched coverage offload on high-miss workloads; keep direct quads for stable UI. Host timers are perturbed and not additive to uninstrumented GPU timings.
- **Compact** (`0ffd79c5`) reduced path-instance traffic from 91,444,224 to 57,152,640 bytes, exactly 37.5% (128 → 80 bytes). Ordered runs increased from 322 to 482, submissions stayed 162. Median improved only 1.3% alone, p95 did not improve. Test alternating shapes/text/images and power-limited GPUs; avoid a default justified only by bandwidth.

Independent repository `dynamic_vector_bench` trial runs: 32 warm + 256 measured, fresh process and exact candidate-vs-off readback checks before timing. `tiny-cycle` (32 phases) p50/p95 off 214/354, admission 252/405, compact 209/370, both 249/422. `tiny-stream` respectively 276/466, 270/440, 271/468, 268/476. Same geometry hashes across switches. The ~18% cycling regression outweighs the marginal small-stream win. Separate `profile_path_trial` runs confirm a cache cliff: off and compact hit 8,192/8,192 with zero uploads; admission and both hit only 3,528/8,192 (43.1%) and issued 256 uploads. Even if the first measured 1,024 requests all missed while priming a second observation, 3,640 further misses remain. A 1,024-fingerprint cycle need not fit 256 four-way sets. Check per-set occupancy and test varied periods and associativity at a fixed byte budget before changing defaults. See [samples](vectors.txt).

## Shadows and shaders

`gpu/shadow_cache.rs` retains one CPU run list, keyed by size, radius, blur, spread and opacity. RGB and translation can change. Logical payload ≤64 KiB, not a bound on total heap use. Not GPU-resident. 12 equal cards: **1,920 hits in 160 frames**, no analytic callbacks on hits, yet 40,320 bytes/frame still sent. Median GPU time off → on 360 → 252 µs; individual on p95s 855 and 341 µs vs off 650 and 572. Two processes each; no reliable tail improvement. One shadow 265 → 214 µs, blur-32 260 → 203 µs. Zero hits on asymmetric cutouts, inset and paired elevations. Test alternating styles and opacity plus clipping before allocating more cache entries. If traffic dominates, compare retained GPU alpha with CPU replay.

1024×600, 80 measured frames per run, same foreground and ramp as audit 2. Full vs tight group layer CPU **11.572 → 0.907 ms**, GPU **3.249 → 0.983 ms**. Zero final pixel difference in all four comparisons. This is a caller bounds experiment, not evidence that every widget uses oversized layers. Derive damage, input halo and output bounds per kernel, including clips and old/new positions. No universal fixed padding.

Native WGSL / Rust-only / parsed text ramp on GPU: **295 / 1,331 / 8,827 µs**. Native sent 256 bytes/frame vs 2,457,600 for text. The new fallback split (`4d3e4db0`) diagnoses missing implementations vs unavailable GPU paths, not individual failure causes. On the small ramp text still fell back 160/160 times; WGSL zero. Next: lower a safe subset of the expression IR, preserving signed/saturating CPU rules; expose selected dispatch in development tools. CPU timings end at pixel probe, GPU includes copy and wait. Desktop `frame_trace.rs` now tracks frame attempts and input batches; use it for integration tests, not as proof of display completion.

## Layout

`fd26eec0` fixed both old repeated-shape cases. At 6,400 placements, current tall ~33 µs, wide ~27 µs. But `crates/tsubo/src/dense.rs:44–134` remembers only the most recent multi-row footprint (wide: most recent footprint). Two alternating sizes repeatedly discard each other's starting row. A three-column fixture leaves one short opening then alternates 1×2 and 1×3; a nine-column fixture alternates 8×1 and 7×1. In baseline pass 1 tall timings for 800/1,600/3,200/6,400 were 0.429/1.976/7.746/30.759 ms. These are isolated packing costs, not full layout timings.

| 6,400 placements | Current two runs | Two-hint trial two runs |
|---|---:|---:|
| Alternating tall | 30.76 / 26.96 ms | 52.0 / 51.4 µs |
| Alternating wide | 23.88 / 23.56 ms | 38.9 / 38.4 µs |
| Repeated wide | 27.1 / 26.9 µs | 28.5 / 28.3 µs |
| Repeated tall | 33.3 / 33.3 µs | 37.0 / 34.7 µs |

[Trial](two-hints.patch) keeps two exact normalized footprints. Only the ≤8-column path indexes `blocked`; shrinking that array from 16 to 8 funds a second cursor and cuts host `Packer` size **152 → 104 bytes**. Monotone occupancy permits restarting at, not after, the last matching placement. Preserves the earlier one-row hole. Three or more alternating footprints can still thrash; this is not a general complexity guarantee. Evaluate bounded per-width/height hints, differential first-fit tests, three-shape mixes, short scratch, no-alloc and MCU stack before landing. Slight repeated-case regression warrants measuring on target.

Three-column retained dense grid 1,024 children, stock passes: Tsubo 58.0–59.3 vs Taffy 1,847–1,924 µs. Four columns 50.9 vs 1,015–1,046 µs. Exact child rectangles and root height checked, includes Taffy style change and default rounding. Column-wrap shrink remains slower: median of four process medians toolkit 1,158 / standalone 945 / Taffy 640 ns per edit. Existing 200-edit batch harness. Taffy comparator 0.16.1, not repository default.

Grid oracle with three seeds, 100,000 cases each:

| Seed | Exact | Other within 1 | Overflow policy | Outside tolerance |
|---|---:|---:|---:|---:|
| 7 | 55,772 | 25,456 | 18,772 | 0 |
| 42 | 55,751 | 25,556 | 18,693 | 0 |
| 2026 | 55,962 | 25,505 | 18,533 | 0 |

Both earlier failures no longer reproduce. See upstream `719961bf` shared-boundary rounding and `docs/plans/GRID-SEED42-17849.md`. **55,998 policy differences remain**, not CSS parity. Wide row-span preflight, retained minimum invalidation and extended-axis scratch reporting landed (`9d7c7650`, `9105ff5b`, `ffdb33fa`). Verify the browser policy cases next; no browser suite or Kani run here.

## Controls and reproduction

M4 Pro Metal, AC, no recorded thermal warning. 1-minute load 6.29 → 4.35 over timed loop, above ≤2 project qualification rule. Diagnostic, not a certified speedup or remote cohort. CPU, GPU and shader controls serial. 83 GPU integration passed, one ignored. Four ordinary vector checks plus 18 named parity runs (six fixtures × three opt-in configurations) passed. Tsubo release library 230/230 on each variant; latest `b2a2f617` direct rustc `--test --cfg 'feature="alloc"'` 231/231 each including new retained mutation test. No production changes.

Use clean detached checkout, set A/B/C to absolute report directories ending `5e4c0f11`, `efd36a89`, `53c91405`. Patches verified against `b2a2f617` too. Keep generated tests in disposable tree.

```sh
git apply "$A/comparators.patch"
cp "$A/effect_audit.rs" crates/vello-oracle/tests/
git apply "$B/scale.patch"
cp crates/vello-oracle/tests/effect_audit.rs crates/vello-oracle/tests/isolated_audit.rs
git apply "$B/isolate.patch"
cp crates/tsubo/tests/walk.rs crates/tsubo/tests/audit.rs
git apply "$C/layout.patch" "$C/trials.patch"
export SUMIE_GPU_REQUIRED=1
F=gpu-vector-trials,sumie/gpu-shadow-cache-trial
cargo test --release --locked --offline -p vello-oracle --features "$F" --test isolated_audit --test dynamic_vector_bench --no-run
# Copy printed binaries to unique paths as ISO and NATIVE. Rebuild with ,gpu-profile for separate counters.
VECTOR_TRIAL=off AUDIT_CASE=layers16 "$ISO" compute --nocapture
VECTOR_CASE=tiny-cycle VECTOR_TRIAL=off VECTOR_FRAMES=256 "$NATIVE" benchmark_path_trial --ignored --nocapture
SHADOW=1 "$ISO" effects --nocapture
AUDIT_LARGE=1 cargo test --release --locked --offline -p vello-oracle --features "$F" --test isolated_audit effects -- --nocapture
cargo test --release --locked --offline -p tsubo --test audit audit_ -- --nocapture --test-threads=1
ORACLE_SEED=42 ORACLE_CASES=100000 cargo test --release --locked --offline -p tsubo --test wrap_oracle grids_agree -- --nocapture
# After baseline only:
git apply "$C/two-hints.patch"
cargo test --release --locked --offline -p tsubo --lib --test audit -- --test-threads=1
```

[Observations](observations.txt): `l` layout, `e` effects, `b` large, `v` isolated, `p` profile. Passes 1/4 stock layout, SHADOW unset, off→admission→compact→both; 2/3 trial packer, SHADOW set and reverse switch order. Isolated cases tiny-stable, tiny-stream, layers4, layers16. Native cases tiny-cycle, tiny-stream. TIME p50/p95/p99 ns, STAGES totals over measured frames. [Retained edits](retained.json). `AUDIT_LARGE` compile-time presence only. No prior GPU prototype patch used.
