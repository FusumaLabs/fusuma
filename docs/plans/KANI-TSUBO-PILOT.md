# Tsubo definite-fill Kani pilot

**Status: prepared, not yet run.** The manually dispatched GitHub-hosted
`Kani Tsubo definite fill` workflow installs Kani 0.63.0 on a disposable Linux
runner, fetches locked workspace inputs, and checks a full expected SHA against
the checkout. Its verdict is separate from tests, MSRV and release gates. Gitea
has no qualified runner and reports unavailable, not success. The initial workflow
must first be reachable from the default branch before it can be manually
triggered by GitHub.

The harness invokes the private `distribute_definite_fill` used by `Wrap::widths`,
not a copy. It symbolically considers three fill-track weights each from 0 to 7,
with positive total, and initial room from 0 through 255. It checks every assigned
width and the leftover are at most the initial room, and their sum plus the leftover
is exactly the initial room. Total weight is constructed from the same three
weights, as at the production call. The loop-unwind limit is 16; Kani must discharge
unwinding assertions for a successful verdict. Those ranges are *proof assumptions*,
not production limits. No conclusion is made for larger values, other track counts,
track rounding quality, or a future extended-grid scratch interface. A proof of
conservation also does not replace independent CSS or pixel checks.

On an approved disposable Linux runner, run the workflow on the qualified ref with
`expected_sha` set to its full commit. To reproduce outside the workflow, install
`kani-verifier` version 0.63.0, run `cargo kani setup`, fetch with `cargo fetch
--locked`, then invoke `nu scripts/ci/kani_tsubo.nu <full-commit>` from a clean
tracked checkout. The driver requires the named harness to run and a successful
Kani verdict. Pin/toolchain availability and solver runtime remain to be verified
on the hosted runner; neither passing script controls nor a compiled harness is a
proof result.
