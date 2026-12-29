#!/usr/bin/env nu
use std/assert
use ../bench/vector_trial_abba.nu [audit-trial]
use ../bench/dynamic_vector.nu [geometry-hash parse-run]
use ../bench/dynamic_vector_cohort.nu [build-log-receipt]
def rejects [f: closure] { assert (try { do $f; false } catch { true }) }
export def sample [trial: string] {
    let hashes = (0..<64 | each { '0000000000000000' })
    let checks = (0..<32 | each { '0000000000000000' })
    let on = ($trial == 'both' | into string)
    let samples = (0..<32 | each { '100' } | str join ',')
    let attempts = (0..<64 | each { '1' } | str join ',')
    $"test vector_trial::benchmark_path_trial ... TRIAL_PARITY case=tiny-stable frames=64 admission=($on) compact=($on) info=61646170746572\nVECTOR_ADAPTER case=tiny-stable info=61646170746572\nTRIAL_CONFIG case=tiny-stable trial=($trial) profile=false completion=external_copy_wait\nVECTOR case=tiny-stable engine=sumie mode=gpu frames=32 delay_us=0 paths=2 commands=8 ui_rects=8 copies=1 copy_bytes=245760 warm=32 waits=64 records=0 retries=0 attempts=($attempts) geometry=(geometry-hash $hashes) geometry_frames=($hashes | str join ',') checksums=($checks | str join ',') samples_ns=($samples)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.01s"
}
export def prof [trial: string] {
    let on = ($trial == 'both' | into string)
    $"TRIAL_PARITY case=tiny-stable frames=64 admission=($on) compact=($on) info=61646170746572\nVECTOR_ADAPTER case=tiny-stable info=61646170746572\nTRIAL_COUNTERS case=tiny-stable trial=($trial) profile=true frames=32 completion=external_copy_wait path_hits=1 path_misses=2 path_clipped=0 path_cpu_fallbacks=0 atlas_uploads=2 atlas_bytes=3 atlas_rotations=0 path_quad_bytes=5 other_quad_bytes=6 quad_bytes=11 mask_bytes=3 staged_bytes=2 sent_bytes=3 draws=32 runs=32\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.01s"
}
def build [path: string, features: list<string>] {
    let row = {reason: compiler-artifact manifest_path: '/src/crates/vello-oracle/Cargo.toml' executable: $path target: {name: dynamic_vector_bench kind: [test]} profile: {test: true opt_level: '3'} features: $features package_id: 'p' fresh: false}
    let raw = $"($row | to json -r)\n({reason: build-finished success: true} | to json -r)"
    build-log-receipt $raw /src $path
}
def main [] {
    let sha = (0..<64 | each { 'a' } | str join); let ph = (0..<64 | each { 'b' } | str join); let commit = (0..<40 | each { 'c' } | str join)
    let env_builder = {|t| {VECTOR_CASE: tiny-stable VECTOR_TRIAL: $t VECTOR_FRAMES: '32' SUMIE_GPU_REQUIRED: '1' VECTOR_DELAY_US: '0' VECTOR_MODE: gpu VECTOR_ENGINE: sumie} }
    let args = ['--exact' 'vector_trial::benchmark_path_trial' '--ignored' '--nocapture' '--test-threads=1']
    let pargs = ['--exact' 'vector_trial::profile_path_trial' '--ignored' '--nocapture' '--test-threads=1']
    mut runs = []
    for i in 0..<2 {
        let order = (if $i == 0 { [off both] } else { [both off] })
        for t in $order {
            let out = (sample $t)
            $runs = ($runs | append {pair: $i trial: $t binary_sha256: $sha argv: (['/bin/latency'] | append $args) vector_env: (do $env_builder $t) started_utc: '2026-01-01T00:02:00Z' exit_code: 0 stdout: $out stderr: '' result: (parse-run $out sumie gpu 32 0 tiny-stable | get tiny-stable)})
        }
    }
    let counters = {|t| {case: tiny-stable trial: $t profile: 'true' frames: '32' completion: external_copy_wait path_hits: '1' path_misses: '2' path_clipped: '0' path_cpu_fallbacks: '0' atlas_uploads: '2' atlas_bytes: '3' atlas_rotations: '0' path_quad_bytes: '5' other_quad_bytes: '6' quad_bytes: '11' mask_bytes: '3' staged_bytes: '2' sent_bytes: '3' draws: '32' runs: '32'} }
    let profiles = ([off both] | each {|t| {trial: $t binary_sha256: $ph argv: (['/bin/profile'] | append $pargs) vector_env: (do $env_builder $t) started_utc: '2026-01-01T00:03:00Z' exit_code: 0 stdout: (prof $t) stderr: '' counters: (do $counters $t)} })
    let finger = {revision: $commit lock: $sha runner: $sha parser: $sha cohort: $sha latency_sha: $sha profile_sha: $ph}
    let conditions = {observer: 'synthetic' power: battery thermal: 'stable' processes: 'none' checks: [{time: '2026-01-01T00:00:00Z' load1: 1 free_bytes: 20000000000} {time: '2026-01-01T00:00:30Z' load1: 1 free_bytes: 20000000000} {time: '2026-01-01T00:01:00Z' load1: 1 free_bytes: 20000000000}]}
    let a = {schema: 1 environment_before: [] environment_after: [] source: '/src' commit: $commit latency_binary: '/bin/latency' profile_binary: '/bin/profile' latency_sha: $sha profile_sha: $ph latency_build: (build /bin/latency [gpu gpu-vector-trials]) profile_build: (build /bin/profile [gpu gpu-vector-trials gpu-profile]) build_command: 'synthetic' rustc_at_run: 'rustc' before: $finger after: $finger case: tiny-stable trial: both frames: 32 pairs: 2 adapter: '61646170746572' conditions: $conditions runs: $runs profiles: $profiles summary: {processes: ($runs | each {|r| {pair: $r.pair trial: $r.trial median_ns: 100.0 p95_ns: 100} }) off_over_trial_median_of_paired_medians: 1.0 off_over_trial_median_of_paired_p95: 1.0}}
    assert (audit-trial $a)
    mut calibration_runs = []
    for i in 0..<2 {
        let order = (if $i == 0 { [0 1000] } else { [1000 0] })
        for delay in $order {
            let out = (if $delay == 0 { sample off } else { sample off | str replace 'delay_us=0' 'delay_us=1000' | str replace --all '100,100' '1000100,1000100' })
            $calibration_runs = ($calibration_runs | append {pair: $i delay_us: $delay binary_sha256: $sha argv: (['/bin/latency'] | append $args) vector_env: (do $env_builder off | upsert VECTOR_DELAY_US ($delay | into string)) started_utc: '2026-01-01T00:04:00Z' exit_code: 0 stdout: $out stderr: '' result: (parse-run $out sumie gpu 32 $delay tiny-stable | get tiny-stable)})
        }
    }
    let calibrated = ($a | insert calibration {delay_us: 1000 runs: $calibration_runs shifts_ns: [1000000.0 1000000.0]})
    assert (audit-trial $calibrated)
    let no_shift_out = (sample off | str replace 'delay_us=0' 'delay_us=1000')
    let no_shift = ($calibrated | upsert calibration.runs.1.stdout $no_shift_out | upsert calibration.runs.1.result (parse-run $no_shift_out sumie gpu 32 1000 tiny-stable | get tiny-stable))
    rejects { audit-trial $no_shift | ignore }
    rejects { audit-trial ($calibrated | upsert calibration.shifts_ns [0 0]) | ignore }
    rejects { audit-trial ($calibrated | upsert calibration.runs.1.result.samples_ns (0..<32 | each { 100 })) | ignore }
    rejects { audit-trial ($calibrated | upsert calibration.runs.1.vector_env.VECTOR_DELAY_US '0') | ignore }
    rejects { audit-trial ($calibrated | upsert runs.0.vector_env.VECTOR_DELAY_US '1000') | ignore }
    rejects { audit-trial ($calibrated | upsert profiles.0.vector_env.VECTOR_DELAY_US '1000') | ignore }
    rejects { audit-trial ($calibrated | upsert calibration.delay_us 999) | ignore }
    rejects { audit-trial ($a | upsert runs.1.trial off) | ignore }
    rejects { audit-trial ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace 'profile=false' 'profile=true')) | ignore }
    rejects { audit-trial ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace 'samples_ns=100' 'samples_ns=NaN')) | ignore }
    rejects { audit-trial ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace 'TRIAL_PARITY' 'MISSING_PARITY')) | ignore }
    rejects { audit-trial ($a | upsert runs.0.stdout ($a.runs.0.stdout | str replace 'checksums=0000000000000000' 'checksums=1111111111111111')) | ignore }
    rejects { audit-trial ($a | upsert runs.0.stdout $"($a.runs.0.stdout)\nTRIAL_COUNTERS bogus=1") | ignore }
    rejects { audit-trial ($a | upsert profiles.0.stdout $"($a.profiles.0.stdout)\nTRIAL_CONFIG bogus=1") | ignore }
    rejects { audit-trial ($a | upsert profiles.0.stdout ($a.profiles.0.stdout | str replace 'path_hits=1' 'path_hits=NaN')) | ignore }
    rejects { audit-trial ($a | upsert conditions.checks.1.load1 2.1) | ignore }
    rejects { audit-trial ($a | upsert conditions.checks.1.load1 'NaN') | ignore }
    rejects { audit-trial ($a | upsert conditions.checks.1.time '2026-01-01T00:00:01Z') | ignore }
    rejects { audit-trial ($a | upsert conditions.checks.2.time '2025-12-31T23:00:00Z') | ignore }
    rejects { audit-trial ($a | upsert conditions.checks.1.free_bytes 1) | ignore }
    rejects { audit-trial ($a | upsert runs ($a.runs | drop 1)) | ignore }
    rejects { audit-trial ($a | upsert profile_sha $sha) | ignore }
    rejects { audit-trial ($a | upsert environment_after [{name: WGPU_BACKEND value: vulkan}]) | ignore }
    rejects { audit-trial ($a | upsert summary.off_over_trial_median_of_paired_p95 3) | ignore }
    print 'trial ABBA synthetic auditor: pass'
}
