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

One package, one worker, one build at a time. Each is done when its done-check gives what it says, the project gate
(`nu scripts/ci/quality_gate.nu`) passes, and it is pushed.

| | Package | Files | Done-check |
|---|---|---|---|
| [x] | **W1. tsubo's thin tests.** Tests for `anchor::place`, `Run::place` (sticky), `flex::hold`; code that no test can reach is removed, not excused. Done in `abb4f60`: first measure 327 mutants, 285 caught, 29 missed, 5 unviable, 8 timeouts; after, 311 mutants, 298 caught, 0 missed, 5 unviable, 8 timeouts (timeouts count as caught). Removed as unreachable: `fills > 0` and the early return `used <= total \|\| !any` in `Plan::solve`, the `shrink > 0` guard on `most_base`; `hold` is `min`/`max`. Pinned and not CSS: a child that does not shrink finds its other side by its ratio from the size it asked, before its most holds it (test `a_child_that_does_not_shrink_finds_its_other_side_by_the_size_it_asked`). `tsubo` has no features, so the command is without `--features` | `crates/tsubo/src/anchor.rs`, `crates/tsubo/src/flex.rs` (and `crates/tsubo/tests/` if a test fits there better) | `cargo mutants -p tsubo -f crates/tsubo/src/anchor.rs -f crates/tsubo/src/flex.rs` ends with 0 missed (a mutant left alive is named in the report with the reason it cannot matter); `just layout-gate` prints only the `Node` line and `GATE DONE` |
| [ ] | **W2. sumie's thin tests.** The same for `cpu/transform.rs`, `cpu/icon.rs` and `paint_color` in `cpu/text.rs` | those three files, `crates/sumie/tests/` | `cargo mutants -p sumie -f crates/sumie/src/cpu/transform.rs -f crates/sumie/src/cpu/icon.rs -f crates/sumie/src/cpu/text.rs` ends with 0 missed or each named with its reason |
| [ ] | **W8. A ratio and a most, as CSS** (found in W1; taken after W2, before W4). A child that does not shrink finds its other side by its ratio from the size it asked, before its most holds it: 30 where CSS is said to give 10. First an oracle case (ratio, a most, no shrink) in `taffy_oracle.rs` that shows what Taffy gives. If Taffy gives what tsubo gives, the `KNOWN` comment is corrected and the package ends. Else the rule is fixed in `tsubo::flex` (one place, both walks call it), the `KNOWN` test becomes a `regression_` test with the CSS value, and the `Plan::solve` mutants it told apart get a test of their own. The 1 px rounding case (92 and 809 against Taffy's 91 and 810) stays pinned | `crates/tsubo/src/flex.rs`, `crates/tsubo/tests/taffy_oracle.rs` | the oracle case passes; `cargo mutants -p tsubo -f crates/tsubo/src/flex.rs` 0 missed; `walks_agree` on the five seeds with `ORACLE_CASES=40000` in both feature sets; `just layout-gate` clean; `cargo test --release --workspace --no-fail-fast` |
| [ ] | **W3. The shadow of a shape whose corners differ** (S2 leftover): the shadow follows each corner's radius on the CPU engine and the GPU engine | `crates/sumie/src/cpu/`, `crates/sumie/src/gpu/`, `crates/sumie/tests/` | a `regression_` test on the CPU engine (a shape with one square and one round corner: the shadow near the square corner is not the round one's); the GPU test of the same scene equal to the bit (`--features gpu --test gpu -- --test-threads 1`) |
| [ ] | **W4. TSUBO T0**: `benches/layout-compare` with its own `[workspace]`, `scripts/bench.nu`, `bench.json` | `benches/layout-compare/`, `scripts/bench.nu`, `docs/ROADMAP.md` | `nu scripts/bench.nu` writes `bench.json`; the roadmap's table is what it prints |
| [ ] | **W5. TSUBO T1**: Taffy's fixtures as a score | `crates/tsubo/tests/taffy_fixtures.rs`, the list of skips | the runner prints passed, failed, skipped by reason; the first score is in `bench.json` |
| [ ] | **W6. CRATES C4**: the layers hold, checked in CI | manifests, `scripts/ci/layers.nu` | as `CRATES.md` says |
| [ ] | **W7. `TextShader` to WGSL** (S3) | `crates/fusuma-render/src/shader_text.rs`, `crates/sumie/src/gpu/`, `crates/sumie/tests/gpu.rs` | shaded text on the GPU equal to the CPU engine to the bit on Metal, and it sends no pixels |

## Release 0.3.0 (the whole project; asked 2026-12-17)

Taken after W2 and W8, before W3. S5 and S6 do not hold it: the API may still move in 0.x.

| | Package | Done-check |
|---|---|---|
| [ ] | **R1. Ready to publish.** Every crate in `PUBLISH` (`scripts/project.nu`) has a description and a README that say what it is today; the crates left out of `PUBLISH` (`fusuma-platform-tui`, `-console`, `-embedded`, `-esp`, `-mobile`, `fusuma-cells-panel`) are each put in or the reason they stay out is written in `project.nu`; CHANGELOG has 0.3.0 | `nu scripts/test_project.nu` passes; in a throwaway worktree at 0.3.0, `nu scripts/ci/publish_crate.nu --dry-run` passes for all; `RUSTDOCFLAGS="--cfg docsrs" cargo +nightly doc --no-deps` builds for each |
| [ ] | **R2. CI green on the commit to tag**, the macOS `test` job among them (cancelled at about 15 minutes today: diagnosed, or split so it ends) | `gh run list` shows CI success on that commit |
| [ ] | **R3. `just release 0.3.0`**: the owner's step (the crates.io token; a published version cannot be taken back, only yanked) | the crates are on crates.io at 0.3.0 and docs.rs has built them |

After these: S5 in the plan's order, then S6. Bitmap emoji and shared atlas pages wait for a font to test with and for
S6's atlas work.
