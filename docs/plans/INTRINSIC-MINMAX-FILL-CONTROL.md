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
content sizing rule, not implementation of general CSS intrinsic sizing. Auto +
minmax + fill mixtures, minimum-content sizing, row minmax, and browser/whole-tree
qualification remain open. No browser comparison is claimed by this control.

## Independent browser check to run

`chromium-grid.yml` now runs `intrinsic-minmax-capture.nu` on the exact dispatched SHA. It captures the two DOM fixtures under `host-browser/`, builds the checkout's actual `tsubo` library and a standalone `Wrap::cols` reporter with `rustc`, and fails unless the two browser track lists, grid border widths and child widths equal the stated geometry and the actual Tsubo track sizes. It saves DOM, Tsubo output and provenance on success or failure. A synthetic verifier test rejects mismatched tracks, widths, identities, missing or duplicated results, and non-headless or scaled browser data. Gitea has no qualified Chromium runner. This is a compact sizing check, not a toolkit/whole-tree parity gate.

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
