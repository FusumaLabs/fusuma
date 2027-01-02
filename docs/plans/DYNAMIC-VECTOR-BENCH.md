# ENG-07: stable versus changing vector paths

A separate [streaming host-stage diagnostic](DYNAMIC-VECTOR-STAGES.md) records CPU coverage, splitting, cache admission and atlas queue-write observations; it is not a matched frame benchmark.

**Status: harness implemented; parity, threshold-control and counter receipts exist on the local host; no matched cohort benchmark has been run.** This fixture is independent of the gallery and makes no performance claim. Sumie and Vello receive the same prebuilt path slices, count, order, colours, background, and target dimensions. Six cases draw eight unchanged UI rectangles and 32 tiny paths or four larger 36-command sawtooth paths: stable, a 32-phase cycle, and a nonrepeating stream of up to 32,768 deterministic phases. The first phase is identical across all three. Every case gets a fresh renderer and 32 warmup frames; the stream's measured phases do not repeat its warmup inputs. Cycling is a warm-cache workload, not a stand-in for an unlimited stream. Every full frame clears and redraws: this is a raster/cache workload, not retained UI, SVG parsing, animation input, scene construction, or a displayed-frame-latency measurement. Precomputation is outside the timed interval for both engines. The source-only reconciliation base is `21e565e7b2b5a9164289c00a8468bd63dfb0f78b`; the `draw_lent_image`/hosted-GPU-surface path is intentionally **not exercised**: these are path-only frames with no hosted texture. Tectum producer rendering, texture registration, viewport sampling, host surface damage and camera integration require separate end-to-end measurements.

## Required acceptance

1. Run `regression_dynamic_fixture_changes_geometry_and_keeps_counts` and `regression_fixture_cpu_pixel_parity`, then (with a required adapter) `regression_fixture_gpu_pixel_parity`; check every phase. Whole-image RGB mean must be <2/255, any 32-pixel tile mean <=16/255, no more than 2% of pixels differ by >10 in any RGB channel, alpha is exact. These are existing oracle diagnostic thresholds, not a promise of bit equality. Never relax a failure to obtain a result. Because every parity run exercises those budgets only on images that already pass, the same fixture holds failure controls for each of them: identical images and each budget's inclusive edge are accepted, and a whole-image mean of exactly 2, one extra pixel over the 2% ratio, one 32-pixel tile one level over 16, and a single non-exact alpha byte are each rejected by name (`regression_parity_*`). A control also pins the renderer-side assumption behind the cross-process rule: rendered bytes for a scene do not depend on the frames before it, and the first 32 phases of the streaming cases are not collapsed into repeated images (`regression_fixture_cpu_checksums_are_history_independent_and_distinct`). GPU parity constructs Sumie and Vello on the **same actual device and queue**, preserving Sumie's device-health callbacks. It emits a shared-device adapter marker only after all phases and health checks pass; the runner and artifact audit require that marker and match its metadata to every separately timed process. Identical metadata cannot uniquely identify physical adapters across processes.
2. Release test executable on the same toolchain/tree, matching build features. `VECTOR_MODE=cpu` forces lazy Vello's frame to complete using `pixel(0,0)` inside the timer for both renderers. `VECTOR_MODE=gpu` measures completion through a full GPU-to-GPU presentation copy and `Device::poll` for the precise returned submission index; Vello records its copy with draw whereas Sumie submits an extra copy. The unpublished oracle's additive `present_checked` returns recording failure or the submitted index and attempt count; the benchmark rejects a failed or retried recording, a poll error, or a status other than a completed wait. Existing `present` still discards that outcome. Wgpu submission itself does not report asynchronous validation/device errors, so a completed wait alone is not proof of their absence; the GPU parity gate and device/validation diagnostics remain necessary. Each timed GPU frame copies exactly 320×192×4 bytes into a fresh-per-case, same-format offscreen destination; Vello records the copy in the draw encoder and Sumie uses an extra queue submission. At `73b1fde`, desktop `Shown::present` also copies Sumie's composed target to its acquired surface and calls present, but this fixture does **not** acquire/present a swapchain or sample a lent producer texture. The offscreen target has COPY_SRC for untimed parity readback, which can differ from a window surface allocation. This is host-synchronized offscreen completion, not a GPU timestamp or display latency. GPU checksums are from separately redrawn readback frames outside timing, not a capture of the timed target. The separate fresh-renderer counter pass now enqueues the same offscreen copy and waits on its exact submission for every warmup and measured frame; Sumie's trace counters cover renderer operations, not this external copy submission.
3. For a linked CPU/GPU cohort, use `scripts/bench/dynamic_vector_cohort.nu` as described below, with the exact same GPU-feature executable for all arms. The existing per-mode `dynamic_vector.nu` and remote recipe below remain useful individually, but two independently run artifacts are **not** a counterbalanced cross-mode cohort. Both drivers preflight image comparisons over the complete measured trajectory; GPU parity reads the actual offscreen present destination after checked submission and wait. It alternates separate AB/BA process pairs, saves all frame samples and process ordering/load, requires exact per-engine checksums for the first 32 phases across processes, rejects cross-engine input geometry mismatches, and compares actual wgpu-reported adapter metadata across cases and processes. The metadata is not proof of unique physical device identity on systems with indistinguishable adapter descriptions. It reports median of per-process medians, median of per-process nearest-rank p95, and median paired Sumie/Vello ratios. Run `nu scripts/bench/dynamic_vector.nu --audit <artifact.json>` to reparse raw process records, independently recompute each p95 and paired summary, and reject incomplete/changed AB/BA ordering, wait/copy/record counts, retries, per-frame geometry trajectories, or inconsistent checksums/adapter metadata. The output contains one geometry hash for each warmup and measured frame; the audit recomputes the trajectory hash and checks stable, 32-phase cyclic, unique-stream, and matching first-32-phase invariants. Each successful GPU frame logs a completion entry: for Vello it is the actual recording-attempt count; for Sumie the value 1 signifies its copy submission was waited on, not a count of internal draw submissions. A retry or failed wait aborts the process rather than generating a valid artifact. This is a self-consistency audit, not proof that an arbitrary artifact or binary is genuine. Raw results are authoritative; this is not a confidence interval. Record commit, toolchain/build flags, CPU/GPU names, OS, power/thermal conditions and other machine load alongside the artifact. Avoid running concurrently with full builds; qualify any shared-load noise.
4. Separately run the Sumie `gpu-profile` counter fixture and report path hits, misses, clipped and CPU-fallback counts, staged/uploaded bytes and draw submissions after warmup. Each case has a fresh renderer. Its instrumentation changes the workload; do not combine it with timing comparisons. Vello does not expose equivalent internal counters here. No optimization is justified until counter and matched baseline evidence identify the actual cost and the existing narrow-path API remains compatible.

## Cross-mode cohort procedure (unrun)

The cohort driver uses the same binary and input phases for CPU Sumie, CPU Vello, GPU Sumie and GPU Vello. It first runs the CPU parity test and the required-adapter shared-device GPU parity test (which also compares both GPU images with Sumie CPU), then alternates the four separate processes as `CPU-Sumie, CPU-Vello, GPU-Sumie, GPU-Vello` and the reverse. An even number of rounds is required. Each arm retains its raw process receipt, samples, first-32-phase checksums, full input-geometry trajectory and completion counters. The independent CPU and GPU negative controls check host-timer sensitivity and are excluded from summaries. The audit reruns the existing per-mode checks, matches cross-mode geometry/counts, validates ordering, invocation environment and shared source/lockfile/runner/binary fingerprints, and recomputes per-mode medians/p95 and within-round CPU/GPU ratios. Checksums are required to be stable within each arm, **not equal across CPU and GPU**; independently redrawn GPU parity permits bounded pixel differences.

After explicit authorization and the capacity checks below, build the exact test executable using the locked, offline, two-job Cargo command shown in the historical recipe below, adding `--jobs 2`. Preserve its **stdout JSONL without edits**, stderr and exit status outside the source tree. Refuse a nonzero build exit. The cohort now requires `--build-log` naming that stdout: it retains and re-audits the raw log, requires one successful `build-finished` record and exactly one `dynamic_vector_bench` test executable at the requested path, with `profile.test = true`, `opt_level = "3"`, and the `gpu` feature. The artifact manifest must point to `crates/vello-oracle/Cargo.toml` in the exact source worktree. Pass the binary selected from that JSON log, not a guessed target path. Then replace the separate per-mode driver loop with:

```text
nu scripts/bench/dynamic_vector_cohort.nu --source <clean-frozen-tree> --source-commit <full-commit> --binary <gpu-feature-release-test-executable> --expected-binary-sha256 <sha256> --pairs 20 --frames 128 --budget-ns 16666667 --control-delay-us 10000 --timeout 3600 --raw-dir <new-raw-directory> --output <new-json> --build '<exact build command>' --build-log <cargo-stdout-jsonl> --cpu-model '<CPU>' --adapter '<GPU, backend, driver>' --expected-adapter-hex '<actual-adapter-info-hex>' --conditions '<power, thermal and load>'
nu scripts/bench/dynamic_vector_cohort.nu --audit <new-json>
```

Startup requires at least 20 GiB free, AC power, no competing builds/GPU work, and three one-minute load checks at or below 2.0 at least 30 seconds apart. Independently supervise the whole process tree and stop below 16 GiB or on a hang; preserve the absolute 14 GiB floor. The cohort script does **not** independently enforce those conditions or a continuous disk guard. GNU timeout bounds each child; its raw receipt is written before parsing. Existing wgpu environment variables select the adapter; `--adapter` is an operator attestation, not a selector. Obtain the expected hex-encoded `AdapterInfo` from an independently inspected, required-adapter GPU parity receipt on the intended machine, and pass it with `--expected-adapter-hex`. GPU parity and each timed GPU process must report that exact metadata. Metadata cannot distinguish identical physical devices across processes. Hashes, clean-source checks and the self-reported Cargo JSONL do not prove source-to-binary provenance: the log can be fabricated, an artifact marked fresh can originate in a warm target, and the runner does not observe the build process. Review the independently retained build stderr, exit status, build conditions and machine observations; use a trusted, exclusive target. Timestamps/order are not trusted attestation. The 16 MB JSONL limit is deliberate; exceeding it fails closed rather than discarding messages.

Cross-mode ratios describe paired offscreen completion under the measured conditions. CPU completion forces the lazy frame with a pixel probe; GPU completion includes its offscreen presentation copy and submission wait. The workloads and completion boundaries therefore differ, and the ratios are neither GPU timestamps nor displayed-frame latency, deadlines, a confidence interval, or whole-gallery measurements. Parity is untimed and checksum readbacks are separate redraws, not captures of timed frames. The Q6 animated vector/text damage fixture remains a separate required gate, and this path-only cohort does not replace Q9's separate revision-to-revision GPU-tail workload.

Run `nu --no-config-file scripts/tests/test_dynamic_vector_cohort.nu` in the parent-owned test batch; it uses only synthetic protocol records and does not establish a renderer result.

## Exact-binary remote procedure (unrun; per-mode historical recipe)

Only run with an owner-assigned exclusive slot, at least 14 GiB free, no other heavy work, pinned existing dependencies and the final candidate source including any parent-integrated fixes. The driver requires a **clean committed source tree** at the explicitly supplied full commit, Nushell and GNU coreutils `timeout` on the remote host. Record `rustc -Vv`, `cargo -V`, machine/adapter/driver, power, load and run order. Use a distinct owned target directory and keep all output outside the checkout.

Compile **one GPU-feature release test executable** and use that identical executable in both CPU and GPU modes. Cargo JSON identifies the executable directly; never glob stale binaries. Example on the authorized host (set an owned, empty output directory first):

```nu
$env.CARGO_BUILD_JOBS = '2'
$env.CARGO_NET_OFFLINE = 'true'
$env.CARGO_TARGET_DIR = '/tmp/sumie/target-eng07-remote'
let out = '/tmp/sumie/eng07-remote-REPLACE-WITH-UNIQUE-RUN'
if ($out | path exists) { error make {msg: 'output already exists'} }
mkdir $out
let source = (pwd)
let commit = (^git rev-parse HEAD | str trim)
let build = (do { ^cargo test --offline --locked --release -p vello-oracle --features gpu --test dynamic_vector_bench --no-run --message-format=json } | complete)
$build.stdout | save ($out | path join 'build.jsonl')
$build.stderr | save ($out | path join 'build.stderr')
if $build.exit_code != 0 { error make {msg: 'build failed; see build.stderr'} }
let paths = ($build.stdout | lines | each {|line| $line | from json } | where {|x| $x.reason == 'compiler-artifact' and ($x.target.name? == 'dynamic_vector_bench') and ($x.executable? != null) } | get executable)
if ($paths | length) != 1 { error make {msg: 'expected exactly one benchmark executable in Cargo JSON'} }
let bin = ($paths | first)
let sha = (open --raw $bin | hash sha256)
{binary: $bin, sha256: $sha, commit: $commit} | to json | save ($out | path join 'binary.json')
let geometry = (do { ^$bin --exact regression_dynamic_fixture_changes_geometry_and_keeps_counts --nocapture --test-threads=1 } | complete)
$geometry | to json | save ($out | path join 'geometry.json')
if $geometry.exit_code != 0 or $geometry.stdout !~ 'test result: ok\. 1 passed;' { error make {msg: 'geometry regression failed or absent'} }
let present = (with-env {SUMIE_GPU_REQUIRED: '1'} { do { ^cargo test --offline --locked --release -p vello-oracle --features gpu --lib -- --exact gpu::present_tests::regression_checked_present_distinguishes_record_failure_and_submission --nocapture } | complete })
$present | to json | save ($out | path join 'checked-present.json')
if $present.exit_code != 0 or $present.stdout !~ 'test result: ok\. 1 passed;' { error make {msg: 'checked-present regression failed or absent'} }
let adapter = 'replace with actual GPU, backend and driver'
for mode in [cpu gpu] {
    let adapter_args = (if $mode == 'gpu' { [--adapter $adapter] } else { [] })
    let artifact = ($out | path join $"($mode).json")
    let raw = ($out | path join $"($mode)-raw")
    let result = (do { ^nu scripts/bench/dynamic_vector.nu --source $source --source-commit $commit --binary $bin --expected-binary-sha256 $sha --mode $mode --pairs 20 --frames 128 --budget-ns 16666667 --control-delay-us 10000 --timeout 3600 --raw-dir $raw --output $artifact --build 'record exact cargo command and rustc -Vv' --cpu-model 'replace with CPU' --conditions 'replace with thermal/power/load' ...$adapter_args } | complete)
    $result | to json | save ($out | path join $"($mode)-driver.json")
    if $result.exit_code != 0 { error make {msg: $"($mode) benchmark failed; see raw receipts"} }
    let checked = (do { ^nu scripts/bench/dynamic_vector.nu --audit $artifact } | complete)
    $checked | to json | save ($out | path join $"($mode)-audit.json")
    if $checked.exit_code != 0 { error make {msg: $"($mode) artifact audit failed"} }
}
```

The adapter string is a human receipt, **not an automatic adapter selector**. Select and record the actual required GPU backend with existing wgpu environment configuration, and preserve the JSON build log and console logs. Run the checked-present lib regression and all normal quality gates on the final candidate; the lib test above belongs to a separately built test executable and is not part of the timed binary.

The driver hashes the named executable against the externally supplied digest before and after the parity process, every AB/BA process and the negative control. It requires clean source at the specified full commit, records HEAD, lockfile, runner and executable fingerprints before and after the run, and aborts if they change. This intentionally rejects dirty worktrees rather than trying to identify an uncommitted build. This detects ordinary accidental drift, but is not attestation against a binary swapped and restored during execution and does not prove which sources produced a binary. Build logs, final source and binary receipts are still required. The output path and raw receipt directory are create-only; failed runs must not be presented as successful artifacts. Each started child writes a raw JSON receipt before parsing, including errors and available timeout output. Preserve those receipts and shell/CI logs for failures.

The separate negative-control process runs the **same Sumie binary, geometry, completion and checksums**, but sleeps after each measured frame's actual completion and inside its host timer. Every delayed sample must be at least the injected delay, and each case's median must exceed the corresponding first undelayed Sumie process median by at least half the injected delay; otherwise the run is rejected as insensitive or too noisy. It does not enter the AB/BA statistics. It tests sensitivity to known host delay, not GPU timestamps, raster correctness or sensitivity to every realistic regression; thermal/load drift can trigger a justified rejection. Keep its raw output and investigate, rather than weakening the threshold.

`budget_by_process` counts measured completed-frame elapsed times **strictly greater** than the requested hypothetical budget. Warmup and the negative control are excluded. There is no periodic scheduler, target presentation, frame timestamp, swapchain, deadline, missed-vsync or input-to-photon observation. Therefore these counts are **not missed deadlines or dropped frames**, and cannot establish Q6 host-deadline behavior. The benchmark has changing vector geometry but no text or partial-damage correctness gate: Q6's independent animated vector/text split-damage-vs-full-redraw CPU/GPU fixture must be run separately on the final exact tree. Neither fixture alone proves the other's behavior.

## Local parity and counter receipt (no timing)

On this tree (`2cedf343`, plus an uncommitted change to
`crates/vello-oracle/tests/dynamic_vector_bench.rs` only) the required geometry, CPU parity and
shared-device GPU parity tests each selected **1/1** and passed, and the whole test target ran
**15 passed / 3 ignored / 0 failed** with `SUMIE_GPU_REQUIRED=1` (no skip, no GPU error or device
loss). GPU parity compared Sumie and Vello against a Sumie CPU reference over every phase: 1 per
stable case, 32 per cyclic case and 160 per streaming case. The adapter marker decodes to
`AdapterInfo { name: "Apple M4 Pro", vendor: 0, device: 0, device_type: IntegratedGpu,
backend: Metal, subgroup_min_size: 4, subgroup_max_size: 64, transient_saves_memory:
Some(true), .. }`; its hex form
`41646170746572496e666f207b206e616d653a20224170706c65204d342050726f222c2076656e646f723a20302c206465766963653a20302c206465766963655f747970653a20496e74656772617465644770752c206465766963655f7063695f6275735f69643a2022222c206472697665723a2022222c206472697665725f696e666f3a2022222c206261636b656e643a204d6574616c2c2073756267726f75705f6d696e5f73697a653a20342c2073756267726f75705f6d61785f73697a653a2036342c207472616e7369656e745f73617665735f6d656d6f72793a20536f6d652874727565292c206c696d69745f6275636b65743a204e6f6e65207d`
is the `--expected-adapter-hex` a later cohort run on this machine must supply. The fixture control
and the four budget controls above were mutation-checked: weakening the mean or tile budget,
widening the pixel ratio or per-pixel limit, and deleting the alpha assertion each make a named
control fail.

The separate `gpu-profile` binary (built with
`--features gpu-profile`, same release test profile) ran `profile_vector_counters` in its own
process on the same adapter, 32 warmup and 128 measured frames per case:

| 128-frame case | hits / misses | clipped / CPU fallback | atlas writes / bytes | sent bytes | draw submits / runs |
|---|---:|---:|---:|---:|---:|
| tiny stable | 4096 / 0 | 0 / 0 | 0 / 0 | 0 | 128 / 256 |
| tiny cycle | 4096 / 0 | 0 / 0 | 0 / 0 | 4,784,128 | 128 / 256 |
| tiny stream | 0 / 4096 | 0 / 0 | 4096 / 885,120 | 5,849,472 | 128 / 256 |
| large stable | 512 / 0 | 0 / 0 | 0 / 0 | 0 | 128 / 256 |
| large cycle | 512 / 0 | 0 / 0 | 0 / 0 | 3,076,096 | 128 / 256 |
| large stream | 0 / 512 | 0 / 0 | 512 / 711,912 | 3,719,912 | 128 / 256 |

These counts match the earlier `dbe041d8` host-stage receipt exactly, so the admission behaviour
is unchanged across those revisions; `staged_pixels` and `staged_bytes` were 0 in every case.
The same pass printed `STAGES` wall-clock intervals, which are **not** reported here: the
one-minute load was 8.2 during the GPU parity run and 13.2 during the counter pass (above the
protocol's 2.0), so those intervals and everything else timed are unqualified. `scripts/tests/test_dynamic_vector.nu` and
`scripts/tests/test_dynamic_vector_cohort.nu` (synthetic protocol records only) passed, and scoped
strict Clippy over the test target with `--features gpu` was clean.

What remains open: no AB/BA cohort, no raw per-frame samples, no negative control and no CPU/GPU
or Sumie/Vello ratio exist for this tree, because the quiet-host precondition was not met and the
source was not committed (the cohort refuses a dirty worktree, and this receipt's binary is
therefore not frozen-source provenance). Parity here is diagnostic tolerances, not bit equality;
the counter pass is instrumented and its intervals are separate host observations.

No public production renderer change is required. The exact compile, execution, parity, result and gating evidence will be recorded only after the parent authorizes a build slot. Neither screenshots nor generated artifacts go in Git without review.
