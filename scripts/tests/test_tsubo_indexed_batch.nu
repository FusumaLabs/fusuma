#!/usr/bin/env nu
use std/assert
use runner.nu *
use ../ci/tsubo_indexed_batch.nu [guard require-result]
const ROOT = (path self | path dirname | path join '..' '..' | path expand --strict)

def 'test indexed batch: require exact clean source' [] {
    let sha = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
    guard $sha $sha ''
    assert error {|| guard 'main' $sha '' }
    assert error {|| guard $sha 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' '' }
    assert error {|| guard $sha $sha '?? new-file' }
}

def 'test indexed batch: reject missing duplicated or nonpassing test' [] {
    let good = {exit_code: 0, stdout: "running 1 test\ntest tree::extended_tree_tests::indexed_batch_reorders_offsets_after_atomic_short_scratch ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 251 filtered out; finished in 0.01s\n"}
    require-result $good
    assert error {|| require-result ($good | update exit_code 1) }
    assert error {|| require-result ($good | update stdout { str replace 'running 1 test' 'running 0 tests' }) }
    assert error {|| require-result ($good | update stdout { str replace ' ... ok' ' ... ignored' }) }
    assert error {|| require-result ($good | update stdout { str replace '1 passed' '0 passed' }) }
    assert error {|| require-result ($good | update stdout { $in + $good.stdout }) }
}

def 'test indexed batch: github and gitea require the same control' [] {
    for dir in [.github .gitea] {
        let workflow = (open --raw ($ROOT | path join $dir workflows oracle.yml))
        assert equal (($workflow | lines | where {|line| $line | str contains 'nu scripts/ci/tsubo_indexed_batch.nu' }) | length) 1
    }
}

def main [] { run-tests }
