# tsubo: better than Taffy (plan, 2026-12-11)

Read [README.md](README.md) first.

## What "better" has to mean

Taffy is the measure because it is what Rust toolkits use. "Better" is a claim with four parts; each needs a number
anyone can reproduce:

| Part | Today | Aim |
|---|---|---|
| **Speed** | 2.5x from scratch, 10x to 15x on a small change, 0 allocations against 1 551 (ROADMAP: one run, typed by hand) | the same, from a script, in `bench.json` |
| **Coverage** | flexbox and a simple grid; a subset of CSS | Taffy's own fixtures pass at a stated percentage, with every skipped one named |
| **One algorithm** | `tsubo::tree` and `fusuma-ui/src/layout.rs` both hold the rules; four known differences | two walks, every rule of sizing and placing written once, in `tsubo` |
| **Use by others** | not published, no guide | on crates.io with a guide, an example for a tree that is not Fusuma's |

What Taffy cannot do and `tsubo` does already: integers (the same result on every machine), no allocator, no
recursion, anchors, corner pins, dense packing, per-node dirty flags with a subtree that moves without being laid out.
Keep these as the first lines of the README.

## What exists

`crates/tsubo` (3 900 lines of source, 3 000 of tests, no dependencies):

- `tree.rs` (1 463): `Nodes` trait (`style`, `parent`, `first_child`, `next_sibling`, `content`, `content_at`,
  `baseline`, `measured`, `rect`, `dirty`, `cell` with their setters), `Style`, `layout`.
- `flex.rs`, `wrap.rs`, `areas.rs`, `pin.rs`, `anchor.rs`, `dense.rs`, `geometry.rs`, `style.rs`.
- `tests/taffy_oracle.rs`, `wrap_oracle.rs`, `walk.rs`; Taffy 0.15 as a dev-dependency.

The flat-grid oracle prints **disjoint per-grid** categories in this order: failure under the existing acceptance predicate; exact; non-exact with every component within one pixel; accepted with a narrowed child; accepted through the zero-width position exemption; and remaining tolerated two-pixel horizontal-position drift. Narrowing is identified from output and is not proof of cause. Counts sum to the generated case count; `exact + within_one_nonexact` is the inclusive within-one count. It also reports the largest observed component delta, the corresponding output, and a complete worst-failure fixture in addition to the first failure. Reproduce with `ORACLE_SEED=7 ORACLE_CASES=100000 cargo test --release --locked --offline -p tsubo --test wrap_oracle grids_agree_with_taffys_css_grid -- --nocapture`. This accounting does not change acceptance tolerances or establish CSS equivalence.

`Style` is one value of 31 fields returned by value from `Nodes::style`, with `tracks: [Track; 8]` in it.

`fusuma-ui` uses `tsubo`'s types and pieces (`wrap::{Cell, Cells, Cursor}`, `pin::rect`, `flex::by_ratio`,
`tree::align_of`) but walks by itself in `layout.rs` (4 239 lines).

## Gaps

**Against CSS and Taffy:**

- grid: up to 255 equal columns, row spans only fully inside columns 0–15, with at most 8 explicitly sized tracks and dense packing columns; no `minmax`, no `auto-fill` or `auto-fit`, no placement by line, no named lines; rows are
  one `Track` for all plus `first_row`
- flex: fixed-height forward column wrapping is opt-in in both walks; auto-height and reverse column wrapping, and `order`, remain open. `shrink` is 0 by default where CSS has 1
- position: four corner pins and `at`; no insets on four sides
- fractional percentages are typed in hundredths of a percent; definite-size rounding and the remaining content-sized limitation are documented in ENGINE-COMPARISON. A percent of a box sized by its content differs between the two walks (CSS: it counts as `auto`)
- **intentional tsubo divergence:** a percent-width child of a legacy wrapping **row** is content-sized, not resolved against the flow's width; Taffy resolves it (a 50% empty child in a 100px flow is 0px here, 50px in Taffy). `KNOWN_wrapped_percent_is_content_sized` and `KNOWN_wrapped_percent_keeps_its_content_size` pin this existing contract in the standalone tree and both walks.
- **wrapped distributed-justify rounding:** Taffy accumulates f32 positions before rounding absolute edges. For a 100px row, `space-around` and widths `[14, 36, 14, 1, 16, 80]`, it computes the third child's x as 59.499996 and reports x=59, width=15; the integer engine uses the exact half-pixel and keeps the fixed width, x=60, width=14 (`KNOWN_wrapped_space_around_keeps_the_exact_fixed_width`). The oracle compares fixed widths exactly against Taffy's unrounded integral widths (not a size tolerance) and allows at most 1px horizontal-position difference only for `space-between`, `space-around` and `space-evenly` wrapping lines; a 2px position difference and any size difference fail. The two-walk oracle uses the same restricted horizontal-position allowance.
- no direction (right to left)
- no block layout (Taffy has it; a UI toolkit does not need it: stated, not built)

**Inside:**

- two walks (ROADMAP, "Layout: what is still open"): differences in wrapping rows nested or pinned, percent of a
  content-sized box, the root
- the oracle allows up to 2 px; baselines, pins, `max_lines` and overflow have no oracle
- a soft-wrapped row is measured again (`Dirty::SOFT`, settling capped at two rounds)
- a paragraph is measured twice; the toolkit does not use `content_at`
- `Node` in `fusuma-ui` is 224 bytes against an aim of 128 (`a_node_does_not_grow`)
- lines over eight children rebuild a `Child` including its full Style on each pass; see [AUDIT.md](AUDIT.md)

## External audit A1 and A2 (`ce96c13`)

`ce96c13` clamped equal grids above 16 columns; `4e866fe` corrects that regression: equal columns use the full u8 range and row spans are tracked only when wholly within zero-based columns 0–15. A span reaching column 16 or beyond is one row (unlike Taffy); explicit heights can still overflow. The column-9 and 15 Taffy regressions, 16/17 boundary and crossing spans are tested. On the 64-bit development host `Cursor<u16>` is 432 bytes (was 240) and `Cursor<usize>` 968 (was 520); a same-sitting ≤8-column span benchmark measured 47–48 ns/child before and 47–49 after. A padded-fill counter measures 20 solver passes before and 1 after. A trial alone can change rounding, so the solver conservatively keeps bisection where the old fixed-point level might freeze a bound; randomized comparison holds its placed results to the old solver. `flex.rs` and `wrap.rs`: 561 mutants, 0 missed, 18 unviable and 26 timeouts. `walks_agree` passed 40,000 cases on seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`; the release workspace and `just layout-gate` pass. The tree fuzz target ran 741,784 cases in 41 seconds without a crash. Lines over eight children still rebuild the full `Child` on each pass.

## External audit A10a: wrapped-line flex (`de7260a`)

Wrapped rows now break at each child's bounded flex base, then distribute grow, shrink, auto margins and justification independently on each line through shared `tsubo::wrap` maths. Fixed-item lines with no flex work keep the old fast path; grids are unchanged. The Taffy oracle covers weighted growth, bounds, margins, shrink and each justification. Its fixed-width and float-rounding limitations are pinned above; no size tolerance is used. Both walks passed 40,000 cases on seeds 7, 1, 99, 1234 and 31337 in `box-model` and `box-model,alloc`; the Taffy wrap oracle also passed those seeds. Two 2px tolerance-widening mutants and flow/pin eligibility mutants were killed; changed-line mutation counts and equivalents are in AUDIT A10a, with older whole-file misses ranked as A11. `just layout-gate` and `nu scripts/ci/quality_gate.nu` pass; the fuzz operation compiles. Cursor budgets remain 432/968 bytes, `Node` 224. Same-sitting serial benchmarks on a busy host: 600 fixed wrapped children 24.1 → 24.2 µs, growing wrapped children 96.1 µs, non-wrapped UI scratch 45.8 → 44.1 µs; these short measurements have noise. The sumie stroke half remains open.

## Decision: two walks, one algorithm

The walks are not merged. The toolkit's walk knows things `tsubo` must not (text that settles, scroll extents, hidden
nodes, overlays, damage in screen positions); as hooks on `Nodes` they would make the trait worse for everyone else,
and the roadmap holds measured reasons against the merge.

What is shared is the **maths of one container**: its style and its children's sizes in, their rectangles out, as a
pure function in `tsubo` over lent slices or a cursor, no tree. Both walks call it. This is the way `wrap::Cells`,
`pin::rect`, `flex::by_ratio`, `areas` and `dense` already work. A walk keeps only: whom to visit, when to measure,
what is dirty.

So a new feature is written once and both walks have it, and a difference between the walks can only come from the
order of visiting.

**Speed is a gate of every step**, not a phase: the T0 numbers are run before and after each move, in one sitting. A
move that is slower beyond noise (5 %) is made faster (generic over the cursor so it inlines, no `dyn`, no copy of
`Style`) or reverted and written down as tried.

## Design

### Style in two parts

```rust
/// What every box has. Small, `Copy`, returned by value.
pub struct Style { axis, width, height, padding, gap, align, justify, margin, min, max, shrink, basis, ratio, flags: u16, pin, at, grid: GridRef }

/// What only a grid has: asked for when `Style::grid` says so.
pub trait Nodes {
    fn tracks(&self, id: Self::Id, axis: Axis) -> &[Track];        // any number of columns and rows
    fn placement(&self, id: Self::Id) -> Placement;                // span, line, area; default: auto
    ..
}
```

Booleans (`reverse`, `safe`, `wrap`, `dense`, the four auto margins) go into `flags`. A tree keeps tracks where it
likes: `fusuma-ui` in a side table by grid, a chip in a `static`. This removes the 8-column limit, shrinks `Style`
and is the main step to a 128-byte `Node`.

### Tracks

```rust
pub enum TrackSize {
    Fixed(u16), Fill(u16), Auto, Equal, MinContent, MaxContent,
    MinMax(Min, Max),               // minmax(100px, 1fr)
    FitContent(u16),
}
pub enum Repeat { Count(u8), AutoFill, AutoFit }
pub enum Placement { Auto, Span(u8, u8), Lines { col: (i8, i8), row: (i8, i8) }, Area(u8) }
```

Sizing follows the CSS grid algorithm's track steps in integers; where integer division leaves pixels over, they go to
the first tracks in order (state this rule once in the docs: it is why results can differ from Taffy by a pixel).

### A CSS preset

`Style::default()` stays as it is (`shrink` 0: the toolkit's choice). `Style::css()` gives CSS's initial values
(`shrink` 1, `align: Stretch`, row axis). The fixture runner and the guide for outside users use `css()`.

### One rounding rule

Layout is in whole pixels of the target. The oracle compares with Taffy's rounded output; the allowed difference goes
from 2 px to 1 px, and each case that needs the 1 px is of a named kind (pixels left over in fill, in percent, in
`space-around`).

### What layout gives the renderer and the tree

For `sumie` and for damage, `layout` also reports, at no extra walk:

- a box's **content extent** (what a scroll container scrolls over): not exposed by `tree::layout` today; `flex::Sums::content` alone is not a tree-wide extent;
- which boxes **moved** and which were **sized** (`Dirty` after layout), so the tree maps them to damage and, later, to
  chunk generations: a box that only moved keeps its chunk and gets a new offset;
- nothing about ink: shadows and transforms are not layout ([ELEVATION.md](ELEVATION.md), [MOTION.md](MOTION.md)).

## Phases

Each ends with `just layout-gate`, the oracles and a ROADMAP line.

### T0. Numbers anyone can make

`benches/layout-compare` with its own `[workspace]` (the roadmap's open item): tsubo against Taffy on the same trees
(from scratch, one cell that fits, one that grows, deep, wrapped), allocations counted, written to `bench.json` by
`scripts/bench.nu`; the README table generated from it.

Gate: the script reproduces the roadmap's table within noise, or the roadmap is corrected to what it prints.

#### LAY-04 bounded fixture baseline (not T0/T1 complete)

Reproduce the named compatibility rows with `cargo test --release -p fusuma-ui --features box-model,alloc --test walks_agree layout_compatibility_scoreboard -- --nocapture`; replace the feature list with `box-model` to observe the toolkit's no-alloc dense fallback. Thirteen executed cases compare each child's Taffy rectangle separately for toolkit, standalone with caller index, standalone without an index (128 row bytes), and standalone exposing zero row-scratch bytes (its harness still reserves a 128-byte array). They cover 15/16/17-column grids, dense fallbacks, fixed-height column wrap, 12.5% fractional cross sizes (including 24.5 px rounding to 25), legacy row percentages, and wrapped row/column grow and shrink. The grow fixture places three 40px-basis items into a 100px main axis; the shrink fixture shrinks a 140px item to 100px before the next item wraps. A focused test pins the oracle's actual rectangles as well as both walks' parity.

Outcomes are disjoint exact/rounded/unsupported/skipped/failed; only named unsupported cases are excluded from comparison. Here “exact” means exact against Taffy's **rounded** `layout()` output, not unrounded CSS geometry; the separate strict gate below distinguishes the half-pixel case. The scoreboard's “rounded” class is restricted to the existing one-pixel x-only distributed-wrap rule; none of these fixtures uses that additional allowance. No generated Taffy/browser fixture corpus is counted. Root rectangles are excluded from the scoreboard because the harness supplies the viewport separately. Two same-build invocations for each feature set produced byte-identical case and total rows.

| Feature / walk | exact | rounded | unsupported | skipped | failed |
|---|---:|---:|---:|---:|---:|
| `box-model`, toolkit | 10 | 0 | 3 | 0 | 0 |
| `box-model,alloc`, toolkit | 11 | 0 | 2 | 0 | 0 |
| either, standalone with index | 11 | 0 | 2 | 0 | 0 |
| either, standalone without index | 11 | 0 | 2 | 0 | 0 |
| either, standalone without row scratch | 10 | 0 | 3 | 0 | 0 |

Unsupported: row spans starting in zero-based column 16 are degraded to one row; toolkit dense needs `alloc`; standalone dense without row bytes falls back to ordinary grid; and the legacy wrapped row sizes a 12.5%-width leaf from content (0px) where Taffy gives 25px. The dense fallback is checked against an ordinary grid, and the column-16 and legacy-percent cases are asserted to differ from Taffy. Both walks must agree on the unsupported legacy case. Column-wrap flex-shrink is now executed, not skipped. These are thirteen hand-authored cases, not a coverage percentage or evidence of CSS conformance.

#### LAY-04 full-construction, allocation and retained-edit samples

Run `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=0 LAY04_BENCH_JSON=/tmp/lay04-bench.json cargo test --release -p fusuma-ui --features box-model,alloc --test walks_agree lay04_retained_flex_samples -- --ignored --nocapture --test-threads=1` (set `CARGO_TARGET_DIR` to the owned target). [`lay04-bench.json`](lay04-bench.json) records the second of two consecutive `box-model,alloc` runs, not a selected fastest run, on macOS 26.7.3 / Apple M4 Pro / rustc 1.100.0 `aarch64-apple-darwin`, 2026-12-20. Schema 2 identifies the `alloc` feature, six fixture names, two width/height values, all rectangles (viewport, flow, then children), and raw samples. Both alloc runs had identical geometry and allocation counts; a separate `box-model` run had identical geometry but different toolkit setup allocation, as expected from its different tree storage. Timing samples varied.

Each engine builds a fresh tree from prepared fixture data and runs its first layout. Seven `setup_ns` and `first_layout_ns` values are the averages of 100 separately clocked setup and first-layout phases; together they cover tree construction plus first layout, **not** destruction, input preparation, or a single end-to-end wall clock. The timed loop validates every tree against the same Taffy viewport, flow and child rectangles outside the clocks. Prebuilt Taffy styles are cloned when constructing its tree, whereas toolkit and standalone construct styles from the common `Spec`; harness node-ID vectors and standalone `Flat`/dirty vectors are included. Toolkit uses `Tree<64>` and `update`, which performs theme, disabled-state and animation bookkeeping; standalone uses caller-owned flat buffers, no index entries and 128 lent row bytes. Taffy's and the two walks' APIs and storage are not identical, so these are matched geometry and measured phase boundaries, not equal amounts of work or memory. Setup/first-layout timing uses fixed engine order; it is not a controlled speed comparison.

Separately, `allocation-counter` measures the current thread for one setup, first layout and retained edit each, recording total allocation calls/bytes and its peak live calls/bytes in each scope. Setup counts **include harness allocations**, while the already-created fixture input and screen, stack storage, 128 row bytes, and later destruction are excluded; peak is scoped to the counter, not total process RSS. Timing uses the same instrumented allocator but not the counting scopes. For these six `box-model,alloc` flex fixtures, toolkit and standalone first-layout and retained-edit scopes reported zero calls; Taffy first-layout reported 6–11 and retained edit 6–11. This does not establish a general no-allocation property for other features or production adapters. In the alloc build toolkit setup included 2–3 calls / 14,352–14,384 bytes; standalone's vector-backed harness included 10–11 calls / 919–2,257 bytes; Taffy construction included 7 calls / 20,720–20,752 bytes. The no-alloc feature run still uses this `std` test harness: only the toolkit feature changes.

The retained arrays are distinct from setup/first-layout arrays: each batch alternates 200 *real* changes of the flow's width (fraction and row cases) or height (column flex cases), invoking toolkit `set_style`/`update`, standalone `mark`/`layout` with tracked dirty bits, or Taffy `set_style`/`compute_layout`. The flow and its ancestor are checked as dirty before standalone layout and the flow is checked settled afterwards. Both styles and a return edit are checked before timing; all rectangles are checked at each batch's final value. Engine order alternates by retained sample. A failure prevents writing JSON. Existing trees, prebuilt toolkit edit styles and engine-specific invalidation make retained-edit timings different in scope from fresh construction. Rows with legacy percentage divergence and unsupported grids are not timed. No timing is per-layout p95/p99 and no speed or browser conformance claim follows from these short shared-host samples. Manual mutations of the first-value reset, allocator calibration and edited standalone geometry were caught; these are targeted checks, not exhaustive mutation coverage. The updated slice passed `just layout-gate` (Node 224 bytes), `nu scripts/ci/quality_gate.nu`, `nu scripts/design.nu check`, and `walks_agree` with 40,000 cases for seeds 7, 1, 99, 1234 and 31337 in both `box-model` and `box-model,alloc`.

#### LAY-04 retained-edit fairness correction (schema 3)

The older schema 2 retained schedule alternated only `[toolkit, standalone, Taffy]` and its reverse, so standalone was always in the middle and seven samples gave unequal first/last positions. Schema 3 replaces that schedule with all six three-engine permutations, repeated twice: each engine is first, middle and last four times. `retained_engine_order` records the actual schedule (0 toolkit, 1 standalone, 2 Taffy); `retained_raw_ns` records the undivided elapsed nanoseconds for each 200-edit batch, while the three existing arrays retain integer batch averages. Setup/first-layout construction samples remain seven per engine in fixed order; they are not balanced and are not an equivalent-work speed contest. The schema 2 checked-in historical evidence is unchanged.

#### LAY-04 strict unrounded geometry gate (schema 4)

Taffy `layout()` returns rounded rectangles by default. The older claim that all six historical flex fixtures had *exact* geometry was therefore too strong: `fractional-column-half` produces unrounded widths 24.5 and 26.5 at widths 196 and 212, although its rounded output equals the integer walks. Schema 2 historical samples remain unchanged and the half-pixel case remains in the separate compatibility scoreboard, but it is excluded from the strict matched benchmark. The remaining five flex cases (including 200→216 fractional-column-wrap, 25→27 pixels) and the ordinary grid form the schema 4 `lay04-flex-exact-v2` / `lay04-grid-exact-v2` fixture sets. Existing schema 3 timing was not qualified.

The non-timed `lay04_matched_geometry_preflight` checks both values and return for all six retained fixtures: every viewport, flow and child must match **unrounded**, finite, integral, representable Taffy geometry. Two actual Taffy half-pixel layouts must be rejected independently. Construction and retained benchmark comparisons now use the same unrounded check; silent truncation and rounded-only equality are not accepted as exact. This remains narrower than a tolerance-based compatibility oracle. The GitHub and Gitea oracle workflows call `nu scripts/ci/lay04_geometry.nu <full-checkout-sha>` after the normal oracle. The driver checks a clean exact checkout, builds with locked offline Cargo into a fresh private target, selects the one test executable from Cargo's JSON, records its hash and the source/lock hashes, and requires one named test plus all 18 case/edit and two rejection receipts. A zero-test, missing or duplicate receipt fails. It removes only its private temporary target afterwards; no runtime is sampled. The driver assumes its local Rust toolchain, Cargo configuration and registry cache are trusted; its receipt is not a supply-chain attestation.

Direct Rust 1.90 builds of current Tsubo, toolkit, Sumie and exact locked cached Taffy/dependency sources passed the named preflight **1/1** each with fixed and `alloc` toolkit storage, and the real construction rejection control **1/1**. Three compiled mutants were caught: rounding away the fractional control, using rounded construction geometry, and omitting a case (the latter test still ran but the receipt validator rejected it). This was not Cargo or hosted qualification; the new workflow still needs a successful exact-SHA run. Run ignored benchmarks only on an exclusive host after stable one-minute load ≤2.0 and record power/thermal conditions, executable hash, source SHA, configuration and raw JSON. The balanced schedule does not remove thermal drift, allocator or instrumentation overhead or inherently different invalidation work. Raw batch totals are not per-operation latency samples or tail percentiles; no new speed ranking is claimed.

#### LAY-04 matched grid benchmark slice (not yet measured)

The `lay04_grid_scratch_geometry` test and ignored `lay04_retained_grid_samples` benchmark add one ordinary row-major grid: four equal tracks, 12 fixed-height leaves, no spans, 128 lent row bytes and no standalone index. Both 120px and 160px grid widths must match Taffy at every rectangle. Before timing, each retained result, including the return edit, is compared with a newly constructed tree of the same engine and with Taffy. The edit changes the grid width in an existing viewport; it is a localized **subtree style edit**, not an individual cell edit. This slice is not evidence for dense, implicit, nested or extended-template grids.

When an exclusive timing slot and sufficient disk are available, first run `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/sumie/astra-final-target cargo test --offline --locked -p fusuma-ui --features box-model,alloc --test walks_agree lay04_grid_scratch_geometry -- --exact --nocapture`. Then run `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/tmp/sumie/astra-final-target LAY04_BENCH_JSON=/tmp/lay04-grid-bench.json cargo test --release --offline --locked -p fusuma-ui --features box-model,alloc --test walks_agree lay04_retained_grid_samples -- --ignored --exact --nocapture --test-threads=1`. Verify that each command executes one named test; shared-target stale artifacts have previously produced zero-test runs. The schema 3 JSON retains seven construction batch-average samples, twelve retained-edit raw batch totals and averages per engine, the engine order and every reference rectangle. Setup and first layout are separately timed for rebuilt trees (100 operations per sample); edits alternate 200 times on retained trees with balanced engine positions. Taffy `set_style`/`compute_layout`, toolkit `set_style`/`update`, and standalone dirty marking/`layout` use different invalidation implementations; edit is not a rebuild or an equal-work comparison. Allocation scopes include the harness and timings use its instrumented allocator. The test checks geometry outside timed regions, not after every individual edit inside a batch. Record host, build, power and thermal conditions and retain the raw JSON; samples are not per-operation percentiles or a universal speed ranking. No timing or compile result is claimed here.

#### LAY-04 fixture gaps and browser accounting

The thirteen scoreboard cases are handwritten **Taffy** comparisons, not browser tests. No browser-generated fixture corpus was found in the worktree or installed Taffy crate; no browser fixture was imported, executed, passed, failed or classified. Its total and unsupported count are therefore **unknown**, not zero, and no browser percentage is reported. The future browser runner must preserve a manifest and count exact, policy-rounded, unsupported, skipped and failed separately; unsupported and skipped never increment passing counts. It must identify unsupported reasons per case rather than silently excluding failures.

Known gaps: the 17-column row-span crossing, legacy content-sized wrapped-row percentage, no-alloc toolkit dense packing and standalone dense packing without row scratch remain unsupported in the named scoreboard. No browser cases yet cover those divergences, intrinsic/minmax and auto tracks, auto-height/reverse column wrapping, ratio-dependent cross sizing, visual order/baselines, sticky/clipping/scroll extents, or text/intrinsic measurements. The construction/allocation benchmark covers only six exact flex fixtures: no grid, index/scratch fallback, intrinsic text, browser-derived input, embedded allocator/stack high-water mark, broad sizes, or full application construction. `bench.json` for the whole suite and a browser runner/manifest remain open.

A separate reproducible standalone root-dirty harness is `cargo test --release -p tsubo --test walk lay04_standalone_fixture_samples -- --ignored --nocapture`. It checks geometry before/after each timing batch, prints all seven samples of 100 layouts, and reports lent row bytes and index entries. It excludes construction, Taffy and toolkit timing; it does not measure isolated from-scratch layout, allocations, per-layout p95 or p99. One shared-host run, macOS 26.7.3 / Apple M4 Pro / rustc 1.100.0 aarch64, nanoseconds per layout (batch averages):

| Case | Seven samples (ns) |
|---|---|
| grid 15 / 16 | `1175,1337,1148,1145,1145,1145,1145` / `1267,1259,1262,1262,1262,1264,1260` |
| grid 17 ordinary / crossing | `1282,1271,1270,1273,1271,1272,1268` / `1275,1275,1273,1274,1273,1271,1271` |
| dense indexed / no index | `590,587,589,590,589,585,588` / `415,408,413,407,410,412,410` |
| dense no row bytes / column | `343,340,344,339,340,340,344` / `284,282,285,283,282,281,281` |

These are raw, single-session baselines, not a speed ranking or comparison: fixtures and fallback semantics differ. As a separate 20-pair release-build check of this test-only change, legacy wrapped-row batch averages had median/p95 24.30/25.40 → 24.45/25.30 µs, dashboard 44.90/45.50 → 44.95/45.60 µs, and the same-binary transposed row/column fixture 20.345/21.041 vs 39.208/39.865 µs. Paired ratio median/p95 were 1.004/1.029, 1.000/1.009, and 1.921/1.966 respectively. These noisy shared-host batch measurements are not per-layout p95 and support no speed claim. The layout gate, workspace quality/design gates and all five 40,000-case seeds in both feature sets passed; manually removing the rounding-policy guard made the focused classifier regression fail. All scratch is caller-provided and bounded (at most 128 row bytes and 7 index entries here); the benchmark harness itself uses `Vec`. The versioned flex-only JSON above is not the planned whole-suite `bench.json`; wider matched construction and allocation workloads and external browser fixtures remain open.

### T1. Taffy's fixtures as a score

Taffy has layout fixtures generated from a browser (in its repository under `test_fixtures`; path to confirm in a
clone). A runner in `crates/tsubo/tests/taffy_fixtures.rs` reads them, builds the tree with `Style::css()`, compares
within 1 px, and prints: passed, failed, skipped by reason (block layout, a feature not built). The list of skips is a
file in the repository; the score goes into `bench.json`.

Gate: the runner works and the first score is written down, whatever it is. This number, not our own tests, is the
coverage claim.

### T2. Style in two parts

`Style` split, `Nodes::tracks` and `placement`, flags; `fusuma-ui`'s `Node` follows. Gate: `a_node_does_not_grow`
lowered to the new size; benchmarks of T0 not slower.

### T3. One algorithm (in small slices)

First, a list: every place where `layout.rs` and `tsubo::tree` each compute a size or a position by their own code
(use CodeGraph on both; write the list into this file). Then one container kind at a time, smallest first: the maths
moves into a pure function in `tsubo`, both walks call it, the twin code is deleted, one commit. Expected order:
alignment and justify of a line, main-axis fill and shrink, percent and min/max clamps, a grid's track sizes, cell
placement, the root.

A `KNOWN` case in `walks_agree.rs` goes when the code it guarded is shared; one that remains comes from the order of
visiting: decide which walk is right by CSS, fix the other.

Gate after each slice: `walks_agree` on the five seeds in both feature sets; the gallery's `check-layout`; T0 numbers
for both walks not slower beyond noise. Gate of the phase: the list is empty or each line left has a reason, and
`layout.rs` holds no arithmetic on sizes that `tsubo` also holds.

T4 does not wait for the end of T3: a feature may start once the container it touches is shared.

### T4. Coverage

Each feature is written once, as container maths in `tsubo`; a feature that needs code in `layout.rs` beyond a call is
a sign T3 missed a slice: do that slice first. In the order that raises the T1 score most; measure after each: `minmax` and the intrinsic tracks; `auto-fill`,
`auto-fit`; placement by line and named areas through `Placement` (`areas.rs` exists: join it); wrapping column;
`order`; insets on four sides; percent of a content-sized box as CSS; direction.

Gate: the T1 score for flexbox and grid fixtures is at least 95 %, every skip named. If 95 % is out of reach for a
stated reason (a feature we choose not to have), the reason is the result.

### T5. Oracles and measuring once

Oracles for baselines, pins, `max_lines`, overflow; the 1 px rule; `content_at` used by the toolkit so a paragraph is
measured once; soft wrapping settles in one round where the width is known.

### T6. For others

A README written for someone who has never seen Fusuma; `examples/` with a tree in a `Vec` and one in a `static` array
on `thumbv6m`; docs for every public item; `cargo semver-checks`; published with the workspace release.


## Tests that must exist

- incremental equals from scratch after any change (the existing fuzz target, with tracks and placement added)
- no allocation, no recursion (a test that runs `layout` with a counting allocator and a small stack)
- the fixture score does not go down (CI compares with `bench.json`)
- the same input gives the same output on x86-64, aarch64, wasm32 and a 32-bit target (integers make this true; one
  test in CI proves it)
- `size_of::<Style>()` and `size_of::<Node>()` budgets
