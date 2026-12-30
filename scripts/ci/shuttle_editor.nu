#!/usr/bin/env nu
# Only executed tests on the exact checkout qualify; no modeled JNI claims.
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

export def guard [expected: string, head: string, status: string] {
    if $expected !~ '^[a-f0-9]{40}$' or $expected != $head {
        error make {msg: 'INPUT ERROR: expected full checkout SHA must equal HEAD'}
    }
    if not ($status | str trim | is-empty) {
        error make {msg: 'INPUT ERROR: tracked checkout is dirty'}
    }
}

export def require-tests [result: record, count: int, name: string] {
    if $result.exit_code != 0 or not ($result.stdout | str contains $'test result: ok. ($count) passed; 0 failed; 0 ignored;') {
        error make {msg: $'TEST FAILURE: ($name) did not execute all required tests'}
    }
}

export def require-replacement-test [stdout: string] {
    if not ($stdout | str contains 'test tests::old_cancel_races_replacement_session_start ... ok') {
        error make {msg: 'TEST FAILURE: missing old cancellation versus replacement admission schedule'}
    }
}

export def require-work-tests [stdout: string] {
    for test in [
        'cancelled_real_job_ignores_late_wake_and_never_delivers'
        'real_blocking_publication_races_initial_poll'
        'real_blocking_publication_wakes_latest_registered_waker'
        'real_jobs_wake_races_poll_without_losing_or_duplicating_completion'
    ] {
        if not ($stdout | str contains $'test work_tests::($test) ... ok') {
            error make {msg: $'TEST FAILURE: missing production work schedule ($test)'}
        }
    }
}

def main [expected: string] {
    let head = (^git -C $ROOT rev-parse HEAD | str trim)
    let status = (^git -C $ROOT status --porcelain --untracked-files=no)
    guard $expected $head $status
    cd $ROOT
    print $'source=($head); Shuttle=0.8.1; scheduler=random; schedules=1000 per case; work seed=7; sources=production atomic_state.rs and work.rs'
    print (^rustc -Vv)
    $env.CARGO_NET_OFFLINE = 'true'
    let modeled = (do { ^cargo test --locked --offline --manifest-path scripts/concurrency/shuttle-editor/Cargo.toml -- --nocapture --test-threads 1 } | complete)
    print --no-newline $modeled.stdout
    print --stderr --no-newline $modeled.stderr
    require-tests $modeled 10 'Shuttle admission and production async work'
    require-replacement-test $modeled.stdout
    require-work-tests $modeled.stdout
    # The native bridge regressions exercise actual mpsc replies and app ownership;
    # they are not modeled schedules or evidence for Android ArcSwap internals.
    let native = (do { ^cargo test --locked --offline -p fusuma-platform-desktop --test editor_bridge -- --nocapture } | complete)
    print --no-newline $native.stdout
    print --stderr --no-newline $native.stderr
    if $native.exit_code != 0 or not ($native.stdout | str contains 'test result: ok.') or not ($native.stdout | str contains 'test native_close_wins_before_admission_and_old_request_cannot_mutate ... ok') or not ($native.stdout | str contains 'test suspended_host_disconnects_pending_and_old_clients_before_fresh_session ... ok') {
        error make {msg: 'TEST FAILURE: native editor bridge regressions failed'}
    }
}
