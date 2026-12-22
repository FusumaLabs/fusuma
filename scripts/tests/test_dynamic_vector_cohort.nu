#!/usr/bin/env nu
use std/assert
use ../bench/dynamic_vector.nu [geometry-hash parse-run summarize]
use ../bench/dynamic_vector_cohort.nu [order cross-geometry cohort-summary audit-cohort build-log-receipt]

const CASES = [tiny-stable tiny-cycle tiny-stream large-stable large-cycle large-stream]
const SHA = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
const BIN = '/synthetic/vector-test'
const ARGS = ['--exact' 'benchmark_vector' '--ignored' '--nocapture' '--test-threads=1']

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }
def hex32 [x: int] { $x | format number | get lowerhex | str replace '0x' '' | fill -a right -c '0' -w 8 }
def phase-hash [i: int] { $"00000000(hex32 $i)" }
def envs [mode: string, engine: string, delay: int] { {VECTOR_MODE: $mode, VECTOR_ENGINE: $engine, VECTOR_FRAMES: '32', VECTOR_DELAY_US: ($delay | into string), SUMIE_GPU_REQUIRED: '1'} }

def output [engine: string, mode: string, delay: int = 0, ns: int = 1] {
    $CASES | each {|case|
        let stable = ($case | str ends-with stable); let cycle = ($case | str ends-with cycle)
        let phases = (0..<64 | each {|i| if $stable { 0 } else if $cycle { $i mod 32 } else { $i } })
        let hashes = ($phases | each {|i| phase-hash $i })
        let checks = (0..<32 | each {|i| phase-hash (if $stable { 0 } else { $i }) })
        let gpu = ($mode == 'gpu'); let waits = (if $gpu { 64 } else { 0 }); let records = (if $gpu and $engine == 'vello' { 64 } else { 0 })
        let attempts = (if $gpu { 0..<64 | each { '1' } | str join ',' } else { '-' })
        let prefix = (if $gpu { $"VECTOR_ADAPTER case=($case) info=61646170746572\n" } else { '' })
        $"($prefix)VECTOR case=($case) engine=($engine) mode=($mode) frames=32 delay_us=($delay) paths=2 commands=8 ui_rects=8 copies=(if $gpu { 1 } else { 0 }) copy_bytes=(if $gpu { 245760 } else { 0 }) warm=32 waits=($waits) records=($records) retries=0 attempts=($attempts) geometry=(geometry-hash $hashes) geometry_frames=($hashes | str join ',') checksums=($checks | str join ',') samples_ns=(0..<32 | each { $ns | into string } | str join ',')"
    } | str join "\n"
}

def child [mode: string, engine: string, delay: int, ns: int] {
    let stdout = $"(output $engine $mode $delay $ns)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s"
    {binary_sha256: $SHA, argv: ([$BIN] | append $ARGS), vector_env: (envs $mode $engine $delay), started_utc: '2026-01-01T00:00:00Z', exit_code: 0, stdout: $stdout, stderr: '', results: (parse-run $stdout $engine $mode 32 $delay)}
}

def parity [mode: string] {
    let marker = (if $mode == 'gpu' { "VECTOR_PARITY_SHARED info=61646170746572\n" } else { '' })
    {binary_sha256: $SHA, argv: [$BIN '--exact' $"regression_fixture_($mode)_pixel_parity" '--nocapture' '--test-threads=1'], vector_env: (envs $mode '' 0), started_utc: '2026-01-01T00:00:00Z', exit_code: 0, stdout: $"($marker)test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s", stderr: ''}
}

def build-log [] {
    let artifact = {reason: 'compiler-artifact', package_id: 'synthetic#vello-oracle@0.3.1', manifest_path: '/synthetic/source/crates/vello-oracle/Cargo.toml', target: {name: dynamic_vector_bench, kind: [test]}, profile: {opt_level: '3', test: true}, features: [std gpu], executable: $BIN, fresh: false}
    [($artifact | to json --raw) ('{"reason":"build-finished","success":true}')] | str join "\n"
}

def fixture [] {
    mut runs = []
    for i in 0..<2 {
        for arm in (order $i) {
            $runs = ($runs | append ((child $arm.mode $arm.engine 0 1) | merge {pair: $i, mode: $arm.mode, engine: $arm.engine}))
        }
    }
    let fp = {revision: '1111111111111111111111111111111111111111', lock_sha256: $SHA, cohort_sha256: $SHA, runner_sha256: $SHA, binary_sha256: $SHA}
    {schema: 1, kind: 'dynamic_vector_cpu_gpu_cohort', pairs: 2, frames: 32, budget_ns: 10, delay_us: 1, binary: $BIN, binary_sha256: $SHA, source: '/synthetic/source', build_command: 'synthetic', build_log: (build-log-receipt (build-log) '/synthetic/source' $BIN), cpu_model: 'synthetic', adapter_attestation: 'synthetic', expected_adapter_hex: '61646170746572', conditions: 'synthetic', before: $fp, after: $fp, rustc_before: 'synthetic', rustc_after: 'synthetic', environment_before: [], environment_after: [], parity: {cpu: (parity cpu), gpu: (parity gpu)}, runs: $runs, controls: {cpu: ((child cpu sumie 1 1001) | insert delay_us 1), gpu: ((child gpu sumie 1 1001) | insert delay_us 1)}, per_mode_summary: {cpu: (summarize ($runs | where mode == cpu) 2 10), gpu: (summarize ($runs | where mode == gpu) 2 10)}, cross_mode_summary: (cohort-summary $runs 2)}
}

def main [] {
    assert equal (order 0) [{mode: cpu, engine: sumie} {mode: cpu, engine: vello} {mode: gpu, engine: sumie} {mode: gpu, engine: vello}]
    assert equal (order 1) ((order 0) | reverse)
    let a = (fixture)
    assert (audit-cohort $a)
    # A successful substring cannot certify contradictory or duplicate libtest summaries.
    let failure = 'test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'
    let duplicate = ($a.runs.0.stdout + "\n" + $failure)
    rejects { audit-cohort ($a | upsert runs.0.stdout $duplicate) | ignore }
    rejects { audit-cohort ($a | upsert parity.cpu.stdout ($a.parity.cpu.stdout + "\n" + $failure)) | ignore }
    rejects { audit-cohort ($a | upsert controls.gpu.stdout ($a.controls.gpu.stdout + "\n" + $failure)) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace '0 ignored;' '1 ignored;')) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace '0 failed;' '1 failed;')) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace ' 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s' '')) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.stdout ($a.runs.0.stdout + "\n" + ($a.parity.cpu.stdout))) | ignore }
    let raw = (build-log)
    rejects { build-log-receipt ($raw | str replace '"opt_level":"3"' '"opt_level":"0"') '/synthetic/source' $BIN }
    rejects { build-log-receipt ($raw | str replace '"test":true' '"test":false') '/synthetic/source' $BIN }
    rejects { build-log-receipt ($raw | str replace '"gpu"' '"cpu"') '/synthetic/source' $BIN }
    rejects { build-log-receipt ($raw | str replace '/synthetic/vector-test' '/other/vector-test') '/synthetic/source' $BIN }
    rejects { build-log-receipt ($raw | str replace '/synthetic/source/crates/vello-oracle/Cargo.toml' '/other/Cargo.toml') '/synthetic/source' $BIN }
    rejects { build-log-receipt ($raw | str replace '"success":true' '"success":false') '/synthetic/source' $BIN }
    rejects { build-log-receipt $"($raw)\n($raw)" '/synthetic/source' $BIN }
    rejects { build-log-receipt ($raw | str replace '"reason"' 'invalid') '/synthetic/source' $BIN }
    rejects { audit-cohort ($a | upsert build_log.sha256 ('b' | fill -w 64 -c b)) | ignore }
    assert equal $a.cross_mode_summary.tiny-stable.sumie.cpu_over_gpu_median_of_paired_medians 1.0
    rejects { audit-cohort ($a | upsert after.revision '2222222222222222222222222222222222222222') | ignore }
    rejects { audit-cohort ($a | upsert rustc_after 'different') | ignore }
    rejects { audit-cohort ($a | upsert adapter_attestation '') | ignore }
    rejects { audit-cohort ($a | upsert expected_adapter_hex '6f74686572') | ignore }
    rejects { audit-cohort ($a | upsert environment_after [{name: WGPU_BACKEND, value: Vulkan}]) | ignore }
    rejects { audit-cohort ($a | upsert pairs 3) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.engine vello) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.vector_env.VECTOR_MODE gpu) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.binary_sha256 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb') | ignore }
    rejects { audit-cohort ($a | upsert parity.gpu.stdout 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s') | ignore }
    rejects { audit-cohort ($a | upsert parity.gpu.stdout "VECTOR_PARITY_SHARED info=6f74686572\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s") | ignore }
    rejects { audit-cohort ($a | upsert controls.cpu.stdout (($a.controls.cpu.stdout) | str replace 'delay_us=1' 'delay_us=0')) | ignore }
    rejects { audit-cohort ($a | upsert per_mode_summary.cpu.tiny-stable.sumie.median_of_process_p95_ns 999) | ignore }
    rejects { audit-cohort ($a | upsert cross_mode_summary.tiny-stable.sumie.cpu_over_gpu_median_of_paired_p95 999) | ignore }
    rejects { audit-cohort ($a | upsert runs.0.started_utc '2025-01-01T00:00:00Z') | ignore }
    let cpu = (parse-run (output sumie cpu) sumie cpu 32)
    let gpu = (parse-run (output sumie gpu) sumie gpu 32)
    cross-geometry $cpu $gpu
    rejects { cross-geometry $cpu ($gpu | upsert tiny-stable.paths 3) }
    rejects { cross-geometry $cpu ($gpu | upsert tiny-cycle.geometry_frames.1 '0000000000000000') }
    # Change every CPU arm and its control consistently, so both CPU engine
    # checks still agree; only the cross-mode path-count check should reject it.
    let changed = ($a.runs | each {|r|
        if $r.mode == 'cpu' {
            let stdout = ($r.stdout | str replace -a 'paths=2' 'paths=3')
            $r | upsert stdout $stdout | upsert results (parse-run $stdout $r.engine cpu 32)
        } else { $r }
    })
    let control_out = ($a.controls.cpu.stdout | str replace -a 'paths=2' 'paths=3')
    let bad = ($a | upsert runs $changed | upsert controls.cpu.stdout $control_out | upsert controls.cpu.results (parse-run $control_out sumie cpu 32 1))
    rejects { audit-cohort $bad | ignore }
    print 'synthetic dynamic-vector CPU/GPU cohort regressions: pass'
}
