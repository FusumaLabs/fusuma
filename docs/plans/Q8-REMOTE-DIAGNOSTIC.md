# Q8 remote capture diagnostic (dispatch recipe)

**Not executed.** This is a manual remote-run recipe, not a workflow result or a release gate. The parent chooses the runner, immutable image, candidate and retention; no image pull, Rust build, GPU or capture was performed while preparing it. The script runs only CPU uniform captures and comparator self-tests. It does not complete ENG-11.

## Preconditions and scope

* Use a dedicated Linux worker, an exclusive build slot (at most two Cargo jobs) and a fresh owned evidence volume. The worker must start with **at least 20 GiB free**. During each command the Nushell PID 1 supervises a background job and samples free space every two seconds; on failed `df` or below **16 GiB** it exits with an error so the container runtime tears down all descendants. It does not send SIGKILL to namespace PID 1, which cannot reliably be killed by a child in the same PID namespace. The runner refuses to start unless it is PID 1. This sampled guard cannot prevent a fast writer crossing the floor between samples; supervise the worker independently too. Targets, vendors, source archives and full outputs can be large. Never delete another owner's files.
* Provision **before dispatch**, without relying on this recipe to download anything, a locally available, immutable image containing Git, GNU tar, coreutils, Nushell 0.116.1, a fixed Rust toolchain under `/opt/rustup` with shims on `PATH`, system build tools, and `/seed/cargo` containing an offline cache sufficient to `cargo vendor --locked --offline` for **both** commits. No writable global Cargo config or host toolchain mounts. Record the image construction, toolchain, seed contents and image ID; copying a preseeded cache is not proof of where its packages originally came from. Missing dependencies fail the job; do not silently retry online.
* The read-only checkout has the reviewed diagnostic script, comparator, pinned fixture, full Git objects, and a **clean** HEAD (including no untracked files). Mount a standalone checkout whose `.git` directory and objects are inside the mount, without external object alternates; a linked worktree's `.git` file normally points outside the container and is not sufficient. Baseline is fixed at `9638f855b75f09320fd9c8208ebb625d967a2b66`, immediately before Q8. Candidate must be a full lowercase commit descended from `00a236d6d4cf85cc2ef2ca208366a905d2a5777c`. The script injects only the pinned fixture into the baseline archive; candidate must already contain byte-identical fixture `f21f4ace542506c4f779785214fa26d23cf40794e68eee5ede34f8e2b0c429c5`. Record a later uniform-image fix as a separate candidate commit; do not change the fixture or comparator pin implicitly.
* This compares complete CPU probe pixels for 8 shapes × 3 cast configurations × 2 clips × 3 shadow kinds × 2 formats, 288 frames. RGB565 is compared through its expanded RGBA `Probe` values, not raw stored words. The negative control is the **same candidate executable**, with one known RGBA8 pixel changed. There is no GPU coverage in this capture.

## Dispatch on the provisioned worker

Paste the following into Nushell on an authorized exclusive Linux worker after filling the five inputs. `tool_rev` must be the full commit containing the reviewed PID-1 supervisor fix; the checkout must be clean at that commit. The fixed candidate `00a236d` isolates the Q8 Sumie changes against `9638f85` (the intervening commits change other crates); use a separately reviewed later full candidate if the acceptance target is instead the later tree. `run_id` must be new. The image ID is the locally inspected Docker **image ID**, not a mutable tag. Provision the image, offline seed and evidence parent before this step; the snippet never pulls or fetches. The candidate/baseline lockfiles are identical for this isolated comparison, but completeness and provenance of `/seed/cargo` still need external confirmation.

```nu
let repo = '/absolute/path/to/clean/standalone-checkout'
let evidence = '/absolute/path/to/owned/evidence-parent'
let tool_rev = '<full-40-hex-commit-containing-supervisor-fix>'
let image_id = 'sha256:<64-hex-local-image-id>'
let run_id = '<new-simple-name>'
let baseline = '9638f855b75f09320fd9c8208ebb625d967a2b66'
let candidate = '00a236d6d4cf85cc2ef2ca208366a905d2a5777c'
let fixture = 'crates/sumie/tests/shadow_uniform_snapshot.rs'
let fixture_hash = 'f21f4ace542506c4f779785214fa26d23cf40794e68eee5ede34f8e2b0c429c5'
if $run_id !~ '^[A-Za-z0-9_-]+$' or $tool_rev !~ '^[0-9a-f]{40}$' { error make {msg: 'invalid run ID or tool commit'} }
for p in [$repo $evidence] {
  if $p != ($p | path expand --strict) or ($p | str contains ':') { error make {msg: 'use existing absolute canonical mount paths without colons'} }
}
let objects = ($repo | path join .git objects)
if (($repo | path join .git | path type) != 'dir') or (($objects | path expand --strict) != $objects) or (($objects | path join info alternates) | path exists) { error make {msg: 'need standalone Git checkout without external object alternates'} }
let status = (do { ^git -C $repo status --porcelain=v1 --untracked-files=all } | complete)
let head = (do { ^git -C $repo rev-parse HEAD } | complete)
if $status.exit_code != 0 or ($status.stdout | str trim | is-not-empty) or $head.exit_code != 0 or ($head.stdout | str trim) != $tool_rev { error make {msg: 'tool checkout is not clean at the selected revision'} }
for commit in [$baseline $candidate] {
  let available = (do { ^git -C $repo cat-file -e $"($commit)^{commit}" } | complete)
  if $available.exit_code != 0 { error make {msg: $"missing Git commit ($commit)"} }
}
let ancestor = (do { ^git -C $repo merge-base --is-ancestor $baseline $candidate } | complete)
if $ancestor.exit_code != 0 { error make {msg: 'baseline is not an ancestor of candidate'} }
let pinned = (do { ^git -C $repo show $"($candidate):($fixture)" } | complete)
if $pinned.exit_code != 0 or (($pinned.stdout | into binary | hash sha256) != $fixture_hash) or ((open --raw ($repo | path join $fixture) | hash sha256) != $fixture_hash) { error make {msg: 'fixture pin mismatch'} }
let space = (do { ^df --output=avail -B1 -- $evidence } | complete)
if $space.exit_code != 0 or (($space.stdout | lines | last | str trim | into int) < 21474836480) { error make {msg: 'need at least 20 GiB on evidence volume'} }
if (($evidence | path join $run_id) | path exists) { error make {msg: 'run directory already exists'} }
let inspect = (do { ^docker image inspect $image_id } | complete)
if $inspect.exit_code != 0 { error make {msg: 'image is not locally provisioned'} }
let image = ($inspect.stdout | from json | first)
if $image.Id != $image_id { error make {msg: 'image ID mismatch'} }
$inspect.stdout | save --raw ($evidence | path join $"($run_id)-image-inspect.json")
let host = (do { ^uname -a } | complete)
if $host.exit_code != 0 { error make {msg: 'cannot record host'} }
$host.stdout | save --raw ($evidence | path join $"($run_id)-host-uname.txt")
let uid = (^id -u | str trim)
let gid = (^id -g | str trim)
let docker_args = [
  run --pull=never --network=none --read-only --init=false --entrypoint nu
  --user $"($uid):($gid)" --env RUSTUP_HOME=/opt/rustup --env PATH=/opt/cargo/bin:/usr/bin:/bin
  --volume $"($repo):/repo:ro" --volume $"($evidence):/evidence:rw"
  $image_id --no-config-file /repo/scripts/ci/q8_capture.nu
  --repo /repo --candidate $candidate --out $"/evidence/($run_id)"
  --seed-cargo-home /seed/cargo --image-digest $image_id
]
let run = (do { ^docker ...$docker_args } | complete)
$run.stdout | save --raw ($evidence | path join $"($run_id)-container.stdout")
$run.stderr | save --raw ($evidence | path join $"($run_id)-container.stderr")
$"($run.exit_code)\n" | save --raw ($evidence | path join $"($run_id)-container.status")
if $run.exit_code != 0 { error make {msg: 'Q8 container failed or was interrupted'} }
```

Keep the container exit status, inspect output, host details, complete evidence directory, and exact dispatch command together. Under `$evidence/$run_id`, the retained manifest is `manifest.json`; the result is `logs/comparison.stdout` and its status is `logs/comparison.status`; raw captures are `logs/{baseline,candidate,negative}-capture.stdout`, with matching stderr, status, command/environment and guard logs. Source trees, tar archives, vendor manifests, targets and copied executables are under `baseline/` and `candidate/`; the negative capture uses the candidate executable in place. Tool copies and their manifest are under `tools/` and `tool-manifest.json`. Host-side image inspection, `uname` and container output/status are `$evidence/$run_id-*`. A failed/interrupted job leaves partial evidence; never reuse that output name or describe it as a pass. Review logs/status files for every stage. For rechecking a successful manifest, run the retained comparator in the **same image** with evidence mounted at `/evidence`, because the manifest paths are absolute container paths. Do not edit outputs or manifest in place.

The script records the tool HEAD and clean status, copies and hashes its tools, validates each Git tree to reject links, submodules, unsafe names and special entries before archiving and extraction, inserts and checks the baseline fixture, and fingerprints every archived source file, directory mode and symlink target. It copies the offline registry seed to the owned volume, vendors dependencies separately for each lockfile, fingerprints both vendor trees, switches each build to a fresh Cargo home and unique target, and compares source/vendor fingerprints after the build. Both builds use `--locked --offline --release --jobs 2` with one recorded toolchain/environment. It selects the sole Cargo JSON `compiler-artifact` for the named integration test from **that build's** log, requires its path inside that build's target, copies it and checks its SHA-256. It then executes the copied binaries: baseline/candidate without, negative with `SUMIE_SHADOW_NEGATIVE_CONTROL`; stdout, stderr, status, argv, working directory, explicit environment and disk samples are retained after each completed command. Nushell buffers each command's streams, so an interrupted command may leave no streams or status; treat that run as incomplete. The comparator and its synthetic self-test run last; their outputs and statuses are retained.

Run `nu --no-config-file scripts/tests/test_q8_capture.nu` for the runner's synthetic snapshot, artifact, disk-decision and process-result controls. These do not test Docker teardown, real disk pressure, Cargo, GPU or rendering.

These controls tie artifacts to locally recorded inputs in the provisioned offline container; they are **not a signed build attestation**. Docker's image ID, network isolation, seed provenance, host kernel/CPU, runtime and execution records are externally supplied and require independent review. Build scripts execute inside that image; the container and kernel are trusted. The two lockfiles may differ and are recorded separately. A passing comparator proves equality of supplied frame bytes and the specified one-pixel control, not an actual screen image, asymmetric correctness, GPU behavior or performance.

## Separate acceptance inventory — not executed by the CPU recipe

Run on the actual candidate in independently provisioned slots, retain complete commands, status and device identity, and require `SUMIE_GPU_REQUIRED=1` for every GPU command. A software adapter is software evidence only; do not label it physical-GPU or Metal evidence. Record actual backend/device/driver independently: `asymmetric_shadow_gpu` itself does not emit the ENG-08 adapter receipt. The ENG-08 oracle receipt identifies the device of **its own process**, not automatically the adapter used by another process.

| Coverage | Source/test and required evidence |
| --- | --- |
| Asymmetric CPU | `cargo test --locked --offline --release --jobs 2 -p sumie --no-default-features --test asymmetric_shadow`, then repeat with `--features alloc`. RGBA8 and RGB565 zero/nonzero corners, target strips, clipped/animated damage; also obtain an untouched-baseline red for the zero-corner assertion. |
| Rectangular and mask-clipped GPU | `SUMIE_GPU_REQUIRED=1 cargo test --locked --offline --release --jobs 2 -p sumie --features gpu-profile --test asymmetric_shadow_gpu -- --nocapture --test-threads=1`. One mask exercises run-sink, five exceed four GPU mask layers and require staged CPU fallback, and a fractional transform exercises fallback. `gpu-profile` is essential to assert staged pixels. The fixture checks all pixels outside its rectangular clip, nonvacuous centre/halo/corner points and the pre-existing exact/nonexact criteria. |
| Capacity and adjacent guardrails | The same five-mask GPU-profile fixture asserts the shadow capacity fallback. The separate `regression_styled_gpu_uses_cpu_fallback_when_masks_exceed_gpu_capacity` in `--features gpu --test gpu` exercises styled strokes, not shadow parity. Also run the required-adapter clip serial rollover regressions in the sumie GPU unit tests and the independent 4096 scratch/transform regression. Record their exact selected test counts and exits. |
| Remaining ENG-11 acceptance | Byte-exact 288-frame comparison and one-pixel negative, CPU/GPU cases above, matched uniform/asymmetric timing, stack/code size, changed-line mutations, and final workspace quality/design gates. Current recipe supplies none until real successful runs and review. |

Use the disk floor and serialized build rules for these separate commands too. Do not treat a skipped adapter, a zero-test filtered command, a synthetic comparator self-test, or a failed/partial capture as coverage.
