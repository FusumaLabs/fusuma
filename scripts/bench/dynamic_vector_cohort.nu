#!/usr/bin/env nu
# One CPU/GPU cohort, one prebuilt executable, no build or implicit hardware selection.
use dynamic_vector.nu [audit parse-run summarize run-child require-binary parity-adapter require-parity-adapter]

const CASES = [tiny-stable tiny-cycle tiny-stream large-stable large-cycle large-stream]
const SCRIPT = (path self)
const INNER = (path self | path dirname | path join 'dynamic_vector.nu')

def fail [s: string] { error make {msg: $"vector cohort: ($s)"} }

def cmd [name: string, args: list<string>] {
    let r = (do { ^$name ...$args } | complete)
    if $r.exit_code != 0 { fail $"command failed ($name): ($r.stderr)" }
    $r.stdout | str trim
}

def digest [p: path] { open --raw $p | hash sha256 }

# Cargo's JSON is evidence of what Cargo reported, not proof that the supplied
# log was produced by this invocation, or that a fresh=false/true artifact
# was built from the claimed source. Preserve bytes for independent re-audit.
export def build-log-receipt [raw: string, source: string, binary: string] {
    if ($raw | str length) > 16000000 { fail 'Cargo JSON log exceeds 16 MB limit' }
    let rows = ($raw | lines | where {|line| not ($line | str trim | is-empty) } | each {|line|
        try { $line | from json } catch { fail 'malformed Cargo JSON log' }
    })
    let finished = ($rows | where {|row| ($row | get -o reason) == 'build-finished' })
    if ($finished | length) != 1 or ($finished.0 | get -o success) != true { fail 'Cargo build did not finish successfully' }
    let target = ($rows | where {|row|
        ($row | get -o reason) == 'compiler-artifact' and ($row | get -o target.name) == 'dynamic_vector_bench' and ($row | get -o executable) != null
    })
    if ($target | length) != 1 { fail 'expected exactly one executable benchmark artifact' }
    let a = $target.0
    if ($a | get -o manifest_path) != ($source | path join 'crates/vello-oracle/Cargo.toml') or ($a | get -o executable) != $binary or ($a | get -o target.kind) != ['test'] or ($a | get -o profile.test) != true or ($a | get -o profile.opt_level) != '3' or 'gpu' not-in ($a | get -o features | default []) { fail 'benchmark artifact source, executable, profile or GPU feature mismatch' }
    {sha256: ($raw | into binary | hash sha256), raw_jsonl: $raw, package_id: $a.package_id, features: $a.features, profile: $a.profile, fresh: $a.fresh}
}

def fingerprint [source: path, binary: path, commit: string] {
    if (cmd git ['-C' $source 'rev-parse' '--show-toplevel'] | path expand) != $source { fail 'source must be a worktree root' }
    if not ((cmd git ['-C' $source 'status' '--porcelain=v1' '--untracked-files=all']) | is-empty) { fail 'source must be clean' }
    let revision = (cmd git ['-C' $source 'rev-parse' '--verify' 'HEAD^{commit}'])
    if $revision != $commit { fail 'source commit mismatch' }
    let cohort = (digest $SCRIPT); let inner = (digest $INNER)
    if $cohort != (digest ($source | path join 'scripts/bench/dynamic_vector_cohort.nu')) or $inner != (digest ($source | path join 'scripts/bench/dynamic_vector.nu')) { fail 'running scripts differ from frozen source' }
    {revision: $revision lock_sha256: (digest ($source | path join 'Cargo.lock')), cohort_sha256: $cohort, runner_sha256: $inner, binary_sha256: (digest $binary)}
}

def environment [] {
    $env | transpose name value | where {|x| ($x.name | str starts-with 'WGPU_') or $x.name in [RUSTFLAGS CARGO_ENCODED_RUSTFLAGS VK_ICD_FILENAMES VK_DRIVER_FILES] } | sort-by name
}

# Reverse the full four-arm order in alternating rounds; each mode's
# Sumie/Vello processes are AB then BA.
export def order [round: int] {
    let forward = [{mode: cpu, engine: sumie} {mode: cpu, engine: vello} {mode: gpu, engine: sumie} {mode: gpu, engine: vello}]
    if ($round mod 2) == 0 { $forward } else { $forward | reverse }
}

def vector-env [mode: string, engine: string, frames: int, delay: int] {
    {VECTOR_MODE: $mode, VECTOR_ENGINE: $engine, VECTOR_FRAMES: ($frames | into string), VECTOR_DELAY_US: ($delay | into string), SUMIE_GPU_REQUIRED: '1'}
}

def completed [r: record] {
    if $r.exit_code != 0 or $r.stdout !~ 'test result: ok\. 1 passed;' or (($r.stdout + $r.stderr) | str contains 'SKIPPED:') or ($r.stderr | str contains 'dynamic-vector GPU error:') or ($r.stderr | str contains 'dynamic-vector GPU lost:') { fail 'process failed, skipped or reported GPU error/device loss' }
}

def child-contract [r: record, binary: string, sha: string, args: list<string>, envs: record] {
    if $r.binary_sha256 != $sha or $r.argv != ([$binary] | append $args) or $r.vector_env != $envs { fail 'raw child executable, arguments or environment mismatch' }
    if (try { $r.started_utc | into datetime | ignore; false } catch { true }) { fail 'missing child timestamp' }
}

# Images may legitimately differ across CPU/GPU. The required shared-device GPU
# parity test compares both GPU images to Sumie CPU on every measured phase;
# here we independently bind all four timed arms to the same input trajectory.
export def cross-geometry [cpu: record, gpu: record] {
    for case in $CASES {
        for field in [geometry geometry_frames paths commands ui_rects warm] {
            if ($cpu | get $case | get $field) != ($gpu | get $case | get $field) { fail $"cross-mode ($case) ($field) mismatch" }
        }
    }
}

def p95 [xs: list<int>] { let n = ($xs | length); $xs | sort | get ((($n * 95 + 99) // 100) - 1) }

export def cohort-summary [runs: list, pairs: int] {
    mut out = {}
    for case in $CASES {
        mut entry = {}
        for engine in [sumie vello] {
            let ratios = (0..<$pairs | each {|i|
                let arms = ($runs | where pair == $i | where engine == $engine)
                let cpu = ($arms | where mode == cpu | first | get results | get $case | get samples_ns)
                let gpu = ($arms | where mode == gpu | first | get results | get $case | get samples_ns)
                {median: (($cpu | math median) / ($gpu | math median)), p95: ((p95 $cpu) / (p95 $gpu))}
            })
            $entry = ($entry | insert $engine {cpu_over_gpu_median_of_paired_medians: ($ratios | get median | math median), cpu_over_gpu_median_of_paired_p95: ($ratios | get p95 | math median)})
        }
        $out = ($out | insert $case $entry)
    }
    $out
}

# Reuse the existing raw protocol and per-mode audit, then validate cross-mode
# input identity and the enclosing cohort ordering/provenance.
export def audit-cohort [a: record] {
    if $a.schema != 1 or $a.kind != 'dynamic_vector_cpu_gpu_cohort' or $a.pairs < 2 or ($a.pairs mod 2) != 0 or $a.frames < 32 or $a.frames > 32736 or $a.budget_ns <= 0 or $a.delay_us < 1 or $a.delay_us > 1000000 { fail 'invalid cohort configuration' }
    if $a.binary_sha256 !~ '^[0-9a-f]{64}$' or $a.before != $a.after or $a.before.binary_sha256 != $a.binary_sha256 or $a.before.revision !~ '^[0-9a-f]{40}$' { fail 'source or executable provenance mismatch' }
    for key in [binary source build_command cpu_model adapter_attestation conditions rustc_before] {
        if (($a | get $key) | str trim | is-empty) { fail 'missing cohort provenance or conditions' }
    }
    for key in [lock_sha256 cohort_sha256 runner_sha256] { if ($a.before | get $key) !~ '^[0-9a-f]{64}$' { fail 'invalid source fingerprint' } }
    if $a.rustc_before != $a.rustc_after or $a.environment_before != $a.environment_after { fail 'toolchain or environment changed' }
    if (build-log-receipt $a.build_log.raw_jsonl $a.source $a.binary) != $a.build_log { fail 'Cargo build log receipt mismatch' }
    if $a.expected_adapter_hex !~ '^([0-9a-f]{2})+$' or (parity-adapter $a.parity.gpu.stdout) != $a.expected_adapter_hex { fail 'expected adapter differs from GPU parity' }
    if ($a.runs | length) != ($a.pairs * 4) { fail 'incomplete cohort' }
    let bench_args = ['--exact' 'benchmark_vector' '--ignored' '--nocapture' '--test-threads=1']
    for mode in [cpu gpu] {
        let parity = ($a.parity | get $mode)
        child-contract $parity $a.binary $a.binary_sha256 ['--exact' $"regression_fixture_($mode)_pixel_parity" '--nocapture' '--test-threads=1'] (vector-env $mode '' $a.frames 0)
        let control = ($a.controls | get $mode)
        child-contract $control $a.binary $a.binary_sha256 $bench_args (vector-env $mode sumie $a.frames $a.delay_us)
        if $control.delay_us != $a.delay_us { fail 'control delay mismatch' }
        let rows = ($a.runs | where mode == $mode)
        let summary = (summarize $rows $a.pairs $a.budget_ns)
        if ($a.per_mode_summary | get $mode) != $summary { fail 'per-mode summary mismatch' }
        let mode_artifact = {schema: 3, mode: $mode, frames: $a.frames, pairs: $a.pairs, warmup: 32, budget_ns: $a.budget_ns, binary_sha256: $a.binary_sha256, parity: $parity, runs: $rows, negative_control: $control, summary: $summary}
        audit $mode_artifact | ignore
    }
    for i in 0..<$a.pairs {
        let expected = (order $i)
        for j in 0..<4 {
            let r = ($a.runs | get ($i * 4 + $j)); let e = ($expected | get $j)
            if $r.pair != $i or $r.mode != $e.mode or $r.engine != $e.engine { fail 'cohort order mismatch' }
            child-contract $r $a.binary $a.binary_sha256 $bench_args (vector-env $r.mode $r.engine $a.frames 0)
        }
        for engine in [sumie vello] {
            let arms = ($a.runs | where pair == $i | where engine == $engine)
            cross-geometry ($arms | where mode == cpu | first | get results) ($arms | where mode == gpu | first | get results)
        }
    }
    let ordered = ([$a.parity.cpu $a.parity.gpu] | append $a.runs | append [$a.controls.cpu $a.controls.gpu])
    let times = ($ordered | each {|r| $r.started_utc | into datetime })
    if $times != ($times | sort) { fail 'child timestamps contradict cohort order' }
    if (cohort-summary $a.runs $a.pairs) != $a.cross_mode_summary { fail 'cross-mode summary mismatch' }
    true
}

def main [
    --binary: path
    --expected-binary-sha256: string
    --source: path = '.'
    --source-commit: string
    --pairs: int = 20
    --frames: int = 128
    --budget-ns: int
    --control-delay-us: int = 10000
    --timeout: int = 600
    --output: path
    --raw-dir: path
    --build: string
    --build-log: path
    --cpu-model: string
    --adapter: string
    --expected-adapter-hex: string
    --conditions: string
    --audit: path
] {
    if $audit != null { let a = (open $audit); audit-cohort $a | ignore; print $"PASS: audited ($a.pairs) four-arm CPU/GPU rounds"; return }
    if $binary == null or $expected_binary_sha256 == null or $source_commit == null or $budget_ns == null or $output == null or $raw_dir == null or $build == null or $build_log == null or $cpu_model == null or $adapter == null or $expected_adapter_hex == null or $conditions == null { fail 'required flags missing; see --help' }
    if $expected_binary_sha256 !~ '^[0-9a-f]{64}$' or $source_commit !~ '^[0-9a-f]{40}$' or $expected_adapter_hex !~ '^([0-9a-f]{2})+$' or $pairs < 2 or ($pairs mod 2) != 0 or $frames < 32 or $frames > 32736 or $budget_ns <= 0 or $control_delay_us < 1 or $control_delay_us > 1000000 or $timeout < 1 { fail 'invalid run arguments' }
    for value in [$build $cpu_model $adapter $conditions] { if ($value | str trim | is-empty) { fail 'empty build, machine, adapter or conditions' } }
    let source = ($source | path expand); let binary = ($binary | path expand); let output = ($output | path expand); let raw = ($raw_dir | path expand)
    if ($output | path exists) or ($raw | path exists) { fail 'refusing to overwrite output or raw directory' }
    if $output == $source or $raw == $source or ($output | str starts-with $"($source)/") or ($raw | str starts-with $"($source)/") { fail 'output and raw directory must be outside source tree' }
    if ((which timeout | length) == 0) or not ((cmd timeout ['--version']) | str contains 'GNU coreutils') { fail 'GNU timeout is required' }
    let before = (fingerprint $source $binary $source_commit)
    require-binary $binary $expected_binary_sha256
    let build_receipt = (build-log-receipt (open --raw $build_log) $source $binary)
    let rustc_before = (cmd rustc ['-Vv']); let env_before = (environment)
    let machine = {host: (sys host | select name os_version long_os_version kernel_version), cpu: (sys cpu | first | select -o brand vendor_id)}
    mkdir --fail-if-exists $raw
    cd $source
    mut parity = {}
    for mode in [cpu gpu] {
        let receipt = (run-child $binary $expected_binary_sha256 ['--exact' $"regression_fixture_($mode)_pixel_parity" '--nocapture' '--test-threads=1'] (vector-env $mode '' $frames 0) $timeout ($raw | path join $"parity-($mode).json"))
        completed $receipt
        if $mode == 'gpu' { parity-adapter $receipt.stdout | ignore }
        $parity = ($parity | insert $mode $receipt)
    }
    let adapter_info = (parity-adapter $parity.gpu.stdout)
    if $adapter_info != $expected_adapter_hex { fail 'actual GPU adapter differs from required adapter' }
    mut runs = []
    let args = ['--exact' 'benchmark_vector' '--ignored' '--nocapture' '--test-threads=1']
    for pair in 0..<$pairs {
        for arm in (order $pair) {
            let r = (run-child $binary $expected_binary_sha256 $args (vector-env $arm.mode $arm.engine $frames 0) $timeout ($raw | path join $"round-($pair)-($arm.mode)-($arm.engine).json"))
            completed $r
            let results = (parse-run $r.stdout $arm.engine $arm.mode $frames)
            if $arm.mode == 'gpu' { require-parity-adapter $adapter_info $results }
            $runs = ($runs | append ($r | merge {pair: $pair, mode: $arm.mode, engine: $arm.engine, results: $results}))
        }
    }
    mut controls = {}
    for mode in [cpu gpu] {
        let r = (run-child $binary $expected_binary_sha256 $args (vector-env $mode sumie $frames $control_delay_us) $timeout ($raw | path join $"control-($mode).json"))
        completed $r
        let results = (parse-run $r.stdout sumie $mode $frames $control_delay_us)
        if $mode == 'gpu' { require-parity-adapter $adapter_info $results }
        $controls = ($controls | insert $mode ($r | merge {delay_us: $control_delay_us, results: $results}))
    }
    let after = (fingerprint $source $binary $source_commit)
    let per_mode = {cpu: (summarize ($runs | where mode == cpu) $pairs $budget_ns), gpu: (summarize ($runs | where mode == gpu) $pairs $budget_ns)}
    let a = {schema: 1, kind: 'dynamic_vector_cpu_gpu_cohort', pairs: $pairs, frames: $frames, budget_ns: $budget_ns, delay_us: $control_delay_us, binary: $binary, binary_sha256: $expected_binary_sha256, before: $before, after: $after, rustc_before: $rustc_before, rustc_after: (cmd rustc ['-Vv']), environment_before: $env_before, environment_after: (environment), machine: $machine, nushell: (version | get version), source: $source, build_command: $build, build_log: $build_receipt, cpu_model: $cpu_model, adapter_attestation: $adapter, expected_adapter_hex: $expected_adapter_hex, conditions: $conditions, parity: $parity, runs: $runs, controls: $controls, per_mode_summary: $per_mode, cross_mode_summary: (cohort-summary $runs $pairs)}
    audit-cohort $a | ignore
    $a | to json --indent 2 | save $output
    $a.cross_mode_summary | to json --indent 2 | print
}
