# Cyberdeck List: single-column cell trial (not retained)

The paired preference measurements in `CYBERDECK-PATTERN-PAIRED.md` show an extra CPU cost when the Cyberdeck List patterns are enabled. The earlier R1 paint-body isolation in `ENGINE-COMPARISON.md` found that those frames call hatch, not dots; its sampler also identified `Cells::line` among Sumie's hot stacks. This identifies a place to try an optimization, not proof that any one branch dominates the whole frame.

## Trial

At baseline `11e945e79f6aba4e8f527db954df4c091066889b`, experimental commit `81e61c9ea9a28b0364b1769ae1bc9997b2ba50cc` added a desktop-alloc-only early return in `sumie::raster::fill::Cells::line` for a piece whose endpoints are wholly inside the chunk and the same pixel column. It bypassed clipping and boundary crossings, calling the original cell accumulation once; the fixed/no-alloc path was unchanged. The trial retained the original routine as a differential reference for a test covering directions, negative coordinates, both chunk edges, exact pixel boundaries, degenerate edges, and repeated accumulation. Its initial version incorrectly handled an upright edge exactly on the chunk's left boundary; that differential test failed, and the trial excluded the case before measurement. The test passed for the corrected trial. This is bounded testing, not proof for all edge coordinates.

The change was **reverted**: no meaningful speedup was observed. It does not ship as an optimization and no AA, clipping, or drawing policy changed. Do not treat this trial as a general rejection of optimizing hatch rasterization.

## Controlled observations

Apple M4 Pro, AC power, release LTO, locked/offline builds, 1024×600, paired List diagnostic and idle CPU: four baseline and four candidate processes in `ABBA ABBA` order, each 500 rounds per theme, 1,000 observations per engine and pattern setting per process. Table entries are the median of the four process-level p50 or p95 statistics, in µs; observations are not pooled. All timing includes full invalidation/render plus a pixel probe, not presentation, incremental damage, GPU, or cold setup.

| Theme / Sumie setting | Baseline p50 / p95 | Trial p50 / p95 |
|---|---:|---:|
| Dark, patterns on | 564.25 / 580.71 | 566.06 / 580.35 |
| Dark, patterns off | 307.23 / 319.71 | 307.88 / 320.75 |
| Light, patterns on | 567.44 / 581.06 | 568.04 / 581.73 |
| Light, patterns off | 308.25 / 321.71 | 309.08 / 321.88 |

Vello dark pattern-on process-median p50 was 531.10/534.19 µs baseline/trial, a non-target control showing some between-process variation. Differences are within ordinary measurement noise, not evidence of improvement.

The existing gallery oracle passed in both binaries and all **126 side-by-side full RGB PPM images** compared byte-for-byte across builds. These PPM files do not contain alpha. Each List benchmark process also checked full RGBA self-replay before/after for each engine, theme and pattern setting, geometry equality between settings, and the unchanged Sumie/Vello pixel tolerance. Cross-build full RGBA and cross-build pattern-off frame equality were **not** separately captured; neither follows from RGB gallery equality or self-replay. This limitation did not affect the decision to reject the trial.

Raw logs, full RGB images, source SHAs, binary SHA-256, toolchain, host and power are in `/tmp/sumie/cyberdeck-cell-ab/` on the measured host. Baseline and candidate were built with identical `cargo test --release --offline --locked -p vello-oracle --test cyberdeck_list_profile --test gallery_pages --no-run`, `CARGO_BUILD_JOBS=2`, `CARGO_INCREMENTAL=0`, and the same target directory. The first attempted candidate binaries were byte-identical to baseline because the shared Cargo target did not notice the alternate worktree's older file timestamp. The candidate source was touched, rebuilt, and the measured binaries' hashes differ; the original build logs were replaced by the corrected build logs. Reuse across worktrees requires this explicit freshness check or another trusted isolation strategy.

`cargo test --release --offline --locked -p sumie --features alloc --lib same_column_fast_path_matches_unclipped_and_clipped_cell_writes` and `... cached_row_endpoints_emit_the_same_runs_as_recomputed_endpoints` each passed once on the trial; strict alloc Sumie lib/test Clippy also passed. No fixed/no-alloc test, full workspace gate, independent rerun on another host, or GPU timing was run for the rejected patch.
