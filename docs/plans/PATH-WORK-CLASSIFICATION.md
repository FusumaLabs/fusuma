# Dynamic path work classification

`classify_dynamic_path_work` is an ignored, offline, **non-timing** diagnostic on
`dynamic_vector_bench`'s existing six matched 320×192 geometries. It uses the
same `paths(case, frame)` generator and geometry hash, for frames 0–31. Run in
an already-built locked workspace with:

```text
cargo test --offline --locked -p vello-oracle --features gpu --test dynamic_vector_bench classify_dynamic_path_work -- --ignored --exact --nocapture
```

Each `PATH_WORK` row reports nondegenerate flattened fill segments (including
closure) and the sum and union of clipped **path bounding-box** 16×16 tile
counts. In this specific fixture each path is one explicitly closed integer
line-only contour. Nonzero lines map to Sumie's flattened fill edges without
subpixel saturation; out-of-range points, unsupported commands, missing/extra
closes, empty dimensions, arithmetic overflow, and excessive tile maps reject
rather than silently approximate. No GPU is initialized by this test. The
surface, tile size, path count, frame, and geometry hash identify what was
counted; paths outside the surface contribute edges but no candidate tiles.

Bounding-box tiles are a conservative candidate estimate, **not** actual
coverage, intersected-edge tiles, compute dispatches, device residency, GPU
execution, or completed frames. Multiple paths may contribute the same tile:
`path_bbox_tiles` counts each path's clipped box, while `unique_bbox_tiles`
counts the union. Curves, strokes, transforms, clips other than the surface,
multiple contours and other workloads need separate validated instrumentation.
The diagnostic performs no production runtime work and does not change path
routing, cache policy, fallback, rendering, or performance claims.

## Local control

At base `b2a2f617`, the ignored test selected **1/1** and emitted 192 rows
(32 per case). Tiny paths each frame had 224 flattened segments, 245–253
summed path-bounding-box tiles and 190 unique candidates; large paths had 140
segments, 200 summed and 190 unique. The first 32 stream and cycle frames use
the same trajectories, so this is not evidence about the rest of the stream.
Source and binary hashes, raw rows, standalone tests, and scoped strict Clippy
logs are in `/tmp/sumie/path-work-check/`. These are geometry counts, not
actual covered tile counts or timed renderer results.
