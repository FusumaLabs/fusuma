#!/usr/bin/env nu
# Explicit opt-in experiment. It does not replace the ordinary Kani gate.
use kani_tsubo.nu [guard require-verdict]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def models [] {
    [damage_bounded_real_waste damage_pilot_target_zero damage_pilot_target_one damage_pilot_target_two]
}

export def controls [] {
    [
        {name: reach_real_waste, marker: 'reachable bounded real waste'}
        {name: reach_target_zero, marker: 'reachable target zero'}
        {name: reach_target_one, marker: 'reachable target one'}
        {name: reach_target_two, marker: 'reachable target two'}
        {name: reach_stub_zero, marker: 'stub zero reachable'}
        {name: reach_stub_large, marker: 'stub large reachable'}
    ]
}

export def model-flags [name: string] {
    if ($name | str starts-with 'damage_pilot_') or ($name | str starts-with 'reach_target_') or ($name | str starts-with 'reach_stub_') or $name == 'damage_three_nondeterministic_waste' { ['-Z' 'stubbing'] } else { [] }
}

# Kani --harness is substring-matched, not an exact-name selector. Reject
# both collisions and a selected control when the requested proof differs.
export def require-selection [r: record, name: string] {
    let actual = ($r.stdout | ansi strip | lines | where { |line| $line | str starts-with 'Checking harness ' })
    let expected = $'Checking harness pieces::kani_damage::($name)...'
    if $actual != [$expected] { error make {msg: 'KANI FAILURE: expected exactly the named harness'} }
}

# A compiler error, timeout, or any unexpected failing property is not a
# nonvacuity witness. Inspect the description in the *same* failed check.
export def require-control [r: record, marker: string] {
    if $r.exit_code != 1 or not ($r.stdout | str contains 'VERIFICATION:- FAILED') {
        error make {msg: 'KANI CONTROL FAILURE: missing expected verifier failure'}
    }
    let failed = ($r.stdout | split row "\nCheck " | where { |section| $section | str contains '- Status: FAILURE' })
    if ($failed | length) != 1 { error make {msg: 'KANI CONTROL FAILURE: expected exactly one failed property'} }
    let description = ($failed.0 | lines | where { |line| $line | str contains '- Description: ' })
    if ($description | length) != 1 or not ($description.0 | str contains $marker) {
        error make {msg: 'KANI CONTROL FAILURE: failure is not the sole named assertion'}
    }
}

export def require-stub [r: record] {
    if not ($r.stdout | str contains '- Stub: super :: waste -> pilot_waste') {
        error make {msg: 'KANI PILOT FAILURE: required waste stub was not reported'}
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
    {source: $head, kani: ($version.stdout | str trim), rustc: (^rustc -Vv), harnesses: (models), controls: (controls), scope: 'experimental bounded waste overapproximation with postcondition partitions'} | to json --indent 2 | save ($out | path join provenance.json)
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    $env.CARGO_TERM_COLOR = 'never'
    mut failed = []
    for name in (models) {
        print $'Proving fusuma-ui::($name)'
        let started = (date now)
        let flags = (model-flags $name)
        let result = (do { ^timeout 600s cargo kani -p fusuma-ui --harness $name --no-default-features ...$flags } | complete)
        let elapsed_ms = (((date now) - $started) / 1ms | into int)
        $result.stdout | ansi strip | save ($out | path join $'($name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($name).stderr.log')
        let success = (try {
            require-selection $result $name
            require-verdict $result
            if not ($flags | is-empty) { require-stub $result }
            true
        } catch { false })
        {harness: $name, elapsed_ms: $elapsed_ms, exit_code: $result.exit_code, success: $success} | to json --indent 2 | save ($out | path join $'($name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if not $success { $failed = ($failed | append $name) }
    }
    for control in (controls) {
        let name = $control.name
        print $'Checking expected failure fusuma-ui::($name)'
        let started = (date now)
        let flags = (model-flags $name)
        let result = (do { ^timeout 120s cargo kani -p fusuma-ui --harness $name --no-default-features ...$flags } | complete)
        let elapsed_ms = (((date now) - $started) / 1ms | into int)
        $result.stdout | ansi strip | save ($out | path join $'($name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($name).stderr.log')
        let success = (try {
            require-selection $result $name
            require-control $result $control.marker
            if not ($flags | is-empty) { require-stub $result }
            true
        } catch { false })
        {harness: $name, elapsed_ms: $elapsed_ms, exit_code: $result.exit_code, expected_failure: $control.marker, success: $success} | to json --indent 2 | save ($out | path join $'($name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if not $success { $failed = ($failed | append $name) }
    }
    if not ($failed | is-empty) { error make {msg: $'KANI PILOT FAILURE: ($failed | str join ", ")'} }
    print 'All bounded experimental partitions and nonvacuity controls returned required verdicts; independent review and the ordinary Kani gate remain required.'
}
