#!/usr/bin/env nu
# Separate bounded Tsubo result; never substitutes for the ordinary Kani gate.
use kani_tsubo.nu [guard require-verdict]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def proofs [] {
    [tsubo_extended_batch_short_output_atomic tsubo_extended_batch_short_scratch_atomic
     tsubo_extended_batch_short_extents_zero_atomic tsubo_extended_batch_short_extents_one_atomic
     tsubo_extended_batch_late_invalid_atomic tsubo_extended_batch_success_contract]
}

export def controls [] {
    [
        {name: tsubo_extended_batch_extents_zero_nonvacuity, marker: 'reachable extents zero control'}
        {name: tsubo_extended_batch_extents_one_nonvacuity, marker: 'reachable extents one control'}
    ]
}

# Kani's --harness filter can select multiple names; require exactly this one.
export def require-selection [r: record, name: string] {
    let actual = ($r.stdout | ansi strip | lines | where { |line| $line | str starts-with 'Checking harness ' })
    let expected = $'Checking harness extended_grid::kani_extended_grid::($name)...'
    if $actual != [$expected] { error make {msg: 'KANI FAILURE: expected exactly the named harness'} }
}

# Reject compile errors, timeouts, missing results, and unrelated failed properties.
export def require-control [r: record, marker: string] {
    let stdout = ($r.stdout | ansi strip)
    if $r.exit_code != 1 or not ($stdout | str contains 'VERIFICATION:- FAILED') {
        error make {msg: 'KANI CONTROL FAILURE: missing expected verifier failure'}
    }
    let failed = ($stdout | split row "\nCheck " | where { |section| $section | str contains '- Status: FAILURE' })
    if ($failed | length) != 1 { error make {msg: 'KANI CONTROL FAILURE: expected exactly one failed property'} }
    let description = ($failed.0 | lines | where { |line| $line | str contains '- Description: ' })
    if ($description | length) != 1 or not ($description.0 | str contains $'"($marker)"') {
        error make {msg: 'KANI CONTROL FAILURE: wrong assertion'}
    }
}

def main [expected: string, output: path] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    let status = (^git -C $ROOT status --porcelain --untracked-files=no)
    guard $expected $head $status
    let version = (do { ^cargo kani --version } | complete)
    if $version.exit_code != 0 or not ($version.stdout | str contains '0.69.0') {
        error make {msg: 'ENVIRONMENT UNAVAILABLE: Kani 0.69.0 is required'}
    }
    let out = ($output | path expand)
    if ($out | path exists -n) { error make {msg: 'INPUT ERROR: output directory must not already exist'} }
    mkdir $out
    {source: $head, kani: ($version.stdout | str trim), rustc: (^rustc -Vv), proofs: (proofs), controls: (controls), scope: 'bounded extended-batch Tsubo proof only'} | to json --indent 2 | save ($out | path join provenance.json)
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    $env.CARGO_TERM_COLOR = 'never'
    let targets = ((proofs | each { |name| {name: $name, marker: null} }) | append (controls))
    mut failed = []
    for target in $targets {
        let name = $target.name
        print $'Checking tsubo::($name)'
        let started = (date now)
        let result = (do { ^timeout 600s cargo kani -p tsubo --harness $name } | complete)
        let elapsed_ms = (((date now) - $started) / 1ms | into int)
        $result.stdout | ansi strip | save ($out | path join $'($name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($name).stderr.log')
        let success = (try {
            require-selection $result $name
            if $target.marker == null { require-verdict $result } else { require-control $result $target.marker }
            true
        } catch { false })
        {harness: $name, elapsed_ms: $elapsed_ms, exit_code: $result.exit_code, expected_failure: $target.marker, success: $success} | to json --indent 2 | save ($out | path join $'($name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if not $success { $failed = ($failed | append $name) }
    }
    if not ($failed | is-empty) { error make {msg: $'KANI BATCH FAILURE: ($failed | str join ", ")'} }
    print 'Bounded Tsubo batch proofs and named reachability controls verified; the independent ordinary multi-engine gate remains required.'
}
