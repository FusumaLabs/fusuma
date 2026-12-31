# Dynamic path work classification

`classify_dynamic_path_work` is an ignored, offline, **non-timing** diagnostic on
`dynamic_vector_bench`'s existing six matched 320×192 geometries. It uses the
same `paths(case, frame)` generator and geometry hash, for frames 0–33. The
first 32 frames cover one full cycle; frames 32 and 33 show the first two
post-cycle streaming geometries at the same indices as the wrapped cycle. Run in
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
counted; paths outside the surface contribute edges but no candidate tiles. The
geometry signature is a diagnostic hash, not a collision-free identity or
cryptographic attestation. The separate fixture regression checks complete
command equality for stable and wrapped cycling scenes, complete inequality for
streaming at frames 32 and 33, and the corresponding hash equality/inequality.
Each row's geometry hash and counts are computed from the same generated scene.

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
actual covered tile counts or timed renderer results. This historical receipt
predates the two-frame extension; it does not contain frames 32–33.

The extension, tested locally on the `c88699bc` worktree, emitted **204 rows**
(34 per case), with exact command identity and matching signatures for stable
and wrapped cycling cases. At frames 32 and 33, both tiny and large streaming
commands and signatures differ from cycling at the *same* frame. Tiny streaming
has 224 edges, respectively 248/245 summed bounding-box candidates and 190
unique candidates; large streaming has 140 edges, 200 summed and 190 unique
at both frames. Raw rows, binary/source hashes and the frame-33-only wrap mutant
are in `/tmp/sumie/vector-divergence.Iahq1z/`. This bounded window does not
establish coverage of subsequent frames or actual GPU tile work.

## Pixel-center occupancy control

`sample_dynamic_path_centers` evaluates frame 33 of the same six scenes using a
separate bounded integer **even-odd** point-in-polygon diagnostic. Each pixel
center is sampled once, in doubled integer coordinates. The ray test treats y
intervals as half-open and crossing equality as outside that crossing. Results
report the sum and union of pixel-center hits, and the sum and union of 16×16
tiles containing at least one such hit; the test also requires each count of
sample tiles not to exceed the corresponding bounding-box count. The surface,
geometry hash and candidate counts identify each row. The diagnostic rejects
unsupported or unrepresentable input via the existing line-path validator,
limits the surface to one million pixels, and limits pixel/edge checks to 100
million. This is diagnostic work only; those bounds are not renderer limits.

The standalone control independently computes winding parity for every pixel of
all 15,625 triangles whose vertices lie in `[-1,3]²` (including degenerate and
boundary-tie cases), plus overlapping clipped rectangles and invalid/oversized
cases. It does not depend on either renderer. Center hits and sampled tiles are
**not raster coverage**: they exclude anti-aliasing, fill-rule differences,
subpixel sampling, curves, strokes, nested contours, transforms and non-surface
clips. They are not Vello compute dispatches, Hybrid work, GPU timing or proof
of visual parity. Distinguish sum from union and do not infer an engine speedup.

In a locked-offline debug run based on `bf3a5f63`, this exact test selected
**1/1** and emitted six rows. At frame 33, respectively stable / cycle /
stream, tiny geometry had 22,016 / 21,944 / 20,960 unique sampled centers and
190 / 190 / 189 unique sampled tiles (the bbox union was 190 in each); large
geometry had 35,268 / 35,164 / 34,658 unique centers and 190 sampled tiles
in each (bbox union also 190). Source/binary hashes and raw rows are in
`/tmp/sumie/path-sample-check.15PGSS/`. These are a single bounded window of
geometry samples, not a comparison of engine speed or pixel output. Run in an
already-built workspace with:

```text
cargo test --locked --offline -p vello-oracle --features gpu --test dynamic_vector_bench sample_dynamic_path_centers -- --ignored --exact --nocapture
```
