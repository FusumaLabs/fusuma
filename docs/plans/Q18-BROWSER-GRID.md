# Q18 proposed intrinsic grid Chromium differential

**Status: UNCAPTURED and UNRUN.** This slice adds thirteen browser inputs, not browser results. It does not claim that Chromium, either Rust walk, Taffy, fixed storage, or alloc has passed. The pre-existing Chrome 154 capture is for a different flex manifest and cannot be reused. No browser, Rust build, or Cargo test was run to prepare this slice.

Each generated page has a 200×100 column-flex container with start-aligned intrinsic CSS grid. The grid has three columns: fixed, `minmax(0, fr)`, and either `minmax(0, fr)` or `auto`. One 10px-high explicit-size child spans the first two or all three columns. The original four inputs retain their original semantics. New inputs vary fraction weight and rounding, full span, gaps, margins, and mixed auto/fraction tracks. These are candidate differentials, **not claims of browser-compatible outcomes**: the tests intentionally include shapes for which Tsubo currently has a documented fallback. The tree replay emits root/grid/child rectangles from both the widget tree and generic Tsubo walk, and the same manifest emits the CSS. Existing `intrinsic_partial_fill.rs` independently compares related cases to Taffy; those prior tests are **not** a Chromium capture for this harness. The original ten cases use physical left/right margins. Three new cases use CSS `margin-inline-start` and `margin-inline-end`, in an explicitly `horizontal-tb`, LTR root; their start/end values map to physical left/right respectively in the Rust fixtures. Asymmetric and one-sided inputs make this mapping observable. They do not represent RTL logical margins.

The comparison adapter reuses the established Q10 validator: exact walk-to-walk coordinates and at most one CSS pixel against the captured browser for each coordinate, with the exact generated TSV bound to each walk output. Schema, missing/duplicate IDs, rectangle counts and mode mismatches fail. `capture-check` checks raw manifest, generated HTML/TSV and raw browser hashes, and the reported UA and DPR; these self-reported provenance fields are not signatures or proof of browser execution. The comparator tests use wholly synthetic data, not captured output.

## Authorized capture and replay

The optional operator driver `scripts/layout-browser/grid-capture.nu` runs an explicitly named Chromium against the generated local file with a new profile, fixed 1280×720 window and requested DPR. It requires a clean tracked source tree at the supplied full commit, a new simple absolute output path, and an explicitly supplied GNU-compatible timeout binary. It captures the actual serialized `#result` text only after `data-state=done`, and rejects a bad process exit, ambiguous DOM, wrong DPR, or changed executable. It retains generated HTML/TSV, DOM, stderr, browser JSON and provenance including the executable SHA-256, full reported browser version, revision and host. Headless file capture and these operator-supplied fields are **not** attestation, do not establish network isolation or prove an actual window presentation, and do not replace preserving the exact source and independent logs. Review the browser output and stderr; never use `--no-sandbox`. Paths intentionally cannot contain spaces or URL metacharacters. The timeout must actually implement GNU timeout semantics. This driver and its tests are prepared, not yet validated against a real Chromium session.

Example, with approved local paths and exact full commit (no browser is bundled or provisioned):

```text
nu scripts/layout-browser/grid-capture.nu capture scripts/layout-browser/grid-intrinsic.json /tmp/sumie/q18-real /absolute/path/to/chromium /absolute/path/to/timeout 2.0 'host and OS details' <full-commit>
```

After producing independent fixed and alloc walk files below, the single acceptance command is:

```text
nu scripts/layout-browser/grid-capture.nu compare-both scripts/layout-browser/grid-intrinsic.json /tmp/sumie/q18-real/provenance.json /tmp/sumie/q18-real/walk-fixed.json /tmp/sumie/q18-real/walk-alloc.json /tmp/sumie/q18-real/comparison.json
```

`compare-both` refuses a missing or aliased walk file, wrong mode/TSV/capture, either mode's differences, or any fixed-versus-alloc rectangle difference (even within browser tolerance); it retains hashes and the exact per-mode differences, not the underlying walk or browser files, which must also be archived. A successful self-reported comparison is not proof of actual Chromium or Cargo execution. Preserve independent logs and toolchain/source provenance. The synthetic controls exercise rejection, not real Chromium.

1. On a suitable approved Chromium host, from the exact integration source revision, generate into a new evidence directory:

   `nu scripts/layout-browser/grid-intrinsic.nu generate scripts/layout-browser/grid-intrinsic.json /tmp/sumie/q18-grid-generated`

2. Serve **that exact generated HTML** in Chromium with fixed viewport and DPR. Wait for `#result[data-state=done]`; save its exact `textContent` as `browser.json`. Record full browser version, UA, DPR, host, source revision, capture method, and time. Construct a new neighboring provenance JSON using the schema in `scripts/layout-browser/captures/chrome-154-provenance.json`; hash the exact manifest, generated HTML, generated TSV and raw browser JSON. Do not copy any old capture or fabricate a browser result. Run `capture-check` against that new file.
3. With the separately authorized exclusive warm target and disk guard, run the ignored Rust replay under both `box-model` and `box-model,alloc`, each with `LAYOUT_BROWSER_CASES` set to the exact generated `cases.tsv` and `LAYOUT_BROWSER_WALKS` set to a distinct output file. Example for the first mode:

   `cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model --test browser_grid_parity browser_grid_fixture_walks -- --ignored --nocapture`

   Repeat with `--features box-model,alloc` and a separate output. For each, invoke `nu scripts/layout-browser/grid-intrinsic.nu compare <manifest> <provenance> <walks.json> <mode> <report.json>`. Report all diffs; do not silently change the tolerance or reinterpret missing rows as passes.
4. Run `nu scripts/tests/test_layout_browser_grid.nu` and the existing Q10 comparator tests. Follow with the ordinary fixed/alloc layout, Node/Cursor, retained update, fuzz and mutation gates. The synthetic comparator controls do not replace the real capture/replay.

## Explicitly not yet represented

This intentionally narrow schema cannot model indefinite percentage heights, vertical writing modes, RTL logical edges, dense placement, scratch growth, multiple children, or spans starting after the first column. It only covers logical inline margins under LTR horizontal writing. The generic `tsubo::tree::Style`/`Nodes` walk has no RTL direction equivalent to `Tree::set_rtl`; mirroring its output after layout would hide that missing reference, so RTL is not represented as a parity case. It includes a mixed `auto`/fraction case, but an explicit-size child spanning tracks is not an intrinsic text-content measurement. They are **proposed and unrecorded**, not skipped passes. Before adding them, describe precise CSS-to-Tsubo semantics and construct fixtures where both tree representations and the browser observe equivalent box structures. Dense scratch capacities should include insufficient, exact, and grown buffers plus retained re-layout; a normal browser has no equivalent caller scratch capacity, so use Chromium for final geometry and separate explicit recovery/state assertions for Tsubo. RTL and vertical writing modes require independent logical-to-physical mapping and should not be inferred from LTR physical placement. Indefinite percentages need a genuinely indefinite ancestor and an independently checked reference. Capture those cases as new evidence, rather than appending them to the historical provenance.
