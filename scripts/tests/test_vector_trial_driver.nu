# Synthetic renderer executables under the real host timeout: no renderer or benchmark timing.
# Freeze the current inputs in a disposable Git fixture. Dependency maintenance
# intentionally changes the outer lockfile before running the quality gate.
const repo = (path self | path dirname | path dirname | path dirname | path expand)
let newdir = $'/tmp/sumie/trial-fake-(random uuid)'
mkdir $newdir
let dir = ($newdir | path expand)
let source = ($dir | path join source)
for file in [Cargo.lock crates/vello-oracle/Cargo.toml scripts/bench/vector_trial_abba.nu scripts/bench/dynamic_vector.nu scripts/bench/dynamic_vector_cohort.nu] {
    let target = ($source | path join $file)
    mkdir ($target | path dirname)
    cp ($repo | path join $file) $target
}
^git -C $source init -q
^git -C $source add -f .
^git -C $source -c user.name=Fixture -c user.email=fixture@example.invalid commit -q --no-gpg-sign -m 'Synthetic vector inputs'
let helper = ($repo | path join scripts/tests/test_vector_trial_abba.nu)
let latency = ($dir | path join 'latency.nu')
let profile = ($dir | path join 'profile.nu')
$"#!/usr/bin/env nu\nuse ($helper) [sample prof]\ndef main [--exact: string, --ignored, --nocapture, --test-threads: string] { if $env.VECTOR_DELAY_US == '0' { sample $env.VECTOR_TRIAL | print } else { sample $env.VECTOR_TRIAL | str replace 'delay_us=0' 'delay_us=1000' | str replace --all '100,100' '1000100,1000100' | print } }\n" | save $latency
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
let run = {|raw_dir, receipt| (do { ^nu --no-config-file ($source | path join scripts/bench/vector_trial_abba.nu) --source $source --commit $commit --latency-binary $latency --latency-sha $lsha --latency-log $ll --profile-binary $profile --profile-sha $psha --profile-log $pl --case tiny-stable --trial both --adapter 61646170746572 --conditions $conditions --build-command synthetic --pairs 2 --frames 32 --timeout 15 --calibrate-delay-us 1000 --raw-dir $raw_dir --output $receipt } | complete) }
# A changed fixture must still be rejected before starting any child process.
let marker = ($source | path join unexpected)
'dirty' | save $marker
let dirty = (do $run ($dir | path join dirty-raw) ($dir | path join dirty.json))
if $dirty.exit_code == 0 or ($dirty.stderr | ansi strip) !~ 'source must be clean at exact commit' {
    error make {msg: 'driver did not reject dirty fixture at source validation'}
}
rm $marker
let r = (do $run $raw $output)
if $r.exit_code != 0 { print $r.stderr; error make {msg: 'synthetic driver failed'} }
let audit = (do { ^nu --no-config-file ($source | path join scripts/bench/vector_trial_abba.nu) --audit $output } | complete)
if $audit.exit_code != 0 { print $audit.stderr; error make {msg: 'synthetic artifact audit failed'} }
let result = (open $output)
if ($result.calibration.runs | length) != 4 or $result.calibration.shifts_ns != [1000000.0 1000000.0] { error make {msg: 'synthetic calibration missing or wrong'} }
print $"synthetic external driver and audit pass; not GPU timing: ($dir)"
