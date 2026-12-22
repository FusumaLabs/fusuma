# Astra native evidence: Q16, Q19, Q17 operator handoff

**Source audit:** `8944939e126a49c4f3651b609c65c106577c8c11`. No builds, captures,
external-font runs, or timing runs were performed for this handoff. The commands
below are for a separately authorized operator. Repeat the source/feature checks
on the parent-selected final commit if it differs; don't relabel runs from one
commit as evidence on another. Keep these findings open until reviewed evidence
exists or the owner explicitly defers them.

| Finding | What can run once provisioned | What still blocks closure |
|---|---|---|
| Q16 | Live desktop scale and draw-attempt diagnostic; 25-case offscreen CPU comparison; receipt byte check | Visible desktop and actual DPI factors, frontmost screen capture plus independently linked backing capture, five-case controlled live scene and selected-face evidence, 25 retained comparisons, reviewer |
| Q19 | Pinned local asset check, four real-font targets, synthetic harness controls | Six approved input files, ImageMagick/HarfBuzz binaries, physical Metal slot, same-process adapter evidence, selected-strike/placement/resampling and independent COLRv1 coverage |
| Q17 | Required-adapter parity followed by one matched four-arm release cohort and artifact audit | Exclusive machine and warm build slot, original successful Cargo JSONL, independently inspected target adapter, capacity/load/power and raw receipts |

## Shared preflight

Use a clean detached worktree at the **independently selected** full SHA, not a
moving branch. Record `git rev-parse --verify HEAD`, clean `git status --porcelain=v1
--untracked-files=all`, `rustc -Vv`, `cargo -V`, `nu --version`, target/architecture,
OS and lockfile SHA-256. Use Nushell 0.116.1, the owner-selected compatible toolchain
(workspace MSRV 1.90), approved offline Cargo inputs and an exclusive warm
`CARGO_TARGET_DIR` outside the source tree. Refuse compiler/runner or profile
overrides unless explicitly part of the reviewed configuration. Use locked/offline
Cargo and two jobs. Do not warm, provision, or clean other worktrees from this
procedure. Record GPU environment and actual adapter separately; clear
`FUSUMA_Q2_PROBE` for timing and non-probe tests. Save outputs and exit statuses
create-only outside the source tree, including failed attempts. Select executables
from the real Cargo `compiler-artifact` rows, not a glob or yesterday's build;
record their SHA-256 before/after use. On a new head, rebuild and recapture.

Approximately 6 GiB free on the audit host rules out any heavy local execution.
Use the parent's allocated slot and independent process-tree/disk guard; free
space is not a reservation. Q17 has the stricter start conditions below. Do not
route an untrusted ref onto an owned runner. The [manual native Mac
workflow](../../.github/workflows/native-mac-focused.yml) is hosted `main` only
and runs `fusuma-anim` CPU tests; neither it nor the ordinary macOS/lavapipe CI
jobs demonstrate physical display or Metal. A green run is a separate gate.

## Q16 — native presentation and the 25-case backing comparison

On the authorized graphical OS, first build and retain the output separately:

```nu
^cargo build --locked --offline --jobs 2 --release -p fusuma-showcase-desktop --bin fusuma-showcase-desktop --features q2-label-probe --message-format=json
^cargo test --locked --offline --jobs 2 --release -p fusuma --features sumie,text,fonts-fusuma --test hosted_label_complete_ink -- --test-threads=1 --nocapture
```

For the first command retain stdout JSONL and stderr; take the executable from
the `fusuma-showcase-desktop` binary artifact. For the second expect **seven**
passing CPU tests at the audited SHA, including one test which asserts 25
role/string/theme-scale cases. This fixture uses `Theme::FUSUMA`, selects the
Fusuma preset, compares origin-normalized nonempty ink and does not export PNGs,
selected face, or per-case counts on success. See
[`hosted_label_complete_ink.rs:9–104`](../../crates/fusuma/tests/hosted_label_complete_ink.rs#L9-L104).

In the visible session, run those built desktop bytes directly. Keep each
launch/capture separate; `$desktop` is the independently selected executable.

```nu
with-env {FUSUMA_Q2_PROBE: 'scale:100'} { ^$desktop --pixels rgba8 --size 1600x1000 }
# After closing that process, repeat as needed for this diagnostic:
with-env {FUSUMA_Q2_PROBE: 'scale:150'} { ^$desktop --pixels rgba8 --size 1600x1000 }
```

Navigate to Typography and show the Title card; retain matching `Q2 host`,
`Q2 gallery frame`, `Q2 gallery label draw_attempt` and present-attempt lines.
Changing `scale:` changes **app text scale**, not OS DPI. Switch DPI using real
system settings where available. Record the observed **winit ratio** and its
actual monitor; the window may be fitted to the screen, and requested geometry
isn't evidence of observed geometry. Preserve physical display/window pixels,
logical size, compositor, OS version, time and actual pixel backend. At each
achievable 100/125/150/175/200% **host** factor, preserve an independent OS capture
while stationary and while moving; preserve the matched app backing separately,
with the process/window/frame linkage and actual face/em. A screen capture alone,
internal screenshot, or `Presented` log cannot be substituted for the other
side. Use the approved OS/compositor capture method; obtain permission in advance
and capture only the controlled scene. On macOS, for example, use the built-in
`^screencapture -x -D $display_number $stationary_png` and have the operator use
that same display with a **new** output while moving the window. Verify display
number, actual foreground pixels, timing and original image independently; the
command takes an OS screenshot, not a backing image. An unexposed or unverified
OS factor is `unavailable` (open), not a 100/200% pass or a theme override.

**Current instrumentation limit:** the gallery diagnostic filters to the existing
`Inter Bold: titles` string and prints requested style/clip, not selected
face or pixels ([`examples/gallery/src/lib.rs:3073–3126`](../../examples/gallery/src/lib.rs#L3073-L3126)).
The host prints dimensions/attempts, not an image dump
([`fusuma-platform-desktop/src/lib.rs:985–1019`](../../crates/fusuma-platform-desktop/src/lib.rs#L985-L1019)).
These commands can collect Q2-like observations but cannot by themselves produce
complete Q16. Narrow next change: an opt-in diagnostic fixture (not production
paint changes) sharing the exact five rows and styles of the 25-case regression,
with nonempty original backing/ref/diff images, inset/crop registration, actual
selected face identity and a frame/window marker for correlation with independent
screenshots. Make it part of the selected committed candidate before building,
or disclose separately reviewed external instrumentation. Retain all five **theme**
scales separately regardless of which OS scales are available. No enlarging,
resampling, reusing duplicate screen captures or weakening the pixel oracle.

Use [Q16's protocol and schema](Q16-DESKTOP-PRESENTATION.md). `$receipt` and
`$artifacts` refer to the operator's external inventory and artifact directory;
`$expected` is supplied independently, not read from the receipt.

```nu
^nu --no-config-file scripts/ci/q16_presentation_receipt.nu $receipt $expected Cargo.lock $desktop $artifacts
```

`incomplete` is open even if the script exits zero. Even
`structurally-complete-unverified` needs a human to validate actual screen and
backing provenance, decode PNGs, identify exact displayed content and review all
25 differences. The checker validates a PNG signature, not image pixels or a
process launch ([`q16_presentation_receipt.nu:33–55,117–140`](../../scripts/ci/q16_presentation_receipt.nu#L33-L55)).

## Q19 — real pinned emoji and required physical Metal

Use the [pinned sources, sizes, blobs and license locations](Q19-EXTERNAL-EMOJI.md#inputs-and-redistribution).
Required inputs: the pinned CBDT/CBLC, COLRv1/CPAL and Google sbix files plus the
font OFL, distributor license and pinned artwork notice. Review all licenses
against the cited upstream copies; this audit did not fetch any. Supply six
distinct, canonical absolute regular file paths without symlinks. `$ofl`,
`$distributor`, `$artwork` and `$assets_receipt` are operator-supplied paths; the
three `Q19_*_FONT` vars below must refer to the same inputs for every run. Do not
substitute system Apple Color Emoji or include it in artifacts. Keep tools Git
(the expected 40-character blob IDs), `magick` with PNG support and `hb-shape`
(with `--no-glyph-names --no-positions --no-advances --utf8-clusters`) on PATH.
Retain versions and build metadata. Check `hb-shape` supports those switches,
not just its presence. On the audit host, version/help only confirmed HarfBuzz
15.0.0 lists all four switches and ImageMagick 7.1.2-35 lists its PNG delegate.
That verifies neither the font data nor the tool behavior on the run host.

```nu
^nu --no-config-file scripts/ci/q19_emoji_assets.nu verify $env.Q19_CBDT_FONT $env.Q19_COLR_FONT $env.Q19_SBIX_FONT $ofl $distributor $artwork out> $assets_receipt
^nu --no-config-file scripts/ci/q19_emoji_assets.nu recheck $assets_receipt
^cargo test --locked --offline --jobs 2 --release -p sumie --features bitmap-color --test external_emoji
^cargo test --locked --offline --jobs 2 --release -p sumie --features bitmap-color --test external_emoji external_emoji_cpu -- --ignored --exact --nocapture --test-threads=1
^cargo test --locked --offline --jobs 2 --release -p sumie --features bitmap-color --test external_emoji external_emoji_exact_bitmap_pixel_oracle -- --ignored --exact --nocapture --test-threads=1
^cargo test --locked --offline --jobs 2 --release -p sumie --features bitmap-color --test external_emoji external_emoji_variation_and_zwj_diagnostics -- --ignored --exact --nocapture --test-threads=1
# On the separately authorized physical Mac:
with-env {WGPU_BACKEND: metal, SUMIE_GPU_REQUIRED: '1'} { ^cargo test --locked --offline --jobs 2 --release -p sumie --features bitmap-color,gpu --test external_emoji external_emoji_gpu_required -- --ignored --exact --nocapture --test-threads=1 }
^nu --no-config-file scripts/ci/q19_emoji_assets.nu recheck $assets_receipt
```

Stop on any nonzero result, changed bytes, or wrong test count. The first Cargo
command expects **3 passed, 4 ignored**, not one; the following exact-filter
commands each require **one passed**. The bitmap pixel oracle needs only CBDT and
sbix, unlike the CPU/GPU/VS targets, though stage all six files for the package
of evidence. Without `bitmap-color` the entire test target is cfg-elided; absent
`gpu` with `bitmap-color` invokes an explicit panic in the same-named ignored
GPU test; neither is an acceptance pass. Fix the stale counts/asset-scope
wording in the Q19 plan, not the thresholds. The preflight records hashes of
notice bytes, not sufficiency; the tests pin bytes actually loaded, while
`hb-shape` reopens a path and does before/after check, not an atomic binding
([`external_emoji.rs:93–117,577–631`](../../crates/sumie/tests/external_emoji.rs#L93-L117)).

`Gpu::new` creates a wgpu descriptor **with** `.with_env()`; `WGPU_BACKEND=metal`
selects a backend, but device selection still occurs inside that call
([`sumie/src/gpu/mod.rs:587–629`](../../crates/sumie/src/gpu/mod.rs#L587-L629)).
Q19 starts a fresh `Gpu` for each font, logs only `exact_blend` and does not
check/report `Gpu::status()` explicitly. For physical-Metal evidence, verify the
actual adapter and backend **in each tested process/font**, plus native host
identity and no software fallback. A separate gallery process's adapter record
is insufficient. Narrow test-only fix before booking the physical slot: record
`gpu.device().adapter_info()` per font and assert clean `gpu.status()` after
readback; require the operator's expected Metal/non-software adapter for this
run, not unconditionally for other GPU diagnostics. A missing or mismatched
adapter (or loss) is a failure, not a widened tolerance. Current source already
fails adapter construction and requires nonempty chromatic output; retain the
exact-device equality or existing mean `<0.5` policy
([`external_emoji.rs:259–320`](../../crates/sumie/tests/external_emoji.rs#L259-L320)).

Successful commands are not full Q19 closure. The PNG oracle infers the first
usable exact integral candidate, white-composites and normalizes ink crop; it
can fail when no such strike exists, and cannot prove bearing placement, actual
private selection or resampling. Separate VS/ZWJ output may report unsupported
coverage even with one passing libtest; do not score it as a correctly rendered
ligature. Need actual selected glyph/strike, positions/advances, resampled and
transformed/strip GPU output, independent COLRv1 on the same bytes with existing
bound, and real monochrome/feature-disabled controls. Preserve failures and
report unsupported inputs; do not substitute another font or relax the bound.

## Q17 — one release binary, one matched CPU/GPU cohort

Allocate a quiet approved physical GPU host and exclusive warm target. Start
only with **at least 20 GiB free**, AC power, no competing heavy work, three
one-minute load readings at or below 2.0 at least 30 seconds apart, and a
separate whole-process-tree guard. Early stop below 16 GiB or on a hang; 14 GiB
is the hard floor. Record all readings, CPU/GPU/backend/driver, power, thermal
and input/load conditions. GNU coreutils `timeout` must be available as **`timeout`**
on PATH (BSD timeout or only a `gtimeout` command isn't enough for this driver;
no `timeout` was found on the audit host).
The given `--timeout` caps each child, not total wall time. These checks are
operator duties; the driver enforces GNU timeout but doesn't supervise disk,
thermal state or load ([`dynamic_vector_cohort.nu:168–185`](../../scripts/bench/dynamic_vector_cohort.nu#L168-L185),
[`dynamic_vector.nu:235–251`](../../scripts/bench/dynamic_vector.nu#L235-L251)).
Outside Linux, per-child `/proc/loadavg` receipts can be null; preserve approved
independent load readings instead of treating null as zero.

From the exact clean worktree, set `$out` to a new external evidence directory
and `$expected` independently. With the guards running, build only once for
both timing modes (do **not** enable `gpu-profile` for this binary):

```nu
let source = (pwd | path expand --strict)
let command = 'cargo test --locked --offline --jobs 2 --release -p vello-oracle --features gpu --test dynamic_vector_bench --no-run --message-format=json'
let build = (do { ^cargo test --locked --offline --jobs 2 --release -p vello-oracle --features gpu --test dynamic_vector_bench --no-run --message-format=json } | complete)
let build_log = ($out | path join build.jsonl)
$build.stdout | save --raw $build_log
$build.stderr | save --raw ($out | path join build.stderr)
($build.exit_code | into string) | save --raw ($out | path join build.exit)
if $build.exit_code != 0 { error make {msg: 'Q17 Cargo build failed'} }
let artifacts = ($build.stdout | lines | each {|line| $line | from json } | where {|row| $row.reason == 'compiler-artifact' and ($row | get -o target.name) == 'dynamic_vector_bench' and ($row | get -o executable) != null })
if ($artifacts | length) != 1 { error make {msg: 'Q17 needs exactly one benchmark executable'} }
let bin = $artifacts.0.executable
let bin_sha = (open --raw $bin | hash sha256)
```

Keep the original stdout unmodified, plus stderr and exit code; the runner
rechecks one successful `build-finished` row and the exact binary and manifest
paths, test target/profile, `opt_level = "3"` and feature `gpu`. Do not strip or
truncate output to fit the 16 MB input cap. The gate does not exclude
`gpu-profile` in a broader Cargo build; this recipe deliberately excludes it.
A useful hardening is to reject `gpu-profile` in the timing receipt before the
cohort and add the synthetic tamper control. Cargo JSON and file hashes are not
build/process attestation; a fresh artifact on a warm target must still have
trustworthy build provenance
([`dynamic_vector_cohort.nu:19–45`](../../scripts/bench/dynamic_vector_cohort.nu#L19-L45)).

Choose backend via reviewed wgpu environment before parity (e.g. on Mac,
`$env.WGPU_BACKEND = 'metal'`; for a Linux hardware Vulkan run select actual
vendor ICD, not lavapipe). `--adapter` is a label, not a selector. Both headless
Sumie and Vello constructors use `.with_env()`; required-adapter presence isn't
hardware proof. Record the geometry and checked-present regressions separately,
as well as the expected adapter for the **same 128-frame** parity trajectory:

```nu
$env.SUMIE_GPU_REQUIRED = '1'
$env.VECTOR_FRAMES = '128'
^$bin --exact regression_dynamic_fixture_changes_geometry_and_keeps_counts --nocapture --test-threads=1
^cargo test --locked --offline --jobs 2 --release -p vello-oracle --features gpu --lib -- --exact gpu::present_tests::regression_checked_present_distinguishes_record_failure_and_submission --nocapture --test-threads=1
let parity = (do { ^timeout --signal=TERM --kill-after=5s 3600s $bin --exact regression_fixture_gpu_pixel_parity --nocapture --test-threads=1 } | complete)
$parity | to json | save ($out | path join required-gpu-preflight.json)
if $parity.exit_code != 0 or $parity.stdout !~ 'test result: ok\. 1 passed;' or (($parity.stdout + $parity.stderr) | str contains 'SKIPPED:') { error make {msg: 'Q17 parity did not execute successfully'} }
use scripts/bench/dynamic_vector.nu [parity-adapter]
let adapter_hex = (parity-adapter $parity.stdout)
$adapter_hex | decode hex | decode utf-8
```

Expect one passing geometry test and one passing checked-present lib test. Before
timing, independently inspect the decoded `AdapterInfo` against the real host,
expected physical GPU/backend/driver and raw required-parity receipt. Don't
copy a random marker from a prior host or accept a software result. Required GPU
parity actually shares a device/queue across engines and logs its `VECTOR_PARITY_SHARED`
marker only after all phases and health checks
([`dynamic_vector_bench.rs:541–594`](../../crates/vello-oracle/tests/dynamic_vector_bench.rs#L541-L594));
metadata equality in later processes can't distinguish identical physical devices.

Set `$cpu_model`, `$adapter` and `$conditions` from the independent hardware/slot
record. Use new paths under the outside-tree output directory:

```nu
let raw = ($out | path join cohort-raw)
let artifact = ($out | path join cohort.json)
^nu --no-config-file scripts/bench/dynamic_vector_cohort.nu --source $source --source-commit $expected --binary $bin --expected-binary-sha256 $bin_sha --pairs 20 --frames 128 --budget-ns 16666667 --control-delay-us 10000 --timeout 3600 --raw-dir $raw --output $artifact --build $command --build-log $build_log --cpu-model $cpu_model --adapter $adapter --expected-adapter-hex $adapter_hex --conditions $conditions
^nu --no-config-file scripts/bench/dynamic_vector_cohort.nu --audit $artifact
```

The driver reruns CPU/GPU parity then runs 20 alternating four-arm rounds
(80 timed processes) plus two excluded delay controls; no need to run independent
per-mode timing loops. Keep raw records, original build logs, audit output,
conditions and host observations. Missing marker, adapter or checksum drift,
retry, device error/loss, failed delay control, failed guard, absent process,
or audit failure means no matched measurement. Review threshold failures, don't
widen them. Only after correctness, the separate `--features gpu-profile`
`profile_vector_counters` fixture can explain Sumie counts (not a timing arm).
The cohort compares **offscreen completion**: CPU forces lazy rendering via
pixel; GPU waits on a copy submission and measures host elapsed time, not GPU
timestamps, real display, vsync, swapchain, deadlines, Q6 or Q9 closure. The
artifact audit is self-consistency, not hardware/process attestation. See
[the cohort design and remaining limits](DYNAMIC-VECTOR-BENCH.md#cross-mode-cohort-procedure-unrun).
