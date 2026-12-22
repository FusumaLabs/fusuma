#!/usr/bin/env nu
use std/assert
use ../bench/dynamic_vector.nu [geometry-hash parse-run check-pair budget-counts verify-control summarize audit require-binary run-child parity-adapter require-parity-adapter]

const CASES = [tiny-stable tiny-cycle tiny-stream large-stable large-cycle large-stream]
const TEST = (path self)

def rejects [f: closure] { assert (try { do $f; false } catch { true }) }
def hex32 [x: int] { $x | format number | get lowerhex | str replace '0x' '' | fill -a right -c '0' -w 8 }
def phase-hash [i: int] { $"00000000(hex32 $i)" }

def record [case: string, engine: string, mode: string, delay: int = 0, ns: int = 1] {
    let stable = ($case | str ends-with stable); let cycle = ($case | str ends-with cycle)
    let phases = (0..<64 | each {|i| if $stable { 0 } else if $cycle { $i mod 32 } else { $i } })
    let hashes = ($phases | each {|i| phase-hash $i })
    let checks = (0..<32 | each {|i| phase-hash (if $stable { 0 } else { $i }) })
    let gpu = ($mode == 'gpu'); let waits = (if $gpu { 64 } else { 0 }); let records = (if $gpu and $engine == 'vello' { 64 } else { 0 })
    let attempts = (if $gpu { 0..<64 | each { '1' } | str join ',' } else { '-' })
    let prefix = (if $gpu { $"VECTOR_ADAPTER case=($case) info=61646170746572\n" } else { '' })
    $"($prefix)VECTOR case=($case) engine=($engine) mode=($mode) frames=32 delay_us=($delay) paths=2 commands=8 ui_rects=8 copies=(if $gpu { 1 } else { 0 }) copy_bytes=(if $gpu { 245760 } else { 0 }) warm=32 waits=($waits) records=($records) retries=0 attempts=($attempts) geometry=(geometry-hash $hashes) geometry_frames=($hashes | str join ',') checksums=($checks | str join ',') samples_ns=(0..<32 | each { $ns | into string } | str join ',')"
}

def output [engine: string, mode: string = cpu, delay: int = 0, ns: int = 1] {
    $CASES | each {|case| record $case $engine $mode $delay $ns } | str join "\n"
}

def main [] {
    # These are independent known FNV-1a u64 results, including the offset-basis overflow boundary.
    assert equal (geometry-hash []) 'cbf29ce484222325'
    assert equal (geometry-hash ['0000000000000000']) 'af63bd4c8601b7df'
    assert equal (geometry-hash ['ffffffffffffffff']) '509c41b379fe466e'
    assert equal (geometry-hash ['0123456789abcdef' 'fedcba9876543210' 'ff00ff00f00ff00f']) 'b150457dbd5463df'
    let raw = (output sumie)
    let a = (parse-run $raw sumie cpu 32)
    let b = (parse-run (output vello) vello cpu 32)
    check-pair $a $b
    assert equal (budget-counts [9 10 11] 10) {samples: 3 over_budget: 1}
    rejects { budget-counts [1] 0 | ignore }
    rejects { parse-run ($raw | str replace 'paths=2' 'paths=0') sumie cpu 32 | ignore }
    rejects { parse-run ($raw | str replace 'delay_us=0' 'delay_us=1') sumie cpu 32 | ignore }
    rejects { parse-run ($raw | str replace 'retries=0' 'retries=1') sumie cpu 32 | ignore }
    rejects { parse-run ($raw | str replace 'geometry_frames=0000000000000000,0000000000000001' 'geometry_frames=0000000000000000,0000000000000000') sumie cpu 32 | ignore }
    let stream = (record tiny-stream sumie cpu)
    let hashes = (0..<64 | each {|i| phase-hash $i })
    let repeated = ($hashes | update 1 (phase-hash 0))
    let mutant = ($stream | str replace $"geometry=(geometry-hash $hashes)" $"geometry=(geometry-hash $repeated)" | str replace ($hashes | str join ',') ($repeated | str join ','))
    rejects { parse-run ($raw | str replace $stream $mutant) sumie cpu 32 | ignore }
    rejects { parse-run $"($raw)\n(record tiny-stable sumie cpu)" sumie cpu 32 | ignore }
    let gpu_a = (parse-run (output sumie gpu) sumie gpu 32)
    let gpu_b = (parse-run (output vello gpu) vello gpu 32)
    check-pair $gpu_a $gpu_b
    let other_adapter = (parse-run ((output vello gpu) | str replace -a 'info=61646170746572' 'info=6f74686572') vello gpu 32)
    rejects { check-pair $gpu_a $other_adapter }
    let shared = 'VECTOR_PARITY_SHARED info=61646170746572'
    assert equal (parity-adapter $shared) '61646170746572'
    require-parity-adapter (parity-adapter $shared) $gpu_a
    rejects { require-parity-adapter (parity-adapter $shared) $other_adapter }
    rejects { parity-adapter '' | ignore }
    rejects { parity-adapter $"($shared)\n($shared)" | ignore }
    rejects { parity-adapter 'VECTOR_PARITY_SHARED info=ff' | ignore }
    rejects { parity-adapter 'VECTOR_PARITY_SHAREDjunk info=61646170746572' | ignore }
    rejects { parse-run ((output vello gpu) | str replace 'attempts=1,1,1' 'attempts=1,2,1') vello gpu 32 | ignore }
    rejects { parse-run ((output vello gpu) | str replace 'records=64' 'records=63') vello gpu 32 | ignore }
    rejects { parse-run ((output sumie gpu) | str replace 'info=61646170746572' 'info=ff') sumie gpu 32 | ignore }
    let control = (parse-run (output sumie cpu 1 1001) sumie cpu 32 1)
    verify-control $a $control 1000
    rejects { verify-control $a (parse-run (output sumie cpu 1 999) sumie cpu 32 1) 1000 }
    rejects { verify-control (parse-run (output sumie cpu 0 900) sumie cpu 32) (parse-run (output sumie cpu 1 1100) sumie cpu 32 1) 1000 }
    mut runs = []
    let hash = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    for i in 0..<2 {
        let order = (if $i == 0 { [sumie vello] } else { [vello sumie] })
        for engine in $order {
            let stdout = $"(output $engine)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s"
            $runs = ($runs | append {pair: $i engine: $engine binary_sha256: $hash exit_code: 0 stdout: $stdout stderr: '' results: (parse-run $stdout $engine cpu 32)})
        }
    }
    let varied = ($runs | each {|run| $run | upsert results.tiny-stable.samples_ns (1..32 | each {|x| $x }) })
    let summary = (summarize $varied 2 16)
    assert equal $summary.tiny-stable.sumie.median_of_process_medians_ns 16.5
    assert equal $summary.tiny-stable.sumie.median_of_process_p95_ns 31
    assert equal $summary.tiny-stable.sumie.budget_by_process.0.over_budget 16
    let control_stdout = $"(output sumie cpu 1 1001)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s"
    let control_receipt = {delay_us: 1 binary_sha256: $hash exit_code: 0 stdout: $control_stdout stderr: '' results: (parse-run $control_stdout sumie cpu 32 1)}
    let parity = {binary_sha256: $hash exit_code: 0 stdout: 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s' stderr: ''}
    let artifact = {schema: 3 mode: cpu frames: 32 pairs: 2 warmup: 32 budget_ns: 10 binary_sha256: $hash parity: $parity runs: $runs negative_control: $control_receipt summary: (summarize $runs 2 10)}
    audit $artifact | ignore
    rejects { audit ($artifact | upsert runs.0.binary_sha256 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb') | ignore }
    rejects { audit ($artifact | upsert summary.tiny-stable.sumie.budget_by_process.0.over_budget 5) | ignore }
    rejects { audit ($artifact | upsert summary.tiny-stable.sumie.median_of_process_p95_ns 999) | ignore }
    rejects { audit ($artifact | upsert negative_control.stdout ($control_stdout | str replace 'delay_us=1' 'delay_us=0')) | ignore }
    rejects { audit ($artifact | upsert runs.2.pair 0) | ignore }
    mut gpu_runs = []
    for i in 0..<2 {
        let order = (if $i == 0 { [sumie vello] } else { [vello sumie] })
        for engine in $order {
            let stdout = $"(output $engine gpu)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s"
            $gpu_runs = ($gpu_runs | append {pair: $i engine: $engine binary_sha256: $hash exit_code: 0 stdout: $stdout stderr: '' results: (parse-run $stdout $engine gpu 32)})
        }
    }
    let gpu_control_stdout = $"(output sumie gpu 1 1001)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s"
    let gpu_control = {delay_us: 1 binary_sha256: $hash exit_code: 0 stdout: $gpu_control_stdout stderr: '' results: (parse-run $gpu_control_stdout sumie gpu 32 1)}
    let gpu_parity = {binary_sha256: $hash exit_code: 0 stdout: $"($shared)\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s" stderr: ''}
    let gpu_artifact = ($artifact | upsert mode gpu | upsert parity $gpu_parity | upsert runs $gpu_runs | upsert negative_control $gpu_control | upsert summary (summarize $gpu_runs 2 10))
    audit $gpu_artifact | ignore
    rejects { audit ($gpu_artifact | upsert parity.stdout 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s') | ignore }
    rejects { audit ($gpu_artifact | upsert parity.stdout "VECTOR_PARITY_SHARED info=6f74686572\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s") | ignore }

    # Synthetic process only: a stub timeout and a child returning an error, never a renderer.
    let scratch = ($'/tmp/sumie/eng07-nu-test-(random uuid)' | path expand)
    mkdir $scratch
    let timeout = ($scratch | path join 'timeout'); let executable = ($scratch | path join 'fake-child'); let receipt = ($scratch | path join 'failed-child.json')
    '#!/bin/sh
if [ "$1" = --version ]; then echo "timeout (GNU coreutils) synthetic"; exit 0; fi
shift 3
exec "$@"
' | save $timeout
    '#!/bin/sh
printf "synthetic failure\n" >&2
exit 7
' | save $executable
    ^chmod +x $timeout $executable
    let expected = (open --raw $executable | hash sha256)
    let child = (with-env {PATH: ([$scratch] | append $env.PATH)} { run-child $executable $expected [] {} 1 $receipt })
    assert equal $child.exit_code 7
    assert ($child.stderr | str contains 'synthetic failure')
    assert equal (open $receipt | get exit_code) 7
    'changed' | save -f $executable
    rejects { require-binary $executable $expected }
    let self_changing = ($scratch | path join 'self-changing')
    '#!/bin/sh
printf "\\n" >> "$0"
' | save $self_changing
    ^chmod +x $self_changing
    let before_change = (open --raw $self_changing | hash sha256)
    let changed_receipt = ($scratch | path join 'changed-child.json')
    rejects { with-env {PATH: ([$scratch] | append $env.PATH)} { run-child $self_changing $before_change [] {} 1 $changed_receipt | ignore } }
    assert ($changed_receipt | path exists)

    # Full driver flow with a fake Git and fake child records; no benchmark or renderer runs.
    let fake_source = ($scratch | path join 'source'); mkdir $fake_source
    'synthetic lock' | save ($fake_source | path join 'Cargo.lock')
    let fake_git = ($scratch | path join 'git')
    '#!/bin/sh
if [ "$3" = status ]; then if [ "$MOCK_DIRTY" = 1 ]; then echo "?? unexpected"; fi; exit 0; fi
if [ "$4" = --show-toplevel ]; then echo "$MOCK_SOURCE"; exit 0; fi
echo 1111111111111111111111111111111111111111
' | save $fake_git
    ^chmod +x $fake_git
    let fake_bench = ($scratch | path join 'fake-bench')
    let a_out = (output sumie); let b_out = (output vello); let c_out = (output sumie cpu 1 1001)
    let ga_out = (output sumie gpu); let gb_out = (output vello gpu); let gc_out = (output sumie gpu 1 1001)
    let fake_text = $'#!/bin/sh
case "$VECTOR_MODE:$VECTOR_ENGINE:$VECTOR_DELAY_US" in
gpu::0) echo "VECTOR_PARITY_SHARED info=61646170746572" ;;
cpu:sumie:0) cat <<SUMIE
($a_out)
SUMIE
;;
cpu:vello:0) cat <<VELLO
($b_out)
VELLO
;;
cpu:sumie:1) cat <<CONTROL
($c_out)
CONTROL
;;
gpu:sumie:0) cat <<GSUMIE
($ga_out)
GSUMIE
;;
gpu:vello:0) cat <<GVELLO
($gb_out)
GVELLO
;;
gpu:sumie:1) cat <<GCONTROL
($gc_out)
GCONTROL
;;
esac
echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.01s"
'
    $fake_text | save $fake_bench
    ^chmod +x $fake_bench
    let fake_hash = (open --raw $fake_bench | hash sha256)
    let result_file = ($scratch | path join 'result.json'); let raw_dir = ($scratch | path join 'raw')
    let script = ($TEST | path dirname | path join '../bench/dynamic_vector.nu' | path expand)
    let driver = (with-env {PATH: ([$scratch] | append $env.PATH), MOCK_SOURCE: $fake_source} { do { ^nu $script --binary $fake_bench --expected-binary-sha256 $fake_hash --source $fake_source --source-commit '1111111111111111111111111111111111111111' --mode cpu --pairs 2 --frames 32 --budget-ns 10 --control-delay-us 1 --timeout 5 --output $result_file --raw-dir $raw_dir --build synthetic --cpu-model synthetic --conditions synthetic } | complete })
    if $driver.exit_code != 0 { error make {msg: $"synthetic full driver failed: ($driver.stderr)"} }
    let artifact = (open $result_file)
    audit $artifact | ignore
    assert equal ($artifact.runs | get engine) [sumie vello vello sumie]
    assert equal (ls $raw_dir | length) 6
    let audited = (do { ^nu $script --audit $result_file } | complete)
    if $audited.exit_code != 0 { error make {msg: $"synthetic artifact CLI audit failed: ($audited.stderr)"} }
    assert ($audited.stdout | str contains 'PASS: audited 2 AB/BA pairs')
    let gpu_result = ($scratch | path join 'gpu.json'); let gpu_raw = ($scratch | path join 'gpu-raw')
    let gpu_driver = (with-env {PATH: ([$scratch] | append $env.PATH), MOCK_SOURCE: $fake_source} { do { ^nu $script --binary $fake_bench --expected-binary-sha256 $fake_hash --source $fake_source --source-commit '1111111111111111111111111111111111111111' --mode gpu --adapter synthetic --pairs 2 --frames 32 --budget-ns 10 --control-delay-us 1 --timeout 5 --output $gpu_result --raw-dir $gpu_raw --build synthetic --cpu-model synthetic --conditions synthetic } | complete })
    if $gpu_driver.exit_code != 0 { error make {msg: $"synthetic GPU-mode driver failed: ($gpu_driver.stderr)"} }
    let gpu_artifact = (open $gpu_result)
    audit $gpu_artifact | ignore
    assert equal ($gpu_artifact.runs | get engine) [sumie vello vello sumie]
    assert equal (ls $gpu_raw | length) 6
    let dirty = (with-env {PATH: ([$scratch] | append $env.PATH), MOCK_SOURCE: $fake_source, MOCK_DIRTY: '1'} { do { ^nu $script --binary $fake_bench --expected-binary-sha256 $fake_hash --source $fake_source --source-commit '1111111111111111111111111111111111111111' --mode cpu --pairs 2 --frames 32 --budget-ns 10 --control-delay-us 1 --timeout 5 --output ($scratch | path join 'dirty.json') --raw-dir ($scratch | path join 'dirty-raw') --build synthetic --cpu-model synthetic --conditions synthetic } | complete })
    assert ($dirty.exit_code != 0)
    assert ($dirty.stderr | str contains 'source must be clean')
    print 'ENG-07 parser, FNV, matched pairs, control, budget, artifact, raw receipts and synthetic CPU/GPU-mode driver: pass'
}
