# Wide equal columns: caller-owned width primitive

Compact non-divisible equal grids above eight columns still lose the remainder
in the existing `Cols::geometry()` and whole-tree layout paths. Changing the
public, exhaustive `TrackGeometry` enum would break downstream exhaustive
matches. Expanding `Cols` from eight to sixteen inline widths increased its
64-bit host size from 80 to 112 bytes in a separate trial, even for narrow
grids; that trial was not adopted. Arrays big enough for all 255 columns
would cost substantially more. A borrowed slice cannot encode a virtual
fractional sequence without changing the existing `Borrowed` contract.

`Wrap::equal_columns_into` is an explicit, dependency-free alternative for a
**definite** equal-column axis. The caller supplies one `u32` per column
(4 × columns bytes, up to 1,020 bytes). The method validates grid, equal-track
mode and buffer length before the first write; on error the entire output is
unchanged, and on success its tail is unchanged. It retains the full shared
width by rounding cumulative boundaries and handles gaps larger than the
available width by assigning zero to tracks. It does not allocate and adds no
fields to `Cols`, `Track` or a tree node. `Cols` remained 80 bytes and `Track`
2 bytes on the tested 64-bit host; actual stack frames have not been measured.

A caller uses the same `Wrap` and availability to obtain compact `Cols`, calls
`equal_columns_into` into its own storage, then constructs
`GridView::borrowed(&cols, &widths)`. Use that same view for `size_in`,
`shifts_in` and every `next_in` call of one cursor pass. The caller must keep
the grid, cells and widths stable for that pass. The standalone regressions in
`crates/tsubo/src/wrap.rs` cover 1–255 columns, size, placement, spans,
saturated inputs, unchanged tails and rejected requests. The existing
compact view and intrinsic paths are unchanged. This primitive does **not**
wire borrowed widths into the ordinary Tsubo or toolkit whole-tree APIs, nor
does it add dense packing or browser qualification. Existing whole-tree wide
remainder discrepancies therefore remain open.

Borrowed geometry currently sums widths for starts and spans, so this path can
cost more than compact uniform geometry on wide grids. There is no benchmark
or claim of a speedup. Whole-tree integration needs caller-owned lifetime and
workspace preflight across measurement, placement and incremental passes, plus
Chrome and fixed/alloc toolkit comparisons; it must not pretend this primitive
alone qualifies those paths.
