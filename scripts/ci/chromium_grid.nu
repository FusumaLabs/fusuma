#!/usr/bin/env nu
# Exact-checkout Q18 browser differential. Imports alone never start Chromium.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def guard [expected: string, head: string, tracked_status: string] {
    if $expected !~ '^[a-f0-9]{40}$' or $head != $expected {
        error make {msg: 'INPUT ERROR: expected full checkout SHA must equal HEAD'}
    }
    if not ($tracked_status | str trim | is-empty) {
        error make {msg: 'INPUT ERROR: tracked checkout is dirty'}
    }
}

# Keep the mode and the test names together; a missing/filtered test must not pass.
export def modes [] {
    [
        {features: 'box-model', label: 'fixed'}
        {features: 'box-model,alloc', label: 'alloc'}
    ]
}

export def require-one-test [result: record, label: string] {
    if $result.exit_code != 0 {
        error make {msg: $'TEST FAILURE: ($label) failed; see saved test log'}
    }
    if not ($result.stdout | str contains 'test result: ok. 1 passed; 0 failed;') {
        error make {msg: $'TEST FAILURE: ($label) did not execute exactly one named test'}
    }
}

def log-run [file: path, command: list<string>] {
    let r = (do {
        $env.CARGO_TERM_COLOR = 'never'
        run-external $command.0 ...($command | skip 1)
    } | complete)
    {command: $command, exit_code: $r.exit_code, stdout: ($r.stdout | ansi strip), stderr: ($r.stderr | ansi strip)} | to json --indent 2 | save --force $file
    print --no-newline $r.stdout
    print --stderr --no-newline $r.stderr
    $r
}

def main [expected: string, output: path, browser: path, timer: path] {
    let root = $ROOT
    let head = (^git -C $root rev-parse HEAD | str trim)
    let status = (^git -C $root status --porcelain --untracked-files=no)
    guard $expected $head $status
    if not ($browser | path exists) or not ($timer | path exists) {
        error make {msg: 'ENVIRONMENT UNAVAILABLE: installed Chrome binary or GNU timeout missing; no browser parity result'}
    }
    let out = ($output | path expand)
    if ($out | path exists) { error make {msg: 'INPUT ERROR: output directory must not already exist'} }
    let manifest = ($root | path join 'scripts' 'layout-browser' 'grid-intrinsic.json')
    let capture = ($root | path join 'scripts' 'layout-browser' 'grid-capture.nu')
    let host = $'GitHub-hosted Linux; RUNNER_OS=($env.RUNNER_OS? | default "unknown"); RUNNER_ARCH=($env.RUNNER_ARCH? | default "unknown"); ImageOS=($env.ImageOS? | default "unknown"); ImageVersion=($env.ImageVersion? | default "unknown")'
    # The driver checks the clean tracked tree, SHA, process status, browser hash/version,
    # and result JSON. It uses no --no-sandbox flag and owns a new profile.
    let captured = (do { ^nu $capture capture $manifest $out $browser $timer 2.0 $host $expected } | complete)
    print --no-newline $captured.stdout
    print --stderr --no-newline $captured.stderr
    if $captured.exit_code != 0 { error make {msg: 'CAPTURE FAILURE: Chromium did not produce a validated result; inspect browser logs'} }
    {sha: $head, rustc: (^rustc -Vv), cargo: (^cargo -V), runner_os: ($env.RUNNER_OS? | default 'unknown'), runner_arch: ($env.RUNNER_ARCH? | default 'unknown'), image_os: ($env.ImageOS? | default 'unknown'), image_version: ($env.ImageVersion? | default 'unknown'), scope: 'hosted Chromium differential, not display or physical presentation'} | to json --indent 2 | save ($out | path join 'build-provenance.json')
    for mode in (modes) {
        $env.LAYOUT_BROWSER_CASES = ($out | path join 'cases.tsv')
        $env.LAYOUT_BROWSER_WALKS = ($out | path join $'walk-($mode.label).json')
        let replay = (log-run ($out | path join $'replay-($mode.label).json') [cargo test --locked --offline --release -p fusuma-ui --no-default-features --features $mode.features --test browser_grid_parity browser_grid_fixture_walks -- --ignored --exact --nocapture])
        require-one-test $replay $'browser replay ($mode.label)'
        if not ($env.LAYOUT_BROWSER_WALKS | path exists) { error make {msg: $'TEST FAILURE: missing ($mode.label) walk file'} }
    }
    let comparison = (do { ^nu $capture compare-both $manifest ($out | path join 'provenance.json') ($out | path join 'walk-fixed.json') ($out | path join 'walk-alloc.json') ($out | path join 'comparison.json') } | complete)
    print --no-newline $comparison.stdout
    print --stderr --no-newline $comparison.stderr
    if $comparison.exit_code != 0 { error make {msg: 'COMPARISON FAILURE: inspect comparison.json and capture/replay provenance'} }
    for mode in (modes) {
        let oracle = (log-run ($out | path join $'taffy-($mode.label).json') [cargo test --locked --offline --release -p fusuma-ui --no-default-features --features $mode.features --test astra_intrinsic_grid_oracle])
        if $oracle.exit_code != 0 { error make {msg: $'TEST FAILURE: Taffy differential ($mode.label) failed; see log'} }
        for name in [q18_reported_intrinsic_spans_match_taffy_in_both_walks q18_named_track_span_cases_match_taffy_in_both_walks competing_partial_and_full_spans_match_taffy_in_both_orders] {
            if not ($oracle.stdout | lines | any {|line| $line == $'test ($name) ... ok'}) {
                error make {msg: $'TEST FAILURE: missing Taffy differential ($name) in ($mode.label)'}
            }
        }
    }
}
