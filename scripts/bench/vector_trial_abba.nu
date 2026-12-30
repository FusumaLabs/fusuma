#!/usr/bin/env nu
# Matched Sumie trial vs off. Measurements are host-observed completed copies, not display latency.
use dynamic_vector.nu [parse-run completed run-child require-binary verify-timeout]
use dynamic_vector_cohort.nu [build-log-receipt]
const CASES = [tiny-stable tiny-cycle tiny-stream large-stable large-cycle large-stream]
const LATENCY = ['--exact' 'vector_trial::benchmark_path_trial' '--ignored' '--nocapture' '--test-threads=1']
const PROFILE = ['--exact' 'vector_trial::profile_path_trial' '--ignored' '--nocapture' '--test-threads=1']
const SELF = (path self)
def fail [s: string] { error make {msg: $"trial ABBA: ($s)"} }
def digest [p: path] { open --raw $p | hash sha256 }
def cmd [name: string, args: list<string>] { let r = (do { ^$name ...$args } | complete); if $r.exit_code != 0 { fail $"($name) failed: ($r.stderr)" }; $r.stdout | str trim }
def fields [line: string] {
    mut out = {}
    for p in ($line | split row ' ' | skip 1 | where {|x| not ($x | is-empty) }) {
        let kv = ($p | split row '=')
        if ($kv | length) != 2 or ($kv.0 | is-empty) or ($kv.1 | is-empty) or $kv.0 in ($out | columns) { fail 'malformed or duplicate protocol field' }
        $out = ($out | insert $kv.0 $kv.1)
    }
    $out
}
def marker [text: string, name: string] {
    let rows = ($text | lines | where {|l| ($l | str index-of $"($name) ") >= 0 })
    if ($rows | length) != 1 { fail $"missing or duplicate ($name)" }
    let line = ($rows | first); fields ($line | str substring ($line | str index-of $"($name) ")..)
}
def absent [text: string, name: string] { if ($text | str contains $"($name) ") { fail $"unexpected ($name)" } }
def envs [case: string, trial: string, frames: int, delay: int = 0] { {VECTOR_CASE: $case VECTOR_TRIAL: $trial VECTOR_FRAMES: ($frames | into string) SUMIE_GPU_REQUIRED: '1' VECTOR_DELAY_US: ($delay | into string) VECTOR_MODE: 'gpu' VECTOR_ENGINE: 'sumie'} }
def gpu-environment [] { $env | transpose name value | where {|x| ($x.name | str starts-with 'WGPU_') or $x.name in [RUSTFLAGS CARGO_ENCODED_RUSTFLAGS VK_ICD_FILENAMES VK_DRIVER_FILES] } | sort-by name }
def test-args [profile: bool] { if $profile { $PROFILE } else { $LATENCY } }
def flags [trial: string] { {admission: ($trial in [admission both] | into string) compact: ($trial in [compact both] | into string)} }
def parity [out: string, case: string, trial: string, frames: int, adapter: string] {
    let f = (marker $out TRIAL_PARITY); let t = (flags $trial)
    if ($f | columns | sort) != [admission case compact frames info] or $f.case != $case or $f.frames != (($frames + 32) | into string) or $f.admission != $t.admission or $f.compact != $t.compact or $f.info != $adapter { fail 'parity marker mismatch' }
    let ix = ($out | str index-of 'TRIAL_PARITY ')
    for n in ['TRIAL_CONFIG ' 'TRIAL_COUNTERS ' 'VECTOR case='] { let at = ($out | str index-of $n); if $at >= 0 and $at < $ix { fail 'parity did not precede measurement' } }
}
def parse-latency [r: record, case: string, trial: string, frames: int, adapter: string, delay: int = 0] {
    completed $r; parity $r.stdout $case $trial $frames $adapter
    absent $r.stdout TRIAL_COUNTERS
    let f = (marker $r.stdout TRIAL_CONFIG)
    if $f != {case: $case trial: $trial profile: 'false' completion: 'external_copy_wait'} { fail 'latency config mismatch' }
    let result = (parse-run $r.stdout sumie gpu $frames $delay $case | get $case)
    if $result.adapter != $adapter { fail 'adapter mismatch' }
    $result
}
def parse-profile [r: record, case: string, trial: string, frames: int, adapter: string] {
    completed $r; parity $r.stdout $case $trial $frames $adapter
    absent $r.stdout TRIAL_CONFIG; absent $r.stdout VECTOR
    let a = (marker $r.stdout VECTOR_ADAPTER)
    if $a != {case: $case info: $adapter} { fail 'profile adapter mismatch' }
    let f = (marker $r.stdout TRIAL_COUNTERS)
    let keys = [atlas_bytes atlas_rotations atlas_uploads case completion draws frames mask_bytes other_quad_bytes path_clipped path_cpu_fallbacks path_hits path_misses path_quad_bytes profile quad_bytes runs sent_bytes staged_bytes trial]
    if ($f | columns | sort) != $keys or $f.case != $case or $f.trial != $trial or $f.profile != 'true' or $f.frames != ($frames | into string) or $f.completion != 'external_copy_wait' { fail 'profile config mismatch' }
    for key in ($keys | where {|k| $k not-in [case completion profile trial] }) {
        let v = ($f | get $key)
        if $v !~ '^\d+$' or (try { $v | into int | ignore; false } catch { true }) { fail 'invalid counter' }
    }
    $f
}
def child-contract [r: record, bin: string, sha: string, case: string, trial: string, frames: int, profile: bool, delay: int = 0] {
    if $r.binary_sha256 != $sha or $r.argv != ([$bin] | append (test-args $profile)) or $r.vector_env != (envs $case $trial $frames $delay) { fail 'child binary, args or environment mismatch' }
    try { $r.started_utc | into datetime | ignore } catch { fail 'invalid child timestamp' }
}
def require-conditions [c: record] {
    if ($c.checks | length) < 3 or $c.power not-in [AC battery] or ($c.thermal | str trim | is-empty) or ($c.processes | str trim | is-empty) or ($c.observer | str trim | is-empty) { fail 'missing host conditions' }
    let rows = ($c.checks | each {|r|
        let when = (try { $r.time | into datetime } catch { fail 'invalid condition timestamp' })
        let load = (try { $r.load1 | into float } catch { fail 'invalid load' })
        if $load < 0 or $load > 2.0 or ($load | into string | str lowercase) in ['nan' 'inf' '-inf'] or $r.free_bytes < 17179869184 { fail 'host load or disk floor' }
        {time: $when load1: $load}
    })
    if ($rows | get time) != ($rows | get time | sort) { fail 'condition order' }
    for i in 1..<($rows | length) { if (($rows | get $i | get time) - ($rows | get ($i - 1) | get time)) < 30sec { fail 'load checks less than 30 seconds apart' } }
}
def p95 [xs: list<int>] { $xs | sort | get (((($xs | length) * 95 + 99) // 100) - 1) }
def summary [runs: list, pairs: int, trial: string] {
    let ratios = (0..<$pairs | each {|i|
        let q = ($runs | where pair == $i); let a = ($q | where trial == off | first | get result.samples_ns); let b = ($q | where trial == $trial | first | get result.samples_ns)
        {median: (($a | math median) / ($b | math median)) p95: ((p95 $a) / (p95 $b))}
    })
    {processes: ($runs | each {|r| {pair: $r.pair trial: $r.trial median_ns: ($r.result.samples_ns | math median) p95_ns: (p95 $r.result.samples_ns)} }) off_over_trial_median_of_paired_medians: ($ratios | get median | math median) off_over_trial_median_of_paired_p95: ($ratios | get p95 | math median)}
}
# Independent, opt-in sensitivity calibration: two ABBA pairs, same off renderer and trajectory.
# Sleep is host time after completion, not GPU work; success is not a performance qualification.
export def audit-calibration [cal: record, bin: string, sha: string, case: string, frames: int, adapter: string, reference: record] {
    if $cal.delay_us < 1000 or $cal.delay_us > 50000 or ($cal.runs | length) != 4 { fail 'invalid calibration bounds or count' }
    mut shifts = []
    for i in 0..<2 {
        let order = (if $i == 0 { [0 $cal.delay_us] } else { [$cal.delay_us 0] })
        mut medians = {}
        for j in 0..<2 {
            let delay = ($order | get $j); let r = ($cal.runs | get ($i * 2 + $j))
            if $r.pair != $i or $r.delay_us != $delay { fail 'calibration order mismatch' }
            child-contract $r $bin $sha $case off $frames false $delay
            let result = (parse-latency $r $case off $frames $adapter $delay)
            if $result != $r.result { fail 'calibration stored latency mismatch' }
            for k in [geometry geometry_frames checksums paths commands ui_rects warm copies copy_bytes waits records retries attempts adapter] { if ($result | get $k) != ($reference | get $k) { fail $"calibration trajectory mismatch: ($k)" } }
            $medians = ($medians | upsert (if $delay == 0 { 'baseline' } else { 'delayed' }) ($result.samples_ns | math median))
        }
        $shifts = ($shifts | append ($medians.delayed - $medians.baseline))
    }
    # Demand both process-pair shifts, rather than a favorable pooled result.
    if ($shifts | any {|s| $s < ($cal.delay_us * 500) }) { fail 'injected delay not detected in both pairs' }
    if $cal.shifts_ns != $shifts { fail 'calibration summary mismatch' }
    true
}
export def audit-trial [a: record] {
    if $a.schema != 1 or $a.case not-in $CASES or $a.trial not-in [admission compact both] or $a.frames < 32 or $a.frames > 32736 or $a.pairs < 2 or ($a.pairs mod 2) != 0 { fail 'invalid configuration' }
    if $a.commit !~ '^[0-9a-f]{40}$' or $a.latency_sha !~ '^[0-9a-f]{64}$' or $a.profile_sha !~ '^[0-9a-f]{64}$' or $a.latency_sha == $a.profile_sha or $a.adapter !~ '^([0-9a-f]{2})+$' { fail 'invalid provenance' }
    if (try { ($a.adapter | decode hex | decode utf-8 | encode utf-8 | encode hex | str lowercase) != $a.adapter } catch { true }) { fail 'invalid adapter' }
    require-conditions $a.conditions
    for k in [source latency_binary profile_binary build_command rustc_at_run] { if (($a | get $k) | str trim | is-empty) { fail 'missing provenance' } }
    for label in [latency profile] {
        let build = ($a | get $"($label)_build"); let bin = ($a | get $"($label)_binary")
        if (build-log-receipt $build.raw_jsonl $a.source $bin) != $build { fail 'build receipt mismatch' }
        if 'gpu-vector-trials' not-in $build.features or (('gpu-profile' in $build.features) != ($label == 'profile')) { fail 'build feature mismatch' }
    }
    if $a.before != $a.after or $a.environment_before != $a.environment_after or $a.before.revision != $a.commit or $a.before.latency_sha != $a.latency_sha or $a.before.profile_sha != $a.profile_sha { fail 'source, binary or GPU environment drift' }
    for key in [lock runner parser cohort] { if ($a.before | get $key) !~ '^[0-9a-f]{64}$' { fail 'invalid source fingerprint' } }
    if ($a.runs | length) != ($a.pairs * 2) or ($a.profiles | length) != 2 { fail 'incomplete runs' }
    mut reference = {}
    for i in 0..<$a.pairs {
        let order = (if ($i mod 2) == 0 { [off $a.trial] } else { [$a.trial off] })
        for j in 0..<2 {
            let r = ($a.runs | get ($i * 2 + $j)); let t = ($order | get $j)
            if $r.pair != $i or $r.trial != $t { fail 'ABBA/BAAB order mismatch' }
            child-contract $r $a.latency_binary $a.latency_sha $a.case $t $a.frames false
            let result = (parse-latency $r $a.case $t $a.frames $a.adapter)
            if $result != $r.result { fail 'stored latency mismatch' }
            if ($reference | columns | is-empty) { $reference = $result }
            for k in [geometry geometry_frames checksums paths commands ui_rects warm copies copy_bytes waits records retries attempts adapter] { if ($result | get $k) != ($reference | get $k) { fail $"trajectory mismatch: ($k)" } }
        }
    }
    for i in 0..<2 {
        let r = ($a.profiles | get $i); let t = ([off $a.trial] | get $i)
        if $r.trial != $t { fail 'profile order mismatch' }
        child-contract $r $a.profile_binary $a.profile_sha $a.case $t $a.frames true
        if (parse-profile $r $a.case $t $a.frames $a.adapter) != $r.counters { fail 'counter mismatch' }
    }
    let calibration = ($a | get -o calibration | default null)
    if $calibration != null { audit-calibration $calibration $a.latency_binary $a.latency_sha $a.case $a.frames $a.adapter $reference | ignore }
    let cal_runs = (if $calibration == null { [] } else { $calibration.runs })
    # Project each cohort to scalar timestamps before joining. `flatten` on
    # receipt records can also expand their nested argv and counter fields.
    let run_times = ($a.runs | each {|r| $r.started_utc | into datetime })
    let profile_times = ($a.profiles | each {|r| $r.started_utc | into datetime })
    let cal_times = ($cal_runs | each {|r| $r.started_utc | into datetime })
    let times = ($run_times ++ $profile_times ++ $cal_times)
    if $times != ($times | sort) { fail 'process timestamps out of order' }
    let last_check = ($a.conditions.checks | last | get time | into datetime)
    let first_run = ($times | first)
    if $first_run < $last_check or ($first_run - $last_check) > 5min { fail 'host checks must precede the run by at most five minutes' }
    if (summary $a.runs $a.pairs $a.trial) != $a.summary { fail 'summary mismatch' }
    true
}
def fingerprint [source: string, latency: string, profile: string, revision: string] {
    if (cmd git ['-C' $source 'rev-parse' '--show-toplevel'] | path expand) != $source or not ((cmd git ['-C' $source 'status' '--porcelain=v1' '--untracked-files=all']) | is-empty) or (cmd git ['-C' $source 'rev-parse' 'HEAD^{commit}']) != $revision { fail 'source must be clean at exact commit' }
    let base = ($source | path join scripts bench)
    if (digest $SELF) != (digest ($base | path join 'vector_trial_abba.nu')) { fail 'runner not from frozen source' }
    {revision: $revision lock: (digest ($source | path join Cargo.lock)) runner: (digest $SELF) parser: (digest ($base | path join 'dynamic_vector.nu')) cohort: (digest ($base | path join 'dynamic_vector_cohort.nu')) latency_sha: (digest $latency) profile_sha: (digest $profile)}
}
def main [--source: path --commit: string --latency-binary: path --latency-sha: string --latency-log: path --profile-binary: path --profile-sha: string --profile-log: path --case: string --trial: string --adapter: string --conditions: path --build-command: string --pairs: int = 20 --frames: int = 128 --timeout: int = 600 --calibrate-delay-us: int = 0 --raw-dir: path --output: path --audit: path] {
    if $audit != null { let a = (open $audit); audit-trial $a | ignore; print 'PASS: audited matched trial receipts'; return }
    if ([$source $commit $latency_binary $latency_sha $latency_log $profile_binary $profile_sha $profile_log $case $trial $adapter $conditions $build_command $raw_dir $output] | any {|x| $x == null }) { fail 'missing required argument' }
    if $pairs < 2 or ($pairs mod 2) != 0 or $frames < 32 or $frames > 32736 or $timeout < 1 or $case not-in $CASES or $trial not-in [admission compact both] or $commit !~ '^[0-9a-f]{40}$' or $latency_sha !~ '^[0-9a-f]{64}$' or $profile_sha !~ '^[0-9a-f]{64}$' or $latency_sha == $profile_sha or $adapter !~ '^([0-9a-f]{2})+$' { fail 'invalid run arguments' }
    if $calibrate_delay_us != 0 and ($calibrate_delay_us < 1000 or $calibrate_delay_us > 50000) { fail 'calibration delay must be 1000..50000 microseconds' }
    verify-timeout
    let source = ($source | path expand); let lat = ($latency_binary | path expand); let prof = ($profile_binary | path expand); let raw = ($raw_dir | path expand); let out = ($output | path expand)
    if ($raw | path exists) or ($out | path exists) or ($raw | str starts-with $"($source)/") or ($out | str starts-with $"($source)/") or $raw == $source or $out == $source { fail 'output must be new and outside source' }
    let c = (open $conditions); require-conditions $c
    let before = (fingerprint $source $lat $prof $commit)
    require-binary $lat $latency_sha; require-binary $prof $profile_sha
    let lb = (build-log-receipt (open --raw $latency_log) $source $lat); let pb = (build-log-receipt (open --raw $profile_log) $source $prof)
    if 'gpu-vector-trials' not-in $lb.features or 'gpu-profile' in $lb.features or 'gpu-vector-trials' not-in $pb.features or 'gpu-profile' not-in $pb.features { fail 'binary build feature mismatch' }
    let last_check = ($c.checks | last | get time | into datetime)
    let now = (date now)
    if $now < $last_check or ($now - $last_check) > 5min { fail 'stale or future host checks' }
    let rustc = (cmd rustc ['-Vv']); let environment_before = (gpu-environment); mkdir --fail-if-exists $raw; cd $source
    mut runs = []
    for i in 0..<$pairs {
        let order = (if ($i mod 2) == 0 { [off $trial] } else { [$trial off] })
        for t in $order {
            let r = (run-child $lat $latency_sha $LATENCY (envs $case $t $frames) $timeout ($raw | path join $"latency-($i)-($t).json"))
            let result = (parse-latency $r $case $t $frames $adapter)
            let row = ($r | merge {pair: $i trial: $t result: $result})
            $runs = ($runs ++ [$row])
        }
    }
    let profiles = ([off $trial] | each {|t|
        let r = (run-child $prof $profile_sha $PROFILE (envs $case $t $frames) $timeout ($raw | path join $"profile-($t).json"))
        let counters = (parse-profile $r $case $t $frames $adapter)
        $r | insert trial $t | insert counters $counters
    })
    let calibration = (if $calibrate_delay_us != 0 {
        mut cal_runs = []
        mut shifts = []
        for i in 0..<2 {
            let order = (if $i == 0 { [0 $calibrate_delay_us] } else { [$calibrate_delay_us 0] })
            mut medians = {}
            for delay in $order {
                let r = (run-child $lat $latency_sha $LATENCY (envs $case off $frames $delay) $timeout ($raw | path join $"calibration-($i)-($delay).json"))
                let result = (parse-latency $r $case off $frames $adapter $delay)
                $medians = ($medians | upsert (if $delay == 0 { 'baseline' } else { 'delayed' }) ($result.samples_ns | math median))
                let row = ($r | merge {pair: $i delay_us: $delay result: $result})
                $cal_runs = ($cal_runs ++ [$row])
            }
            $shifts = ($shifts | append ($medians.delayed - $medians.baseline))
        }
        {delay_us: $calibrate_delay_us runs: $cal_runs shifts_ns: $shifts}
    } else { null })
    let after = (fingerprint $source $lat $prof $commit)
    let environment_after = (gpu-environment)
    let a = {schema: 1 environment_before: $environment_before environment_after: $environment_after source: $source commit: $commit latency_binary: $lat profile_binary: $prof latency_sha: $latency_sha profile_sha: $profile_sha latency_build: $lb profile_build: $pb build_command: $build_command rustc_at_run: $rustc before: $before after: $after case: $case trial: $trial frames: $frames pairs: $pairs adapter: $adapter conditions: $c runs: $runs profiles: $profiles calibration: $calibration summary: (summary $runs $pairs $trial)}
    audit-trial $a | ignore; $a | to json --indent 2 | save $out; print ($a.summary | to json)
}
