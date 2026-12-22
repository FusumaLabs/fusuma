# Q9: paired offscreen GPU tail fixture

This opt-in experiment compares two **Sumie revisions**, not Sumie against Vello and not whole-gallery performance. It drives the same 640×360 text/path scene with a fixed 40-frame warmup and changing text size/path position. Each recorded sample starts immediately before scene commands and ends after `flush()` and a blocking `device.poll(wait_indefinitely())`; a device-health check follows the timed interval. The result is **CPU wall time through GPU queue completion**, including CPU work, scheduling, submission and waiting. It is not a GPU timestamp, compositor present, end-to-end frame latency, or a zero-copy claim. Setup, readbacks, checksums and output are outside the timed interval. The script retains every frame sample and per-frame deltas of path/glyph hits and misses, atlas rotations, staged bytes and draw submissions; those counters have the bounded definitions in `GpuTrace` and do not account for every queue submission or allocation.

Before timing, each arm must independently pass the required-adapter `q9_cpu_gpu_fixture_pixel_parity_required_adapter` test from its **same executable**. It compares all 96 phases of the identical path/text fixture to a CPU renderer with runtime text enabled, after GPU completion and readback. The existing Sumie policy applies: bit-exact for an exact-blend device, otherwise four-channel mean strictly below 0.5/255. The two parity receipts must have identical CPU and GPU aggregate checksums, threshold mode and actual adapter metadata, and each timed process's adapter metadata must match its parity receipt. A failed blend probe, missing adapter, failed readback or mismatch aborts; the runner retains parity stdout/stderr in schema-2 successful artifacts. Metadata matches do not distinguish physically separate adapters with identical descriptions. Parity is untimed and is not presentation or a GPU timestamp.\n\nTwo additional full-image rolling-64 checksums are taken after warmup and after the final measured frame and must match across every process. A failed/empty readback aborts; per-frame readbacks are forbidden by a counter assertion. The checksums are not cryptographic and do not inspect intermediate timed frames; the 96-phase parity is a separately redrawn correctness gate, not a readback of those timed frames. The fixture identifier, dimensions, warmup count, frame count, actual adapter/backend/driver identity and source fixture SHA-256 must match across all runs. Build reproducibility, independent visual/conformance checks and checksum collision risk remain separate concerns.

## Controlled execution (not performed by this patch)

Use two clean, frozen, independently prepared source trees that both contain byte-identical copies of `crates/sumie/tests/gpu_tail.rs` and the same `Cargo.lock`. Build the ignored test binary in **release** mode with locked, offline Rust 1.90, serializing heavy work and using no more than two Cargo jobs. Capture actual build commands, logs, rustc identity, tree state, lockfile, fixture and executable digests independently; do not infer a binary's provenance from its name. For each arm the specific command to attest is:

```text
cargo test --locked --offline --release -p sumie --features gpu-profile --test gpu_tail --no-run
```

Find the exact test executable produced by that command. Keep a separate JSON manifest per arm, outside the source trees. Its exact fields are shown below; each digest is lowercase SHA-256 and `rustc_vv` is the complete, trimmed output of `rustc -Vv` (including embedded newlines). Fill these with **observed** values from the actual build, not placeholders:

```json
{"schema":1,"source_clean":true,"source_commit":"<full commit>","lock_sha256":"<sha256>","fixture_sha256":"<sha256>","executable_sha256":"<sha256>","rustc_vv":"<actual rustc -Vv>","command":"cargo test --locked --offline --release -p sumie --features gpu-profile --test gpu_tail --no-run"}
```

The manifests are operator **attestations**, not signed build proofs. The runner compares them against clean source trees and actual files before starting, retains their contents and hashes, and rechecks source HEAD, clean state, lockfile, fixture, executable, manifest and rustc after the sweep. It cannot prove the executables were actually built from the claimed trees, that ignored/generated inputs were unchanged at build time, or that a transient mutation did not occur. Freeze the builds and independently review provenance before using results as evidence. Never compare two different fixture versions or lockfiles as if they were the same workload.

A quiet-run authorization and AC power are required separately. Check at least 20 GiB free on all involved filesystems before starting, and put an **independent continuously supervised** process-tree disk guard in place to stop the run below 16 GiB. The runner checks these thresholds only at startup and between processes; it cannot stop a long process if the threshold is crossed within that process, and has no per-process hang timeout. The external supervisor must stop the whole process tree on a disk-floor breach or hang. Do not start it without that supervisor. Keep an absolute 14 GiB floor. No competing builds or other GPU work. Record three one-minute load checks at or below 2.0, spaced by at least 30 seconds; the final check must be no more than two minutes before execution. Retain a JSON attestation outside the source trees, for example (supply real observations):

```json
{"schema":1,"on_ac_power":true,"no_competing_builds":true,"external_guard_running":true,"external_guard_description":"<supervisor and process-tree stop method>","load_samples":[{"at":"<ISO 8601>","load_1m":0.0},{"at":"<ISO 8601>","load_1m":0.0},{"at":"<ISO 8601>","load_1m":0.0}]}
```

The values above illustrate the format and are not measurements. The runner validates structure, load bounds and timestamp spacing/freshness but does not independently measure AC, load, competing workloads or the external guard. Its checks and the flag below therefore require honest operator attestation, not just a successful command.

Once independently authorized, with an existing output directory and a new output filename outside either source tree:

```text
nu scripts/bench/gpu_tail.nu <source-a> <test-exe-a> <manifest-a.json> <source-b> <test-exe-b> <manifest-b.json> <preflight.json> <new-output.json> --pairs 20 --frames 300 --conditions-attested
```

The runner first runs the untimed required-adapter CPU/GPU parity process once per arm, rechecks preflight freshness, then launches isolated A/B then B/A processes in alternating pairs; pairs must be even. It retains parity receipts, raw process stdout/stderr, ordered samples, runner fingerprint and metadata, plus pooled nearest-rank median, p95, p99 and max. A process, protocol, provenance, adapter, endpoint checksum, disk or source-state failure prevents writing the final artifact. Treat the pooled tail as a descriptive distribution under the reported host load, not independent samples or a confidence interval. Inspect process-level and pair-level variation before claiming an improvement; collect enough independent sessions and retain the underlying raw output. The live resource guard must also cover the build phase.

## Checks for the instrumentation

`nu scripts/tests/test_gpu_tail.nu` exercises synthetic parser/statistics, parity-protocol errors, malformed data, adapter and image mismatch, build-manifest mismatch, and load-attestation checks without starting a GPU or Cargo. Run `cargo test --locked --offline --release -p sumie --features gpu-profile --test gpu_tail parity_threshold_rejects_empty_length_and_pixel_mutations -- --exact` as a non-GPU comparator regression. The required-adapter parity test and ignored timed fixture still require compilation and explicit GPU execution under the appropriate slot; the Nu tests do not establish that the Rust fixture builds or that either GPU arm works. Run the existing GPU/conformance tests and the project's required gates separately before treating any revision as verified. Never release based on this fixture alone.
