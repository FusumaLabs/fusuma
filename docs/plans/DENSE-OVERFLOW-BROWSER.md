# Dense overflow: operator-only Chromium differential

Status: fixture and replay are implemented, but **no browser result has been
captured or compared**. The pre-existing intrinsic-grid corpus did not exercise
dense backfill combined with a definite, overflowing block height.

The three cases have fixed width/height, equal minmax(0, 1fr) columns, 10px
children, varying spans, and normal or 3px gaps. They exercise backfill as well
as rows beyond the grid's 10–12px content height. The parent and every child
rectangle are captured, including overflow. The alloc toolkit, indexed Tsubo,
and Tsubo without an index must agree with each other exactly and with Chrome
within the existing 1 CSS px comparison limit. This comparison does not imply
that every browser case has a 0.5 px maximum. Row-span, explicit placement,
column-dense, implicit columns, arbitrary child sizes, and no-alloc toolkit dense
are unsupported by this fixture. Generic layout requires full row scratch; the
adapter provides 128 bytes and this bounded fixture uses at most 16 children.
No fixed/no-alloc dense parity claim is made.

From a clean full-SHA checkout the coordinator can dispatch the existing
GitHub-hosted Chromium workflow with `expected_sha=<sha>` and
`dense_overflow=true`. The regular intrinsic grid gate runs unchanged first.
The optional step then captures Chrome with an isolated profile, runs the
locked offline `box-model,alloc` replay, and retains inputs, DOM, browser and
walk rectangles, provenance, logs and comparison in the distinct
`chromium-dense-<sha>-<attempt>` artifact, even on failure. The comparator
fails on malformed, duplicate or absent records, any out-of-range value,
missing alloc replay, walk disagreement, or differences beyond the existing
limit. `provenance.json` is self-reported, not a signed build receipt; it does
not establish physical presentation or qualification on Gitea, where the
existing browser workflow explicitly reports unavailable.

The fixtures are bounded on purpose; unsupported input is rejected rather than
silently mapped to a different flow. A green run establishes only these named
cases. Chrome/Tsubo disagreement remains a failure and is not filtered or
relabelled as expected behavior. Change production only after inspecting a
retained capture and reproducing a defect. Test the lightweight input and
comparator controls with `nu scripts/tests/test_chromium_dense_overflow.nu`.
