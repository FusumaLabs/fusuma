# tsubo

Dense placement uses bounded first-fit hints for repeated and containing footprints. Use the same growing occupancy throughout a packing pass. Unrelated shapes can still require rescans.

Integer, `no_std`, allocation-free box layout for user interfaces. It is the layout engine of
[Fusuma](https://github.com/FusumaLabs/fusuma) and can be used on its own, the way Taffy is.

```toml
tsubo = "0.3"
```

There are no cargo features; the library needs no dependencies.

## The name

*Tsubo* has two meanings in Japanese, and both fit:

- **坪**, a traditional measure of floor area: two tatami mats, a whole unit, never a fraction. The crate works the same way:
  every size, position and gap is a whole pixel, so no floating point is involved.
- **壺**, a pot or vase: something that holds things. A layout holds the boxes of a user interface.

## Why integers

- The same tree lays out **identically** on a microcontroller without an FPU and on a desktop. No rounding differences, no
  "off by one pixel on this platform".
- No allocation and no `std`: it builds with `#![no_std]` and needs no allocator.
- Fast: a dashboard of 838 boxes is laid out from scratch in 30 us where Taffy takes 90, and a text that changed on a page
  of 1 601 boxes in 3 us, with zero allocations (`cargo test --release --test taffy_oracle --test walk -- --ignored --nocapture`).
- Checked: against Taffy on random trees (`tests/`), and its incremental layout against a layout from scratch by a fuzzer.

## What is in it

| Part | What it is |
|---|---|
| `Rect`, `Size`, `Point` (`geometry`) | whole-pixel geometry |
| `Axis`, `Length`, `CrossAlign`, `Justify`, `SelfAlign`, `Intrinsic`, `Pin`, `Track` (`style`) | the words a layout is described in: fixed, fill (with a weight), percent, min-content and so on; alignment and justification as in CSS |
| `flex::Item`, `flex::Plan` | the flex solver: given what each child asks for along the axis, it says what each one takes |
| `flex::Extent` | what the children of a row or a column come to: the size a container asks for by its content |
| `flex::Line`, `flex::Child`, `flex::Run` | a whole row or column over plain values: every child gets its place along and across the line (margins and auto margins, `justify`, `align` and `align_self`, baselines, ratio, least and most, sticky children of a scrolling line) |
| `wrap::Wrap`, `wrap::Cells`, `wrap::Cursor` | rows that wrap and grids over any list of children: up to 255 equal columns, or eight explicit column tracks (fixed, as wide as the widest cell, a share); children over several columns and rows, rows that are fixed, equal or as tall as their cells, `align-content`; each child is handed out with its place and nothing is allocated |
| `tree::Nodes`, `tree::Style`, `tree::layout` | nested rows, columns, wrapping rows and grids over **your** tree: implement the trait (parent, children, a size and a rectangle per node), call `layout`. No recursion, so any depth of tree on the same stack; with a flag per node, only what changed is laid out |
| `dense::Packer` | dense grid placement (`grid-auto-flow: row dense`): where each child goes, over bytes the caller lends |
| `areas::Areas` | named grid areas (`grid-template-areas`): a template of up to 8 by 8 cells, and for each name the columns and rows it covers and the empty cells to fill before it |
| `pin` | children out of the flow, at a corner, an edge or the middle of their container (`position: absolute`; `Pin::{TopLeft, TopRight, BottomLeft, BottomRight, Top, Bottom, Left, Right, Center}`) |
| `anchor::place` | a panel on a side of another box, flipped to the other side when it does not fit and kept inside the screen (CSS anchor positioning) |

Row-span bookkeeping covers zero-based columns 0–15 only. A child whose column span extends into column 16 or later is treated as spanning one row, unlike CSS/Taffy; its explicit height can still overflow that row. Dense packing supports at most eight columns.

For long dense grids, `Nodes::dense_index` and `dense_index_mut` can lend matching per-grid slices of `Option<DenseEntry<Id>>` with at least one entry per in-flow child. Tsubo sorts that caller-owned storage once when packing and reuses it across measurement and placement; it is not the row-byte scratch. The storage must remain intact for that grid and be distinct from other grids. Source-ordered dense grids are walked directly even without an index. Missing or short index storage falls back to the bounded, allocation-free batch walk (quadratic on backfilled grids); insufficient row-byte scratch still falls back to ordinary grid placement. Mark changes as usual.

`Plan::solve` shares the room among `Fill` children, holds each between its least and most size, and takes room back from
children that shrink when nothing fits. It finds the result CSS reaches by repeatedly freezing children, but with one
bisection when bounds can bite, and no list of frozen children, so it needs no allocation. A trial skips bisection when the bounds cannot affect the result.

## What is not in it

Scrolling, scroll snap, hidden nodes and overlays live in `fusuma-ui`'s own tree walk, which is built on the same
`flex::Line`, `wrap::Wrap`, `dense::Packer`, `areas::Areas`, `pin` and `anchor::place`. The caller measures text;
`tree::Nodes::content_at` lets a leaf give its height at a width for wrapping. `tsubo` knows nothing about widgets or drawing.

## Only what changed

Keep a `tree::Dirty` (a byte) per node and give it to `Nodes::dirty` and `Nodes::set_dirty`. Call `tree::mark(&mut tree, id)`
when a node's style, content or children change, **and for every new node**. `layout` then measures only the marked nodes and
the ones above them, places the children only of a box that changed or whose child came out another size, moves what is in a
box that only moved without looking at it, and clears the marks. A tree with no marks, at the bounds it had, is not looked at.
The places are the ones a layout from scratch gives (`tests/walk.rs`, and the `tree` fuzz target). Without the two methods every
layout is from scratch.

## Example

```rust
use tsubo::flex::{Item, Plan};

// A 300 px row with a fixed 100 px child and two children that share the rest 1:2.
let items = [
    Item { natural: 100, hi: u32::MAX, ..Item::default() },
    Item { fill: Some(1), hi: u32::MAX, ..Item::default() },
    Item { fill: Some(2), hi: u32::MAX, ..Item::default() },
];
let each = |f: &mut dyn FnMut(&Item)| items.iter().for_each(|i| f(i));
let used: u32 = items.iter().map(Item::base).sum();
let plan = Plan::solve(&each, 300, used, 3, false);
assert!(!plan.bounded); // no bounds and nothing shrinks: the plain share applies
```

## A whole tree

```rust
use tsubo::tree::{Nodes, Style, layout};
use tsubo::{Axis, Length, Rect, Size};

// A row with two boxes: 100 px, and one that takes the rest.
struct Page {
    style: [Style; 3],
    measured: [Size; 3],
    rect: [Rect; 3],
}

impl Nodes for Page {
    type Id = usize;
    fn style(&self, id: usize) -> Style { self.style[id] }
    fn parent(&self, id: usize) -> Option<usize> { (id > 0).then_some(0) }
    fn first_child(&self, id: usize) -> Option<usize> { (id == 0).then_some(1) }
    fn next_sibling(&self, id: usize) -> Option<usize> { (id == 1).then_some(2) }
    fn measured(&self, id: usize) -> Size { self.measured[id] }
    fn set_measured(&mut self, id: usize, size: Size) { self.measured[id] = size; }
    fn rect(&self, id: usize) -> Rect { self.rect[id] }
    fn set_rect(&mut self, id: usize, rect: Rect) { self.rect[id] = rect; }
}

let cell = Style { height: Length::Fixed(40), ..Style::DEFAULT };
let mut page = Page {
    style: [
        Style { axis: Axis::Row, width: Length::Fill(1), gap: 10, ..Style::DEFAULT },
        Style { width: Length::Fixed(100), ..cell },
        Style { width: Length::Fill(1), ..cell },
    ],
    measured: [Size::default(); 3],
    rect: [Rect::default(); 3],
};
layout(&mut page, 0, Rect::new(0, 0, 320, 240));
assert_eq!(page.rect[2], Rect::new(110, 0, 210, 40));
```

## How it is checked

Against [Taffy](https://github.com/DioxusLabs/taffy) as an oracle, a dev-dependency only (the crate itself depends on nothing):
`tests/taffy_oracle.rs` lays out random trees of nested rows and columns with both and demands the same places (0 of 314 000
trees differed on four seeds), `tests/wrap_oracle.rs` does it for rows that wrap (0 of 600 000) and grids, dense ones too (3 of
600 000, a pixel in a column under a child over several auto columns), `tests/walk.rs` for wrapping rows that take their width
from a column (0 of 500 000), and `fusuma-ui`'s `flex_oracle.rs` and `grid_oracle.rs` do the same for its walk (a new seed every
week in CI), which is also fuzzed with an incremental-versus-full check. `tests/walk.rs` also changes random trees (rows,
columns, wrapping rows, grids, pinned boxes) at random and demands, after every change, the places a layout from scratch gives,
and lays out a tree 200 000 boxes deep on a 64 KB stack. Speed: a dashboard of 838 boxes from scratch takes
`tree::layout` about a third of Taffy's time, with no allocation (`speed_against_taffy`, run by hand); `fusuma-ui` is compared
in `taffy_bench.rs` and, against iced, in `benches/cross-toolkit`.

## Licence

MIT.
