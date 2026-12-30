#!/usr/bin/env nu
use std/assert
use runner.nu *

const ROOT = (path self | path dirname | path join '..' '..')

def 'test headless workflow: explicit trusted dispatch only' [] {
    let gh = (open ($ROOT | path join .github workflows mobile-headless.yml))
    let gt = (open ($ROOT | path join .gitea workflows mobile-headless.yml))
    assert equal ($gh.on | columns) [workflow_dispatch]
    let inputs = $gh.on.workflow_dispatch.inputs
    assert equal $inputs.expected_sha.required true
    assert equal $inputs.target.required true
    assert equal $inputs.target.options [ios linux]
    assert equal $gh.permissions.contents read
    let guard = $gh.jobs.guard
    let checkout = ($guard.steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/checkout@' } | first)
    assert equal $checkout.with.ref '${{ github.sha }}'
    assert equal $checkout.with.persist-credentials false
    let verify = ($guard.steps | where {|s| ($s.run? | default '') | str contains 'mobile_qualification.nu guard' } | first)
    assert equal $verify.env.SHA '${{ github.sha }}'
    assert equal $verify.env.EXPECTED '${{ inputs.expected_sha }}'
    assert ($guard.steps | any {|s| ($s.run? | default '') | str contains 'MOBILE_TARGET not-in' })
    assert ($guard.steps | any {|s| ($s.run? | default '') == 'nu scripts/tests/test_mobile_sway_build.nu' })
    assert equal ($gt.on | columns) [workflow_dispatch]
    assert equal ($gt.jobs | columns) [unavailable]
    assert ($gt.jobs.unavailable.steps.0.run | str contains 'error make')
}

def 'test headless workflow: actual lane entrypoints and evidence remain independent' [] {
    let wf = (open ($ROOT | path join .github workflows mobile-headless.yml))
    assert equal ($wf.jobs | columns) [guard ios linux]
    for lane in [ios linux] {
        let job = ($wf.jobs | get $lane)
        assert equal $job.needs guard
        assert equal $job.if $"inputs.target == '($lane)'"
        assert (($job | get -o continue-on-error | default false) == false)
        let checkout = ($job.steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/checkout@' } | first)
        assert equal $checkout.with.ref '${{ github.sha }}'
        assert equal $checkout.with.persist-credentials false
        let artifact = ($job.steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/upload-artifact@' } | first)
        assert ($artifact.with.path | str contains $'target/mobile-headless/($lane)/')
        assert ($artifact.with.path | str contains 'ci-provenance.json')
        assert equal $artifact.with.if-no-files-found error
        assert ($artifact.with.name | str contains '${{ github.sha }}')
        assert ($job.steps | any {|s| ($s.env?.MOBILE_SHA? | default '') == '${{ github.sha }}' })
    }
    let ios = $wf.jobs.ios
    assert equal $ios.runs-on macos-latest
    assert ($ios.steps | any {|s| ($s.run? | default '') | str contains 'scripts/ci/ios_simulator_ui.nu --device-type' })
    assert ($ios.steps | any {|s| ($s.run? | default '') | str contains 'rustup target add aarch64-apple-ios-sim' })
    assert (($ios.steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/upload-artifact@' } | first).with.path | str contains 'Results.xcresult')
    let linux = $wf.jobs.linux
    assert equal $linux.runs-on ubuntu-latest
    assert ($linux.steps | any {|s| ($s.run? | default '') | str contains 'scripts/mobile/linux_wayland.nu run' })
    assert ($linux.steps | any {|s| ($s.run? | default '') == 'nu scripts/ci/mobile_sway_build.nu' })
    let run_steps = ($linux.steps | get -o run | compact | str join "\n")
    assert equal ($run_steps | split row 'target/mobile-headless-sway-build/x86_64-unknown-linux-gnu/release/fusuma-showcase-mobile' | length) 3
    assert (not ($run_steps | str contains 'target/x86_64-unknown-linux-gnu/release/fusuma-showcase-mobile'))
    assert (not ($run_steps | str contains 'target/release/fusuma-showcase-mobile'))
    assert ($linux.steps | any {|s| ($s.run? | default '') | str contains 'sway grim' })
}

def main [] { run-tests }
