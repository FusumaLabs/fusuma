# PERF-03 — Cyberdeck List CPU: matched light/dark pattern controls

**Status: reproduced and profiled; no production change; PERF-03 stays open.** This is a
receipt for `ASTRA-ENGINE-GAPS.md` PERF-03, not a closure and not a Sumie/Vello ranking.
Source was `2cedf343bad49578f5ff28f824dfe8cf48ad0b01` in a detached clean worktree; every
run below named exactly one test and passed its own geometry, per-engine replay and
cross-engine pixel gate at that source.

## What could not be measured

Apple M4 Pro, macOS 27.3.1 (26C91), Rust 1.100.0, AC attached. **The host never came
within the load the timing protocol requires** — load average 6.2–10.5 for the whole
sitting, from other builders on the same machine. So there is **no latency result here**:
nothing below is a p50/p95/p99, an fps figure, or an improvement claim. The wall-clock
windows printed by the harness are omitted for that reason even where they were captured.
What replaces them is deterministic work counts from a diagnostic build and symbolized
sampling used for attribution only.

## Reproduction

```text
CARGO_TARGET_DIR=<separate> CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=1 \
  cargo test --release --offline --locked -p vello-oracle --test cyberdeck_list_profile --no-run \
  --config 'profile.release.strip="none"'
```

The overrides only add symbols (`strip = "none"`, `debug = 1`) for `sample`; LTO and one
codegen unit stay as the repository's release profile sets them. Saved binary SHA-256
`060900d4f0a6c185e0edb20eb2802d1657c0c8880e0707eb5acff3334a252d21` (8.8 MB). Both matched
controls come from the existing harness — `cyberdeck_list_cpu_matched_frames` with
`FUSUMA_LIST_MODE=sumie FUSUMA_LIST_PATTERN=on` and again with `off` (the preference is
`Msg::Patterns(1)`, which turns hatch and dots off together), each running its own light and
dark scene, 1024×600, bundled fonts, `--exact --ignored --nocapture --test-threads=1`.

Observed pixel gates (mean over the frame, largest flat-area channel difference):

| Preference | Dark | Light |
|---|---|---|
| on | mean 0.127592, max_flat 1 | mean 0.132795, max_flat 0 |
| off | mean 0.126540, max_flat 1 | mean 0.132065, max_flat 0 |

Exact-pixel reference for any future candidate: `cyberdeck_list_pattern_preference_paired`
with `FUSUMA_LIST_SNAPSHOT_DIR` writes full 1024×600 RGBA frames outside the timing region.
At this source they are (SHA-256, all 2,457,600 bytes):

| Frame | Sumie | Vello |
|---|---|---|
| dark, patterns on | `e5a6cad3f690693f15918f96d404d449bc9698e4541dbcbd51bf99c1bdfe95fb` | `71e579cfe199648a07e7ebfff06c6b3b2061c8ef0d032e8ea180751d1b1503ff` |
| dark, patterns off | `d6e2ac772782aa4e29998438acb8c620c03217583cfb655091cae52301990bc8` | `c073d3ae812bc78c195433d5a66e4711b3f30746df9905e66a53bcc125705551` |
| light, patterns on | `bc4aa04b28857fb166af980c362561a6c2f62db54e9f21552caa35dfcf002bb2` | `1e67bc86eddb112d67a55c964dcff1504c33dcc90dda27e4550c423259b01f53` |
| light, patterns off | `22626f74fabb9fefdc75ae4a0ddfcc9ddb9ab41f13ecb9422be04b5bb4aabc5e` | `40e5050a2139dc1730d637e1af31dcb672480c3ac43acb78870441fc8cece0ec` |

A candidate is pixel-identical **for these frames** only if `cmp` matches these files.
That is not a claim about RGB565, other pages, other clips or the no-alloc path.

## Deterministic work per frame

Diagnostic build (no shipped behaviour; patch in [Reproducing the counts](#reproducing-the-counts)).
Each figure is **steady state per whole invalidated 1024×600 frame**, taken by differencing two
runs of the same control, `FUSUMA_LIST_SAMPLES=1` and `=2`: the extra round adds exactly one
timed frame per theme, so the difference is two timed frames and nothing else. Totals are not
used, because the run's first frames also build glyph and layout state and paint visibly more
paths (`rasterize_in` calls differ by 45%) — dividing a run total would inflate everything.
The check that the difference really is the timed frame: solid pixels come to 717,791 a frame
in both preferences and in both runs.

| Measure | Patterns on | Patterns off | Hatch alone |
|---|---:|---:|---:|
| `rasterize_in` calls | 37.0 | 19.0 | **18.0** |
| outline edges put in the row order | 2,178 | 162 | **2,016** |
| rows visited | 4,022 | 3,374 | **648** |
| rows replayed from `Kept` | 3,121 | 3,121 | **0** |
| rows actually worked out | 901 | 253 | **648** |
| edge-row visits (Σ active edges over rows) | 19,488 | 9,568 | **9,920** |
| mean active edges per row | 4.85 | 2.84 | **15.31** |
| emitted `Run::Solid` / pixels | 3,126 / 717,791 | identical | **none** |
| emitted `Run::Edge` / pixels | 3,600 / 26,366 | 2,952 / 3,152 | **648 / 23,214** |
| … of those pixels, alpha 0 | 8,526 | 0 | **8,526** |
| … of those pixels, alpha 255 | 2,854 | 2,854 | **0** |

Reading, in the order that matters:

1. The hatch is 18 of 37 rasterizer calls and **92.6% of every outline edge the frame
   orders** (2,016 of 2,178), and it owns 648 of the **901 rows the rasterizer actually works
   out** (72%) and 50.9% of all edge-row visits. It is the only part of this workload that
   spends its time in the general polygon filler.
2. Each call orders **112 outline edges for 8 stroked lines** and only ~16 are ever active:
   the stroker emits 14 edges a line (the two sides plus each round cap's arc pieces, the
   default cap of `stroke_path`) and every cap arc lands outside the clip — `decor::hatch`
   runs each line one pixel past both ends precisely so the clip cuts them. So 96 of each
   call's 112 edges (86%, 1,728 of the frame's 2,016) can never contribute, yet all of them
   are pushed, given a `Slope` and sorted.
3. Hatch rows never replay from `Kept` (0 of 648): a 45° line is not upright, so the row
   shortcut that makes the rest of this frame cheap (3,121 of 4,022 rows replayed) is
   unavailable exactly where the work is.
4. The preference's whole delta is the hatch: `Run::Solid` runs and pixels are *identical*
   with patterns on and off (3,126 runs, 717,791 pixels), so the dotted track draws nothing
   on this page. That agrees with the earlier compile-time panic probe in
   `ENGINE-COMPARISON.md` without needing one — a dotted track is `fill_rect`, which would
   show as solid runs.
5. 37% of the hatch's emitted edge pixels carry **alpha 0**: `Gather` merges an empty stretch
   shorter than `MIN_STRIP` into the run in progress, so a row's eight 1–3 px strokes arrive
   as one ~36 px run, a third of which mixes nothing. `P::mix` at alpha 0 is the identity
   (checked for both `mix565` and `mix_rgba8`), so those pixels are pure cost.

## Symbolized sampling

Two separate Sumie-only processes (`FUSUMA_LIST_MODE=sumie FUSUMA_LIST_PATTERN=on|off`,
200,000-round loops), `sample <pid> 6 1` on each, same wall clock, so absolute sample counts
are comparable across the two. Attribution is by innermost symbolized frame, as a share of
that process's `paint` subtree — **sample counts, not exclusive time**, and the release build
inlines heavily, so `coverage_in`'s own bucket also holds the whole inlined row loop.

| Area (`sumie::cpu::…`, `fill::…`) | on | off | moves |
|---|---:|---:|---|
| `coverage_in` (includes the inlined row loop) | 32.8% | 21.6% | up |
| `fill::Cells::line` | 9.4% | 1.8% | up |
| `eg::fill_solid` | 14.6% | 25.7% | down |
| `cpu::blend_mask` | 7.9% | 13.2% | down |
| `cpu::blend_plain` | 3.7% | 3.3% | — |
| `cpu::clip_cover` | 3.6% | 6.0% | down |
| `memset` | 3.7% | 1.5% | up |
| `fill::Stroker` | 2.1% | 0.0% | up |
| `fill::sort_by_key` (the 112-edge order) | 1.9% | 0.0% | up |
| `fill::Outline` | 1.2% | 0.3% | up |
| `compiler_builtins::u128_div_rem` | 1.1% | 0.0% | up |

The buckets that appear only with the preference are exactly the setup-and-fill ones the
counts above predict (`Stroker`, `Outline`, the order's sort, `u128_div_rem` from `Slope::of`
and `along`, and `Cells::line`), and the buckets that shrink are the ones the hatch replaces
(no solid spans, fewer clip covers). What this does **not** give is the hatch's share of the
frame: the two processes painted different numbers of frames in the same wall clock, so the
absolute counts cannot be normalised without a timing figure. `ASTRA-ENGINE-GAPS.md` already
records that delta from matched timing (284 µs of the frame, against Vello's 95 µs); these
counts say where it goes, not how much of it there is.

The cost is spread over five passes of a 16-edge active set per row — about 80 cycles per
edge-row — with no single named instruction above 2% of the hatch. That is why the two
earlier narrow trials in `ENGINE-COMPARISON.md` (the `Slope::of` unit-slope arm and the
`Cells::line` negative-unit cut arm) showed nothing: each removed a fraction of one pass.

## Candidates, and why none was shipped

Each line below is a *work* reduction with exact pixels, measured or derived from the counts
above — never an inferred time saving.

| Candidate | Work it removes per frame | Ceiling |
|---|---|---:|
| Order only the edges the visited rows can reach (`rasterize_rows`) | part of the 1,728 never-active ordered edges; 18 sorts of 112 → shorter | ≤2% |
| Do not blend alpha-0 pixels of an edge run | 8,526 identity mixes and their stores | ≤2% |
| Keep `Cells`/`out`/`pieces` in `Rows` instead of zeroing ~4 KB per path | 37 zeroings of ~4 KB | ≤1.5% |
| Butt caps where the cap cannot touch the raster bounds (`Stroker::cap`) | ~2/3 of the hatch's 2,016 outline edges and their arcs | ≤5% |

Every one is at or below this repository's documented ±5% frame-time noise, so none of them
could be accepted on measurement even on an idle host, and none touches the ~284 µs hatch
share structurally. Two of them are also narrower than they look: a row-band filter cannot
drop the cap arcs that fall outside the clip in **x** only (they still add winding for the
first chunk), and a per-pixel alpha-0 branch in `Blend::blend_row` adds a compare to every
edge pixel in the gallery to save a third of them here. They are recorded, not shipped.

## Next experiment (needs an idle host)

The only lever above the noise floor is structural: fuse the five per-row passes (retain,
upright/`Kept` test, endpoint clipping, `Cells::line`, sweep) into one walk of the active
set, so the 16 active edges are loaded once and the 1,728 dead ones are never ordered or
sorted. A 2–3× on the hatch's ~284 µs is the plausible ceiling (frame −20…−30%), which is
finally above noise. Timing for it belongs on the repository's own dispatch-only channel rather than
on a shared workstation: `cyberdeck_cpu` in `.github/workflows/ci.yml` runs
`scripts/ci/cyberdeck_cpu.nu` on `ubuntu-24.04`, which executes
`cyberdeck_list_cpu_matched_frames` in `mode=paired` for both preferences at 500 rounds
(8 raw samples a round) and refuses the log unless the ABBA/BAAB slots, the four pixel gates
and the sample counts all hold. Compare a candidate against this source's hosted baseline
from that job, in the same sitting, and against the same-version Vello numbers it prints.
This session could neither dispatch it nor use host timing (see above). Do not accept a
candidate on sample counts or on work counts alone.

## Reproducing the counts

Apply this to a **disposable** worktree (`git apply`), build with the command above, then run
each pattern's control twice, `FUSUMA_LIST_SAMPLES=1` and `=2`; take the difference for the
steady-state frame (`§Deterministic work per frame`) and read the `RASTER` and `COV` lines
off stderr. Revert before any other build. Patch SHA-256
`5c7a724591de441064683e5714de6c980a0c3ff2456c5f785f61497c3c30ed1c`.

```diff
--- a/crates/sumie/src/lib.rs
+++ b/crates/sumie/src/lib.rs
@@ -1,5 +1,6 @@
 #![doc = include_str!("../README.md")]
 #![no_std]
+extern crate std; // diagnostic build only
 
 #[cfg(feature = "alloc")]
 extern crate alloc;
--- a/crates/sumie/src/raster/fill.rs
+++ b/crates/sumie/src/raster/fill.rs
@@ -1759,6 +1759,7 @@
     }
     let top_of = |e: &Seg| i64::from(e.ay.min(e.by));
     let bottom_of = |e: &Seg| i64::from(e.ay.max(e.by));
+    let (mut diag_rows, mut diag_max, mut diag_kept, mut diag_active) = (0i64, 0usize, 0i64, 0i64);
     // The edges by where they begin, and those the row at hand reaches.
     let Rows { order, active } = rows;
     order.v.clear();
@@ -1825,6 +1826,9 @@
             next += 1;
         }
         active.retain(|i| bottom_of(&list[i]) > top);
+        diag_rows += 1;
+        diag_max = diag_max.max(active.len());
+        diag_active += active.len() as i64;
         if active.len() == 0 {
             kept.forget();
             continue;
@@ -1835,6 +1839,7 @@
             e.ax == e.bx && top_of(e) <= top && bottom_of(e) >= bottom
         });
         if upright && kept.is_for(active.as_slice()) {
+            diag_kept += 1;
             kept.replay(y, &mut emit);
             continue;
         }
@@ -1915,6 +1920,10 @@
         }
         kept.close();
     }
+    std::eprintln!(
+        "RASTER edges={} rows={} kept={} max_active={} active_sum={} rows_y={}..{} lo={} hi={} clip={}..{}x{}..{}",
+        list.len(), diag_rows, diag_kept, diag_max, diag_active, by0, by1, y_lo, y_hi, cx0, cx1, cy0, cy1
+    );
     Ok(())
 }
 
--- a/crates/sumie/src/cpu/mod.rs
+++ b/crates/sumie/src/cpu/mod.rs
@@ -2272,10 +2272,24 @@
         let opacity = u32::from(color.a);
         let mut result = Ok(());
         let mut buf = [0u8; 256];
+        let (mut d_solid, mut d_spx, mut d_edge, mut d_epx, mut d_zero, mut d_full) =
+            (0, 0, 0, 0, 0, 0);
         fill::rasterize_in(rows, outline, rule, bounds, |y, x, run| {
             if result.is_err() {
                 return;
             }
+            match run {
+                fill::Run::Solid(n) => {
+                    d_solid += 1;
+                    d_spx += n;
+                }
+                fill::Run::Edge(a) => {
+                    d_edge += 1;
+                    d_epx += a.len();
+                    d_zero += a.iter().filter(|&&v| v == 0).count();
+                    d_full += a.iter().filter(|&&v| v == 255).count();
+                }
+            }
             result = match run {
                 // The inside of the shape: one fill, or one mix at the colour's alpha.
                 fill::Run::Solid(n) => self.span(y, x, x + n as i64, value, color.a),
@@ -2292,6 +2306,9 @@
             };
         })
         .map_err(|_| Error::TooComplex)?;
+        std::eprintln!(
+            "COV solid_runs={d_solid} solid_px={d_spx} edge_runs={d_edge} edge_px={d_epx} zero_px={d_zero} full_px={d_full}"
+        );
         result
     }
 
```
