# Dense packing: two footprint hints

`Packer` keeps lower-bound rows for the two most recently used distinct
normalized `(column span, row span)` footprints. A hit resumes **at** its
previous first-fit row, not after it: other columns there may still fit.
Occupancy may only grow between calls. Eviction removes a performance hint,
never a placement or occupied cell. Failed placements retain all production
cursor state and scratch bytes. Width-specific `blocked` prefixes need only
eight entries: wider grids use a separate two-byte-per-row search which never
reads them. One-row placements in the narrow path do not evict tall hints.

The original fourth-audit `two-hints.patch` motivated this bounded strategy;
its claimed timing was collected on a busy machine and is not qualified here.
With test-only visit instrumentation, two 400-child adversarial fixtures visit
1,065 rows (three columns, alternating 1×2/1×3) and 1,197 rows (nine columns,
alternating 8×1/7×1). Disabling the respective second-hint branch visits
67,067 and 80,200 rows. These are operation counts, not time measurements.
Three or more distinct alternating footprints may still thrash, so no general
linear complexity bound is asserted.

The standalone test compares placements and every occupied bit with an
independent boolean first-fit model for columns 1–16, including two and three
alternating footprints, mixed one-/multi-row patterns, randomized shapes,
short scratch and production cursor atomicity after failure. The third-hint
eviction and short-opening backfill are separately checked.

Rust 1.100 emitted non-test `Packer` sizes of 152→104 bytes on the 64-bit M4
host and 84→64 bytes on `thumbv6m-none-eabi`; test-only instrumentation adds a
counter and is excluded from those sizes. These are object sizes, not complete
stack bounds. Standalone test suites on Rust 1.90 and 1.100, a Thumb `no_std`
compile and standalone strict Clippy are local controls. Runtime benchmarks,
full workspace, browser/oracle and hosted checks remain required before
performance claims or integration.

`regression_dense_footprint_hint_matches_both_dimensions_after_eviction` is a
`--lib` production-mutation control: all 4,096 six-placement sequences drawn
from four multi-row footprints run separately at three and nine columns.
An independent boolean-cell oracle checks each placement and every occupied bit;
failed placements preserve scratch and all production search cursors. Named
reachability assertions exercise an older-hint hit, matching width with a
different height, matching height with a different width, and revisit of an
evicted footprint. Eight separately compiled source mutants that match only one
of the two dimensions (previous/older × width/height × narrow/wide) are each
caught by this named test. These are local mutation controls, not a hosted
mutation shard result, an unbounded proof, or a Kani verification verdict.
