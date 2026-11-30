# fusuma-layout

Integer, `no_std`, allocation-free box layout for user interfaces. Whole pixels only, so a tree lays out the same on a chip
without an FPU and on a desktop.

Today the crate holds the geometry (`Rect`, `Size`, `Point`) and the words a layout is described in (`Axis`, `Length`,
`CrossAlign`, `Justify`, `SelfAlign`). The arrangement itself (rows, columns, wrap, grid, fill weights, min/max, margin,
`justify`, `align_self`) still lives in `fusuma-ui` and moves here behind a tree trait. Rows and columns are checked against
[Taffy](https://github.com/DioxusLabs/taffy)'s flexbox in `crates/fusuma-ui/tests/flex_oracle.rs`.
