# Streaming vector host-stage diagnostic

On source `dbe041d88e8dff38634630eb597a61332bd7c560` plus the `gpu-profile` instrumentation in this change, the `profile_vector_counters` test drew 128 frames per case after 32 warmup frames. The test binary uses Sumie's regular path processing and an external GPU copy followed by a blocking completion wait. It was built with `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/sumie/astra-final-target cargo test --release --offline --locked -p vello-oracle --features gpu-profile --test dynamic_vector_bench --no-run --message-format=json`. The exact named test ran once with `SUMIE_GPU_REQUIRED=1` on Apple M4 Pro / Metal, AC power and 80% battery; no macOS thermal warning was recorded. Raw build JSON/stderr, instrumented output and parity logs: `/tmp/sumie/vector-stream-dbe041d8/` (local, not release artifacts).

These wall-clock intervals are **separate instrumented host observations**, not the matched benchmark's frame times or GPU execution times. `Instant` and trace updates perturb each path. The intervals count complete-path cache misses only; atlas upload timing includes any atlas users, although these path-only cases have no glyph or image workload. The queue-write interval ends when the host API returns, not when the GPU consumes the data. A miss can be clipped or fail separately; the table below records cases with no clipped paths or CPU fallback. On wasm the nanosecond fields are deliberately zero; counters remain available.

| 128-frame case | hits / misses | cover | cut | keep | atlas writes / bytes | host atlas write | rotations | total sent |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| tiny stable | 4096 / 0 | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 0 |
| tiny cycle | 4096 / 0 | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 4,784,128 |
| tiny stream | 0 / 4096 | 4.478 ms | 0.996 ms | 1.011 ms | 4096 / 885,120 | 8.810 ms | 0 | 5,849,472 |
| large stable | 512 / 0 | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 0 |
| large cycle | 512 / 0 | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 3,076,096 |
| large stream | 0 / 512 | 3.517 ms | 1.053 ms | 0.379 ms | 512 / 711,912 | 2.105 ms | 0 | 3,719,912 |

The 4,096 tiny-stream queue writes motivate examining safe upload coalescing; this is not proof that batching would improve completed frames. Queue writes must precede every consuming submission, and atlas rotation must flush pending users before reuse. Cycling traffic despite no atlas upload shows that the remainder includes other renderer buffers; cache hits do not mean zero transfer. Do not trade away stable/cycling reuse or claim a cache-size increase fixes unique paths.

The named geometry, CPU parity and shared-device GPU parity tests each executed one test and passed; strict Clippy for the feature/test passed. These checks cover the fixture's image tolerances, not exact pixels or all clipping/AA behavior. No production optimization was made. A requested uninstrumented matched Sumie/Vello ABBA run was **not run**: host one-minute load rose above 2.0 (up to 5.9) after the counter pass, violating `DYNAMIC-VECTOR-BENCH.md`'s quiet-host cohort precondition. Do not compare this instrumented run to the audit's frame numbers. Once quiet, run the preflight and matched cohort with preserved raw output before deciding whether a batching trial is worthwhile; then gate full-image and clipping parity and retain the existing cache-hit and atlas-pressure controls.
