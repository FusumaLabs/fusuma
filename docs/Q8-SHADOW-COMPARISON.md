# Uniform-shadow exact capture comparison

This tool checks **retained CPU captures**, not a renderer run. It is pinned to
`crates/sumie/tests/shadow_uniform_snapshot.rs` with SHA-256
`f21f4ace542506c4f779785214fa26d23cf40794e68eee5ede34f8e2b0c429c5` at
`36a79e3`. It does not build, start a process under test, contact a GPU, or
claim visual acceptance. Use a separately authorized build/capture slot and
keep captures, executables, source copies and results outside Git.

## Capture, separately from comparison

1. Prepare frozen baseline and candidate source trees, including the identical
   pinned fixture. Record each full 40-character commit and a SHA-256 fingerprint
   of the complete source/build-input snapshot (including dirty and untracked
   inputs). Save the fixture source from each tree. The fingerprinting method and
   its retained input manifest are operator evidence; the comparator cannot
   reconstruct or certify them. Do not equate the source commit with a clean tree.
2. With the **same** machine, Rust toolchain, target, feature set, profile and
   invocation, build the test executable from each frozen tree. Retain separately
   named copies of the actual executables and independently record their SHA-256s.
   Preserve build logs and how each executable was tied to its source. Use the
   exact same candidate executable for the negative capture. The checker verifies
   each supplied executable's bytes, not its claimed origin.
3. Run only `capture_uniform_shadows_for_exact_comparison` in each executable,
   with `--ignored --nocapture` (the libtest output must contain its test name and
   the successful single-test summary). Capture all stdout to distinct baseline,
   candidate, and negative files. Ensure `SUMIE_SHADOW_NEGATIVE_CONTROL` is
   **unset** in the baseline and candidate process environments and **set** in
   the negative process environment. Record the full environment, process exit
   status and capture commands separately. Do not truncate or filter `FRAME`
   records. The manifest's normalized `command` must be the same for all three,
   contain `shadow_uniform_snapshot`, `--ignored`, and `--nocapture`; use the
   common executable basename when captures reside in different directories.
4. Copy and hash the full stdout files, fixture source files, and binaries. Record
   full `rustc -vV`, target, features, profile, normalized command and machine
   identifiers in the manifest as strings. `features` should state explicit
   features and whether defaults were enabled; `machine` should identify the
   capture environment. The comparator requires these values to match across
   runs, but cannot independently establish them.

Example manifest (all placeholders **must** be replaced, hashes lower-case):

```json
{
  "schema": 1,
  "width": 40, "height": 40,
  "formats": ["rgba8", "rgb565"], "frames_per_format": 144,
  "probe_encoding": "rgba8",
  "baseline": {
    "source_commit": "<40 hex>", "source_tree_sha256": "<64 hex>",
    "fixture_path": "/owned/baseline/shadow_uniform_snapshot.rs", "fixture_sha256": "<64 hex>",
    "executable_path": "/owned/baseline/shadow_uniform_snapshot", "executable_sha256": "<64 hex>",
    "capture_path": "/owned/baseline/stdout.log", "capture_sha256": "<64 hex>",
    "rustc_verbose": "<full rustc -vV>", "target": "<target>", "features": "<features and defaults>",
    "profile": "<profile>", "command": "./shadow_uniform_snapshot --ignored --nocapture",
    "machine": "<machine and environment>", "negative_control": false
  },
  "candidate": { "...": "same fields, candidate paths and fingerprints", "negative_control": false },
  "negative": { "...": "same fields, negative capture; candidate executable and source", "negative_control": true }
}
```

This abbreviated JSON illustrates the schema and is **not** a runnable manifest:
expand every field in `candidate` and `negative`. Commit and source fingerprint
may differ between baseline and candidate. The candidate and negative control
must claim the same commit, source fingerprint and executable hash. The
executable paths may differ if their bytes match.

## Compare

```sh
nu scripts/shadow_uniform_compare.nu /owned/manifest.json > /owned/comparison.json
nu scripts/tests/test_shadow_uniform_compare.nu
```

The first command exits nonzero without a result on missing or inconsistent
provenance, invalid file hashes, a failed/incomplete test log, wrong dimensions,
format/order/count/identity, malformed pixels, or **any** baseline/candidate
pixel difference. It checks all 288 captures (144 per target), each 40×40
four-byte RGBA values as returned by `Probe`, including the RGB565 target's
expanded RGBA values. It compares all pixel bytes rather than only hashes.
The candidate-vs-negative comparison requires exactly the fixture's single
pixel change at RGBA8 `(0,0)` in the first case, from `ebdccdff` to `000000ff`;
any other difference fails. Successful JSON records the manifest, tool and
capture hashes and the supplied provenance. The synthetic test generates fake
pixels and a fake executable solely to validate the checker; it is not rendering
or proof that any real baseline, candidate or negative capture was run.

Even a passing result establishes only the comparison of the supplied logs.
File hashes do not independently prove source-to-binary provenance, process
exit status, environment, compiler flags, machine identity, or that the logs
were generated by the claimed executable. Those require retained, independently
reviewed build and capture evidence. This fixture is CPU-only, covers uniform
shadows for its enumerated shapes/casts/clips, and does not establish GPU parity,
presentation correctness, asymmetric-shadow behavior, or performance.
