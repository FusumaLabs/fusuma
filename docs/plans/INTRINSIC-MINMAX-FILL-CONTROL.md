# Intrinsic fixed-minmax / fill control

For the compact grid's natural-width calculation, templates made entirely of fixed,
fixed/fixed `Track::minmax`, and fill tracks now apply the fixed minmax maximum
as its growth limit before solving the hypothetical flex fraction. This follows
the CSS Grid track-sizing order for a max-content constraint: maximize finite
track growth limits before expanding flexible tracks. `Track::minmax` normalizes a
maximum smaller than its minimum. In particular, `minmax(20px, 100px) 1fr`
with separate 80px and 10px contributions resolves to 100px and 10px; a 150px
item spanning both resolves to 100px and 50px. Gaps and margins are part of
the spanning contribution. The natural solver's existing overflow and integral
rounding policies are unchanged.

The standalone regression also compares bounded tracks with fixed maximum tracks
in each of three positions with unequal flex weights and competing spans, and
checks that the definite-width path remains unchanged. This is a narrow maximum-
content sizing rule, not implementation of general CSS intrinsic sizing. General auto +
minmax + fill mixtures, minimum-content sizing, row minmax, and whole-tree
qualification remain open.

## Auto, fixed minmax, and one fill with separate items

A narrow max-content case with only single-track items and exactly one flexible
track now takes finite fixed-minmax tracks to their growth limits before flex
expansion, even when the template also contains auto tracks. For `auto
minmax(20px,100px) minmax(0,1fr)` and separate 80px, 0px, and 10px items,
the prior standalone result was `[80,20,10]` and the candidate is
`[80,100,10]`. This follows CSS Grid's maximize-tracks-before-expand-flexible-
tracks ordering under a max-content constraint; the auto track's single-item
max-content contribution is already known. The fixed-minmax empty-track
control covers each track position. Definite sizing is unchanged. Templates
with spanning items deliberately retain the existing general path, whose
intrinsic contribution algorithm remains open. Multiple flex tracks with only
single-track items are covered by the subsequent narrow extension below.
The zero-width middle item is intentional. The minmax maximum is a track sizing
limit, not the item's width.

The exact-SHA Chromium fixture now includes this third case and checks all
three computed tracks, grid width, and item widths against Tsubo; synthetic
verifier negatives passed, but **no browser run is claimed for this extension**.
The prior two-case Chromium pass cannot qualify the new third case. Standalone
Rust 1.90 and 1.100 each passed 248 tests; a Thumb compile passed on 1.100.
Three independently compiled mutants (span guard, single-fill guard, and
bounded-track choice) were caught by the named regression. These controls do
not establish general browser, Taffy, toolkit, or whole-tree parity.

## Multiple flexible tracks with separate items

The natural-width path now also handles auto, fixed, fixed/fixed minmax and
multiple fill tracks when every placed item spans one track. Auto tracks take
their individual max-content contributions, fixed minmax tracks take their
finite growth limits, and the largest item contribution divided by its track's
flex factor sets a common hypothetical fraction. Boundaries are rounded
cumulatively using the existing integer policy. For separate contributions
80, 0, 10 and 30 on `auto minmax(20px,100px) minmax(0,1fr)
minmax(0,2fr)`, the prior Tsubo result was `[80,20,10,30]`; the candidate
is `[80,100,15,30]`. Definite sizing and spanning-item behavior are unchanged.
This does not implement general auto-plus-flex spans, indefinite row sizing or
fractional CSS pixel layout.

The fourth exact-SHA Chromium fixture compares grid and child rectangles and
Tsubo widths for this case. Synthetic verifier negatives passed; **the browser
has not run for this extension**. Standalone Tsubo tests passed 249/249 on both
Rust 1.90 and 1.100, Thumb compiled on 1.100, and strict standalone Clippy
passed. Three compiled mutants removing the span guard, finite growth or maximal
fraction were caught. No Cargo, Taffy, toolkit, GPU, performance or Kani verdict
is claimed.

## Flex-only spans in an auto/minmax template

The natural-width solver now admits a narrower spanning case: the compact
(maximum eight-column) template contains both auto and fixed/fixed minmax,
at least two fill tracks, and every spanning item covers **only** fill
tracks. Single-track auto contributions are known; finite minmax tracks
maximize before flex expansion. For each item over flexible tracks, divide
its outer width less internal gaps by the sum of those tracks' flex factors;
the largest resulting hypothetical fraction sizes all fill tracks, with
existing cumulative integer-boundary rounding. A span touching an auto,
fixed or minmax track falls back to the previous general path, as does a
span-only template without both auto and minmax. Definite-basis sizing stays
on its existing path.

For `auto minmax(20px,100px) minmax(0,1fr) minmax(0,2fr)`, a separate
80px auto item and a 90px item spanning the last two tracks give a fraction
of 90/3 = 30 and `[80,100,30,60]`. The prior standalone result was
`[80,20,0,0]`. Controls cover competing single-track contributions, gap and
margin subtraction, integer rounding, `u32::MAX`, an unsupported mixed span,
and definite sizing. Exact-SHA browser comparison is **pending**: the
fifth fixture checks actual Chromium tracks, grid width and child widths;
synthetic verifier success is not a browser verdict. This is not general
spanning intrinsic sizing, fractional-pixel CSS or toolkit/whole-tree parity.

## Independent browser check to run

`chromium-grid.yml` now runs `intrinsic-minmax-capture.nu` on the exact dispatched SHA. It captures the six DOM fixtures under `host-browser/`, builds the checkout's actual `tsubo` library and a standalone `Wrap::cols` reporter with `rustc`, and fails unless the browser track lists, grid border widths and child widths equal the stated geometry and the actual Tsubo track sizes. It saves DOM, Tsubo output and provenance on success or failure. A synthetic verifier test rejects mismatched tracks, widths, identities, missing or duplicated results, and non-headless or scaled browser data. Gitea has no qualified Chromium runner. This is a compact sizing check, not a toolkit/whole-tree parity gate.

No browser was run for this change. Render this standalone HTML without adding
body styles that constrain its width, then inspect computed track sizes and each
border box with the browser's layout tools:

```html
<!doctype html>
<meta charset="utf-8">
<style>
.grid { display: grid; width: max-content; grid-template-columns: minmax(20px, 100px) minmax(0, 1fr); gap: 0; padding: 0; border: 0; }
.item { height: 10px; padding: 0; border: 0; margin: 0; }
</style>
<div id="separate" class="grid"><div class="item" style="width:80px"></div><div class="item" style="width:10px"></div></div>
<div id="spanning" class="grid"><div class="item" style="width:150px; grid-column:1 / span 2"></div></div>
```

Expected track widths / grid border width are `100px 10px / 110px` for
`separate` and `100px 50px / 150px` for `spanning`. `minmax(0, 1fr)`
corresponds to Tsubo `Track::fill(1)`; CSS's bare `1fr` has an automatic
minimum and is not the same contract. A mismatch requires investigation, not a
widened tolerance. This fixture does not establish nested layouts or the toolkit
walk.

## Isolated auto / minmax span with two flex tracks

A candidate extends only the four-track natural template `auto
minmax(a,b) minmax(0,1fr) minmax(0,2fr)` to one two-column item
spanning the first two tracks, with all other items single-track. The auto
track receives the span's outer contribution less its internal gap and the
minmax track's fixed minimum; then the minmax reaches its growth limit and
the two flex tracks use the largest fraction from their separate items. The
bounded track's maximum cannot absorb an intrinsic contribution during the
preceding base-size step. No other span, definite-width sizing, wider template,
or non-matching track order uses this branch.

For the fixture with separate 80/0/10/30px items and a 150px item spanning
the first two tracks, the independently specified expectation is
`[130,100,15,30]`; the baseline Tsubo returned `[130,20,10,30]`.
The sixth exact-SHA Chromium fixture compares those tracks, the grid width,
and child widths; **Chromium has not run the new fixture**. This rule must
not be treated as browser-confirmed until the new exact-SHA run passes. It is
not a general spanning algorithm or toolkit/whole-tree parity result. Gap,
margin, competing auto contribution, two-spans fallback, and definite-basis
controls are included in the unit regression. Standalone suites passed 251/251
on Rust 1.90 and 1.100, Thumb compiled on 1.100, and strict standalone Clippy
passed. Four compiled mutants covering count, auto maximum, gap, and span
position were caught; the position mutant was caught by a separate fallback
control. Cargo, Taffy, toolkit, Kani, timing, and browser qualification did not
run.
