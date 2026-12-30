# Fusuma performance: rendering and layout

Across seven runs on an Apple M4 Pro, **Sumie completed the CPU gallery sweep in 43–45 ms versus Vello’s 72–77 ms**. **Tsubo resized a 600-box wrapping row in 17–18 µs versus Taffy’s 47–49 µs**. GPU throughput varied more: Sumie delivered 1.71–1.77× Vello’s queued throughput in the first session and 2.56–2.81× in the repeat, with no change to the code. Those GPU figures were measured before both engines drew the same styled text; with matched styled text the queued comparison is about 1.6× (see [matched styled text](#sumie-vs-vello-040)).

The tables show run 1 of the four-run repeat and the range of paired speedups across both sessions (three runs, then four). Lower time is better. Speedup is the other engine’s time divided by Fusuma’s time in the same run. These are UI workloads, not a ranking of every renderer or CSS layout engine.

## Sumie vs Vello 0.4.0

The gallery benchmark redraws 126 page and theme combinations at 1024 × 600, covering the Fusuma and Cyberdeck designs in light and dark modes. Each time below is the **sum of page timings**, not the time for one frame.

| Full gallery redraw | Sumie | Vello | Speedup across seven runs |
|---|---:|---:|---:|
| CPU, completed output | 45.1 ms | 76.7 ms | 1.67–1.72× |
| GPU, wait after each frame | 53.7 ms | 96.3 ms | 1.46–1.79× |
| GPU, queue frames before waiting | 26.2 ms | 72.5 ms | 1.71–2.81× |

**Why Sumie fits UI rendering.** Buttons, icons and text often reuse the same shapes in different positions or colors. Sumie can reuse a path’s pixel coverage rather than rasterizing it again. Its GPU atlas keeps glyphs and pictures available across frames. On the CPU, the rasterizer can replay a row of coverage when the same vertical edges continue down a panel. These optimizations fit repeated UI geometry. The benchmark measures their combined result, not the contribution of each one.

**What the GPU numbers mean.** Waiting after every frame measures how quickly a draw finishes. Queuing 20 frames lets CPU and GPU work overlap, which measures sustained throughput, not input latency. In this integration Vello also copies the result for presentation, while Sumie draws directly to its target. Neither timing includes pixel readback. The comparison captures that integration advantage; it does not isolate GPU rasterization speed.

**Matched styled text.** The queued-GPU range above was measured while the Vello oracle still drew unstyled text, so the two engines were not doing equal work. An external recheck at `2768197f` forwarded the same typography to both and measured 25.3 ms against 41.1 ms (1.60×), and the CPU gallery 45.1 ms against 71.3 ms (1.58×). Matched present totals are still missing: the harness refused the copy because Sumie's external target is BGRA and the copy target was RGBA. That is fixed, and the numbers need a run on an exclusive GPU.

**CPU timing correction.** The original benchmark stopped before Vello finished rasterizing. Both engines now read a pixel inside the timer to force completion. Sumie won 123–125 of 126 pages per run at printed precision. Cyberdeck’s light List was the most consistent exception: six Vello wins and one tie.

**What changes when both engines copy for presentation?** In the [four-run repeat](plans/ENGINE-COMPARISON.md#four-run-repeat-at-68512b1), Sumie had lower median and p95 GPU completion times on seven of eight default scenes. On Cyberdeck light Charts, Vello finished sooner at both the median and p95. The p95 ranking changed on several scenes between sessions. Treat the gallery result as an integration measurement, not a promise of smoother animation.

## Tsubo vs Taffy 0.15.1

Both engines reused existing trees and alternated between two widths for 2,000 layouts. Times below are **per layout**. These tests measure resizing, not tree construction.

| Resize workload | Tsubo | Taffy | Speedup across seven runs |
|---|---:|---:|---:|
| 838-box dashboard | 34.5 µs | 86.9 µs | 1.94–2.59× |
| 600-box wrapping row | 17.4 µs | 48.4 µs | 2.73–2.80× |

**What changes when only one label updates?** Tsubo uses integer geometry and caller-provided storage. It can skip measurement for unchanged subtrees. In a separate 1,601-box test, a same-size text edit took **1.82 µs**. A taller edit that moved later cards took **22.4 µs**, versus **68.1 µs** for a full layout. This compares Tsubo with itself, not Taffy.

**Dense grids trade memory for speed.** For the same 6,400 children with holes and row spans, the standalone walk took **1.58–1.67 ms with an index** and **33.35–35.08 ms without it**. The caller supplies 150 KiB for the index on this host. Already ordered dense cells needed 0.27–0.28 ms in a simpler fixture. These are not measurements of Fusuma’s widget grid. Taffy supports broader CSS grid and positioning rules; there’s no Taffy timing for these grid fixtures.

## Fourth audit: diagnostic queue

An external audit measured `53c91405` and separately checked test-only `b2a2f617` on an Apple M4 Pro / Metal. The timed loop ran on AC with one-minute load **6.29 → 4.35**, above the project's ≤2.0 quiet-host limit. Treat the results below as hypotheses to reproduce, not qualified speedups, hardware-independent rankings, or a reason to enable trials. Original local artifacts are `docs/plans/engine-audit-53c91405/{README.md,observations.txt,vectors.txt,retained.json}` in the audit checkout; they are not included in this commit. Earlier Vello 0.4.0 Hybrid gallery timings above are a different workload and must not be combined with compute Vello 0.12.1 figures.

| Diagnostic workload | Audit observation | Boundary / next control |
|---|---|---|
| 6,400 alternating dense placements | Tall 26.96–30.76 ms → 51.4–52.0 µs, wide 23.56–23.88 ms → 38.4–38.9 µs in an unmerged two-hint prototype | Isolated packing, not full layout; test 1–16 columns, three or more footprints, first-fit/backfill, scratch failures and MCU memory before paired timing. |
| 32 paths × 32 animation phases | Admission off median/p95 214/354 µs, on 252/405 µs; profiling hits 8,192 → 3,528 of 8,192 | Separate profiling processes and runtime-opt-in trial; check set collision/eviction and multiple periods, with pixels and uploads matched. |
| 512 changing paths | Off / admission+compact median 1,546 / 1,304 µs; compute Vello 672 µs | External-copy completion, not display latency; trial-capable builds, zero measured stream hits. Largest sampled channel error against compute was 6/255, not bit parity. |
| Compact instances, same stream | Path-instance bytes 91,444,224 → 57,152,640 (37.5%); ordered runs 322 → 482 | Bandwidth reduction is not established frame-time or power savings; test mixed geometry and bandwidth-limited devices. |
| 12 equal shadows | Off/on median 360/252 µs; 1,920 cache hits, still 40,320 bytes/frame uploaded | CPU coverage reuse, not GPU-resident; mixed/asymmetric/elevation fixtures had no demonstrated hits. |
| 1024×600 filter layer | Full/tight CPU 11.572/0.907 ms; GPU 3.249/0.983 ms, final images equal in this fixture | Caller-supplied bounds, not evidence that production widgets allocate a full-surface layer. |
| Parsed TextShader ramp | Parsed GPU-path completion 8,827 µs versus native WGSL 295 µs | Parsed shader fell back to CPU; native example is not a semantics-preserving compiler. |

The grid oracle reported **167,485 exact**, **76,517 other within one pixel**, **55,998 overflow-policy classifications**, and **zero outside-tolerance failures** over three 100,000-case seeds. These classifications are not 300,000 exact matches or universal CSS conformance. The audit did not run browser or Kani qualification.

For adoption, use independent pixel/geometry controls and exclusive matched ABBA or paired processes with raw samples, medians and tails; record power and thermal state, stable load ≤2.0, exact source and binary provenance. Keep instrumented host stages, GPU execution, completion waits and physical display separate. Admission, compact instances and shadow reuse remain feature- and runtime-off by default. Acceptance steps and queued exact-SHA gates are in the [roadmap](ROADMAP.md#fourth-engine-audit-priority-and-acceptance-2026-12-30).

## Reproduce the results

Measured at `68512b1`, Apple M4 Pro, macOS 26.7.3 arm64, rustc 1.100.0, release LTO. Run from repository root serially, once per round. Remove `--offline` if dependencies aren’t cached.

```sh
cargo test --locked --offline --release -p vello-oracle --test gallery_pages sumie_draws_every_page_as_vello -- --ignored --nocapture --test-threads=1
SUMIE_GPU_REQUIRED=1 cargo test --locked --offline --release -p vello-oracle --features gpu --test gpu_pages -- --ignored --nocapture --test-threads=1
cargo test --locked --offline --release -p tsubo --test taffy_oracle --test walk -- --ignored --nocapture --test-threads=1
```

Vello CPU uses `u8_pipeline` without multithreading. CPU and synchronized GPU totals use the best of six draws per page, not typical or worst-case frame times. Speedups use the printed design totals, not a sum of rounded page times. Repeated runs on a shared development machine do not establish a regression or a hardware-independent ranking. The [first session](plans/bench-68512b1.txt) and [repeat session](plans/bench-68512b1-repeat.txt) excerpts support the reported totals and win counts, but do not contain the individual draw samples, per-frame checksums, or full test results. The [matched raw-sample rerun](plans/REPORT-TASKS.md) is still open.

See the [full benchmark report](plans/ENGINE-COMPARISON.md) for all seven runs, correctness checks and proposed improvements. For more context, see [CSS support](CSS.md), [crate architecture](CRATES.md) and the [roadmap](ROADMAP.md).
