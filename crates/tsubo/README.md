# tsubo

Integer, `no_std`, allocation-free box layout for user interfaces. It is the layout engine of
[Fusuma](https://github.com/Dodai-Tech/fusuma) and can be used on its own, the way Taffy is.

## The name

*Tsubo* has two meanings in Japanese, and both fit:

- **坪**, a traditional measure of floor area: two tatami mats, a whole unit, never a fraction. The crate works the same way:
  every size, position and gap is a whole pixel, so no floating point is involved.
- **壺**, a pot or vase: something that holds things. A layout holds the boxes of a user interface.

## Why integers

- The same tree lays out **identically** on a microcontroller without an FPU and on a desktop. No rounding differences, no
  "off by one pixel on this platform".
- No allocation and no `std`: it builds with `#![no_std]` and needs no allocator.
- Fast: about 1.5x faster than Taffy for a layout from scratch, 8 to 15x on a change, with zero allocations (see
  `docs/ROADMAP.md` in the Fusuma repository).

## What is in it

| Part | What it is |
|---|---|
| `Rect`, `Size`, `Point` (`geometry`) | whole-pixel geometry |
| `Axis`, `Length`, `CrossAlign`, `Justify`, `SelfAlign`, `Intrinsic`, `Pin`, `Track` (`style`) | the words a layout is described in: fixed, fill (with a weight), percent, min-content and so on; alignment and justification as in CSS |
| `flex::Item`, `flex::Plan` | the flex solver: given what each child asks for along the axis, it says what each one takes |
| `flex::Line`, `flex::Child`, `flex::Run` | a whole row or column over plain values: every child gets its place along and across the line (margins and auto margins, `justify`, `align` and `align_self`, baselines, ratio, least and most, sticky children of a scrolling line) |
| `wrap::Wrap`, `wrap::Cells`, `wrap::Cursor` | rows that wrap and grids over any list of children: up to eight column tracks (fixed, as wide as the widest cell, a share), children over several columns and rows, rows that are fixed, equal or as tall as their cells, `align-content`; each child is handed out with its place and nothing is allocated |
| `tree::Nodes`, `tree::Style`, `tree::layout` | nested rows, columns, wrapping rows and grids over **your** tree: implement the trait (children, a size and a rectangle per node), call `layout` |

`Plan::solve` shares the room among `Fill` children, holds each between its least and most size, and takes room back from
children that shrink when nothing fits. It finds the result CSS reaches by repeatedly freezing children, but with one
bisection and no list of frozen children, so it needs no memory.

## What is not in it

Pins, scroll snap, named grid areas, dense packing (the walk takes the places from the caller: `Cells::placed`) and laying out only
what changed live in `fusuma-ui`'s own tree walk, which is built on `flex::Line` and `wrap::Wrap`. `tsubo` knows nothing about
widgets or drawing. `tree::layout` recurses, so the stack it needs grows with the depth of the tree; `fusuma-ui` walks without
recursion. A wrapping row in `tree` breaks at its own width when that is fixed; with any other width it is measured as one line.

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
    fn first_child(&self, id: usize) -> Option<usize> { (id == 0).then_some(1) }
    fn next_sibling(&self, id: usize) -> Option<usize> { (id == 1).then_some(2) }
    fn measured(&self, id: usize) -> Size { self.measured[id] }
    fn set_measured(&mut self, id: usize, size: Size) { self.measured[id] = size; }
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
trees differed on four seeds), `tests/wrap_oracle.rs` does it for rows that wrap (0 of 600 000) and grids (3 of 600 000, a
pixel in a column under a child over several auto columns), and `fusuma-ui`'s `flex_oracle.rs` and `grid_oracle.rs` do the same for its walk (a new seed every
week in CI), which is also fuzzed with an incremental-versus-full check. Speed: a dashboard of 838 boxes from scratch takes
`tree::layout` about a third of Taffy's time, with no allocation (`speed_against_taffy`, run by hand); `fusuma-ui` is compared
in `taffy_bench.rs` and, against iced, in `benches/cross-toolkit`.
