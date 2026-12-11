# tsubo: better than Taffy (plan, 2026-12-11)

Read [README.md](README.md) first.

## What "better" has to mean

Taffy is the measure because it is what Rust toolkits use. "Better" is a claim with four parts; each needs a number
anyone can reproduce:

| Part | Today | Aim |
|---|---|---|
| **Speed** | 2.5x from scratch, 10x to 15x on a small change, 0 allocations against 1 551 (ROADMAP: one run, typed by hand) | the same, from a script, in `bench.json` |
| **Coverage** | flexbox and a simple grid; a subset of CSS | Taffy's own fixtures pass at a stated percentage, with every skipped one named |
| **One engine** | `tsubo::tree` and `fusuma-ui/src/layout.rs` both lay out; four known differences | the toolkit lays out with `tsubo::tree` |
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

`Style` is one value of 31 fields returned by value from `Nodes::style`, with `tracks: [Track; 8]` in it.

`fusuma-ui` uses `tsubo`'s types and pieces (`wrap::{Cell, Cells, Cursor}`, `pin::rect`, `flex::by_ratio`,
`tree::align_of`) but walks by itself in `layout.rs` (4 239 lines).

## Gaps

**Against CSS and Taffy:**

- grid: at most 8 columns; no `minmax`, no `auto-fill` or `auto-fit`, no placement by line, no named lines; rows are
  one `Track` for all plus `first_row`
- flex: no wrapping column, no `order`; `shrink` is 0 by default where CSS has 1
- position: four corner pins and `at`; no insets on four sides
- a percent of a box sized by its content differs between the two walks (CSS: it counts as `auto`)
- no direction (right to left)
- no block layout (Taffy has it; a UI toolkit does not need it: stated, not built)

**Inside:**

- two walks (ROADMAP, "Layout: what is still open"): differences in wrapping rows nested or pinned, percent of a
  content-sized box, the root
- the oracle allows up to 2 px; baselines, pins, `max_lines` and overflow have no oracle
- a soft-wrapped row is measured again (`Dirty::SOFT`, settling capped at two rounds)
- a paragraph is measured twice; the toolkit does not use `content_at`
- `Node` in `fusuma-ui` is 224 bytes against an aim of 128 (`a_node_does_not_grow`)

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

For `sumi` and for damage, `layout` also reports, at no extra walk:

- a box's **content extent** (what a scroll container scrolls over), already there;
- which boxes **moved** and which were **sized** (`Dirty` after layout), so the tree maps them to damage and, later, to
  chunk generations: a box that only moved keeps its chunk and gets a new offset;
- nothing about ink: shadows and transforms are not layout ([ELEVATION.md](ELEVATION.md), [MOTION.md](MOTION.md)).

## Phases

Each ends with `just layout-gate`, the oracles and a ROADMAP line.

### T0. Numbers anyone can make (3 days)

`benches/layout-compare` with its own `[workspace]` (the roadmap's open item): tsubo against Taffy on the same trees
(from scratch, one cell that fits, one that grows, deep, wrapped), allocations counted, written to `bench.json` by
`scripts/bench.nu`; the README table generated from it.

Gate: the script reproduces the roadmap's table within noise, or the roadmap is corrected to what it prints.

### T1. Taffy's fixtures as a score (1 week)

Taffy has layout fixtures generated from a browser (in its repository under `test_fixtures`; path to confirm in a
clone). A runner in `crates/tsubo/tests/taffy_fixtures.rs` reads them, builds the tree with `Style::css()`, compares
within 1 px, and prints: passed, failed, skipped by reason (block layout, a feature not built). The list of skips is a
file in the repository; the score goes into `bench.json`.

Gate: the runner works and the first score is written down, whatever it is. This number, not our own tests, is the
coverage claim.

### T2. Style in two parts (1 week)

`Style` split, `Nodes::tracks` and `placement`, flags; `fusuma-ui`'s `Node` follows. Gate: `a_node_does_not_grow`
lowered to the new size; benchmarks of T0 not slower.

### T3. One walk (2 to 3 weeks, the risky one)

`fusuma-ui` implements `Nodes` for `Tree` and calls `tsubo::tree::layout`; what `layout.rs` does beyond boxes (text,
scroll extents, sticky, snap, anchors to nodes) becomes hooks of `Nodes` or stays as passes after layout. The `KNOWN`
cases in `walks_agree.rs` are decided one by one: which walk is right by CSS, then both agree, then the test and one
walk go.

Gate: every gallery page in every design is the same picture as before at the 14 widths, or a difference is listed
with its reason; `check-layout` in the gallery passes; T0 numbers for `fusuma-ui` not slower by more than 5 %.
If a case cannot be made to agree in two days of work: keep that case in `layout.rs`, write why in ROADMAP, go on.

### T4. Coverage (2 to 3 weeks)

In the order that raises the T1 score most; measure after each: `minmax` and the intrinsic tracks; `auto-fill`,
`auto-fit`; placement by line and named areas through `Placement` (`areas.rs` exists: join it); wrapping column;
`order`; insets on four sides; percent of a content-sized box as CSS; direction.

Gate: the T1 score for flexbox and grid fixtures is at least 95 %, every skip named. If 95 % is out of reach for a
stated reason (a feature we choose not to have), the reason is the result.

### T5. Oracles and measuring once (1 week)

Oracles for baselines, pins, `max_lines`, overflow; the 1 px rule; `content_at` used by the toolkit so a paragraph is
measured once; soft wrapping settles in one round where the width is known.

### T6. For others (3 days)

A README written for someone who has never seen Fusuma; `examples/` with a tree in a `Vec` and one in a `static` array
on `thumbv6m`; docs for every public item; `cargo semver-checks`; published with the workspace release.

About 8 to 10 weeks. T0 and T1 first: they turn the claim into a number.

## Tests that must exist

- incremental equals from scratch after any change (the existing fuzz target, with tracks and placement added)
- no allocation, no recursion (a test that runs `layout` with a counting allocator and a small stack)
- the fixture score does not go down (CI compares with `bench.json`)
- the same input gives the same output on x86-64, aarch64, wasm32 and a 32-bit target (integers make this true; one
  test in CI proves it)
- `size_of::<Style>()` and `size_of::<Node>()` budgets
