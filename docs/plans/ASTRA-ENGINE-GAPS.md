# Astra: layout and renderer gaps after 0.4.0

This is a work plan, not an acceptance report. Astra's two independent analyses targeted
published `b84b9cf2686fcb0e0c762a10c4be5ef4b611dcc9`, not this candidate. This document
attributes its measurements to Astra; the authoring pass inspected source and existing
harnesses but did not rerun Chromium, Taffy, Vello, physical GPU workloads or timings.
Keep the [retained-ink findings](REPORT-TASKS.md#astra-follow-up), physical evidence,
release and mobile qualifications separately tracked. Astra reanalyzes the source directly;
this plan does not require an evidence handoff.

## Fusuma 0.5.0 priorities

- **Tsubo: close CSS semantics gaps first.** Tsubo was faster than Taffy on the measured
  flex workloads; that is not a claim about all layouts. Prioritize intrinsic grid sizing,
  extended tracks, and independent row templates, followed by wrapping, logical edges,
  and the remaining CSS milestones below. Keep the integer-first, dependency-free,
  `no_std`/no-alloc core and existing compact storage budgets. Require agreement across
  both walks and storage modes, plus independent browser and Taffy checks where applicable.
- **Sumie: improve measured workloads, not the renderer wholesale.** The measured UI
  workloads show Sumie is competitive with Vello and often faster, not universally faster.
  Expand workload coverage, equalize GPU output and presentation boundaries, measure
  completed-frame p50/p95/p99, and track retained repaint damage alongside pixel correctness.
  Profile and fix demonstrated losses and GPU fallbacks before considering broader changes.

## Closure pass after `2cedf343`

- **CSS-01/02 and part of CSS-03:** generalized compact intrinsic grid sizing.
  [Per-ID triage](ASTRA-CSS-TRIAGE.md) separates this slice from extended tracks,
  logical axes and other open semantics. [Q18](Q18-BROWSER-GRID.md) adds five
  named-track fixtures; toolkit and Taffy agreement is not itself browser evidence.
- **PERF-01:** the oracle preserves icon-font selection and editing geometry when
  explicit typography is supplied; tests hold em, tracking and editing across five text faces.
- **PERF-02/05:** `engine_trace` emits ordered `ENG03_RAW` samples, `ENG03_IDENTITY`,
  `ENG03_STATS` and checksum/geometry results. Sumie splits record, submit, copy and
  completion; Vello's integrated copy is marked as such. No surface presentation or
  quiet-host comparison is established by these receipts.
- **PERF-03/04:** [Cyberdeck List attribution](PERF-03-CYBERDECK-LIST-CPU.md) isolates
  hatch work without qualifying a speedup; [dynamic vector controls](DYNAMIC-VECTOR-BENCH.md)
  exercise parity-budget boundaries. Matched timing remains open.
- **PERF-06:** retained ink correctness exercised; qualified stage and damage measurements remain open.
- **PERF-07:** Sumie classifies opaque clip masks once and can omit them when deep stacks
  exceed hardware mask slots. Truly narrowing stacks still fall back. GPU profile counters
  distinguish depth declines from staged pixels; exact GPU-path and bounded fallback pixel
  checks cover order and clip restoration.
- **Sweep oracle:** arbitrary starts now use an actual rotated sweep in the Vello reference,
  checked against independent angular samples; CPU evidence does not qualify GPU timing.

## Reported baseline and limits

- Astra's typography recheck reports 105 targeted passes, 3 ignored and 0 failures; 25
  isolated labels across 100–200% scaling lost no glyph pixels, versus 104 previously.
  A different tree with an unrelated scroll sibling lost 42 title pixels; unrelated
  accented labels reportedly expanded a counter update's damage from 437 to 521,566
  pixels at 96 labels. Area is not elapsed time. Q21/Q22 changes and their tests need
  exact-head qualification; overlays and hosted surfaces need separate bounds/lifecycle
  evidence. Incremental-versus-fresh pixels, clip/AA and failure retry stay mandatory.
- The second report says Chrome 154 at DPR 2, four Rust configurations and 14 intrinsic
  grid fixtures produced exact toolkit/generic and fixed/alloc agreement, but four cases
  differed from Chrome by more than one CSS pixel. It reports Taffy 0.15.1 matching the
  four container widths: partial fractional span 95.33/95/22, full equal span
  100/100/20, full weighted span with gaps 104/104/28, asymmetric logical margins
  81/81/26 (Chrome/Taffy/Tsubo pixels). These are difficult selected fixtures, not a
  percentage of CSS compatibility. Do not equate agreement of the two Tsubo walks with
  an independent semantic oracle.
- Astra's 126-case gallery timings and the experimental oracle correction are summarized
  in [ENGINE-COMPARISON.md](ENGINE-COMPARISON.md#astras-corrected-adapter-comparison-at-040).
  A queued batch is not synchronized frame latency or a presentation result. The report's
  dense 6,400-child indexed versus fallback comparison is **within Tsubo**, not against
  Taffy. Source inspection confirms the checked-in Vello oracle at this baseline calls
  legacy `style.size` for vector measurement/layout and editor geometry; fix and test it
  before treating styled gallery comparisons as valid.

## Layout: staged CSS parity without changing compact-core defaults

1. **CSS-01–03 · P0 · intrinsic spans and competing items.** First reproduce the four
   exact inputs with real Chrome output and an independent Taffy fixture; retain failure
   controls. Fix the shared Tsubo sizing rule, not one walk only. Carry wide integer
   ratios through span constraints with checked/saturating arithmetic; validate the
   algorithm against the oracles rather than assuming a ratio formula solves all cases.
   Cover asymmetric physical/logical margins, gaps, fixed/auto/fill and weighted spans,
   partial and full spans, multiple competing items, indefinite/definite sizing, zero
   room and overflow. Require exact agreement of both walks and fixed/alloc configurations,
   plus independent Chromium geometry within the existing one-CSS-pixel tolerance. Keep
   actual Chrome provenance and explicit failures for absent browser execution. No new
   filters to hide failures, and do not silently substitute synthetic browser data.
2. **CSS-04–06 · P1 · tracks.** Design extended min/max, caller-owned arbitrary track
   lists and independent row templates as an optional representation, not a larger
   compact `Track` or `Node` imposed everywhere. Demonstrate `minmax(240px, 1fr)`,
   >8 explicit columns, >16-column row-span behavior and row-track cases with independent
   oracles; define finite scratch, lifetime, overflow and no-scratch fallback behavior.
   Present compact fixed/fixed `Track::minmax` limits honestly until these ship.
3. **CSS-07–09 · P1 · flow and direction.** Add intrinsic column wrapping, wrap reverse
   and logical-edge/RTL behavior in separately testable slices. Compare mixed directions,
   baseline and minimum-size interactions against Chrome; keep the existing fixed-height
   column behavior compatible and exercise incremental reflow and accessibility order.
4. **CSS-10–15 · P2/P3 · breadth.** Plan content-box, auto-fit/fill, implicit tracks,
   column-dense placement, an expanded nested flex/grid differential corpus, optional
   block layout and named lines. Treat CSS cascade/parser, complex text/line breaking,
   floats, vertical writing, stacking contexts and subgrid as explicit future scope, not
   as delivered merely because an API accepts similar words.

Every layout change retains the zero-production-dependency, `no_std`, fixed-storage and
allocation-free paths; node footprint remains 184/224 bytes. Run the existing layout gate,
feature matrices and fixed/alloc seeded walk comparison, browser and Taffy regression
corpus, debug overflow and embedded targets on a sufficiently provisioned host. Recheck
performance and memory separately with and without optional scratch. Chrome/Taffy behavior
and source-level API breadth are independent of timing.

The definite-axis primitive also supports all-or-nothing batch preflight and
sizing of independently definite axis requests. This validates every supplied
track list and the total output, scratch and extent capacities before changing
buffers. `tsubo::tree::layout_extended` is the first tree consumer: an opt-in
fixed-size root grid with borrowed column and row templates, column and row
spans, and nested compact subtrees. `tsubo::tree::layout_extended_many` takes
the same templates for any number of named grids in one subtree, so a twelve-column
grid can sit below the root: each entry names a node and its borrowed tracks, the
sum of every entry's columns and rows has to fit the caller's output and scratch,
and duplicate or missing entries are rejected before any geometry changes. It
recomputes its subtree and rejects non-start `align-content`, dense placement and
templates on nodes outside the subtree. `layout_extended_many_indexed` is an opt-in
alternative for `Ord` node IDs: it rebuilds a validated sorted index in one
caller-owned slot per template and uses it in placement without enlarging nodes.
It preserves failure-atomic tree geometry; the index is scratch even on errors.
`ExtendedTracks::requirements` and `extended_requirements` compute the required
output, scratch and indexed-template slot counts without allocation or mutation.
They count capacity only; they do not validate templates, tracks, spans or tree
structure, and successful sizing does not mean layout will succeed.
Extended tree entry points accept single-row children in columns beyond 15;
the multi-template entry points also accept templates wider than 16 columns.
Their compact cursor tracks multi-row occupancy only within the first 16, so
all three reject a multi-row span crossing that boundary before tree writes,
rather than silently reducing it to one row. The root entry point retains its
implicit-row behavior; the multi-template variants require explicit rows. An
invalid-span error can modify track workspace. `WideRowOccupancy` provides a
caller-owned, bounded occupancy primitive for source-order walks across up to
255 columns, using the same first-fit search as the compact cursor. It is not
yet wired into extended-tree layout: it does not track child identities, ended
children, or row heights, so it does not lift the tree preflight restriction.
An independent opt-in `layout_extended_wide` accepts a single fixed-size,
source-order root with all children ending within explicit rows. It lends a
per-column state slice and ended-child slice for both the active cursor and
look-ahead. Prediction and slot placement share the same state, including row
floors and child IDs. The existing 20-column regression now produces a
20-pixel spanning child and puts its follower at x=170; a legacy API control
still rejects it without tree writes. Repeated calls with a span removed and
restored reuse the same storage. A one-short slice is rejected before track
sizing or any tree write; invalid spans are rejected before tree writes.
Standalone tests compare compact and wide cursors, including implicit row
floors, and exercise 255 simultaneous endings. Occupancy, floor and snapshot
mutants were caught. These are targeted local controls, not browser, toolkit,
full workspace, or hosted proof qualification. The compact cursor type has
not grown, but the effect on compact runtime and stack usage has not been
measured. Nested borrowed templates, wider spans in the existing multi-template
APIs, and the exposed toolkit extended-grid walk remain open.
A standalone optimized probe on the M4 Pro (100 samples, late templates) measured
legacy/indexed median preflight prefix 861/67 µs and whole layout 1,389/357 µs at
10,000 nodes/128 templates, with output and rectangle parity. At 100 nodes/one
template the median whole-layout times were both 5.0 µs and indexed preflight
was slower (0.29 vs 0.17 µs); it is not a universal improvement. The prefix
stops at a short scratch error and is not isolated sizing or full validation.
The toolkit walk in `fusuma-ui` now places compact flows and grids through the
same `GridView` cursor interface as the generic walk. A private placement test
also lends twelve resolved column widths and independent row heights, and a
nested two-row fixture compares rectangles with `layout_extended_many`, including
a percentage-height row span. Short borrowed column storage is rejected before
that private placement begins. The toolkit's ordinary row-flow measurement also
uses `GridView::size_in` through a private helper. Its twelve-column fixture
checks borrowed widths and explicit row heights without writing geometry, while
the compact view retains the existing `Wrap::size` result. This is a measurement
and placement seam, **not** an exposed extended toolkit layout API: whole-tree
template preflight, integrating borrowed tracks into the measurement/settle walk,
incremental invalidation and descendants whose definite size depends on layout
remain open, so CSS-06 is not complete. On the local host, the existing
`walks_agree` suite passed with seed 7 and 40,000 cases in each of `box-model`
and `box-model,alloc` (32 passed and one ignored in each run). Hosted tree,
browser and broader performance gates remain required.

### CSS-07 slice: percentage height in a fixed-height wrapped column

A wrapped column with a definite fixed block size now resolves children's
percentage heights against its **inner** height before measurement, line
breaking, flex settlement and placement. A finite maximum on an intrinsic
height is not definite: that path retains intrinsic child sizing. The shared
`ColumnCells` adapter supplies the resolved height in both walks; the existing
row-flow percentage compatibility rule is unchanged.

The 100 × 100, two-child 50% case matches Taffy and the independently captured
Chrome 158 geometry (20 × 50 at y=0 and y=50). The paired generic/toolkit test
also checks retained and fresh results during fixed-height resizes. Additional
Tsubo fixtures cover padding, margins, a min bound, line wrapping, shrink, fill
basis and the intrinsic finite-maximum control. Local results are scoped to
these fixtures and seed-7 walk comparisons; the patch itself still requires
exact-SHA hosted browser/oracle and complete quality qualification. Additional
sources of definiteness beyond fixed and percentage ancestor chains remain open.

**Fractional fit slice:** definite, start-justified column flows preserve
percentage-height fractions through line fitting and round cumulative edges.
Lines with a growing or shrinking child fall back to the existing integral flex
solver, as do non-start justifications; their fractional behavior remains open.
A non-fitting flex child does not change the previous line, and a zero-basis,
zero-padding fill at the end of a fully occupied line remains zero-sized there,
including at `u32::MAX`. A mode-checked last-slot cursor bit carries this fact
without treating a saturated coordinate as a sentinel or interpreting a grid
column number as a flow flag; generic and toolkit walks have saturation
regressions, and all 16 ordinary grid slots have a flag regression.
The cursor reuses flow-only bits and does not grow its fixed storage. An odd
101px parent with two 50% children now places both in one column, and a third
still wraps. Retained 101→100→101, reverse direction, padding/bounds and a
real gap have regressions. Independent local replays of the supplied 100-case
Chrome 154 capture found 12 cases outside 1px on baseline in both alloc and
fixed builds; this candidate had none. The assigned local build slot passed
four UI library configurations, strict scoped Clippy and paired-walk seeded
controls. Exact-SHA hosted browser/oracle and CI qualification remain required.
A review caught and corrected a later-child fallback that moved already-fitted
children; a no-percent fixed-column control observes 20 `flow_child` calls in
both modes, not a timing result. The separately developed ancestor-derived and
zero-height intrinsic fixes are described below; their combination needs
exact-SHA qualification. A standalone combined regression covers a 202px fixed
ancestor, 50% flow and 50% children, producing a 101px flow with 51px/50px
children. This is not a claim for general flexible lines, non-start
justifications, or unrestricted CSS.

An opt-in observation fixture isolates a 100 px fixed wrapped column, a 50%
wrapped column inside a fixed 200 px ancestor, an intrinsic-height control, and
an intrinsic column with only a 100 px maximum. Each has two 50%-height
children. Dispatch `chromium-grid.yml` with `expected_sha` set to the candidate
SHA and `ancestor_column=true`; inspect the `chromium-ancestor-column-*`
artifact. The capture driver validates framing but does not itself replay
Fusuma. Hosted Chrome 158 run `52350366102` at `2057ad20` gave 100×100 flow
boxes with children `(0,0,20,50)` and `(0,50,20,50)` in both fixed and
ancestor-percentage cases. Intrinsic and max-only flows were 100×0, with both
children `(0,0,20,0)`.

Four `browser_column_*` tests compare those exact rectangles with both toolkit
and generic walks. On baseline `84ae8597` both `box-model` and
`box-model,alloc` ran all four tests: fixed and max-only passed; ancestor-derived
percentage and intrinsic failed identically in both walks. The percentage case
resolved the flow to 100 px but gave children `(0,0,20,0)` and `(20,0,20,0)`.
The intrinsic case gave the correct zero heights but placed the second child at
`x=20`, rather than Chrome's `x=0`. A subsequent candidate routes unbounded
column flows vertically and uses a definite fixed/percentage ancestor chain
to establish the placement basis. All four regressions pass locally in both
feature configurations. A padded multi-level percentage chain and a retained
200→100→200 ancestor resize also pass against fresh toolkit and generic walks.
Independent review found two regressions in that first candidate: generic root
percent/fill and explicit subtree layouts ignored supplied bounds, and a
fixed-to-intrinsic definiteness change with unchanged rectangles could leave
clean descendants stale. A subsequent candidate threads the actual layout
root through placement and invalidates affected percentage chains. The six
review cases, including switching between whole-tree and subtree layouts,
pass standalone; toolkit and generic retained transitions in both directions
match fresh layouts. A percentage- or fill-height subtree layout leaves its
placement path dirty for a subsequent whole-tree walk to restore its original
basis. Review subsequently found the subtree's own rectangle could remain at
its temporary size; the latest candidate also marks its immediate parent for
placement. A later fixed-height subtree move exposed the same geometry issue;
the follow-up also marks the path when any subtree root rectangle changes.
An existing dirty-byte bit summarizes percentage-height column flows to avoid a
whole clean percentage chain being revisited. The summary is refreshed along
changed paths so removing the last flow does not leave it permanently marked.
Instrumented 128-node chains with no flows, including after the last flow was
removed, used 10 style reads versus 640 before the respective fixes (operation
counts, not timing results). Reparenting, sibling flows, and unchanged bounds
have dedicated tests. These are local results; exact-SHA hosted qualification
remains open. Other sources of definiteness, including non-root
flex allocation and stretch, are not inferred.

### API milestones and acceptance fixtures

| Slice | Public behavior | Required regression examples |
| --- | --- | --- |
| CSS-04–05 | Borrowed track descriptions and caller-owned output or scratch; a definite axis can express fixed, fractional, and fixed-min/fraction-max tracks without enlarging compact `Track`. | `minmax(240px, 1fr)` below its minimum, above its minimum, and among competing flexible tracks; a 1202 px dashboard with twelve 91 px tracks and eleven 10 px gaps; short workspace leaves outputs untouched. |
| CSS-06 | Independent column and row templates consumed by both walks; axis sizing alone does not close this item. | Three explicit rows of 40/180/64 px inside a 300 px axis; spanning items and explicit row gaps with spare space; more than sixteen columns without silent span truncation. |
| CSS-07–08 | Column wrapping under resolved constraints and opt-in reverse cross-start. Preserve child traversal order and existing default wrapping. | Auto height with an effective block constraint, asymmetric lines and gaps, row/column and main-axis reverse combinations, resize and retained reflow. |
| CSS-09–10 | Logical edges map through direction; opt-in content-box affects specified sizes, keeping border-box as the default. | Asymmetric RTL/LTR margins and padding, percent sizes, independent min/max, auto margins, and asymmetric borders. |
| CSS-11–12 | Distinct auto-fit/auto-fill semantics, implicit templates and column-dense placement. | 1000 px with 12 px gaps: three occupied auto-fit tracks at about 325⅓ px versus four 241 px auto-fill tracks; holes filled without reordering source traversal. |
| CSS-13–15 | Extend browser fixtures alongside each feature; separate opt-in block layout and named line lookup. | Nested flex/grid with fractional gaps, logical edges and both storage modes; duplicate or unresolved names have documented behavior, not silently incorrect placement. |

**Current browser checkpoint:** [14-case pass](https://github.com/FusumaLabs/fusuma/actions/runs/51147949441). The [18-case extension](https://github.com/FusumaLabs/fusuma/actions/runs/51206428895) found one unresolved placement discrepancy: an explicitly sized 30 px child in a 20 px fixed track is clamped by both walks, while Chrome preserves its width. Track widths agree in that case. Keep the fixture and 1 CSS px tolerance; qualify the placement fix independently of track sizing.

**Verification layers:** bounded Kani proofs of production arithmetic (conservation, overflow, and valid placement ranges), unit regressions for concrete counterexamples, browser/Taffy differential tests for observable semantics, and measured budget/resize checks for performance. A proof about three tracks does not establish a twelve-column API, and a passing differential corpus does not prove all integer inputs are safe.

## Renderer: correctness first, then workload-level improvements

1. **PERF-01 · P0 · oracle typography.** Forward effective em size and fractional tracking
   consistently for measurement, drawing, caret, hit testing and selection. Verify fallback
   and zero-spacing behavior, explicit size versus line height, fractional tracking,
   weight/face, alignment, selection and hit round trips with nonvacuous tests; a font or
   style silently ignored is failure. Re-run existing CPU/GPU gallery image gates without
   loosening tolerances. The Vello adapter remains a development-only reference, never a
   production dependency; shared font/shaping work limits its independence.
2. **PERF-02/05 · P0/P1 · matched completed work and tails.** In each engine compare the
   same scene, target format, device/queue, warmup and final presentation copy. Capture
   all raw frames, output checksums and pixel/geometry comparisons; report submit,
   completed render, copy and any actual presentation boundaries separately. Use serial
   independent processes and balanced AB/BA ordering; record binary and source identity,
   adapter/backend/driver, compiler flags, machine load, power and thermal conditions.
   Report per-case p50/p95/p99 and sample counts (with enough frames for meaningful tails),
   plus aggregate and individual losses. `engine_trace` currently reports per-process
   median/p95 and geometry/checksum summaries, not raw samples or p99: extend or pair it
   with a raw-sample harness before making tail claims. A completed offscreen copy does not
   prove screen presentation. Keep the existing uneven-copy gallery results separately.
3. **PERF-03 · P1 · Cyberdeck List CPU losses.** Reproduce both themes and pattern-on/off
   with `engine_trace::profile_gallery`, e.g. `ENG03_MODE=cpu`, `ENG03_ENGINE=sumie|vello`,
   `ENG03_CASE=1/List/true/false` (dark, patterns on) and `1/List/false/false` (light),
   plus `/true` pattern-off controls; select `ENG03_FRAMES` on an isolated worker. The
   existing harness forces lazy Vello CPU completion via `pixel(0,0)`. Compare matching
   geometry and images before timing. Prior source-documented profile identifies `coverage_in`,
   `fill_solid` and `Cells::line` as sampling leads and hatch/dots as a strong control,
   not a proved cause. Use matched symbolized sampling, then one narrow change at a time;
   don't remove effects, relax pixels, or infer speed saved from sample counts.
4. **PERF-04 · P1 · dynamic vector.** Run the existing
   [`dynamic_vector_cohort.nu` protocol](DYNAMIC-VECTOR-BENCH.md) on an authorized exclusive
   worker: parity, actual completed copies, stable/cyclic/stream workloads, AB/BA processes,
   raw samples, adapter metadata, binary identity and negative control. Run `gpu-profile`
   counters separately: their instrumentation changes timing. Fixtures and validator passing
   do not establish measured speed or physical-device performance.
5. **PERF-06 · P1 · retained text.** Use the exact Q21/Q22 candidate and prior baseline on
   matching inputs and outputs, with the [Q24 probe](../../scripts/bench/retained_ink.md)
   across 1/8/32/96 titles. Keep `set_text`, update and paint times separate; paint includes
   ink preparation, not just drawing. Preserve raw rectangles and compute covered union
   separately from their area sum and the frame's presentation bounding box. Include a
   geometry-changing workload before generalizing. Count ink queries and collision checks
   in a separately instrumented run; no renderer-context identity exists to justify a
   cross-frame measurement cache merely from node identity or equal bounds.
6. **PERF-07 · P2 · GPU fallbacks and complex clips.** Source `GpuTrace` exposes opt-in
   cumulative shader/path CPU fallback counts, path/glyph atlas hits and misses, clip
   uploads, padded staged bytes, runs and submissions; callbacks include non-fallback work.
   Read counters only after explicit flush and separately from performance arms. Compare
   stable/reopened/changing/nested clips and asymmetric shadows with exact pixels, transform,
   blend, mask and device-loss controls; distinguish staged bytes from true modified pixels
   and counter deltas from GPU time. Query CPU path and shadow work separately before
   replacing anything with GPU execution. General vector scenes and multilingual cache
   pressure need their own matched cases; no feature-wide victory follows from UI gallery.

### Independent audit findings

QUALITY-02 is fixed: labels keep their overhang when a dialog is closed, a toast is still
in its hidden phase, or host mode is on with no surface, since `prepare_label_ink` now asks
what the paint pass really draws instead of counting registered layers.

PERF-02 is unblocked but unmeasured: the matched harness copied into a fixed RGBA target
while Sumie's external target is BGRA, so the copy was refused. Each copy target now keeps
its own engine's format and both readbacks normalize to RGBA. No matched present total exists until an exclusive GPU run.

LAY-07 remains open. Two of 160 generated two-child cases in the external corpus kept their
children right but clamped the grid box to the parent (257 and 203 px against 200) where
Chromium overflowed it; Taffy over-widened on 81 of the same 160. That corpus is not in the
repository, so the two inputs cannot be replayed from our manifest: keep the finding open
and re-derive the fixtures from an external capture before changing intrinsic minimum
handling.

PERF-08 remains open. With patterns on, Cyberdeck List costs Sumie 284 µs more than
without them and Vello 95 µs, so Sumie loses at both p50 and p99; without patterns Sumie
is faster. Profile hatch and dot emission as their own workload before changing either
engine's raster path.

### Promotion gates for each claimed workload

Keep a named loss open until **the actual workload** passes image/geometry and functional
oracles, shows an improvement against both its own prior version and the same-version Vello
reference in balanced independent runs, and has no unacceptable p95/p99, memory, startup,
feature-coverage or other-platform regression. Publish negative and neutral results; retain
the fixed/no-alloc, embedded RGB565 and CPU fallback paths. A loss-free selected corpus is
not a proof of superiority on all possible scenes, GPUs or objectives. Keep Vello/Taffy as
independent development oracles rather than replacing Sumie/Tsubo or their production paths.
