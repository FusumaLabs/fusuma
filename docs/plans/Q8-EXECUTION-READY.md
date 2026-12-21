# Q8: operator provisioning and real Docker teardown diagnostic

**Prepared, not run.** There is no checked-in image ID, offline Cargo seed, confirmed 20 GiB evidence volume, or approved exclusive worker. This is a manual trusted-operator path, not a workflow-dispatch job and not a finding that any hosted or self-hosted runner is provisioned. The `proxmox` runner is named for the demo only; its Q8 image, space and authorization are unknown. GitHub-hosted `ubuntu-24.04` is a possible *ephemeral* worker, not a guarantee of the required free space or preseeded image. No untrusted refs, secrets, privileged containers or self-hosted Docker configuration are introduced. A hosted job that selects its workflow code from a dispatch ref without an independent trusted-main boundary is not authorized by this recipe.

## Fixed inputs and authorization

Use an exclusive Linux worker with an owned evidence parent and >=20 GiB free before starting, an independent continuous 16 GiB supervisor, and two Cargo jobs at most. Check and independently supervise both the evidence filesystem and the Docker daemon's storage filesystem if they differ; the teardown helper's automatic preflight checks only the evidence parent. The tmpfs is bounded, but Docker and log storage can still consume the daemon filesystem. Use a clean **standalone** checkout whose HEAD and local `refs/heads/main` both equal the independently reviewed main commit containing the teardown scripts and the runner's PID-1 supervisor; verify that local ref's origin and review through a separate trusted channel. Git objects must include baseline `9638f855b75f09320fd9c8208ebb625d967a2b66` and candidate `00a236d6d4cf85cc2ef2ca208366a905d2a5777c`. The candidate and baseline `Cargo.lock` bytes match. Baseline does not have the fixture; the existing runner injects the checked fixture (`f21f4ace542506c4f779785214fa26d23cf40794e68eee5ede34f8e2b0c429c5`). A later candidate is a separate, owner-approved comparison.

The image must be independently reviewed and immutable. Its `/opt/rustup` and `/opt/cargo/bin` must contain one fixed Rust toolchain compatible with workspace MSRV 1.90, Cargo and Nushell 0.116.1; `PATH=/opt/cargo/bin:/usr/bin:/bin` must also find Git, GNU tar, GNU df, GNU timeout, and the system compiler/linker. `/seed/cargo` must contain an offline Cargo cache sufficient for `cargo vendor --locked --offline` for the fixed lockfile. The image must work as an unprivileged user with a read-only root. Seed, base-image publisher and build provenance require independent review; a Docker image ID is not a signed build attestation.

## Provision the offline seed and image (separate authorized preparation)

These are **remote provisioning commands**, not local checks and not yet executed. The `cargo fetch` step contacts the configured Cargo registries: do it only on a network-approved preparation worker, using a fresh owned scratch directory, no credentials and trusted pinned Git objects. The actual capture and Docker teardown run are networkless. Substitute absolute canonical paths and an operator-approved, already-local base image reference pinned by registry digest. The base image must already contain the tools above; this recipe does not choose or download an unreviewed mutable image.

```nu
let repo = '/absolute/path/to/clean/standalone-checkout'
let scratch = '/absolute/path/to/new-owned-seed-directory'
let tool_rev = '<full-40-hex-reviewed-tool-commit>'
let base_ref = 'registry.example/q8-toolchain@sha256:<approved-64-hex-digest>'
let baseline = '9638f855b75f09320fd9c8208ebb625d967a2b66'
if $base_ref !~ '^.+@sha256:[0-9a-f]{64}$' or $tool_rev !~ '^[0-9a-f]{40}$' { error make {msg: 'need pinned base and reviewed tool commit'} }
let head = (do { ^git -C $repo rev-parse HEAD } | complete)
let main = (do { ^git -C $repo rev-parse --verify refs/heads/main } | complete)
let status = (do { ^git -C $repo status --porcelain=v1 --untracked-files=all } | complete)
if $head.exit_code != 0 or ($head.stdout | str trim) != $tool_rev or $main.exit_code != 0 or ($main.stdout | str trim) != $tool_rev or $status.exit_code != 0 or ($status.stdout | str trim | is-not-empty) { error make {msg: 'checkout and local main must match reviewed tool commit'} }
let base = (do { ^docker image inspect $base_ref } | complete)
if $base.exit_code != 0 { error make {msg: 'approved base image is not already local'} }
let base_info = ($base.stdout | from json | first)
if $base_ref not-in ($base_info.RepoDigests? | default []) { error make {msg: 'local base does not advertise approved digest'} }
mkdir --fail-if-exists $scratch
mkdir ($scratch | path join source) ($scratch | path join cargo)
$base.stdout | save --raw ($scratch | path join base-inspect.json)
let archive = ($scratch | path join baseline.tar)
let archived = (do { ^git -C $repo archive --format=tar $"--output=($archive)" $baseline } | complete)
if $archived.exit_code != 0 { error make {msg: 'baseline Git object unavailable'} }
let unpacked = (do { ^tar -xf $archive -C ($scratch | path join source) } | complete)
if $unpacked.exit_code != 0 { error make {msg: 'baseline archive extraction failed'} }
let rustup_home = ($env.RUSTUP_HOME? | default ($nu.home-dir | path join .rustup))
let seed_env = [$"PATH=($env.PATH)" $"HOME=($scratch)" $"RUSTUP_HOME=($rustup_home)" $"CARGO_HOME=($scratch | path join cargo)"]
let rustc = (do { ^env -i ...$seed_env rustc -vV } | complete)
let cargo_version = (do { ^env -i ...$seed_env cargo -vV } | complete)
if $rustc.exit_code != 0 or $cargo_version.exit_code != 0 { error make {msg: 'missing provisioning toolchain'} }
$rustc.stdout | save --raw ($scratch | path join seed-rustc.txt)
$cargo_version.stdout | save --raw ($scratch | path join seed-cargo.txt)
let fetched = (do { cd ($scratch | path join source); ^env -i ...$seed_env cargo fetch --locked } | complete)
$fetched.stdout | save --raw ($scratch | path join fetch.stdout)
$fetched.stderr | save --raw ($scratch | path join fetch.stderr)
$"($fetched.exit_code)\n" | save --raw ($scratch | path join fetch.status)
if $fetched.exit_code != 0 { error make {msg: 'seed fetch failed; do not use partial seed'} }
let dockerfile = "ARG Q8_BASE\nFROM ${Q8_BASE}\nCOPY cargo/ /seed/cargo/\n"
$dockerfile | save --raw ($scratch | path join Dockerfile)
"*\n!cargo/\n!cargo/**\n!Dockerfile\n" | save --raw ($scratch | path join .dockerignore)
let image = (do { ^docker build --network=none --pull=false --build-arg $"Q8_BASE=($base_ref)" --iidfile ($scratch | path join image-id.txt) $scratch } | complete)
$image.stdout | save --raw ($scratch | path join image-build.stdout)
$image.stderr | save --raw ($scratch | path join image-build.stderr)
$"($image.exit_code)\n" | save --raw ($scratch | path join image-build.status)
if $image.exit_code != 0 { error make {msg: 'offline image build failed'} }
let image_id = (open --raw ($scratch | path join image-id.txt) | str trim)
if $image_id !~ '^sha256:[0-9a-f]{64}$' { error make {msg: 'invalid locally built image ID'} }
print $"Retain the complete provisioning directory and review image ($image_id)."
```

Provisioning has not demonstrated cache completeness: only the later **offline** vendor runs for both trees can do that. Keep the image base inspection, toolchain output, lockfile/archive, entire seed and Docker build logs for review. The seed must contain no tokens, private source material or host-specific Cargo configuration. The build context above contains only operator-owned inputs; it is not copied into Git. Space for seed/image and the capture must be budgeted separately. Network-approved fetching is a provisioning action, not part of the networkless capture.

## Required real teardown test before the capture

`q8_docker_teardown.nu` first requires >=20 GiB free on the evidence parent, records its `df` output and fails before starting Docker on an error or insufficient space. It then starts one uniquely named, unprivileged, networkless, read-only Docker container from the **same local image ID** used for capture. PID 1 runs the repository's actual `supervise`; it launches a descendant which records readiness and would create an escape marker after 15 seconds. The host retains `docker top` showing that child, then triggers the guard. On trigger the probe uses **real GNU df** against an isolated 8 MiB Docker tmpfs; no host filesystem is filled. A pass requires the recorded free-byte sample to be positive and <=8 MiB, the expected guard message, container exit 1 without OOM or Docker error, no escape marker after a 17-second observation, and the host PID from `docker top` absent from `ps` after that observation. PID reuse or a `ps` error conservatively fails. It retains Docker image inspect, command arguments, output/status, pre-trigger process listing and child host PID, guard log, final inspect, `ps` output/status, and result. The host script does not forcibly kill the container; a timeout is a failure, not a pass. Inspect only the uniquely named owned container if intervention is needed.

```nu
let repo = '/absolute/path/to/clean/standalone-checkout'
let tool_rev = '<full-40-hex-reviewed-commit-containing-these-scripts>'
let image_id = 'sha256:<64-hex-locally-built-and-reviewed-image-id>'
let probe_out = '/absolute/path/to/new-owned-teardown-evidence-directory'
nu --no-config-file ($repo | path join scripts/ci/q8_docker_teardown.nu) --repo $repo --tool-rev $tool_rev --image-id $image_id --out $probe_out
```

A successful test would establish this container runtime's PID-1 exit and descendant teardown under an actual small-filesystem sample. It does **not** fill the real evidence filesystem, prove the production `df` path, guarantee the 2-second guard stops a fast writer, test a real renderer, or establish GPU/physical-device behavior. Keep the independent 16 GiB supervisor and do not infer a successful test from classifier-only synthetic tests. A failed/missing guard, missing observed child, timeout, error other than the guard, OOM, zero `df` result, or surviving child invalidates the run.

Only after separately reviewing the teardown result and confirming free space again should an authorized operator run the **single** networkless capture dispatch in [`Q8-REMOTE-DIAGNOSTIC.md`](Q8-REMOTE-DIAGNOSTIC.md), with the identical reviewed image ID and a fresh output directory. That existing runner records baseline/candidate/negative captures, executable hashes and JSON build provenance, and invokes the 288-frame byte comparator. Retain all its required evidence as described there; a Docker teardown pass is not a Q8 pixel pass. GPU clipping/capacity and all other ENG-11 gates remain separate.
