# LAY-04 / Q10 browser layout fixture

This isolated source slice adds `crates/fusuma-ui/tests/browser_parity.rs` and preserved fixture data; it does not add a browser driver or claim a completed browser parity run. The original Chrome 154 user-agent token / DPR 2 capture covers only the 10 cases in `scripts/layout-browser/fixtures.json`. Its exact raw result, provenance, generated HTML and TSV are in `scripts/layout-browser/captures/`; manifest SHA-256 is `5373db2d34fddb39d92ea08bb824aa849c0c7f48647d3f52ac69d6f923436168`. Full Chrome build was not separately recorded. Source base of the capture was `abb87e18ac332679507f273c8929e3b1f1879b64`, not this patch; no pixel or new browser result is inferred.

`fixtures-expanded.json` preserves those ten case definitions and proposes ten additional row/wrap/flex cases, including exact fit, a one-pixel overflow, and 0.24%/0.25% half-pixel thresholds. **No browser capture exists for the expanded manifest.** The preserved Chrome data must not be used as if it covered those ten cases. Intrinsic/text content, wrapped percentages, RTL, margins, grid/minmax, non-start alignment and fractional flex weights are outside this fixture, not passed cases.

The supported nonwrapping fractional-percentage edge lacked direct Rust replay assertions. New cases independently specify a 200px row: 0.01% -> 0.02px -> 0, 99.99% -> 199.98px -> 200, 0.24% -> 0.48px -> 0, and 0.25% -> 0.5px -> 1 under Fusuma's documented integer half-up policy. The 50px sibling in the small-width cases checks the resulting x position. Both walks have assertions; they have **not** been run, and the expected integers are not browser measurements. CSS browsers may retain subpixels; only a genuine future capture can establish whether the existing one-pixel envelope holds. Wrapped-row percentages remain a separate established legacy limitation (`Length` documentation and `regression_fractional_half_percent_in_wrapped_flow_keeps_legacy_size`); this slice does not change it.

The Rust fixture adds direct assertions for four captured integer cases, plus two mathematically specified wrap cases that are **not a Chrome capture**. Both the toolkit and standalone `tsubo::tree` walks are asserted exactly. Its ignored external-output test accepts TSV and emits both walks plus the exact TSV and feature mode. The comparison driver is a separate Nushell-only work item; Python or shell scripts are forbidden by the repository workflow rule.

No local Cargo, real browser capture or comparison was run for this source slice. With explicit owner authorization and disk/build slot, run offline on a suitable owned target:

```text
cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model --test browser_parity regression_q10_ -- --nocapture
cargo test --locked --offline --release -p fusuma-ui --no-default-features --features box-model,alloc --test browser_parity regression_q10_ -- --nocapture
```

Then use a separately verified Nushell driver for capture identity, matching TSV, individual rect comparisons, actual browser replay and explicit unverified errors. A one-CSS-pixel browser envelope must never relax the existing walk-to-walk requirement; these start-aligned cases require both walks to match exactly. Resolve any Rust or browser discrepancy without changing the saved capture or existing tolerance, run mutations and quality gates, and record proof before claiming parity. No performance numbers.
