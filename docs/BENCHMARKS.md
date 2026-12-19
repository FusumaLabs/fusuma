# Fusuma performance: rendering and layout

On an Apple M4 Pro, **Sumie delivered 2.13–2.16× the queued GPU throughput of Vello** across Fusuma’s gallery. **Tsubo laid out an 838-box dashboard in about one third of Taffy’s time** when the window changed width. Both leads held across three runs.

These are results for Fusuma’s UI workloads, not a ranking of every renderer or CSS layout engine. The tables show the first run’s times and the range of speedups across all three runs. Lower time is better. Speedup is the other engine’s time divided by Fusuma’s time for the same run.

## Sumie vs Vello 0.4.0

The gallery benchmark redraws 126 page and theme combinations at 1024 × 600, covering the Fusuma and Cyberdeck designs in light and dark modes. Each time below is the **sum of page timings**, not the time for one frame.

| Full gallery redraw | Sumie | Vello | Speedup across three runs |
|---|---:|---:|---:|
| CPU | 47.2 ms | 60.0 ms | 1.25–1.27× |
| GPU, wait after each frame | 65.8 ms | 95.0 ms | 1.44–1.50× |
| GPU, queue frames before waiting | 33.6 ms | 72.7 ms | 2.13–2.16× |

**Why Sumie fits UI rendering.** Buttons, icons and text often reuse the same shapes in different positions or colors. Sumie can reuse a path’s pixel coverage rather than rasterizing it again. Its GPU atlas keeps glyphs and pictures available across frames. On the CPU, the rasterizer can replay a row of coverage when the same vertical edges continue down a panel. These optimizations fit repeated UI geometry. The benchmark measures their combined result, not the contribution of each one.

**What the GPU numbers mean.** Waiting after every frame measures how quickly a draw finishes. Queuing 20 frames lets CPU and GPU work overlap, which measures sustained throughput, not input latency. In this integration Vello also copies the result for presentation, while Sumie draws directly to its target. Neither timing includes pixel readback. The comparison captures that integration advantage; it does not isolate GPU rasterization speed.

**Where Vello won.** On the CPU, Cyberdeck’s dark List and Charts pages were faster with Vello in all three runs. In the first run Sumie won 99 of 126 CPU comparisons, tied two and lost 25 at printed precision. The gallery doesn’t establish a winner for continuously changing vector paths, large maps or SVG animation.

## Tsubo vs Taffy 0.15.1

Both engines reused existing trees and alternated between two widths for 2,000 layouts. Times below are **per layout**. These tests measure resizing, not tree construction.

| Resize workload | Tsubo | Taffy | Speedup across three runs |
|---|---:|---:|---:|
| 838-box dashboard | 29.4 µs | 92.5 µs | 3.09–3.15× |
| 600-box wrapping row | 19.1 µs | 51.7 µs | 2.63–2.87× |

**Why Tsubo fits interactive layouts.** Tsubo works in integer pixels and can use storage supplied by the caller. It can also skip measurement for unchanged parts of a tree. That matters when a label changes but the surrounding layout stays put. In a separate 1,601-box test, Tsubo took **1.78 µs for a same-size text edit**, **21.8 µs for a taller edit** that moved later cards, and **67.6 µs for full layout**. This compares Tsubo with itself; Taffy wasn’t timed in that test.

**Where Taffy has the edge.** Taffy supports a broader set of CSS grid and positioning rules. Tsubo’s standalone dense-grid walk also slows sharply as the grid grows: about 28 ms for 6,400 children, beyond a 60 Hz frame budget before painting. That test used a different walk from Fusuma’s widget grid and had no Taffy baseline.

## Reproduce the results

Baseline: commit `4581242`, Apple M4 Pro, macOS arm64, release builds with LTO. Run from the repository root, one command at a time. Repeat each three times. For the CPU gallery, runs two and three also enabled `--features gpu` at build time but still used the CPU adapters.

```sh
cargo test --locked --release -p vello-oracle --test gallery_pages -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p vello-oracle --features gpu --test gpu_pages -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p tsubo --test taffy_oracle --test walk -- --ignored --nocapture --test-threads=1
```

The CPU comparison uses Vello’s `u8_pipeline` without its multithreading feature. CPU and synchronized GPU results use the best of six draws per page, not typical or worst-case frame times. Check that the GPU test prints page timings: it can return success when no adapter is available. The baseline GPU image comparison can undercount large color differences, so the timing results are **not proof of pixel parity**.

See the [full benchmark report](plans/ENGINE-COMPARISON.md) for all three runs, correctness checks and proposed improvements. For more context, see [CSS support](CSS.md), [crate architecture](CRATES.md) and the [roadmap](ROADMAP.md).
