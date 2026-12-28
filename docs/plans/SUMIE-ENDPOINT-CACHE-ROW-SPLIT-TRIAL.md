# Endpoint-cache row split: battery-only trial (not retained)

At baseline `a5d6749b8ef4154beddcdc7d0f61e4c9935c5452`, desktop-alloc rasterization uses up to 32 clipped endpoint pairs per row. The over-capacity path does not store endpoints, but its bounds scan checks cache eligibility on every edge. A trial split the cached and uncached bounds scans once per row; the endpoint calculation, clipping, AA and fixed/no-alloc implementation were unchanged. The trial patch is **not retained**: the timing below shows no benefit and regressions on the measured fallback workloads. This does not show that endpoint caching itself should be removed or rule out other eligibility improvements.

## Controlled measurements and limits

On Apple M4 Pro, macOS 26.7.3, Rust 1.100.0/LLVM 23.1.5, locked offline release builds were made with `CARGO_BUILD_JOBS=2`, `CARGO_INCREMENTAL=0`, and the same target directory. The baseline was clean, the trial was that base plus patch SHA-256 `e2658521f42511081cc4f3752585ffc7e5680d688ba7633f10f107224f2c3218`, and separate Sumie test binary hashes were `5c2bb04131095ba7e05695e09ee0cbe8aac813ae8cf06e3fdc2b572e2ecb0835` / `58c37d7cc2770f14c5e5b93ebd23cc29dc9330b70b6764c682880d7015759fab` (baseline / trial).

The user explicitly accepted **battery-only** timing. Power was battery, 68% and discharging both before and after the repeat; `pmset -g therm` reported no recorded thermal or performance warning, which is not a measurement of actual clock rates or temperature. CPU timing was exclusive, after compilation, with four processes per build in ABBA ABBA order. Each process runs the existing ignored `clipped_endpoint_cache_cost` test: 100 warmups then 1,000 samples per line count, clip, and const-generic cache setting, interleaved within a process. Values below are medians of the four process-level p50s; observations are not pooled. The existing harness emits process-level p50/p95 summaries, **not individual raw samples**.

| Workload | Cache setting | Baseline p50 | Trial p50 | Change |
|---|---|---:|---:|---:|
| 16 lines, wide | enabled | 42.90 µs | 43.25 µs | +0.8% |
| 16 lines, wide | disabled control | 46.75 µs | 46.67 µs | −0.2% |
| 16 lines, narrow | enabled | 7.92 µs | 9.08 µs | +14.7% |
| 128 lines, narrow | enabled | 50.85 µs | 58.12 µs | +14.3% |
| 128 lines, narrow | disabled control | 48.10 µs | 48.00 µs | −0.2% |
| 128 lines, wide | enabled | 186.17 µs | 192.04 µs | +3.2% |
| 128 lines, wide | disabled control | 182.29 µs | 181.48 µs | −0.4% |

The 16-line wide cache benefit remains visible relative to the disabled control, but the row split does not improve the 128-line fallback; the small wide difference and whole-frame effects cannot be generalized. These are row-level synthetic workloads, not a whole-application performance estimate or evidence about AC operation. A previous run on battery was initiated before the power state was noticed and is not used in the table.

Both builds passed the two synthetic complete-frame cache parity tests (RGBA8 and RGB565, true clip and AA assertions) and the cached-versus-recomputed run test. The complete CPU gallery oracle passed in both builds, and all 126 side-by-side full RGB PPM outputs matched byte-for-byte across builds. The PPMs have no alpha; cross-build full RGBA gallery equality and other frame patterns were not separately captured. No GPU, physical presentation, no-alloc runtime, or exhaustive path proof follows.

Binaries, patch, host and power reports, full PPMs and the process-summary logs are retained outside the checkout at `/tmp/sumie/cache-row-ab-a5d6749b/`; these local paths are not portable provenance. Build and timing slots were released. No production change ships with this note.
