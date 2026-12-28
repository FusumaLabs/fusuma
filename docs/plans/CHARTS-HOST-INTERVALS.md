# Matched Charts external-copy host intervals

This opt-in experiment separately measures the two light Charts cases, using
Sumie and Vello on one device and queue. Each cycle draws both engines in ABBA
order, records the same texture-to-texture external copy, submits that copy,
and blocks on device completion. The existing per-engine copy equality,
opaque alpha, and cross-engine RGB/local-tile pixel gates run before and after.
It does not alter the default renderer, completion policy, or gallery timing.

Each raw row has five adjacent host-clock intervals: `scene_ns` is the
showcase frame call after invalidation (the invalidation itself is excluded);
`final_flush_ns` is the last renderer flush/submit call;
`copy_record_ns` includes texture-handle cloning, format/size checks, encoder
creation, copy encoding, and `finish`; `copy_submit_ns` is the external copy's
`queue.submit` host call; `blocking_completion_ns` is the following blocking
`device.poll`. The frame call and final flush can contain renderer-internal
submissions: they are **opaque**, not an exhaustive submission breakdown.
Host intervals do not isolate GPU execution, driver scheduling, or physical
presentation. No timestamp query is used and no host point is joined to a GPU
clock. Instrumentation perturbs measurements.

Choose one light case, retain raw output and source/toolchain/host metadata,
reserve an exclusive GPU/timing slot, and record power/thermal state before and
after. A four-frame smoke runs correctness and prints raw rows, not percentiles:

```sh
PERF02_HOST_SMOKE=1 PERF02_HOST_FRAMES=4 PERF02_CASE=1/false/Charts \
  SUMIE_GPU_REQUIRED=1 cargo test --release --offline --locked -p vello-oracle \
  --features gpu --test gpu_pages \
  matched_gallery::charts_external_copy_host_intervals -- --ignored --exact --nocapture --test-threads=1
```

A diagnostic distribution requires `PERF02_HOST_FRAMES=1000` or more, divisible
by four, with `PERF02_HOST_SMOKE` unset. It prints raw frames and nearest-rank
p50/p95/p99 per interval and engine. Percentiles of separate intervals do
not add to a percentile of total frame latency. Successive frames within one
process are not independent process runs. Repeat under the same power state and workload;
label battery-only or AC and do not generalize across them. Results from this
separate diagnostic must not be pooled with the uninstrumented matched gallery
or GPU-marker runs.

`matched_host.rs` unit tests reject reversed elapsed points, conversion overflow,
and insufficient/unbalanced sample counts. They do not prove GPU behavior.
The isolated checked-duration and sampling controls passed standalone Rust
2/2. The release `gpu_pages` target compiled offline at `0a94120b`; scoped
strict Clippy passed, and the two named host controls plus the two existing
ordering/percentile controls each executed once and passed. This document-only
follow-up does not change the measured code. No GPU smoke or timing has run;
exact-source hosted qualification remains required.
