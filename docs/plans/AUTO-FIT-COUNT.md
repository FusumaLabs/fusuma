# Auto-fit column-count helper

`tsubo::areas::auto_fit(width, min, gap, max, children)` returns the number of
noncollapsed columns when all items are ordinary auto-placed single-track items
and each repeated track has `minmax(min, 1fr)` at a definite width. It is also
re-exported by `fusuma-ui`. The caller builds that many equal flexible columns;
when the return value is zero it must omit or specially handle the empty grid.
This helper does not change `Wrap`, perform layout, or reproduce collapsed CSS
line identities. Explicit placement, spanning items, implicit columns,
indefinite widths and full repeat syntax are outside the contract. Its
zero-minimum policy remains the existing `auto_fill` policy and does not claim
to implement browser-specific minimum track flooring.

`Tree::grid_auto_fit` is an explicit, allocation-free toolkit snapshot for a
fixed, unpadded width with no width-changing box constraints or dense packing.
It chooses columns with the helper and returns no node for an empty item count
or a zero column cap. It rejects a minimum larger than the fixed width rather
than silently drawing an undersized CSS minimum track. The caller must add
exactly the declared ordinary single-track, auto-placed visible children and
rebuild the snapshot when their count, width, or gap changes. Parent constraints,
child spans/pins and explicit placement are not dynamically checked. Existing
`Tree::grid` and indefinite layout are unchanged. Direct exact-source toolkit
rectangle tests cover one, two and four items, wrapping, a two-column cap,
empty snapshots and rejected styles; hosted Cargo, browser and performance
qualification remain required.

The existing `auto_fill` count now widens its sums to `u64` before division:
`width = u32::MAX`, `min = 0`, `gap = u32::MAX / 2` fits three tracks, not two.
The zero/zero policy and `max == 0` behavior are unchanged.

The standalone no-dependency tests compare the count with an independent
footprint loop across 196,416 combinations and exercise empty, partially filled,
full and wrapped grids. `auto-fit-columns.html` independently specifies the
320px fixture: with 100px minima and 10px gaps, auto-fit with zero, one, two or
four items has 0, 1, 2 or 3 noncollapsed tracks; auto-fill with two items keeps
three tracks. The fixture checks actual browser track widths and child positions
as well as the Tsubo helper counts. The exact-SHA Chromium workflow captures
provenance and fails closed on missing, stale or mismatched output. This fixture
has not yet run in a browser; the helper comparison is not toolkit geometry or
general CSS conformance. The unmeasured cost of widened integer division on
embedded targets remains a performance question.
