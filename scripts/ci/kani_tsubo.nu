#!/usr/bin/env nu
# Only Kani's own verdict on the named bounded harness counts as a proof.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def guard [expected: string, head: string, tracked_status: string] {
    if $expected !~ '^[a-f0-9]{40}$' or $head != $expected {
        error make {msg: 'INPUT ERROR: expected full checkout SHA must equal HEAD'}
    }
    if not ($tracked_status | str trim | is-empty) {
        error make {msg: 'INPUT ERROR: tracked checkout is dirty'}
    }
}

export def require-verdict [r: record] {
    if $r.exit_code != 0 or not ($r.stdout | str contains 'VERIFICATION:- SUCCESSFUL') {
        error make {msg: 'KANI FAILURE: named harness did not return a successful verification'}
    }
}

def main [expected: string] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    let status = (^git -C $ROOT status --porcelain --untracked-files=no)
    guard $expected $head $status
    let version = (do { ^cargo kani --version } | complete)
    if $version.exit_code != 0 or not ($version.stdout | str contains '0.63.0') {
        error make {msg: 'ENVIRONMENT UNAVAILABLE: Kani 0.63.0 is required'}
    }
    print $version.stdout
    print (^rustc -Vv)
    print $'source=($head); proof=tsubo_definite_fill_conservation; bounds: 3 tracks, room <= 255, weights 0..7, total > 0'
    cd $ROOT
    $env.CARGO_NET_OFFLINE = 'true'
    let result = (do { ^cargo kani -p tsubo --harness tsubo_definite_fill_conservation } | complete)
    print --no-newline $result.stdout
    print --stderr --no-newline $result.stderr
    require-verdict $result
}
