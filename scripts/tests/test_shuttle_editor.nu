#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/shuttle_editor.nu [guard require-tests require-work-tests require-replacement-test]
const ROOT = (path self | path dirname | path join '..' '..')

def 'test shuttle: exact clean source required' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard main $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha ' M source' }
}
def 'test shuttle: all schedules tests must actually run' [] {
    require-tests {exit_code: 0, stdout: 'test result: ok. 4 passed; 0 failed; 0 ignored;'} 4 'model'
    assert error {|| require-tests {exit_code: 0, stdout: 'test result: ok. 0 passed; 0 failed;'} 4 'model' }
    assert error {|| require-tests {exit_code: 1, stdout: 'test result: ok. 4 passed; 0 failed; 0 ignored;'} 4 'model' }
    assert error {|| require-tests {exit_code: 0, stdout: 'test result: ok. 3 passed; 0 failed; 1 ignored;'} 4 'model' }
}
def 'test shuttle: replacement schedule cannot be omitted' [] {
    let good = 'test tests::old_cancel_races_replacement_session_start ... ok'
    require-replacement-test $good
    assert error {|| require-replacement-test '' }
    assert error {|| require-replacement-test ($good | str replace ' ... ok' ' ... ignored') }
}
def 'test shuttle: production work schedules cannot be omitted' [] {
    let good = [
        'cancelled_real_job_ignores_late_wake_and_never_delivers'
        'real_blocking_publication_races_initial_poll'
        'real_blocking_publication_wakes_latest_registered_waker'
        'real_jobs_wake_races_poll_without_losing_or_duplicating_completion'
    ] | each {|name| $'test work_tests::($name) ... ok'}
    require-work-tests ($good | str join "\n")
    assert error {|| require-work-tests ($good | skip 1 | str join "\n") }
    assert error {|| require-work-tests (($good | str join "\n") | str replace ' ... ok' ' ... ignored') }
}
def 'test shuttle: hosted only and real source included' [] {
    let w = (open --raw ($ROOT | path join '.github' 'workflows' 'shuttle-editor.yml'))
    let g = (open --raw ($ROOT | path join '.gitea' 'workflows' 'shuttle-editor.yml'))
    let h = (open --raw ($ROOT | path join 'scripts' 'concurrency' 'shuttle-editor' 'src' 'lib.rs'))
    assert ($w | str contains 'runs-on: ubuntu-24.04')
    assert ($w | str contains 'cargo fetch --locked')
    assert ($w | str contains 'persist-credentials: false')
    assert ($g | str contains 'ENVIRONMENT UNAVAILABLE')
    assert ($h | str contains 'crates/fusuma-platform-desktop/src/editor_bridge/atomic_state.rs')
    assert ($h | str contains 'crates/fusuma/src/reactive/work.rs')
    assert ($h | str contains 'shuttle::check_random')
    let helper = (open --raw ($ROOT | path join 'scripts' 'ci' 'shuttle_editor.nu'))
    assert ($helper | str contains "require-tests $modeled 10 'Shuttle admission and production async work'")
}
def main [] { run-tests }
