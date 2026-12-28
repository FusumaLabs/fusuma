# Wide dense placement pilot

The 87-case compact Chromium fixture remains unchanged. Hosted run
`52387177956` on `c01a1af2` included three additional dense fixtures and
reported 76 differences across the 9-, 12- and 16-column cases. Those cases
were outside the then-supported scope: Tsubo packed at most eight columns,
the toolkit enabled dense packing only at 2–8, and `Style::span(16)` was
clamped to 15. The last condition also made the 16-column toolkit and generic
walks represent different inputs. The retained receipt and comparison are
`/tmp/sumie/grid-52387177956/`; its outputs are not a passing verdict.

This candidate extends Tsubo's dense packer and the alloc/box-model toolkit's
dense table to 9–16 columns. For up to eight, the original one-byte-per-row
path is unchanged. Wider grids use two little-endian bytes per row; the caller
must supply twice the row scratch for Tsubo. A short scratch slice leaves an
individual `place` call unchanged; the tree's existing whole-pack fallback
clears every stored child cell and lays the grid out in source order. The
alloc toolkit allocates two occupancy bytes per row, in addition to its
existing placement table. On a 64-bit host `Packer` remains 16 bytes, `Cols`
80 bytes and `Track` 2 bytes; no Node or Track fields are changed. This does
not measure peak stack, copied locals or runtime, and no embedded memory or
performance qualification is claimed.

The toolkit span remains 1–15 because its column span is four bits. Full
16-column span is **not** supported in the toolkit and is not included in the
new comparison. Grids above 16 columns still fall back to source order.
Non-divisible equal-width grids above eight remain a separate rounding issue.

`scripts/layout-browser/dense-wide.json` contains three divisible-width
9/12/16-column backfill cases; the 16-column case uses a 15-column child. The
`--wide` capture rejects span 16 and non-divisible tracks. A coordinator can
dispatch `chromium-grid.yml` for the exact candidate SHA with
`wide_dense=true`; the normal compact suite is not replaced. The wide run
saves browser DOM, both generic/indexed walks, toolkit walk and comparison in
`chromium-dense-wide-<sha>-<attempt>`. No browser result, toolkit Cargo test,
or hosted verdict has yet been obtained for this candidate.
