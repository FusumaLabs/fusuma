# W9 Plus: executable remote cost and stack gate

**Prepared, not run.** Plus candidate `6a0db5778ffc3e0e3403b0fa31b8250cc50ad90a` is based on `75922b0af8146a164b7e5475c39b643954dadea9`; it is **not** contained in main `bfd5994b4202a2902c70f308622aec33a1b14c4f`. These exact two commits isolate the historical change. If the candidate is rebased, otherwise modified, or combined with the separate generic target-error fix, redo all correctness, stack and cost runs on the resulting exact commit, with its exact immediate parent as control. CI 50808433020 was reported green for `6a0db57`, but this document has not independently fetched it and green alone is not closure.

The repository-owned executable narrow gate is `nu scripts/bench/w9_plus_gate.nu`: it runs the supplied prebuilt matched cost and requested-stack test executables and audits their receipts. It does **not** build them or replace the prerequisite correctness and quality gates below. At source preparation the named historical revisions are present, candidate's exact parent is the specified baseline, their `Cargo.lock` SHA-256 is identical (`3a44f66bae6cbb88060cd298fcc22509c93b9d3978a390ce12554c19bee6f911`), and the named test targets and required-adapter test exist in the candidate. Those are source/input checks, not execution evidence. Verify them again remotely; the Rust fixtures have not been compiled or run.

This kit adds two identical test-only fixtures and a Nushell runner. No local Cargo, performance or GPU execution has occurred. Run only on an owner-approved quiet remote machine with one build/benchmark gate at a time, at most two Cargo jobs, a continuously supervised **14 GiB free-space floor**, existing dependencies, and a separate owned target directory for each arm/feature set. Stop immediately on a floor breach; the runner does not monitor free space continuously. Do not copy fixture output into source control without review. The examples below use Nushell, Git, Cargo, Rust and GNU coreutils `timeout`; no Python is used.

## Correctness first, exact source and features

Start with clean detached worktrees at `75922b0` and `6a0db57`. Record full commit IDs, `git status`, rustc/Cargo versions and the complete logs. The candidate must pass the existing no-allocation icons and text+icons tests, clip/target-error and independent-paint/order tests, and the required-adapter GPU parity boundary test, plus the full normal quality gate and an independent mutation review. For example, on **the candidate tree** with an exclusive slot:

```nu
$env.CARGO_BUILD_JOBS = '2'
$env.CARGO_NET_OFFLINE = 'true'
$env.CARGO_TARGET_DIR = '/tmp/sumie/target-w9-candidate-quality'
let noalloc = (do { ^cargo test --offline --locked --release -p sumie --no-default-features --features fonts,icons --lib --test chip --test frame_contract --test icon_overlap --test w9_shape_compositing } | complete)
if $noalloc.exit_code != 0 { error make {msg: $"no-alloc gate failed: ($noalloc.stderr)"} }
let text = (do { ^cargo test --offline --locked --release -p sumie --no-default-features --features text,icons --test icon_overlap --test w9_shape_compositing } | complete)
if $text.exit_code != 0 { error make {msg: $"text gate failed: ($text.stderr)"} }
let gpu = (with-env {SUMIE_GPU_REQUIRED: '1'} { do { ^cargo test --offline --locked --release -p sumie --features gpu,icons --test gpu regression_icon_overlap_gpu_cache_clip_damage_and_size_boundary -- --exact --nocapture } | complete })
if $gpu.exit_code != 0 or $gpu.stdout !~ 'test result: ok\. 1 passed;' { error make {msg: $"required GPU parity failed or was absent: ($gpu.stderr)"} }
```

Persist stdout, stderr, exit statuses and adapter/driver receipts rather than only the values in the examples. The `6a0db57` tests include a first-target-error/clip-restoration test; the later partial-output test from `/tmp/sumie/wt-w9-readiness-6a` is **not** in `6a0db57`. If selected, integrate it into a new explicit candidate commit and rerun everything against that commit. Do not assume a result for the historical commit validates that changed tree. The independent generic icon target-error fix/test is also a separate change and must be tested separately.

## Build the exact matched binaries

The owner prepares the two detached trees and a separate committed kit checkout containing this runner plus `w9_plus_bench.rs` and `w9_plus_stack.rs`. Copy **only** those two identical test files into `crates/sumie/tests/` of each tree; do not copy any renderer changes. The runner requires `git status --porcelain` in each tree to contain exactly those two untracked fixture files, and checks their hashes and `Cargo.lock` match. Record the two fixture hashes before building. The prepared files have SHA-256 `5b9d125ffabb0f03bbf787514c3b492802bd75cda82c0bd3ffaeacb27770a83c` (cost) and `7f1ced4569292fcc911fa3cfc04999ad4f5f69c5baf9faa6d91cb236332eaee8` (stack); any modified kit requires review and new receipts. The fixture copy is intentional: it is not part of either historical source commit. The tests use standard-library test machinery and heap-backed test framebuffers; the `icons` build tests Sumie's no-`alloc` feature path, not a fully no-heap host process.

Run the following from the kit's worktree, substituting paths and operator observations. `build-arm` collects Cargo JSON and selects test binaries by the exact target name rather than globbing stale artifacts. All four builds are serial, with distinct target directories. This **example is prepared but has not been executed**:

```nu
let kit = '/absolute/path/to/kit'
let base = '/absolute/path/to/clean-75922b0-worktree'
let fixed = '/absolute/path/to/clean-6a0db57-worktree'
let out = '/tmp/sumie/w9-plus-REPLACE-WITH-UNIQUE-RUN'
if ($out | path exists) { error make {msg: 'output already exists'} }
mkdir $out
for tree in [$base $fixed] {
    for file in [w9_plus_bench.rs w9_plus_stack.rs] {
        cp ($kit | path join crates sumie tests $file) ($tree | path join crates sumie tests $file)
    }
}
let cost_fixture = (open --raw ($kit | path join crates sumie tests w9_plus_bench.rs) | hash sha256)
let stack_fixture = (open --raw ($kit | path join crates sumie tests w9_plus_stack.rs) | hash sha256)
{cost_fixture: $cost_fixture, stack_fixture: $stack_fixture, rustc: (^rustc -Vv), cargo: (^cargo -V)} | to json | save ($out | path join 'build-context.json')

def build-arm [root: string, label: string, features: string, out: string] {
    let target = ($out | path join $"target-($label)")
    let r = (with-env {CARGO_BUILD_JOBS: '2', CARGO_NET_OFFLINE: 'true', CARGO_TARGET_DIR: $target} {
        cd $root
        do { ^cargo test --offline --locked --release -p sumie --no-default-features --features $features --test w9_plus_bench --test w9_plus_stack --no-run --message-format=json } | complete
    })
    $r.stdout | save ($out | path join $"($label)-build.jsonl")
    $r.stderr | save ($out | path join $"($label)-build.stderr")
    if $r.exit_code != 0 { error make {msg: $"build failed: ($label)"} }
    let artifacts = ($r.stdout | lines | each {|line| $line | from json } | where {|x| $x.reason == 'compiler-artifact' and ($x.executable? != null) })
    mut bins = {}
    for name in [w9_plus_bench w9_plus_stack] {
        let matches = ($artifacts | where {|x| $x.target.name == $name } | get executable)
        if ($matches | length) != 1 { error make {msg: $"wrong binary count for ($label) ($name)"} }
        let file = ($matches | first)
        $bins = ($bins | insert $name {path: $file, sha: (open --raw $file | hash sha256)})
    }
    $bins
}
let a_chip = (build-arm $base 'base-icons' 'icons' $out)
let b_chip = (build-arm $fixed 'fixed-icons' 'icons' $out)
let a_text = (build-arm $base 'base-text-icons' 'text,icons' $out)
let b_text = (build-arm $fixed 'fixed-text-icons' 'text,icons' $out)
{base_icons: $a_chip, fixed_icons: $b_chip, base_text: $a_text, fixed_text: $b_text} | to json --indent 2 | save ($out | path join 'binary-receipts.json')

let runner = ($kit | path join scripts bench w9_plus_gate.nu)
let base_rev = '75922b0af8146a164b7e5475c39b643954dadea9'
let fixed_rev = '6a0db5778ffc3e0e3403b0fa31b8250cc50ad90a'
# Replace this with the actual agreed hosted worker stack budget in bytes.
let budget = 262144
let configurations = [
    {name: chip, a: $a_chip, b: $b_chip, flags: []}
    {name: text-direct, a: $a_text, b: $b_text, flags: [--text]}
    {name: text-mask, a: $a_text, b: $b_text, flags: [--text --runtime]}
]
for c in $configurations {
    let artifact = ($out | path join $"($c.name).json")
    let raw = ($out | path join $"($c.name)-raw")
    let r = (do { ^nu $runner --base-source $base --base-revision $base_rev --base-cost $c.a.w9_plus_bench.path --base-cost-sha $c.a.w9_plus_bench.sha --base-stack $c.a.w9_plus_stack.path --base-stack-sha $c.a.w9_plus_stack.sha --fixed-source $fixed --fixed-revision $fixed_rev --fixed-cost $c.b.w9_plus_bench.path --fixed-cost-sha $c.b.w9_plus_bench.sha --fixed-stack $c.b.w9_plus_stack.path --fixed-stack-sha $c.b.w9_plus_stack.sha --output $artifact --raw-dir $raw --stack-budget $budget --pairs 10 --frames 20 --samples 20 --timeout 180 --build 'record exact Cargo command and toolchain' --machine 'replace with CPU, OS, core count' --conditions 'replace with power, thermal and load' ...$c.flags } | complete)
    $r | to json | save ($out | path join $"($c.name)-driver.json")
    if $r.exit_code != 0 { error make {msg: $"($c.name) failed; preserve raw logs"} }
    let audit = (do { ^nu $runner --audit $artifact } | complete)
    $audit | to json | save ($out | path join $"($c.name)-audit.json")
    if $audit.exit_code != 0 { error make {msg: $"($c.name) audit failed"} }
}
```

Before accepting a result, confirm Cargo JSON, source commits, fixture hashes and binary SHA-256s. The driver rechecks every binary before/after each process, rechecks both source fingerprints and runner at the end, and refuses pre-existing outputs. These checks detect ordinary drift; neither operator-provided binary/build records nor hashes prove which source produced a binary, and a swap-and-restore during a child is outside their guarantee. The build artifacts and complete logs must be independently reviewed. `--text` and `--runtime` are verified against the test binary's compiled feature receipts; runtime requires `--text`. The no-alloc measured draw must report zero allocations. Runtime masks are warmed before the timed samples and allocation counter, so cold mask creation is not measured.

## Interpretation and release decision

For each of seven cases the runner starts separate base/candidate processes in alternating AB/BA order, captures raw samples, requires independent known overlap witnesses and stable same-arm checksums, and reports the median of process medians, median of process nearest-rank p95s and median paired candidate/base median ratio. Different base/candidate checksums are expected for fixed translucent overlaps. `clear-small`/`clear-large` and opaque controls expose clear/state overhead and unchanged routes; subtracting timings is not proof of isolated draw cost. Shared load can distort small effects; report raw values, distributions, pair order, CPU, power/thermal and load conditions. A workload that repeatedly clears one buffer is not UI frame latency, actual swapchain presentation or GPU work. Decide an explicit cost budget with the owner before evaluating the numbers.

The stack fixture always disables runtime text, including during the `text-mask` configuration: that configuration measures runtime-mask **cost**, but its stack rows cover only the direct path. Runtime-mask construction and draw stack are not covered. The stack probe creates a fresh OS process per arm, case and **requested worker-thread stack size**, then constructs the renderer and draws once in that worker. It covers small, damaged, large, cropped and shaped-clip cases; the framebuffer is preallocated outside the worker. Success requires actual draw completion and the known witness. The runner saves all child output including failures/timeouts and reports `stack_budget_completed` only if both arms completed all five cases at the exact requested budget. A timeout or unknown process failure is **not** evidence of stack overflow. A Rust-reported overflow is recorded separately but may still depend on OS/runtime. `--stack-sizes` controls additional requested sizes; the budget is always included. The host can round stack sizes or enforce a minimum, so requested sizes are **not exact measured peak stack usage**, guard distance, or MCU task-stack requirements. They also exclude spawning-thread/framebuffer storage, interrupts and other application work; do not equate this hosted result with a target stack high-water mark.

Before accepting an embedded stack budget, run the same Plus draws on each representative production target with a guarded/watermarked task stack, measure the target-specific before/after high-water and check guard integrity, account for interrupts and caller/framebuffer storage, and combine it with target-appropriate compiler/ELF call-chain stack analysis where supported. Stack watermarks can miss reserved but unwritten space; unknown dynamic frames remain unknown. Document the actual target budget and margin. If there is no target, hardware slot or owner-approved budget, stack acceptance remains open rather than waived. The bounded Plus branch does not implement general compound geometric union or close W9.
