#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/lay04_geometry.nu [guard selected-binary required-receipts require-result]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

def 'test lay04: only exact clean source revision qualifies' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard 'main' $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha '?? shadow.rs' }
}

def 'test lay04: executable must be the one selected by fresh cargo build' [] {
    let source = '/repo/crates/fusuma-ui/tests/walks_agree.rs'
    let target = '/tmp/fresh/target'
    let item = {reason: compiler-artifact, target: {name: walks_agree, kind: [test], src_path: $source}, profile: {test: true}, executable: '/tmp/fresh/target/release/deps/walks_agree-a'}
    let json = ($item | to json -r)
    assert equal (selected-binary $json $source $target) $item.executable
    assert error {|| selected-binary '' $source $target }
    assert error {|| selected-binary ($json + "\n" + $json) $source $target }
    assert error {|| selected-binary (($item | update target.src_path '/stale/walks_agree.rs') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update executable '/tmp/other/walks_agree') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update executable '/tmp/fresh/target/../old/walks_agree') | to json -r) $source $target }
    assert error {|| selected-binary (($item | update profile.test false) | to json -r) $source $target }
}

def 'test lay04: one successful test and every case edit exactly once' [] {
    let receipts = (required-receipts)
    assert equal ($receipts | length) 20
    let good = {exit_code: 0, stdout: ('running 1 test\ntest lay04_matched_geometry_preflight ... \n' + ($receipts | str join "\n") + '\nok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 27 filtered out; finished in 0.01s\n' | str replace --all '\n' "\n")}
    require-result $good
    assert error {|| require-result ($good | update exit_code 1) }
    assert error {|| require-result ($good | update stdout { str replace 'running 1 test' 'running 0 tests' }) }
    assert error {|| require-result ($good | update stdout { str replace 'test lay04_matched_geometry_preflight ...' 'test unrelated ...' }) }
    assert error {|| require-result ($good | update stdout { str replace '1 passed; 0 failed;' '0 passed; 0 failed;' }) }
    for receipt in $receipts {
        assert error {|| require-result ($good | update stdout { str replace $receipt '' }) }
        assert error {|| require-result ($good | update stdout { $in + $receipt + "\n" }) }
    }
    assert error {|| require-result ($good | update stdout { $in + "LAY04_MATCH case=unknown edit=0 nodes=2\n" }) }
    assert error {|| require-result ($good | update stdout { str replace 'nodes=14' 'nodes=0' }) }
}

def 'test lay04: both hosted oracle workflows run same non-timed gate' [] {
    for dir in [.github .gitea] {
        let workflow = (open --raw ($ROOT | path join $dir workflows oracle.yml))
        assert equal (($workflow | lines | where {|line| $line | str contains 'nu scripts/ci/lay04_geometry.nu' }) | length) 1
    }
}

def main [] { run-tests }
