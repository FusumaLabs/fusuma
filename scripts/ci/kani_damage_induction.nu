#!/usr/bin/env nu
# Opt-in experiment; the ordinary multi-engine job remains mandatory.
use kani_tsubo.nu [guard require-verdict]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def cases [] {
    [
        {name: damage_induction_base, marker: null, seconds: 600}
        {name: damage_induction_transition, marker: null, seconds: 900}
        {name: damage_reach_base, marker: 'damage induction base reachable', seconds: 120}
        {name: damage_reach_one, marker: 'damage induction one-piece transition reachable', seconds: 120}
        {name: damage_reach_two, marker: 'damage induction two-piece transition reachable', seconds: 120}
    ]
}

export def require-selection [r: record, name: string] {
    let actual = ($r.stdout | ansi strip | lines | where {|line| $line | str starts-with 'Checking harness '})
    let expected = $'Checking harness pieces::kani_damage_induction::($name)...'
    if $actual != [$expected] { error make {msg: 'KANI FAILURE: expected exactly the named induction harness'} }
}

export def require-control [r: record, marker: string] {
    if $r.exit_code != 1 or not ($r.stdout | str contains 'VERIFICATION:- FAILED') {
        error make {msg: 'KANI CONTROL FAILURE: missing expected verifier failure'}
    }
    let failed = ($r.stdout | ansi strip | split row "\nCheck " | where {|section| $section | str contains '- Status: FAILURE'})
    if ($failed | length) != 1 { error make {msg: 'KANI CONTROL FAILURE: expected exactly one failed property'} }
    let description = ($failed.0 | lines | where {|line| $line | str contains '- Description: '})
    if ($description | length) != 1 or not ($description.0 | str contains $marker) {
        error make {msg: 'KANI CONTROL FAILURE: wrong failing assertion'}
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
    {source: $head, kani: ($version.stdout | str trim), rustc: (^rustc -Vv), cases: (cases), scope: 'experimental bounded one-step induction'} | to json --indent 2 | save ($out | path join provenance.json)
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    $env.CARGO_TERM_COLOR = 'never'
    mut failed = []
    for item in (cases) {
        let started = (date now)
        let result = (do { ^timeout $'($item.seconds)s' cargo kani -p fusuma-ui --harness $item.name --no-default-features } | complete)
        let elapsed_ms = (((date now) - $started) / 1ms | into int)
        $result.stdout | ansi strip | save ($out | path join $'($item.name).stdout.log')
        $result.stderr | ansi strip | save ($out | path join $'($item.name).stderr.log')
        let success = (try {
            require-selection $result $item.name
            if $item.marker == null { require-verdict $result } else { require-control $result $item.marker }
            true
        } catch { false })
        {harness: $item.name, elapsed_ms: $elapsed_ms, exit_code: $result.exit_code, expected_failure: $item.marker, success: $success} | to json --indent 2 | save ($out | path join $'($item.name).json')
        print --no-newline $result.stdout
        print --stderr --no-newline $result.stderr
        if not $success { $failed = ($failed | append $item.name) }
    }
    if not ($failed | is-empty) { error make {msg: $'KANI INDUCTION PILOT FAILURE: ($failed | str join ", ")'} }
    print 'Both experimental induction obligations and reachability controls returned required verdicts; review composition separately. The ordinary gate remains required.'
}
