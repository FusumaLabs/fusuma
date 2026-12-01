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

`Plan::solve` shares the room among `Fill` children, holds each between its least and most size, and takes room back from
children that shrink when nothing fits. It finds the result CSS reaches by repeatedly freezing children, but with one
bisection and no list of frozen children, so it needs no memory.

## What is not in it

The walk over a tree of nodes (rows, columns, wrapping, grids, spans, pins, sticky, scroll snap) lives in `fusuma-ui`, because it
needs the tree. `tsubo` knows nothing about nodes, widgets or drawing; a child is only an `Item`. You can use the solver and the
vocabulary with your own tree.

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

## How it is checked

Against [Taffy](https://github.com/DioxusLabs/taffy) as an oracle, a dev-dependency of `fusuma-ui` and never of this crate:
`flex_oracle.rs` and `grid_oracle.rs` compare random containers (a new seed every week in CI), and the layout is fuzzed with an
incremental-versus-full check. Speed is compared in `taffy_bench.rs` and, against iced, in `benches/cross-toolkit`.
