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
## Local observation: AC, Apple M4 Pro / Metal

The release `gpu_pages` target compiled offline at `0a94120b`; scoped strict
Clippy passed, and the two named host controls plus the two existing
ordering/percentile controls each executed once and passed. The four-frame
GPU smoke at `32d068f7` passed the named test and both pixel gates, emitted
8 raw samples and no percentiles. On that same source, each light Charts case
then passed 1,000 observations per engine, with 500 first and 500 second
positions for each. AC was connected, battery at 80%, with no recorded thermal
or performance warning before and after each run. These are short sequential
runs on one host, not independent processes across varied conditions.

Host interval p95 in microseconds (not GPU execution):

| Case / engine | Scene | Final flush | Copy record | Copy submit | Blocking completion |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0/false/Charts Sumie | 195.041 | 81.000 | 7.334 | 3.250 | 612.000 |
| 0/false/Charts Vello | 542.791 | 57.000 | 6.750 | 3.375 | 287.167 |
| 1/false/Charts Sumie | 206.167 | 74.834 | 6.667 | 3.084 | 1,064.291 |
| 1/false/Charts Vello | 543.500 | 53.583 | 6.250 | 3.208 | 353.125 |

Raw per-frame observations, p50/p95/p99, smoke output, exact binary SHA-256,
toolchain and before/after power/thermal receipts are retained in
`/tmp/sumie/charts-host-intervals-32d068f7/`. These measurements do not identify
the cause of completion latency, and interval percentiles cannot be added.
The isolated checked-duration and sampling controls also passed standalone Rust
2/2. Hosted exact-source qualification remains required.

## Offline same-frame tail inspection

`scripts/bench/charts_tail_audit.nu` consumes the **raw rows** from the above
host diagnostic without changing the benchmark, its external copy, or its
blocking device poll. It validates the case, fields, integer bounds, frame
counts, `sample`/`cycle` identities, and recorded ABBA position for both
engines. It sorts each engine's frames by the *sum* of the five host intervals
and selects the slowest `ceil(n/20)` frames; ties are broken by sample number.
It reports the nearest-rank p95 of total time, the per-stage median over all
frames, the per-stage median **within those same total-tail frames**, and all
selected frame identities and raw intervals. Ties at the cutoff can be split;
independent stage medians need not sum to any individual frame's total. The
output is descriptive, not a significance test, a process-level comparison,
or a finding about the cause of the tail.

```sh
nu scripts/bench/charts_tail_audit.nu /path/to/host-diagnostic.log '1/false/Charts' 1000 > /path/to/tail.json
nu scripts/tests/test_charts_tail_audit.nu
```

Synthetic controls inject a tail spike into each of the five stages in turn;
they also reject missing, repeated, misordered, wrong-case, invalid, and
non-numeric rows. The auditor accepts only at least 1,000 observations per
engine, divisible by four; smoke logs are not distributions. Its input is
untrusted: the audit **does not authenticate** the source, binary, adapter,
conditions, successful exit, or pre/post pixel gates. Retain the original logs,
source/binary provenance, and host/power/thermal receipts separately. In
particular, `blocking_completion_ns` includes waiting, driver and scheduling
behavior and does not isolate GPU execution; no physical presentation was
measured. Use independently repeated matched runs for any performance claim.

An offline parser check against both previously recorded `32d068f7` 1,000-frame
logs completed; that reanalysis is not a new experiment or a speed claim.
The synthetic audit and a mutant selecting the fastest instead of slowest frames
were checked separately. No new GPU timing was run.
