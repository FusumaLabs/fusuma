# fusuma-layout

Integer, `no_std`, allocation-free box layout for user interfaces. Whole pixels only, so a tree lays out the same on a chip
without an FPU and on a desktop.

The crate holds the geometry (`Rect`, `Size`, `Point`), the words a layout is described in (`Axis`, `Length`, `CrossAlign`,
`Justify`, `SelfAlign`, `Intrinsic`), `Style`, and the flex solver (`flex::Plan`: fill weights, least and most sizes, shrink, basis).
The walk over a tree (rows, columns, wrap, grids, spans, pins, sticky, snap) lives in `fusuma-ui`, which knows the tree.

Checked against [Taffy](https://github.com/DioxusLabs/taffy) as an oracle (a dev-dependency of `fusuma-ui`, never of this crate):
`crates/fusuma-ui/tests/flex_oracle.rs` and `grid_oracle.rs`; compared for speed in `taffy_bench.rs`, and against iced in
`benches/cross-toolkit`.
