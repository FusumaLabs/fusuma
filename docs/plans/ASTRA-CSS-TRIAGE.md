# Astra CSS-01–15: what is shipped, what this slice closed, what remains

A triage receipt for the layout items in
[ASTRA-ENGINE-GAPS.md](ASTRA-ENGINE-GAPS.md) (`Layout: staged CSS parity`), plus the
correctness slice it pointed at: **CSS-01–03, intrinsic spans and competing items**.
Written from the tree at `2cedf343` with the change below applied. It is a work receipt,
not an acceptance report: it names what was run here and what was not.

## The rule this slice changed

A grid with no width of its own (`Length::Content`, measured for its content) now sizes
its columns with one rule, `tsubo::wrap::Wrap::intrinsic_columns`, in the order CSS
states for a max-content pass:

1. **Base sizes.** Fixed columns as they say, bounded (`minmax(min, max)`) columns at
   their minimum, auto columns at what a child covering only them asks for, flexible
   (`1fr`-like) columns at zero. A span that crosses no flexible column hands its unmet
   need to the auto columns it covers — to the ones with no growth limit first, equally,
   the shortest spans first (§12.5.1–§12.5.3).
2. **Maximize** (`Wrap::grow_bounded`, §12.6): bounded columns take the room the grid is
   measured in, up to their maxima. With an indefinite room — the ordinary case, where the
   style's `max` width is `u32::MAX` — that is their maximum.
3. **Expand flexible columns** (§12.7): one fraction for the whole grid, the largest any
   child needs of it once the columns it also covers and the gaps between them have taken
   theirs. The fraction is carried exactly in `u64` until each column's edge is rounded,
   so wide weights cannot lose it.

Before it, four shapes were special-cased (only `Fixed`/`MinMax`/`Fill` tracks; only
`Auto`+`MinMax`+`Fill` with at least two flexible columns and no crossing spans; a
four-column `Auto, MinMax, Fill, Fill` shape pinned to one span; and a single-flexible
column fallback). Everything else fell through to per-column content widths, and bounded
columns only reached their maximum in two of those shapes. Competing items, spans over
auto and flexible columns together, and a second span over the same auto columns were
pinned in tests as *deliberately excluded*.

## Oracle and regressions

`crates/tsubo/tests/intrinsic_grid_oracle.rs` (new) holds three independent checks and one
deterministic fixture set:

- an `f32` model of CSS Grid §12.4–§12.7, written from the spec text with no shared helper
  and the steps in spec order (initialize, resolve intrinsics, maximize, expand flexible);
- Taffy 0.15.1 on the same grids, compared on horizontal child geometry only, leaving out
  the grids where Taffy freezes a column an earlier span grew (0.03 % of them) and the
  container width, which Taffy reports narrower than the columns it then places children
  in;
- the measure-then-place seam: laying the same grid out at the width its own columns add
  up to must not move a column;
- the fixtures opened for: `Auto, minmax(20,100), 1fr` with a 150 span (130/100/10),
  the same with two spans (130/100/15/30), `1fr 1fr auto` with a partial span (25/25/0),
  `20px minmax(20,100) 2fr` with a span (20/100/10) — all of which Taffy matches exactly,
  except the third, where only the model and ours agree.

Four existing tests changed, each having pinned a "deliberately excluded" or "remains on
the general path" fallback that now gives the columns Taffy gives:
`regression_intrinsic_auto_minmax_and_fill_separate_items`,
`regression_intrinsic_auto_minmax_span_with_separate_flex_items`,
`regression_intrinsic_auto_with_span_only_over_flex_tracks` and
`regression_natural_span_with_one_fill_track_keeps_its_contribution`; one incidental
expectation moved from "measured in a 5 px room" to 1000 px so it stops testing the
`max`-width contract (`fusuma-ui/tests/intrinsic_minmax.rs` keeps that contract).

Mutants: ignoring the room the grid is measured in, keeping the smallest fraction,
a span ignoring the columns it also covers, and bounded columns ignoring their maxima are
each killed by an existing test; a span that covers a flexible column growing the auto
ones as well is killed by a new regression. Setting a flexible column's starting width to
its weight is an equivalent mutant — that slot is always overwritten before it is read.

## Per-ID findings

| ID | State | Where it lives, what is missing |
| --- | --- | --- |
| CSS-01 intrinsic spans | **shipped for the compact grid** | `Wrap::intrinsic_columns` (this slice); oracles above; the eighteen Q18 cases and their hosted Chromium 158 pass at `6b29dca0`. Missing: no browser capture for the wider class this slice added (see Remaining). |
| CSS-02 wide ratios | **shipped** | Exact `u64` rational comparison (`need × denominator > numerator × weight`) and cumulative-edge rounding; `regression_intrinsic_fill_ratios_do_not_overflow`, `u32::MAX` spans in four regressions, and the corpus' wide cases. |
| CSS-03 competing items | **partially shipped** | Competing partial/full/weighted spans, margins, gaps, zero room and overflow are covered (`regression_reported_full_spans_count_gaps_and_margins`, `regression_fractional_intrinsic_fixed_fill_spans_and_competing_items`, `fusuma-ui/tests/astra_intrinsic_grid_oracle.rs`, `intrinsic_minmax.rs`). **Asymmetric *logical* margins are not** — they need CSS-09; the Q18 `logical` fixtures map start/end to physical left/right for an LTR root in the fixture layer only. |
| CSS-04 extended min/max | **shipped (definite axis)** | `tsubo::extended_grid::{Track, size_axis, preflight_axes, Axis, Extent}`; `minmax(240px, 1fr)` at, above and beside its minimum. Missing: intrinsic tracks on that axis. |
| CSS-05 caller-owned tracks | **shipped** | `ExtendedWorkspace`, `ExtendedTracks`, `ExtendedRequirements`, `BatchError` refusals before any write; scratch is caller-owned and reusable. |
| CSS-06 row templates | **partially shipped** | `layout_extended`/`_many`/`_many_indexed` take borrowed columns **and** rows; `layout_extended_wide` lifts the 16-column row-span boundary for one source-order root. Missing: whole-tree preflight, borrowed tracks inside the toolkit's measure/settle walk, incremental invalidation, nested borrowed templates, descendants whose definite size depends on layout, and any toolkit-facing extended API. |
| CSS-07 column wrapping | **shipped (fixed height)** | `column_wrap`, resolved percentage heights, fractional fit, `max_lines`; Taffy and hosted Chrome evidence in the ASTRA doc. Missing: auto-height column wrapping. |
| CSS-08 cross reverse | **shipped** | `wrap_reverse` in both walks (`tree.rs` and `fusuma-ui/tests/wrap_reverse.rs`), with `reverse` combinations. |
| CSS-09 logical edges / RTL | **not shipped** | No writing direction anywhere in `tsubo` or `fusuma-ui`. This is the largest remaining P1 gap and the one CSS-03 depends on. |
| CSS-10 content-box | **not shipped** | No `box-sizing`; sizes are border-box only. |
| CSS-11 auto-fit / auto-fill | **partial** | `areas::{auto_fill, auto_fit}` and `Tree::grid_auto_fit` count uniform `minmax(min, 1fr)` auto-placed columns, with the limits stated on the functions (no spans, explicit placement, implicit columns or indefinite widths). A general `repeat(auto-fill|auto-fit, <track list>)` is not represented. |
| CSS-12 implicit tracks / column-dense | **partial** | Implicit rows exist (`rows`, `first_row`); implicit columns do not; `dense` is row-dense only — `grid-auto-flow: column dense` is absent. |
| CSS-13 extended browser fixtures | **shipped as a harness** | `scripts/layout-browser/grid-intrinsic.json` (18 deterministic cases) + `grid-capture.nu` + the ignored `browser_grid_parity` replay; a new fixture needs its own capture. |
| CSS-14 block layout | **not shipped, declared future scope** | — |
| CSS-15 named lines | **not shipped** | Named template *areas* exist (`areas::Areas`) with documented `AreaError`s for unknown, duplicate and non-rectangular names; line names do not. |

## Remaining, in the order worth taking

1. **CSS-09 logical edges and RTL.** The one P1 item nothing has started: a direction on
   `Style`, logical-to-physical mapping for margins, padding, `justify`/`align` and grid
   line order, then the asymmetric-margin column of CSS-03 (the Astra report's fourth
   fixture, `logical_asymmetric_ltr`, is the LTR half of it and is already pinned).
2. **Chrome capture for the class this slice fixed.** The 18 fixtures in
   `grid-intrinsic.json` replay byte-identically before and after this change, so the
   hosted run at `6b29dca0` is unaffected; what is unverified in a browser is the wider
   class (spans over auto and flexible columns together, several competing spans over the
   same auto columns). Add those inputs to the manifest and re-capture, rather than
   loosening a tolerance.
3. **CSS-06 inside the toolkit.** Borrowed row and column templates in the
   measure/settle walk, and the incremental invalidation that follows, are what "independent
   row templates consumed by both walks" still means.
4. **CSS-11/12 breadth.** General `repeat(auto-fill|auto-fit, …)`, implicit columns and
   column-dense placement.

## What was run here, and what it does not cover

Debug profile, `CARGO_TARGET_DIR=/tmp/astra-target-layout`, `CARGO_BUILD_JOBS=2`, no
timing claims (host load was above 2):

- `cargo test -p tsubo` — 261 unit, 4 intrinsic-grid oracle, 1 span-cost, 4 settle,
  18 Taffy, 38 walk, 34 wrap-oracle, 5 doc tests, 0 failures.
- `cargo test -p fusuma-ui --features box-model` and `--features box-model,alloc` —
  whole suite green (791 unit tests, then every integration binary, 0 failures).
- `cargo test --release -p tsubo` and `cargo test --release -p fusuma-ui --features
  box-model` — the same in the release profile, where overflow wraps rather than panics.
- `cargo build -p tsubo --target thumbv6m-none-eabi` and
  `--target riscv32imc-unknown-none-elf` — the crate still builds for a chip
  (`no_std`, no allocator; the change adds no allocation, recursion or `std`).
- `ORACLE_SEED` 7, 1, 99, 1234, 31337 with `ORACLE_CASES=20000`:
  `cargo test -p tsubo --test intrinsic_grid_oracle` — 0 model failures, 0 Taffy failures,
  0 measure/place failures in each run (one column 2 px from the exact model in three
  of the five runs, which the test records and the doc explains).
- Same seeds, `ORACLE_CASES=40000`, both feature sets:
  `cargo test -p fusuma-ui --test walks_agree` — the two walks put every box in the same
  place.
- `nu scripts/layout-browser/grid-intrinsic.nu generate` then the ignored
  `browser_grid_parity` replay under `box-model` and `box-model,alloc`: all 18 cases
  identical across the two walks **and** the two storage modes, and byte-identical to the
  same replay at the parent commit.
- `cargo clippy -p tsubo --all-targets -- -D warnings`, `cargo clippy -p fusuma-ui
  --all-targets --features box-model -- -D warnings`, `cargo fmt -p tsubo -p fusuma-ui --
  --check` — clean.

Not covered: any real Chromium capture or hosted workflow at this SHA; the toolkit's
gallery and desktop pages were not laid out (`cargo test --release --workspace` was not
run); no performance or memory measurement; Kani proofs were not rerun; the fuzz targets
were not run. The two-pixel column drift noted above is integer rounding, not a walk
difference — a browser comparison of that class would need its own capture.
