# Q18 proposed intrinsic grid Chromium differential

**Status: UNCAPTURED and UNRUN.** This slice adds four browser inputs, not browser results. It does not claim that Chromium, either Rust walk, Taffy, fixed storage, or alloc has passed. The pre-existing Chrome 154 capture is for a different flex manifest and cannot be reused. No browser, Rust build, or Cargo test was run to prepare this slice.

Each generated page has a 200×100 column-flex container with start-aligned intrinsic CSS grid. The grid has three columns: fixed, `minmax(0, fr)`, `minmax(0, fr)`. One 10px-high explicit-size child spans the first two columns. The inputs vary weights, gap, and inline margins. The tree replay emits root/grid/child rectangles from both the widget tree and generic Tsubo walk. Existing `intrinsic_partial_fill.rs` independently compares related cases to Taffy; those prior tests are **not** a Chromium capture for this harness.

The comparison adapter reuses the established Q10 validator: exact walk-to-walk coordinates and at most one CSS pixel against the captured browser for each coordinate, with the exact generated TSV bound to each walk output. Schema, missing/duplicate IDs, rectangle counts and mode mismatches fail. `capture-check` checks raw manifest, generated HTML/TSV and raw browser hashes, and the reported UA and DPR; these self-reported provenance fields are not signatures or proof of browser execution. The comparator tests use wholly synthetic data, not captured output.

## Authorized capture and replay

1. On a suitable approved Chromium host, from the exact integration source revision, generate into a new evidence directory:

   `nu scripts/layout-browser/grid-intrinsic.nu generate scripts/layout-browser/grid-intrinsic.json /tmp/sumie/q18-grid-generated`

2. Serve **that exact generated HTML** in Chromium with fixed viewport and DPR. Wait for `#result[data-state=done]`; save its exact `textContent` as `browser.json`. Record full browser version, UA, DPR, host, source revision, capture method, and time. Construct a new neighboring provenance JSON using the schema in `scripts/layout-browser/captures/chrome-154-provenance.json`; hash the exact manifest, generated HTML, generated TSV and raw browser JSON. Do not copy any old capture or fabricate a browser result. Run `capture-check` against that new file.
3. With the separately authorized exclusive warm target and disk guard, run the ignored Rust replay under both `box-model` and `box-model,alloc`, each with `LAYOUT_BROWSER_CASES` set to the exact generated `cases.tsv` and `LAYOUT_BROWSER_WALKS` set to a distinct output file. Example for the first mode:

   `cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model --test browser_grid_parity browser_grid_fixture_walks -- --ignored --nocapture`

   Repeat with `--features box-model,alloc` and a separate output. For each, invoke `nu scripts/layout-browser/grid-intrinsic.nu compare <manifest> <provenance> <walks.json> <mode> <report.json>`. Report all diffs; do not silently change the tolerance or reinterpret missing rows as passes.
4. Run `nu scripts/tests/test_layout_browser_grid.nu` and the existing Q10 comparator tests. Follow with the ordinary fixed/alloc layout, Node/Cursor, retained update, fuzz and mutation gates. The synthetic comparator controls do not replace the real capture/replay.

## Explicitly not yet represented

This intentionally narrow schema cannot model indefinite percentage heights, writing modes, RTL/logical edges, dense placement, scratch growth, multiple children, or partial mixed/content-sized tracks. They are **proposed and unrecorded**, not skipped passes. Before adding them, describe precise CSS-to-Tsubo semantics and construct fixtures where both tree representations and the browser observe equivalent box structures. Dense scratch capacities should include insufficient, exact, and grown buffers plus retained re-layout; a normal browser has no equivalent caller scratch capacity, so use Chromium for final geometry and separate explicit recovery/state assertions for Tsubo. RTL and vertical writing modes require independent logical-to-physical mapping and should not be inferred from LTR physical placement. Indefinite percentages need a genuinely indefinite ancestor and an independently checked reference. Capture those cases as new evidence, rather than appending them to the historical provenance.
