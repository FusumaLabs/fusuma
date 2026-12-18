# Where it stands and what a worker takes next (2026-12-16)

An evaluation from the plans, the roadmap and the tree at `9ec5429`, and the queue of packages cut small enough for a
worker agent. A manager gives one package at a time, checks the done-check itself and ticks it here. `README.md` holds
the rules and the long order; this file is the short end of it.

## Evaluation

**sumie (the renderer).** S1 and S4 are done. S2 (CPU engine) is done but for leftovers. S3 (GPU engine) draws every
command of the toolkit to the bit of the CPU engine on Metal, with shaders (WGSL functions and compute kernels) on the
GPU. Left:

- S2: bitmap emoji (CBDT, sbix); atlas pages shared with the GPU engine; a shape whose corners differ casts the shadow
  of its largest radius; the filler's cost per row; `complex_scene` measured again.
- S3: `TextShader` has no WGSL, so shaded text goes through the CPU engine. Exact blending on lavapipe and WARP is
  open only if wanted.
- S5: the full `BackdropFx` with Kawase, borders with a turning angle, glow, kept layers with transforms, the screen
  shader, the Compositor gallery section and the Hyprland-like showcase. `Paint::Shader` and the WGSL door are in.
- S6: nothing started (chunks kept by node, instance buffers written in part, GPU strips, CPU threads).
- Tests thin, by reading: `cpu/transform.rs` (no test in the file), `cpu/icon.rs` and `cpu/text.rs` (one each;
  `paint_color` has none of its own). Not measured with a coverage tool yet: W2 measures first.

**tsubo (layout).** The engine is used by both walks, held to Taffy by oracles and to each other by `walks_agree`. The
four flex bugs of the review are fixed, and the baseline rule is one function (`flex::lined`). Of the plan
(`TSUBO.md`) T0 to T6 none is ticked: no `benches/layout-compare`, no `bench.json`, no Taffy fixture score, `Style` is
one part, `layout.rs` still holds arithmetic of its own, `Node` is 224 bytes against an aim of 128. Tests thin, by
reading: `anchor::place`'s flip arithmetic, `Run::place` with sticky, `flex::hold`. W1 measures with mutants.

**The toolkit and the rest.** Components, the view layer, TUI and web are done by the roadmap. Open by plan:
ELEVATION 2 to 7, MOTION M1 to M6, CRATES C1 to C5, REVIEW (five API items, bidirectional text, IME) and the 0.3.0
release. Select effects are in (`SelectFx`), off in every design; more kinds for Cyberdeck (decrypt, hologram) are
wanted. Phones and e-paper are built and not run on hardware.

**CI.** `test (macos-latest)` is cancelled at about 15 minutes with no log, on every run: not diagnosed. The quality
gate failed on `b65b513` and `f8eaf0b` (a doc link to a private item), fixed in `9ec5429`.

## Queue

The external audit's A1–A11 queue is in [AUDIT.md](AUDIT.md); A1/A2 passed in `ce96c13`, A3/A4 in `6831ce2`, A5 in `b473a84`, A6 in `819dcf9`, A7 in `0b1faec`, A8 in `d0bb8ad`, and A10's layout half in `de7260a`; A9 is next, A10's stroke half remains open.

One package, one worker, one build at a time. Each is done when its done-check gives what it says, the project gate
(`nu scripts/ci/quality_gate.nu`) passes, and it is pushed.

| | Package | Files | Done-check |
|---|---|---|---|
| [x] | **A1/A2. Wide grid spans and fill bisection** (`ce96c13`): 16-column bound, 16/17 edge and column-9 Taffy regression; padded fills 20 to 1 passes. `walks_agree` passed five seeds at 40,000 in both feature sets; 561 mutants, 0 missed, 18 unviable, 26 timeouts; release workspace and layout gate pass. | `crates/tsubo/src/{wrap,flex}.rs`, oracles, `fuzz/fuzz_targets/tree.rs` | the tests and gates above |
| [x] | **A3/A4. sumie chip tier and raster API** (`6831ce2`): array-only RGB565 scene and 512 seeded scenes against a scalar reference; CI tests bare no-alloc and `fonts,icons`; unused legacy raster implementation removed after caller checks. Quality gate, release workspace and rustdoc pass; reference predicates and renderer clipping/alpha mutants caught. | `crates/sumie`, `scripts/ci` | no-alloc tests, clippy, rustdoc and project gate; A5 is next |
| [x] | **A5. GPU scroll shift** (`b473a84`): copies through a GPU scratch texture, no read-back; Metal regression matches CPU for overlaps, clips, translations and edge cases. 43 GPU tests, release workspace and quality gate pass; 18 shift mutants caught, two equivalent. | `crates/sumie/src/gpu/mod.rs`, `crates/sumie/tests/gpu.rs` | Metal GPU regression and project gate |
| [x] | **A6. GPU lifecycle** (`819dcf9`): resize reuses device and pipelines; typed lost/uncaptured status wakes the host, which switches to CPU. Simulated device loss and errors, 50 Metal GPU tests, release workspace, wasm GPU clippy and quality gate pass. Host recovery is not verified in a real window/browser; mutation evidence is in AUDIT. | `crates/sumie/src/{cpu,gpu}`, desktop and web hosts, `crates/sumie/tests/gpu.rs` | resize, error and device-loss regressions; project gate |
| [x] | **A7. CPU coverage and blur** (`0b1faec`): u64 corner distances, exact reciprocal blur, and corrected large-corner GPU roots. Differential tests, 45 GPU tests after rebase, release workspace and quality gate before rebase pass; timings and mutation evidence in AUDIT. | `crates/sumie/src/{cpu,raster,gpu}`, `crates/sumie/tests/gpu.rs` | differential tests, GPU suite, project gate |
| [x] | **A8. Buffer reuse** (`d0bb8ad`): transform, isolated-group and mask buffers retained; renderer paths, shapes and transformed clips reuse path room. Allocation regressions, 50 Metal GPU tests, release workspace, clippy and quality gate pass; benchmark, mutation evidence and cache-miss exceptions are in AUDIT. | `crates/sumie/src/{cpu,raster}`, `crates/sumie/tests/reuse*` | allocation and pixel regressions, GPU suite, project gate |
| [x] | **T3. Ineffective grid-span lookahead** (`8c8328a`): avoid scanning ahead for spans reduced to one, with unchanged rectangles and a visit counter. Wide-grid walk oracle covers 17–40 columns and boundary spans; five 40,000-case seeds pass in both feature sets. 16 changed-line mutants caught; layout and quality gates pass. Capped-fill bisection remains, measured in AUDIT. | `crates/tsubo/src/{tree,wrap,flex}.rs`, `crates/tsubo/tests/walk.rs`, `crates/fusuma-ui/tests/walks_agree.rs`, `fuzz/fuzz_targets/tree.rs` | visit counter, wide-grid oracle, mutation and project gates |
| [x] | **A10a. Wrapped-line flex** (`de7260a`): per-line grow, shrink and justify shared by both walks; five 40,000-case seeds in both feature sets, release workspace, layout and quality gates pass. Taffy float rounding and content-sized percentages are pinned; changed-line mutation results and equivalents are in AUDIT. | `crates/tsubo/src/{wrap,tree}.rs`, `crates/fusuma-ui/src/layout.rs`, oracles, `fuzz/fuzz_targets/ui.rs` | wrapped Taffy regressions, two-walk oracle and layout/quality gates |
| [ ] | **A10b. StrokeStyle**: caps, joins and dashes in sumie; A10a does not implement this half. | `crates/sumie` | renderer tests and gates as scoped separately |
| [ ] | **A11. tsubo/layout.rs mutation debt**: triage the whole-file misses by risk, including feature-gated paths and public defaults; do not assume survivors equivalent. | `crates/tsubo/src/{tree,wrap}.rs`, `crates/fusuma-ui/src/layout.rs`, tests | classify or kill whole-file survivors; see AUDIT A11 |
| [x] | **W1. tsubo's thin tests.** Tests for `anchor::place`, `Run::place` (sticky), `flex::hold`; code that no test can reach is removed, not excused. Done in `abb4f60`: first measure 327 mutants, 285 caught, 29 missed, 5 unviable, 8 timeouts; after, 311 mutants, 298 caught, 0 missed, 5 unviable, 8 timeouts (timeouts count as caught). Removed as unreachable: `fills > 0` and the early return `used <= total \|\| !any` in `Plan::solve`, the `shrink > 0` guard on `most_base`; `hold` is `min`/`max`. Pinned and not CSS: a child that does not shrink finds its other side by its ratio from the size it asked, before its most holds it (test `a_child_that_does_not_shrink_finds_its_other_side_by_the_size_it_asked`). `tsubo` has no features, so the command is without `--features` | `crates/tsubo/src/anchor.rs`, `crates/tsubo/src/flex.rs` (and `crates/tsubo/tests/` if a test fits there better) | `cargo mutants -p tsubo -f crates/tsubo/src/anchor.rs -f crates/tsubo/src/flex.rs` ends with 0 missed (a mutant left alive is named in the report with the reason it cannot matter); `just layout-gate` prints only the `Node` line and `GATE DONE` |
| [x] | **W2. sumie's thin tests.** The same for `cpu/transform.rs`, `cpu/icon.rs` and `cpu/text.rs`. Done in `6ab21e8` (icon), `e67214a` (text), `9c19eba` (transform). **The command that measures:** `CARGO_BUILD_JOBS=4 cargo mutants -p sumie --features text,icons -j 2 -o /tmp/sumie/mo2 -f crates/sumie/src/cpu/<file>.rs -- --lib` (default features compile none of the three files: `transform` needs `alloc`, `icon` needs `icons`, `text` needs `text`, so the plain command reports every mutant missed; `-- --lib` runs the unit tests, 9 s a mutant against 35 s, and the new tests live in each file's own `mod tests`; `transform.rs` was run with `gpu` too, for its `gpu_*` functions, whose tests need no device). Before and after, per file (timeouts count as caught): `icon.rs` 141 mutants, 94 caught, 43 missed, 4 unviable, then 145, 139 caught, 0 missed, 6 unviable; `text.rs` 129, 34 caught, 91 missed, 4 unviable, then 130, 126 caught, 0 missed, 4 unviable; `transform.rs` 330, 216 caught, 106 missed (44 of them the `gpu_*` functions, compiled out without `gpu`), 6 unviable, 2 timeouts, then 330, 306 caught, 3 missed, 17 unviable, 4 timeouts. Code changed: in `text.rs` `rasterize` hands its pen to `Pen::mask`, guarded by its bounds alone (`pen.cmds.is_empty() \|\| ` is gone: no command has no point); output unchanged by `look`, `against_vello`, `text_oracle` and the GPU test (equal to the CPU engine to the bit). Left alive in `transform.rs`, with their reasons: `477:29` and `477:42` (`fx > -2.0`, `fy > -2.0` as `>=`: a device pixel with anything to show reads at least half a pixel inside the scratch, never exactly 2 before it, and the test only guards an overflow for absurd transforms) and `481:67` (`v < 0.0` as `<=`: at 0 the other factor, `v != trunc(v)`, is already false). Pinned and not right (`KNOWN`): without run-time text a translucent icon is blended once per shape, so where two strokes cross it is darker than along its arms (`drawn_shape_by_shape_a_translucent_crossing_is_blended_twice`), and a colour read between scratch pixels comes back a level too bright (`a_colour_read_between_pixels_is_made_straight_again_to_the_nearest`) | those three files (the tests are in their `mod tests`) | the command above ends with 0 missed or each named with its reason, per file |
| [x] | **W8. A ratio and a most, as CSS.** Fixed in `3c68f0f`: the shared flex placement holds the main size before finding the ratio-dependent cross size. Taffy 0.15.1 and CSS give 20×10 for the non-shrinking item (60 requested, maximum 20, ratio 2:1); the old solver gave 20×30. A direct oracle, a tree case, a regression and solver tests pin it; the 92/809 rounding case stays. `flex.rs` mutation check: 249 tested, 237 caught, 4 unviable, 8 timeouts, 0 missed (timeouts count as caught). `walks_agree`: seeds 7, 1, 99, 1234, 31337 at 40,000 cases in both feature sets; `just layout-gate` and `cargo test --release --workspace --no-fail-fast` pass. | `crates/tsubo/src/flex.rs`, `crates/tsubo/tests/taffy_oracle.rs` | the oracle case passes; `cargo mutants -p tsubo -f crates/tsubo/src/flex.rs` 0 missed; `walks_agree` on the five seeds with `ORACLE_CASES=40000` in both feature sets; `just layout-gate` clean; `cargo test --release --workspace --no-fail-fast` |
| [ ] | **W3. The shadow of a shape whose corners differ** (S2 leftover): the shadow follows each corner's radius on the CPU engine and the GPU engine | `crates/sumie/src/cpu/`, `crates/sumie/src/gpu/`, `crates/sumie/tests/` | a `regression_` test on the CPU engine (a shape with one square and one round corner: the shadow near the square corner is not the round one's); the GPU test of the same scene equal to the bit (`--features gpu --test gpu -- --test-threads 1`) |
| [ ] | **W4. TSUBO T0**: `benches/layout-compare` with its own `[workspace]`, `scripts/bench.nu`, `bench.json` | `benches/layout-compare/`, `scripts/bench.nu`, `docs/ROADMAP.md` | `nu scripts/bench.nu` writes `bench.json`; the roadmap's table is what it prints |
| [ ] | **W5. TSUBO T1**: Taffy's fixtures as a score | `crates/tsubo/tests/taffy_fixtures.rs`, the list of skips | the runner prints passed, failed, skipped by reason; the first score is in `bench.json` |
| [ ] | **W6. CRATES C4**: the layers hold, checked in CI | manifests, `scripts/ci/layers.nu` | as `CRATES.md` says |
| [ ] | **W7. `TextShader` to WGSL** (S3) | `crates/fusuma-render/src/shader_text.rs`, `crates/sumie/src/gpu/`, `crates/sumie/tests/gpu.rs` | shaded text on the GPU equal to the CPU engine to the bit on Metal, and it sends no pixels |

| [ ] | **W9. Two pinned oddities in sumie** (`KNOWN` in `cpu/icon.rs` and `cpu/transform.rs`): without run-time text a translucent icon is blended once per shape, so crossing strokes come darker (`drawn_shape_by_shape_a_translucent_crossing_is_blended_twice`); a colour read between scratch pixels comes back a level too bright (`a_colour_read_between_pixels_is_made_straight_again_to_the_nearest`). Decide each against Vello and the GPU engine, fix or keep with the reason written | `crates/sumie/src/cpu/` | the `KNOWN` tests turn into `regression_` tests or lose the mark with the reason; GPU test and `against_vello` pass |

## Release 0.3.0 (the whole project; asked 2026-12-17)

Taken after W2 and W8, before W3. S5 and S6 do not hold it: the API may still move in 0.x.

| | Package | Done-check |
|---|---|---|
| [x] | **R1. Ready to publish.** Done 2026-12-17 (`f5b9c1d`..`7d70b22`): READMEs and descriptions of the 21 crates brought up to date; at 0.3.0 in a throwaway worktree the dry-run passes for all 21 and the README examples pass as doctests (17 crates). The six crates outside `PUBLISH` stay out (unpublishable scaffolds or path-only). Was: Every crate in `PUBLISH` (`scripts/project.nu`) has a description and a README that say what it is today; the crates left out of `PUBLISH` (`fusuma-platform-tui`, `-console`, `-embedded`, `-esp`, `-mobile`, `fusuma-cells-panel`) are each put in or the reason they stay out is written in `project.nu`; CHANGELOG has 0.3.0 | `nu scripts/test_project.nu` passes; in a throwaway worktree at 0.3.0, `nu scripts/ci/publish_crate.nu --dry-run` passes for all; `RUSTDOCFLAGS="--cfg docsrs" cargo +nightly doc --no-deps` builds for each |
| [x] | **R2. CI green on the commit to tag.** Done: CI on `0fa4bd5` is green, macOS included (the cancelled runs were replaced by newer pushes, not hung). Was: **CI green on the commit to tag**, the macOS `test` job among them (cancelled at about 15 minutes today: diagnosed, or split so it ends) | `gh run list` shows CI success on that commit |
| [ ] | **R3. `just release 0.3.0`**: the owner's step (the crates.io token; a published version cannot be taken back, only yanked) | the crates are on crates.io at 0.3.0 and docs.rs has built them |

After these: S5 in the plan's order, then S6. Bitmap emoji and shared atlas pages wait for a font to test with and for
S6's atlas work.
