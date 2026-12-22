# Q20: ink query pressure probe (not run)

`crates/sumie/tests/ink_query_cost.rs` measures **individual offscreen CPU
`Renderer::measure_text_ink` calls**, in nanoseconds. Each sample has three fresh
renderers: a first request (`cold`), one warmed on the same request (`warm`),
and one warmed then subjected to 89 em sizes of a 62-character ASCII string
(`pressure`). State order alternates forward/reverse. A two-millisecond delay is
a per-sample timer negative control, excluded from all query timings. Raw lines
carry sample index, state and elapsed nanoseconds. No result or speedup is
claimed here.

Opt-in `text-profile` adds actual per-renderer glyph-mask hit, miss, count-clock
and bitmap-budget eviction, and transient-bitmap counters. `Q20_CACHE` reports
setup counters and per-query counters after a reset which does not flush masks,
plus current entry and alpha/color vector capacity snapshots. These counters
saturate and do not account for icon masks, layout, hint maps, transient payload,
container overhead, allocation counts, GPU atlas memory, or high-water marks.
The snapshot scans the cache outside the timed interval. Instrumentation affects
timing; use a feature-off binary as well when measuring ordinary performance.
A fresh renderer does not guarantee cold OS font pages or process-wide caches.
Pressure is outside the timer and changes layout as well as mask-cache state;
it is not a cache-only microbenchmark. Request counts and actual evictions may
differ: the observed counters, not the workload description, are authoritative.

The non-ignored correctness fixture draws the same opaque label with and without
a preceding query, compares every pixel, compares returned bounds to the raster,
and checks warm geometry. The timed fixture runs that control before printing
and, after each measurement, compares the returned metrics and full draw pixels
with a fresh reference, outside the timed interval. These are execution-time
controls; they are not yet observed results.

## Authorized run

Use a clean frozen checkout, a dedicated warm target and an exclusive slot.
Record commit and dirty status, the locked source and Cargo.lock SHA-256,
rustc/cargo versions, the exact executable's SHA-256 and build command, OS,
CPU, power and thermal conditions and other load. Stop the process tree below
16 GiB independently of the 14 GiB absolute floor. Use locked/offline builds,
two jobs, and the project's time/RSS guard. Capture all stdout and stderr plus
exit status; do not treat missing, filtered, or zero samples as a pass.

```text
cargo test --locked --offline --jobs 2 --release -p sumie --features text-profile --test ink_query_cost --no-run --message-format=json
# Select the executable using Cargo's exact target name and kind; hash it.
<absolute-executable> --exact ink_query_does_not_change_pixels_and_matches_opaque_draw_bounds --nocapture
Q20_SAMPLES=30 <absolute-executable> --exact ink_query_cost_and_pressure --ignored --nocapture --test-threads=1
```

The operator must run under the independently configured guard; the commands
above do not implement disk supervision. Preserve every raw `Q20` line. Verify
30 complete samples per state, alternating order, nonnegative timings and all
30 successful delay controls before calculating per-state median and p95 from
raw values. Repeat independent runs in alternating comparison order for any
before/after claim; a single run is not an interval or a speedup. Document
whether machine conditions and exact binary provenance are comparable.

## Not covered

This measures neither retained `Tree::paint_frame` sidecar preparation/full-frame
repaint cost nor GPU work, browser/display latency, total cache memory or memory
high-water marks, color emoji or Q11 visual acceptance.
Those require separate instrumented measurements on the integrated candidate.
No test, timing, compilation, GPU or browser execution has been performed for
this probe yet.
