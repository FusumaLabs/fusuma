#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/gallery_state_capture.nu [guard selected-binary]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

def 'test gallery capture CI: only exact clean source revision qualifies' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard 'main' $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha '?? change.rs' }
}

def 'test gallery capture CI: only fresh cargo-selected test qualifies' [] {
    let source = '/repo/examples/gallery/tests/state_capture.rs'
    let target = '/tmp/fresh/target'
    let item = {reason: compiler-artifact, target: {name: state_capture, kind: [test], src_path: $source}, profile: {test: true}, executable: '/tmp/fresh/target/debug/deps/state_capture-a'}
    let json = ($item | to json -r)
    assert equal (selected-binary $json $source $target) $item.executable
    assert error {|| selected-binary '' $source $target }
    assert error {|| selected-binary ($json + "\n" + $json) $source $target }
    assert error {|| selected-binary (($item | update target.src_path '/stale/state_capture.rs') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update target.name 'another') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update target.kind [bin]) | to json -r) $source $target }
    assert error {|| selected-binary (($item | update profile.test false) | to json -r) $source $target }
    assert error {|| selected-binary (($item | update executable '/tmp/fresh/target/../stale/test') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update executable '/tmp/fresh/target-other/test') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update executable null) | to json -r) $source $target }
}

def 'test gallery capture CI: workflow is manual exact SHA and preserves captures' [] {
    for host in [.github .gitea] {
        let workflow = (open --raw ($ROOT | path join $host workflows/gallery-state-capture.yml))
        for fragment in ['workflow_dispatch:' 'expected_sha:' 'ref: ${{ github.sha }}' 'nu scripts/ci/gallery_state_capture.nu' 'uses: actions/upload-artifact@' 'if: always()' '          CAPTURE_OUTPUT: ${{ runner.temp }}/fusuma-gallery-states-' 'path: ${{ runner.temp }}/fusuma-gallery-states-'] {
            assert ($workflow | str contains $fragment)
        }
        assert (not ($workflow | str contains 'schedule:'))
        assert (not ($workflow | str contains 'pull_request:'))
    }
}

def main [] { run-tests }
