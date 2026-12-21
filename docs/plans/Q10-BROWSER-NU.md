# Q10 Nushell driver (separate slice)

Apply the core Q10 patch first. This Nushell-only driver requires its fixture JSON and captured HTML template, TSV, browser JSON and provenance. It never starts Cargo or a browser. `nu scripts/tests/test_layout_browser.nu` tests generation, original capture identity, stale and missing capture rejection, the one-pixel browser tolerance, and *exact* walk-to-walk equality. A synthetic comparator test is not real layout parity.

```nu
let root = 'scripts/layout-browser'
let old = ($root | path join 'fixtures.json')
let provenance = ($root | path join 'captures/chrome-154-provenance.json')
nu scripts/layout-browser/driver.nu capture-check $old $provenance
nu scripts/layout-browser/driver.nu generate $old /tmp/sumie/browser-original
nu scripts/layout-browser/driver.nu generate ($root | path join 'fixtures-expanded.json') /tmp/sumie/browser-expanded
# Correctly fails with UNVERIFIED: original provenance covers ten cases only.
nu scripts/layout-browser/driver.nu capture-check ($root | path join 'fixtures-expanded.json') $provenance
```

`capture-check` only verifies hash/UA/DPR/record identity; its successful output explicitly says parity is unverified. Missing provenance/results and mismatched hashes fail rather than skip or manufacture pixels. To capture expanded cases, serve generated `index.html` to a real Chromium in a controlled environment and preserve exact `#result` text after `data-state=done` along with full browser version, UA, DPR, host, source revision, method and time. Construct a new provenance JSON in the same schema with hashes of the exact expanded manifest, generated HTML, generated TSV and raw browser JSON; `browser_file` must be a basename beside that provenance. Use `open --raw <file> | hash sha256` for each hash. The existing Chrome 154 provenance is unchanged; do not copy it as an expanded result.

When authorized with sufficient disk and an exclusive build slot, generate the desired cases and run the ignored Rust replay under both modes, using a distinct output per mode. `LAYOUT_BROWSER_CASES` must point to the exact generated TSV. For example in Nushell (replace paths as needed):

```nu
with-env {LAYOUT_BROWSER_CASES: '/tmp/sumie/browser-original/cases.tsv', LAYOUT_BROWSER_WALKS: '/tmp/sumie/walk-box.json'} {
  cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model --test browser_parity browser_fixture_walks -- --ignored --nocapture
}
with-env {LAYOUT_BROWSER_CASES: '/tmp/sumie/browser-original/cases.tsv', LAYOUT_BROWSER_WALKS: '/tmp/sumie/walk-alloc.json'} {
  cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model,alloc --test browser_parity browser_fixture_walks -- --ignored --nocapture
}
nu scripts/layout-browser/driver.nu compare $old $provenance /tmp/sumie/walk-box.json box-model /tmp/sumie/box-report.json
nu scripts/layout-browser/driver.nu compare $old $provenance /tmp/sumie/walk-alloc.json 'box-model,alloc' /tmp/sumie/alloc-report.json
```

For expanded cases replace the manifest, TSV and provenance together, and run both modes anew. Compare errors on feature-mode/TSV mismatch, missing/duplicate/nonfinite/wrong-shape records, any walk-to-walk inequality, or a browser-vs-walk difference greater than one CSS pixel. It writes the report and prints individual differences; errors are nonzero. Browser, real Rust walks, quality gates and mutations remain outstanding; unsupported CSS is documented separately in the core slice.
