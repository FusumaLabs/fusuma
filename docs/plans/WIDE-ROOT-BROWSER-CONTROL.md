# Wide-root crossing span: browser control

This is a narrow oracle for the opt-in standalone `layout_extended_wide` root regression, not a general CSS grid or toolkit check. It compares an isolated Chromium-family browser with the *same fixed expectations* asserted by the standalone Tsubo test `tree::extended_tree_tests::regression_wide_row_span_needs_state_in_every_walk`.

The fixture corresponds to `wide_long_crossing_span`: one fixed 200 × 30 root at (0, 0), 20 fixed 10 px columns, three fixed 10 px rows, no gaps, row-major auto placement, 37 children, stretch alignment and no borders, padding or margins. The 1-based child 16 spans two columns and alternates row spans 2 → 1 → 2; 1-based child 35 is the follower. Each stage is observed synchronously before the next change. Browser root and these **two** children must have these exact integer CSS-pixel rectangles; the Tsubo test asserts the two children on each step (the root is its fixed supplied bounds):

| span | root | child 16 | child 35 |
|---|---|---|---|
| 2 | (0,0,200,30) | (150,0,20,20) | (170,10,10,10) |
| 1 | (0,0,200,30) | (150,0,20,10) | (150,10,10,10) |
| 2 | (0,0,200,30) | (150,0,20,20) | (170,10,10,10) |

From a clean exact checkout, with a Rust compiler, Chromium-family browser and compatible `timeout` already available:

```sh
nu scripts/layout-browser/wide-root-capture.nu <full-commit-sha> <new-absolute-output-directory> <browser-executable> <timeout-executable>
```

The runner compiles Tsubo standalone with `rustc`, runs exactly one named nonzero test, starts a headless browser with a new isolated profile (not the user's tabs), records source/binary/browser provenance and DOM, verifies DPR 1 and headless Chrome user agent, and rejects any mismatch without tolerance. The runner requires unchanged, clean source before and after the checks. `nu scripts/tests/test_wide_root_capture.nu` exercises synthetic positive and fail-closed negative verifier controls; this synthetic test is **not** a browser run. Hosted use must retain the complete output directory and exact source SHA.

This controls the selected rectangles and state reuse only: no comparison of the other 35 children, nested or multi-template wide spans, toolkit walk, physical display, browser accessibility or compact-path performance. A passed standalone fixture and a browser measurement do not establish device qualification. The existing legacy APIs' wide-span rejection remains a separate test.
