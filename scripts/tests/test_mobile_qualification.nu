#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/mobile_qualification.nu [trusted-ref required-file]
use ../ci/mobile_editor_tests.nu [commands passed]

const SHA = '1234567890123456789012345678901234567890'
const ROOT = (path self | path dirname | path join '..' '..')

def 'test mobile guard: exact trusted branch and commit required' [] {
    trusted-ref refs/heads/main $SHA $SHA
    trusted-ref refs/heads/mobile-native-integration $SHA $SHA
    assert error {|| trusted-ref refs/pull/42/merge $SHA $SHA }
    assert error {|| trusted-ref refs/heads/main $SHA '1234567' }
    assert error {|| trusted-ref refs/heads/main $SHA ('f' | fill -w 40 -c 'f') }
    assert error {|| trusted-ref refs/heads/main 'BAD' 'BAD' }
}

def 'test mobile artifacts: empty missing and directories are rejected' [] {
    let tmp = (mktemp -d | str trim)
    let path = ($tmp | path join artifact)
    assert error {|| required-file $path }
    '' | save $path
    assert error {|| required-file $path }
    'real artifact' | save -f $path
    required-file $path
    assert error {|| required-file $tmp }
    rm -r $tmp
}

def 'test mobile workflow: qualified hosts and explicit artifacts' [] {
    let gh = (open ($ROOT | path join .github workflows mobile-qualification.yml))
    let gt = (open ($ROOT | path join .gitea workflows mobile-qualification.yml))
    assert equal ($gh.on | columns) [push workflow_dispatch]
    assert equal $gh.on.push.branches [mobile-native-integration]
    assert equal $gh.jobs.guard.runs-on ubuntu-latest
    let editor = ($gh.jobs | get editor-tests)
    assert equal $editor.runs-on ubuntu-latest
    assert equal $editor.needs guard
    assert (($editor.steps | get -o run | compact | str join ' ') | str contains 'nu scripts/ci/mobile_editor_tests.nu')
    assert equal $gh.jobs.android.runs-on ubuntu-latest
    let android_uploads = ($gh.jobs.android.steps | where {|step| ($step.uses? | default '') | str starts-with 'actions/upload-artifact@' })
    assert equal ($android_uploads | get with.path | sort) ['target/android/fusuma-editor.apk' 'target/android/fusuma.apk']
    assert ($android_uploads | all {|step| $step.with.if-no-files-found == 'error' })
    let lane = (open --raw ($ROOT | path join scripts ci mobile_qualification.nu))
    assert ($lane | str contains "scripts/android.nu build '--editor-bridge'")
    assert ($lane | str contains 'required-file target/android/fusuma-editor.apk')
    assert equal $gh.jobs.ios.runs-on macos-latest
    assert equal ($gh.jobs | get linux-arm64.runs-on) ubuntu-24.04-arm
    assert ($lane | str contains 'required-file ($target_dir | path join aarch64-unknown-linux-gnu release fusuma-showcase-mobile)')
    let arm_upload = (($gh.jobs | get linux-arm64).steps | where {|step| ($step.uses? | default '') | str starts-with 'actions/upload-artifact@' } | first)
    assert equal $arm_upload.with.path 'target/mobile-qualification-linux-arm64/aarch64-unknown-linux-gnu/release/fusuma-showcase-mobile'
    for name in [android ios linux-arm64] {
        let job = ($gh.jobs | get $name)
        assert equal $job.needs guard
        let upload = ($job.steps | where {|step| ($step.uses? | default '') | str starts-with 'actions/upload-artifact@' } | first)
        assert equal $upload.with.if-no-files-found error
        assert not ($upload.with.path | is-empty)
    }
    assert ('unavailable' in ($gt.jobs | columns))
    assert not ('android' in ($gt.jobs | columns))
    assert (($gt.jobs.unavailable.steps.0.run) | str contains 'error make')
}

def 'test mobile editor matrix: exact fixed alloc shaped adapter and transport cases' [] {
    let matrix = commands
    assert equal ($matrix | length) 53
    assert ('host_publishes_current_snapshot_when_generation_or_focus_epoch_is_stale' in ($matrix | get name))
    for entry in [{kind: fixed, count: 9} {kind: alloc, count: 9} {kind: shaped, count: 1} {kind: ios-adapter, count: 5} {kind: transport, count: 11} {kind: android-adapter, count: 6} {kind: ios-native-ffi, count: 3} {kind: doctor, count: 5} {kind: declarative, count: 1} {kind: gallery, count: 3}] {
        assert equal ($matrix | where kind == $entry.kind | length) $entry.count
    }
    assert ($matrix | all {|t| '--locked' in $t.command and '--offline' in $t.command and '--exact' in $t.command and $t.name in $t.command })
    assert ($matrix | all {|t| '--ignored' not-in $t.command and '--include-ignored' not-in $t.command })
}

def 'test mobile editor matrix: zero ignored duplicate and contradictory results fail' [] {
    let name = 'editor::tests::virtual_composition_replaces_selection_and_commits_once'
    let receipt = $"running 1 test\ntest ($name) ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.00s\n"
    assert (passed $receipt $name)
    assert not (passed ($receipt | str replace 'running 1 test' 'running 0 tests') $name)
    assert not (passed ($receipt | str replace $'test ($name) ... ok' $'test ($name) ... ignored') $name)
    assert not (passed ($receipt | str replace '0 ignored' '1 ignored') $name)
    assert not (passed ($receipt | str replace 'test result: ok' 'test result: FAILED') $name)
    assert not (passed $'($receipt)($receipt)' $name)
    assert not (passed $"($receipt)\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s" $name)
    assert not (passed '' $name)
}

def main [] { run-tests }
