#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/mobile_qualification.nu [trusted-ref required-file]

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
    assert equal $gh.jobs.android.runs-on ubuntu-latest
    assert equal $gh.jobs.ios.runs-on macos-14
    assert equal ($gh.jobs | get linux-arm64.runs-on) ubuntu-24.04-arm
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

def main [] { run-tests }
