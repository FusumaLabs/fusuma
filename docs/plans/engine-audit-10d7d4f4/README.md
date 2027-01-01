# Fifth Fusuma audit — cyclic reuse, checked shaders and dense packing

**Scope.** Measured upstream `10d7d4f415f84d7fd78eb97b26f525173c721228`, 95 commits after the last check. Checked six subsequent commits through `e134faa317aeac9c7823aaf02238d79463d15894` separately (254 Tsubo unit tests, 14 CPU capture/shader tests passed). The later commits add auto-fit counting, translucent capture and tests; no new timed GPU or packer implementation. Local checkout `68512b1f` is not the measured revision. CodeGraph index: 21,969 nodes / 138,722 edges including fixtures. [Previous report](../engine-audit-53c91405/README.md).

**Measurement limit:** M4 Pro / Metal, AC, no recorded thermal warning, very high background load (1-minute load ~38–49 during main timing, quiet criterion ≤2). These are diagnostic results, not release gates. Trust counters, equality checks and large repeatable gaps over small timing deltas. Timings below are medians of four process percentiles unless indicated. No browser, mobile GPU, frame-present or energy qualification.

## 1. Why cache admission regresses on cycles

New `e9c9d243` per-set telemetry confirms a specific cause. `crates/sumie/src/gpu/admission.rs:50` maps fingerprints modulo 256 to four FIFO slots. On the repository's 32-phase × 32-path animation, warm-up sees 1,024 fingerprints. [Raw set data](admission.txt), grouped by `warm_observations`:

| Warm load | Sets | Warm requests | Timed observations | Repeat detections | Timed evictions |
|---|---:|---:|---:|---:|---:|
| ≤4 | 174 | 504 | 504 | 504 | 0 |
| 5–10 | 82 | 520 | 4,160 | 0 | 4,160 |

Every overloaded set cycles past its capacity. Each of its 520 paths misses on **all eight laps**; every other path misses once and hits seven times. This accounts for all 4,664 misses and 3,528 hits. Without admission, 8,192/8,192 hit, zero atlas writes. With admission, 256 writes. The profile only observes paths that missed the retained cache, not every rendered path.

**Decision:** leave admission opt-in. Test a bounded policy that stops rotating all slots on misses (e.g. reserve a probation entry until a repeat or timeout), compare a second candidate set at equal memory, and offer explicit transient bypass for known streams. Test 16/31/32/33/64 phases, cold start and an animation interleaved with one-shot charts. First target: no steady-state misses after two full laps on this cycle, without admitting all one-shot paths. Increasing capacity alone can move the cliff.

Repository benchmark 32 warm + 256 measured, 320×192, fresh process per case. Current p50/p95 µs: cycle off **217/290**, admission **272/364**; stream off 280/360, admission 268/338. Same-run [fourth-audit](../engine-audit-53c91405/README.md) binaries rerun in reverse-balanced order: cycle 233/288 vs 255/345, stream 280/366 vs 279/362. [Samples](vectors.txt). Setup includes candidate/off parity checks. Ordinary vector test suite: 10 passed, 5 ignored; selected ignored diagnostics run explicitly.

## 2. Sumie vs compute Vello 0.12.1

External texture copy and exact completion wait on both sides, alternating engines within a process. Same device, path preparation outside timing, eight UI rectangles plus overlapping sets of paths. 24 warm + 160 measured, separate process per case. Opt-in path switches off in trial-capable release binaries. Old/new order 4→5, 5→4, 5→4, 4→5. Old means retained executable from the preceding audit, not a clean source-level bisect.

| Fixture | Prior Sumie p50 | Current Sumie p50/p95 | Paired compute p50/p95, µs |
|---|---:|---:|---:|
| Stable 32 | 209 | 210/309 | 530/719 |
| Streaming 32 | 305 | 320/432 | 509/649 |
| Streaming 128 | 582 | 657/825 | 671/829 |
| Streaming 512 | 1,687 | 1,644/1,909 | 740/1,048 |

No persuasive revision-wide speedup under this load. At 128 even the unchanged compute control shifted from 481 to 671 µs across cohorts. Do not select a fixed cutoff. Stable UI remains a Sumie strength; 512 unique paths still favor compute by ~2.2×. `26ca8751` reuses insertion keys and `0d1c648c` reuses edge split cursors. Current 512 profile: 81,920 misses, 162 writes, 18,173,376 atlas bytes, zero full fallbacks. Coverage ~631 µs/frame vs splitting ~124 and retention ~175. Admission reduces timed retention to ~10 µs but leaves coverage ~615 µs. Compact still cuts path-instance bytes 37.5% and increases ordered runs 322→482. Prioritize a tile/segment coverage experiment; compare changing curves, clip and overdraw independently before choosing routing. Host stage timers are separate observations, not GPU timestamps.

## 3. Checked text shaders: real compute, not transparent acceleration

CodeGraph and source: `ShaderBox` still calls `draw_shader` → `crates/sumie/src/gpu/mod.rs:3134`. New `gpu/text_shader.rs:43,184,231` adapter is explicit, native-only. It allocates staging, copies, maps, waits, copies to host and validates readback identity before CPU composition. `crates/fusuma-render/src/shader_text/lowering.rs:59–108` proves signed integer ranges for a restricted subset. The earlier `x*255/w,y*255/h,t` ramp fails eligibility (division). It is incorrect to claim the old 30× gap is closed.

[New adapter harness](adapter.patch): same translucent `x+t-y,y+t-x,t,127`, background, CPU destination and checked composition on both routes. 8 warm + 64 timed frames, alternating order. All pixels matched on 864 frame pairs including warmups. CPU column is the adapter's scalar `shade` closure, **not** optimized row painting. Readback is included in compute total. No display copy, upload back to a GPU target or pipeline creation in these timings.

| Surface | Readback only p50 | Compute + blend p50/p95 | CPU fallback p50/p95, µs |
|---|---:|---:|---:|
| 64×64 | 231 | 235/396 | 120/130 |
| 320×192 | 345 | 394/632 | 1,790/1,881 |
| 1024×600 | 875 | 1,333/1,542 | 17,893/18,554 |

One first creation took ~64 ms, later constructions sub-ms; not a controlled cold-start study. Next step: expose an ordered GPU-resident destination for eligible boxes, prewarm keyed programs and keep CPU for tiny or unsupported work. Preserve frame/identity/rectangle binding, clipping, alpha and overflow checks. Benchmark ordinary row evaluation before setting automatic thresholds. Do not route normal GPU painting through synchronous readback.

## 4. Layout: fixed two sizes, three still thrash

`4e37afb0` implements two exact hints. Matched Taffy 0.16.1 retained grid, 1,024 children, widths 384/408, all child rectangles and root height checked: three columns 62.1 vs 1,947 µs, four 53.1 vs 1,062 µs. Three seeds × 100k: **167,485 exact, 76,517 additional within 1 px, 55,998 overflow-policy exceptions, zero outside tolerance**. No change vs prior counts and not full CSS parity. Wide root now accepts caller-owned row occupancy, compact walk remains specialized, and intrinsic bounded/flex sizing has new fixes. `026733fb` exposes collapsed auto-fit counts for simple auto-placement, not arbitrary CSS auto-fit.

[New fixture](three.patch) cycles heights 2/3/4 behind a short hole on three columns, or widths 8/7/6 on nine. At 6,400 placements, stock release two-size medians **54/41 µs** (tall/wide); three sizes **33.11/28.25 ms**. Tall in pass 2: 0.51/2.25/7.95/33.10 ms at 800/1,600/3,200/6,400. Isolated packing, not whole layout.

[Diagnostic patch](floor.patch) keeps both exact hints and a lower bound for containing rectangles. If a smaller footprint couldn't fit before row R, a larger footprint can't fit there either, provided occupancy only grows. Retry row R. The width-only blocked prefix remains separate. Store those prefixes as u32 because `blocked ≤ placed_row` on successful commit. Host non-test size 104→80 bytes (test build 112→88); measure 32-bit stack separately. Matched standalone `rustc -O --test` runs with visit counting: tall 33.05/37.28 ms → 59.9/63.0 µs, wide 34.53/32.63 ms → 55.5/54.3 µs. Two-size tall slowed from 48–51 to 55–56 µs. All 13 dense module tests passed on both. A discarded approach replacing an exact hint failed an existing invariant test.

**Not a general complexity fix.** A stale minimum or incomparable dimensions can still defeat the floor. Before production, vary incomparable footprints and scratch sizes, run full property tests, and measure no-alloc MCU targets. Consider separate lower bounds per width class rather than a third exact slot.

## 5. Mixed shadows and capture

`a1735db6` replaces the single-entry trial with four entries and a 64 KiB retained-capacity limit. [Mixed-style test](mixed.patch): 12 translated cards, radii cycling from 6, 24 warm frames + 160 measured. Both enabled runs: 1/2/4 styles **1,920 hits each**, 5 styles **320**, 6 styles **zero**. Five styles end with two extra draws of the first two radii each frame. Ineligible asymmetric cutouts and paired elevations saw no hits. CPU/GPU final readbacks matched. Four-style traffic stayed 40,320 bytes/frame on hits: CPU run reuse, not GPU residency. Timing varied too much to claim a speedup. Test a scan-resistant eviction policy under the same byte budget and compare resident alpha masks, not just larger entry counts.

Checked isolated bounds, borrowed scratch, captured rows and CPU blur have landed. Latest `f05bcf79` adds translucent rectangle support. The `alloc` tests on `e134faa3` passed 4 blurred, 6 capture, 3 clipped-reference and 1 shader test. This is explicit CPU rectangle capture, not automatic scene-wide filter planning. Check nested clips, arbitrary silhouettes and off-surface input dependencies before broader routing.

## Reproduction

[Measurements](observations.txt) use ns for TIME (p50/p95/p99), ADAPTER (0 readback, 1 compute total, 2 CPU), placement and stage records. `vI-4` and `vI-5` are pass I old/new; `l` release, `d` standalone, `m` shadow. Passes 1/4 stock or shadow disabled, 2/3 trial. Diagnostic code only. In a clean detached `10d7d4f4` worktree, use absolute A/B/C/D paths for report directories ending `5e4c0f11`, `efd36a89`, `53c91405`, `10d7d4f4`. Two absent locked dependencies needed downloading before offline runs.

```sh
git apply "$A/comparators.patch"
cp "$A/effect_audit.rs" crates/vello-oracle/tests/
git apply "$B/scale.patch"
cp crates/vello-oracle/tests/{effect_audit,isolated_audit}.rs
git apply "$B/isolate.patch"
cp crates/tsubo/tests/{walk,audit}.rs
git apply "$C/layout.patch" "$C/trials.patch"
cp crates/vello-oracle/tests/{text_shader_runtime_adapter,adapter_audit}.rs
cp crates/vello-oracle/tests/{isolated_audit,mixed_shadow}.rs
git apply "$D/three.patch" "$D/adapter.patch" "$D/mixed.patch"
export SUMIE_GPU_REQUIRED=1
F=gpu-vector-trials,sumie/gpu-shadow-cache-trial
cargo test --release --locked --offline -p vello-oracle --features "$F" --test adapter_audit -- --nocapture --test-threads=1
SHADOW=1 cargo test --release --locked --offline -p vello-oracle --features "$F" --test mixed_shadow effects -- --nocapture
VECTOR_CASE=tiny-cycle VECTOR_TRIAL=admission VECTOR_FRAMES=256 cargo test --release --locked --offline -p vello-oracle --features "$F,gpu-profile" --test dynamic_vector_bench profile_admission_sets -- --ignored --nocapture
cargo test --release --locked --offline -p tsubo --test audit audit_ -- --nocapture --test-threads=1
```

Unset SHADOW for controls. Use the previous report's binary commands with tiny-stable, tiny-stream, layers4, layers16 and switches off. Native tiny-stream/tiny-cycle off and admission; `profile_path_trial` and 512-path profile also compact and both. For the standalone comparison compile a temporary Rust test file containing `extern crate self as tsubo;`, `#[path="/absolute/path/to/dense.rs"] pub mod dense;` and the three audit functions before `audit_dense_vs_taffy` including their test attributes, with `rustc --edition 2024 -O --test`. Build before and after `git apply "$D/floor.patch"`. Run `--test-threads=1 --nocapture`. Test-only visit accounting explains the larger test packer. No production source changes in the development checkout.
