# Q24 retained ink workload (not run)

`crates/fusuma/tests/retained_ink_bench.rs` is a Sumie RGBA8 **CPU** workload for a
single counter changing `12` ↔ `21` alongside 1, 8, 32, or 96 static titles.
Each count has independent plain and accented renderers, warmed by the initial
paint. Theme size is explicitly chosen, rather than a platform default. The
accented workload refuses to run unless actual pixels outside the first title's
allocation are visible. The counter's allocation must stay unchanged, and every
retained frame must equal a freshly invalidated rendering pixel-for-pixel.
The large workload is opt-in; its smaller non-ignored correctness test exercises
one accented title and both updates.

Each `Q24_SAMPLE` records **separate wall-clock intervals** around `set_text`,
`Tree::update`, and `Tree::paint_frame` in nanoseconds. `paint_ns` includes both
ink preparation and actual CPU painting; it does not isolate either. Pair order
alternates by sample. Initial setup, allocating/rendering the independent fresh
frame, pixel comparison, collecting damage rectangles and reporting are **not**
in these timers. The paint interval is CPU submission into this CPU surface,
not GPU completion, display presentation, or a measurement of a different
backend. Correctness checking happens after each timing and warms shared OS/font
state before the next sample. Treat this as a repeated-process workload, not a
cold-cache benchmark. Timer overhead and diagnostic allocation are not
subtracted. No outcome, speedup or cost claim is made by this fixture.

`rect_area_sum` is the sum of the **reported damage rectangle** areas, not their
union, not pixel writes, and not execution time. Overlap can count twice;
`Q24_RECT` preserves every rectangle for independent union/reconciliation.
The `presentation` field is the bounding present rectangle returned by the
frame; it is not display or vsync evidence. Counter dimensions, node count,
actual overhang witness and complete raw per-sample records are emitted too.
A setup or pixel-oracle failure aborts the executable and invalidates the run.

## Controlled execution

On a dedicated, exclusive, sufficiently provisioned worker: record the clean
source commit and dirty status, lockfile and source SHA-256, machine/OS/CPU,
Rust/Cargo versions, environment, thermal/power conditions and background load.
Use a locked, offline release build, two jobs, an exclusive warm Cargo target,
and the repository's process/disk guard. Stop near 16 GiB independently of the
14 GiB absolute floor. No such heavy build or benchmark was run on the authoring
machine.

```nu
cargo test --locked --offline --jobs 2 --release -p fusuma --test retained_ink_bench --no-run --message-format=json
# From Cargo's compiler-artifact JSON select exactly test target retained_ink_bench,
# profile.test == true, and its non-null executable. Record the full path and SHA-256.
# Run that executable (not a guessed Cargo target filename) with the same environment:
run-external $exe --exact retained_ink_workload_checks_real_overhang_and_fresh_pixels --nocapture
with-env {Q24_SAMPLES: '30'} { run-external $exe --exact dense_retained_ink_update_probe --ignored --nocapture --test-threads=1 }
```

Capture stdout/stderr and the process exit status. Require one passing named
correctness test, one passing named benchmark test, all eight case records,
and exactly 30 successful samples per case/count with matching indexed
`Q24_RECT` records, alternating order and `pixel_equal=true`. Do not accept a
filtered, ignored, missing or zero-test run as a measurement. Reconcile all
recorded areas; keep raw data with the executable and source hashes. Repeat
independent runs with controlled matching conditions and AB/BA ordering before
making before/after claims. Each case uses the same fixed input and surface
geometry within its pair; different title text is a workload difference, not a
randomized causal performance experiment. This probe does not replace Q30's
cross-engine or physical-display work.
