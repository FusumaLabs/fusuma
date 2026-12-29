# Synthetic executables and a timeout stub only: no renderer or real timing.
# Requires a clean committed source tree because the driver verifies source identity.
const source = (path self | path dirname | path dirname | path dirname | path expand)
let newdir = $'/tmp/sumie/trial-fake-(random uuid)'
mkdir $newdir
let dir = ($newdir | path expand)
let helper = ($source | path join scripts/tests/test_vector_trial_abba.nu)
let fakebin = ($dir | path join fakebin); mkdir $fakebin
let timeout_stub = ($fakebin | path join timeout)
'#!/usr/bin/env nu
def main [--version, --signal: string, --kill-after: string, --exact: string, --ignored, --nocapture, --test-threads: string, duration: string = "", executable: string = ""] { if $version { print "synthetic GNU coreutils"; return }; run-external $executable ...["--exact" $exact "--ignored" "--nocapture" "--test-threads" $test_threads] }
' | save $timeout_stub
^chmod +x $timeout_stub
let latency = ($dir | path join 'latency.nu')
let profile = ($dir | path join 'profile.nu')
$"#!/usr/bin/env nu\nuse ($helper) [sample prof]\ndef main [--exact: string, --ignored, --nocapture, --test-threads: string] { sample $env.VECTOR_TRIAL | print }\n" | save $latency
$"#!/usr/bin/env nu\nuse ($helper) [sample prof]\ndef main [--exact: string, --ignored, --nocapture, --test-threads: string] { prof $env.VECTOR_TRIAL | print }\n" | save $profile
^chmod +x $latency $profile
let lsha = (open --raw $latency | hash sha256)
let psha = (open --raw $profile | hash sha256)
let build = {|exe, fs| let row = {reason: compiler-artifact manifest_path: ($source | path join crates/vello-oracle/Cargo.toml) executable: $exe target: {name: dynamic_vector_bench kind: [test]} profile: {test: true opt_level: '3'} features: $fs package_id: p fresh: false}; $"($row | to json -r)\n({reason: build-finished success: true} | to json -r)\n" }
let ll = ($dir | path join 'latency.jsonl'); let pl = ($dir | path join 'profile.jsonl')
do $build $latency [gpu gpu-vector-trials] | save $ll
do $build $profile [gpu gpu-vector-trials gpu-profile] | save $pl
let now = (date now)
let host = {observer: synthetic power: battery thermal: synthetic processes: synthetic checks: [{time: ($now - 70sec | format date '%+') load1: 1 free_bytes: 20000000000} {time: ($now - 35sec | format date '%+') load1: 1 free_bytes: 20000000000} {time: ($now | format date '%+') load1: 1 free_bytes: 20000000000}]}
let conditions = ($dir | path join 'conditions.json'); $host | to json | save $conditions
let commit = (^git -C $source rev-parse HEAD | str trim)
let output = ($dir | path join out.json); let raw = ($dir | path join raw)
let r = (with-env {PATH: ([$fakebin] | append ($env.PATH | split row (char esep)))} { do { ^nu --no-config-file ($source | path join scripts/bench/vector_trial_abba.nu) --source $source --commit $commit --latency-binary $latency --latency-sha $lsha --latency-log $ll --profile-binary $profile --profile-sha $psha --profile-log $pl --case tiny-stable --trial both --adapter 61646170746572 --conditions $conditions --build-command synthetic --pairs 2 --frames 32 --timeout 15 --raw-dir $raw --output $output } | complete })
if $r.exit_code != 0 { print $r.stderr; error make {msg: 'synthetic driver failed'} }
let audit = (do { ^nu --no-config-file ($source | path join scripts/bench/vector_trial_abba.nu) --audit $output } | complete)
if $audit.exit_code != 0 { print $audit.stderr; error make {msg: 'synthetic artifact audit failed'} }
print $"synthetic external driver and audit pass: ($dir)"
