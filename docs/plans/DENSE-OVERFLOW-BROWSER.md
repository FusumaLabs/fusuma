# Dense overflow: Chromium differential

The original three cases exercise dense backfill combined with a definite,
overflowing block height. Hosted run `52285519093` compared actual Chrome with
alloc toolkit, indexed Tsubo and unindexed Tsubo at the existing 1 CSS px
limit, with no differences. It covered only 3 evenly divisible grids.

The expanded manifest includes those three cases, 84 definite equal-column
cases for 2–8 columns, widths 11/79/137/200 and gaps 0/3/10. The earlier independent
Chrome 154 capture in the local, independently supplied `docs/plans/quality/24118b0d/` assets compared the 87-case
manifest: 41 cases differed beyond 1 px before the compact remainder fix and
none in its isolated trial. Those local assets and trial are not a hosted
verdict for this commit.

The parent and every child rectangle are captured, including overflow. The
alloc toolkit, indexed Tsubo, and Tsubo without an index must agree with each
other exactly and with Chrome within 1 CSS px. Row spans, explicit placement,
column-dense, implicit columns, arbitrary child sizes, and no-alloc toolkit
dense are unsupported. Generic layout requires full row scratch; the adapter
provides 128 bytes and this fixture uses at most 16 children. This does not
qualify fixed/no-alloc dense parity, arbitrary CSS, or physical presentation.

The compact equal-grid correction distributes the remaining pixels at rounded
cumulative boundaries for definite grids up to eight columns. Intrinsic grids
are unchanged. Equal grids wider than eight retain the former uniform floor:
**non-divisible wider grids remain open**. Three experimental 9-, 12- and
16-column dense cases with divisible widths failed in hosted run `52387177956`:
current dense packing is limited to eight columns, and the toolkit cannot
represent span 16. These unsupported cases are not included in the permanent
87-case gate; wider dense packing and a separate representation decision remain
open. The 8-column width array stays on the stack, with no change to
node or track representation, allocation, or grid preflight.

The Chromium workflow runs this differential as part of a reusable
`workflow_call`, including the weekly scheduled oracle, and permits manual dispatch with
`expected_sha=<sha>` and `dense_overflow=true`. The intrinsic grid gate runs
first. The dense step captures Chrome with an isolated profile, runs locked
offline `box-model,alloc` replay and retains inputs, DOM, browser and walk
rectangles, provenance, logs and comparison in the distinct
`chromium-dense-<sha>-<attempt>` artifact, even on failure. The comparator
fails on malformed or missing data, walk disagreement, or differences beyond
1 px. The provenance is self-reported, not a signed build receipt; Gitea has
no corresponding browser workflow. Test input and comparator controls with
`nu scripts/tests/test_chromium_dense_overflow.nu`.
